
















use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenAccount};

use crate::constants::{LAUNCH_SEED, TEAM_SLOT_SEED};
use crate::errors::FloorError;
use crate::instructions::referrals::{credit, trade_ctx};
use crate::market::TraderCtx;
use crate::instructions::util::{token_amount, transfer, trim_slices};
use crate::events::{emit_event, TeamShareBought};
use crate::state::{TeamSlot, KIND_WALLET, MEMBER_IN, TEAM_SLOT_SIZE};
use crate::v2::instructions::trade::{add_holder_reward, emit_trade_events, ev_to_f, holder_fee_w0, holder_reward, hook_extras_at, market_buy, TRADE_KIND_TEAM_SHARE};
use crate::v2::state::LaunchV2;



#[event_cpi]
#[derive(Accounts)]
pub struct TeamShareBuyV2<'info> {

    #[account(mut)]
    pub member: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(address = launch.load()?.quote_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut, address = launch.load()?.token_vault @ FloorError::BadAccount)]
    pub token_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    /// CHECK:
    #[account(seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump)]
    pub team_slot: UncheckedAccount<'info>,

    #[account(mut, token::mint = base_mint, token::authority = member, constraint = member_base.key() != token_vault.key() @ FloorError::BadAccount)]
    pub member_base: Box<InterfaceAccount<'info, TokenAccount>>,
    pub base_token_program: Program<'info, Token2022>,
}


fn place_of(si: &AccountInfo, launch: &Pubkey, member: &Pubkey) -> Result<usize> {
    require!(*si.owner == crate::ID, FloorError::NotTeamMember);
    let d = si.try_borrow_data()?;
    require!(d.len() >= 8 + TEAM_SLOT_SIZE && d[..8] == *TeamSlot::DISCRIMINATOR, FloorError::NotTeamMember);
    let s: &TeamSlot = bytemuck::from_bytes(&d[8..8 + TEAM_SLOT_SIZE]);
    require_keys_eq!(s.launch, *launch, FloorError::BadAccount);
    let key = member.to_bytes();
    s.members.iter().position(|m| m.state == MEMBER_IN && m.kind == KIND_WALLET && m.key == key).ok_or_else(|| error!(FloorError::NotTeamMember))
}


fn take_owed(l: &mut LaunchV2, place: usize, amount: u64) -> Result<u64> {
    let owed = l.slot_owed[place];
    let gross = if amount == 0 { owed } else { amount.min(owed) };
    require!(gross > 0, FloorError::NothingToDo);
    l.slot_owed[place] = owed - gross;
    l.slot_owed_total = l.slot_owed_total.checked_sub(gross).ok_or(FloorError::Overflow)?;
    Ok(gross)
}


fn give_back(l: &mut LaunchV2, place: usize, refund: u64) -> Result<()> {
    l.slot_owed[place] = l.slot_owed[place].checked_add(refund).ok_or(FloorError::Overflow)?;
    l.slot_owed_total = l.slot_owed_total.checked_add(refund).ok_or(FloorError::Overflow)?;
    Ok(())
}


fn mark_day(l: &mut LaunchV2, ts: i64) -> bool {
    let day = (ts.max(0) as u64) / 86_400 + 1;
    let first = l.team_share_buy_day != day;
    l.team_share_buy_day = day;
    first
}


pub const REF_AT: usize = floor_hook::cpi::EXTRAS;

pub const REF_QUOTE_EXTRAS_AT: usize = REF_AT + 3;
pub const REF_POSITION_AT: usize = REF_QUOTE_EXTRAS_AT + floor_hook::cpi::EXTRAS;




fn ref_shape(len: usize, quote_hooked: bool, hook_at_14: bool) -> Option<bool> {
    if len < REF_QUOTE_EXTRAS_AT {
        return None;
    }
    if !quote_hooked {
        return Some(false);
    }
    (len > REF_POSITION_AT && hook_at_14).then_some(true)
}




