










use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenAccount};

use crate::constants::{LAUNCH_SEED, TEAM_SLOT_SEED};
use crate::errors::FloorError;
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

pub fn team_share_buy_v2<'info>(ctx: Context<'info, TeamShareBuyV2<'info>>, amount: u64, min_out: u64) -> Result<()> {
    let a = &ctx.accounts;
    let extras = hook_extras_at(ctx.remaining_accounts, 0)?;
    let launch = a.launch.key();
    let member = a.member.key();
    let place = place_of(&a.team_slot.to_account_info(), &launch, &member)?;
    let clock = Clock::get()?;
    let gross = take_owed(&mut *a.launch.load_mut()?, place, amount)?;

    let mut d = market_buy(&a.launch, a.base_mint.supply, member, gross, min_out, &clock, [false; 3], TRADE_KIND_TEAM_SHARE, floor_math::v2::book::SOL_BUY_WALK_STEPS)?;
    require!(d.to_ref == [0; 3], FloorError::BadAccount);
    let ev = {
        let mut l = a.launch.load_mut()?;
        give_back(&mut l, place, d.refund)?;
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

    let to_f = holder_fee_w0(&a.launch, &extras[2], d.ev.fees[4])?;
    add_holder_reward(&la, &extras[2], &extras[5], holder_reward(&d) - to_f, d.ev.s_circ, seeds)?;
    ev_to_f(&mut d.ev, to_f);
    floor_hook::cpi::transfer_checked(&a.base_token_program.to_account_info(), &a.token_vault.to_account_info(), &a.base_mint.to_account_info(), &a.member_base.to_account_info(), &la, extras, d.out, a.base_mint.decimals, &[seeds])?;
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
    fn the_first_buyback_of_a_day_is_marked_once() {
        let mut l = zeroed_launch();
        assert!(mark_day(&mut l, 86_400 * 3 + 5));
        assert_eq!(l.team_share_buy_day, 4);
        assert!(!mark_day(&mut l, 86_400 * 4 - 1));
        assert!(mark_day(&mut l, 86_400 * 4));
    }
}