fn member_referral<'a, 'info>(a: &TeamShareBuyV2<'info>, rem: &'a [AccountInfo<'info>], member: &Pubkey, quote_program: &Pubkey) -> (TraderCtx, Option<&'a [AccountInfo<'info>]>) {
    let none = (TraderCtx::default(), None);
    let hook_at_14 = rem.get(REF_POSITION_AT - 1).is_some_and(|h| *h.key == floor_hook::ID);
    let quote_hooked = crate::v2::books::quote_hooked(&a.quote_mint.to_account_info());
    let Some(hooked) = ref_shape(rem.len(), quote_hooked, hook_at_14) else { return none };
    if !a.quote_vault.to_account_info().is_writable || rem[REF_AT + 2].key != quote_program {
        return none;
    }
    let who = [*member];
    let (c, ok) = trade_ctx(rem.get(REF_AT), rem.get(REF_AT + 1), None, &who, &a.quote_mint.key(), quote_program);
    if !ok || !c.tiers.iter().any(|t| *t) {
        return none;
    }
    if !hooked {
        return (c, Some(&[]));
    }
    let x = &rem[REF_QUOTE_EXTRAS_AT..=REF_POSITION_AT];
    let p = &rem[REF_POSITION_AT];
    if !p.is_writable || *p.key != floor_hook::state::position_address(x[1].key, rem[REF_AT].key).0 {
        return none;
    }
    (c, Some(x))
}


fn pay_member_refs<'info>(a: &TeamShareBuyV2<'info>, rem: &[AccountInfo<'info>], x: &[AccountInfo<'info>], to_ref: [u64; 3], seeds: &[&[u8]]) -> Result<()> {
    let refs: u64 = to_ref.iter().sum();
    if refs == 0 {
        return Ok(());
    }
    let (tr, rv, qp) = (&rem[REF_AT], &rem[REF_AT + 1], &rem[REF_AT + 2]);
    let (qv, qm, la) = (a.quote_vault.to_account_info(), a.quote_mint.to_account_info(), a.launch.to_account_info());
    let before = token_amount(rv)?;
    if x.is_empty() {
        transfer(qp, &qv, &qm, rv, &la, refs, a.quote_mint.decimals, Some(&[seeds]))?;
    } else {
        floor_hook::cpi::transfer_checked(qp, &qv, &qm, rv, &la, x, refs, a.quote_mint.decimals, &[seeds])?;
    }
    credit(tr, trim_slices(to_ref, token_amount(rv)?.saturating_sub(before)))
}

pub fn team_share_buy_v2<'info>(ctx: Context<'info, TeamShareBuyV2<'info>>, amount: u64, min_out: u64) -> Result<()> {
    let a = &ctx.accounts;
    let extras = hook_extras_at(ctx.remaining_accounts, 0)?;
    let launch = a.launch.key();
    let member = a.member.key();
    let place = place_of(&a.team_slot.to_account_info(), &launch, &member)?;
    let clock = Clock::get()?;
    let quote_program = a.launch.load()?.quote_token_program;

    let (refs, ref_x) = member_referral(a, ctx.remaining_accounts, &member, &quote_program);
    let gross = take_owed(&mut *a.launch.load_mut()?, place, amount)?;
    let mut d = market_buy(&a.launch, a.base_mint.supply, member, gross, min_out, &clock, &refs, TRADE_KIND_TEAM_SHARE, floor_math::v2::book::SOL_BUY_WALK_STEPS)?;
    require!(ref_x.is_some() || d.to_ref == [0; 3], FloorError::BadAccount);
    let ev = {
        let mut l = a.launch.load_mut()?;
        give_back(&mut l, place, d.refund)?;


        l.slot_bought_owed[place] = l.slot_bought_owed[place].checked_add(d.out).ok_or(FloorError::Overflow)?;
        let first_today = mark_day(&mut l, clock.unix_timestamp);
        TeamShareBought {
            launch,
            member,
            place: place as u8,
            spent: gross - d.refund,
            refund: d.refund,
            tokens: d.out,
            share_left: l.slot_owed[place],
            bought_owed: l.slot_bought_owed[place],
            day: l.team_share_buy_day,
            first_today,
            ts: clock.unix_timestamp,
        }
    };
    let base_mint = a.base_mint.key();
    let bump = [d.bump];
    let seeds: &[&[u8]] = &[LAUNCH_SEED, base_mint.as_ref(), &bump];
    let la = a.launch.to_account_info();
    if let Some(x) = ref_x {
        pay_member_refs(a, ctx.remaining_accounts, x, d.to_ref, seeds)?;
    }

    let to_f = holder_fee_w0(&a.launch, &extras[2], d.ev.fees[4])?;
    add_holder_reward(&la, &extras[2], &extras[5], holder_reward(&d) - to_f, d.ev.s_circ, seeds)?;
    ev_to_f(&mut d.ev, to_f);
    emit_trade_events(&ctx.accounts.event_authority, &d)?;
    emit_event!(ctx, ev);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed_launch() -> Box<LaunchV2> {
        unsafe { Box::<LaunchV2>::new_zeroed().assume_init() }
    }

    #[test]
    fn the_cap_is_what_is_owed_and_the_refund_stays_owed() {
        let mut l = zeroed_launch();
        l.slot_owed[1] = 500;
        l.slot_owed[0] = 7;
        l.slot_owed_total = 507;
        assert_eq!(take_owed(&mut l, 1, 0).unwrap(), 500, "0 = everything owed");
        give_back(&mut l, 1, 500).unwrap();
        assert_eq!(take_owed(&mut l, 1, 9_999).unwrap(), 500, "more than owed is capped");
        give_back(&mut l, 1, 40).unwrap();
        assert_eq!((l.slot_owed[1], l.slot_owed_total), (40, 47));
        assert_eq!(take_owed(&mut l, 1, 10).unwrap(), 10);
        assert_eq!((l.slot_owed[1], l.slot_owed_total), (30, 37));
        assert_eq!(take_owed(&mut l, 2, 0).unwrap_err(), FloorError::NothingToDo.into());
    }



    #[test]
    fn the_member_referral_group_is_optional_and_trailing() {
        assert_eq!((REF_AT, REF_QUOTE_EXTRAS_AT, REF_POSITION_AT), (6, 9, 15));
        for len in [0, 6, 7, 8] {
            for hooked in [false, true] {
                assert_eq!(ref_shape(len, hooked, true), None, "{len} accounts: no referral");
            }
        }
        assert_eq!(ref_shape(9, false, false), Some(false), "the three: a plain quote");
        assert_eq!(ref_shape(16, false, true), Some(false), "a plain quote ignores anything after the three");
        assert_eq!(ref_shape(9, true, false), None, "a launch-token quote without its group: no tier, the buy fills");
        assert_eq!(ref_shape(15, true, true), None, "the quote's six without the position: no tier");
        assert_eq!(ref_shape(16, true, false), None, "slot 14 not floor_hook: no tier");
        assert_eq!(ref_shape(16, true, true), Some(true), "the whole hooked group");
    }

    #[test]
    fn the_first_buyback_of_a_day_is_marked_once() {
        let mut l = zeroed_launch();
        assert!(mark_day(&mut l, 86_400 * 3 + 5));
        assert_eq!(l.team_share_buy_day, 4);
        assert!(!mark_day(&mut l, 86_400 * 4 - 1));
        assert!(mark_day(&mut l, 86_400 * 4));
    }
}
