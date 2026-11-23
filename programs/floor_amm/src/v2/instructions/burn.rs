














use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{self, BurnChecked, Mint};

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, PotsSwept, TokensBurned};
use crate::instructions::util::{mint_supply, require_ata, token_amount};
use crate::state::{TeamSlot, KIND_WALLET, MEMBER_IN, TEAM_SLOT_SIZE};
use crate::v2::book_io::load_book;
use crate::v2::instructions::claim_holder::{check_book, check_hook_program, check_position_address, clamp_position};
use crate::v2::instructions::sync_burns::{refreshed, sweep_all_burned};
use crate::v2::instructions::trade::snapshot;
use crate::v2::state::LaunchV2;

#[event_cpi]
#[derive(Accounts)]
pub struct BurnTokensV2<'info> {
    pub holder: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    pub team_slot: UncheckedAccount<'info>,
    #[account(mut, address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, address = launch.load()?.token_vault @ FloorError::BadAccount)]
    pub token_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub holder_account: UncheckedAccount<'info>,
    pub base_token_program: Program<'info, Token2022>,
    /// CHECK:
    #[account(mut)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub position: UncheckedAccount<'info>,
    /// CHECK:
    pub hook_program: UncheckedAccount<'info>,
}


pub(crate) fn member_places(team_slot: &AccountInfo, launch: &Pubkey, holder: &Pubkey) -> Result<[bool; MAX_MEMBERS]> {
    let mut p = [false; MAX_MEMBERS];
    if team_slot.key == launch {
        return Ok(p);
    }
    require!(*team_slot.owner == crate::ID, FloorError::BadAccount);
    let d = team_slot.try_borrow_data()?;
    require!(d.len() >= 8 + TEAM_SLOT_SIZE && d[..8] == *TeamSlot::DISCRIMINATOR, FloorError::BadAccount);
    let s: &TeamSlot = bytemuck::from_bytes(&d[8..8 + TEAM_SLOT_SIZE]);
    require_keys_eq!(s.launch, *launch, FloorError::BadAccount);
    let key = holder.to_bytes();
    for (i, m) in s.members.iter().enumerate() {
        p[i] = m.state == MEMBER_IN && m.kind == KIND_WALLET && m.key == key;
    }
    Ok(p)
}

#[inline(never)]
pub fn burn_tokens_v2<'info>(ctx: Context<'info, BurnTokensV2<'info>>, place: u8, team_amount: u64, wallet_amount: u64) -> Result<()> {
    let a = &ctx.accounts;
    require!(team_amount > 0 || wallet_amount > 0, FloorError::NothingToDo);
    let i = place as usize;
    require!(i < MAX_MEMBERS, FloorError::BadAccount);
    check_hook_program(&a.hook_program)?;
    let (launch, holder, mint) = (a.launch.key(), a.holder.key(), a.base_mint.key());
    check_book(&a.holder_book, &launch)?;
    check_position_address(&a.position, &launch, &holder)?;
    require_ata(a.holder_account.key, &holder, &mint, &anchor_spl::token_2022::ID)?;
    require_keys_eq!(*a.holder_account.owner, anchor_spl::token_2022::ID, FloorError::BadAccount);
    let (creator, bump) = {
        let l = a.launch.load()?;
        (l.creator, l.bump)
    };
    let is_creator = holder == creator;
    let mut places = member_places(&a.team_slot, &launch, &holder)?;
    let role: u8 = if is_creator { 1 } else if places.iter().any(|x| *x) { 2 } else { 0 };
    if is_creator {
        places[0] = true;
    }
    if team_amount > 0 {
        require!(places[i], FloorError::RoleNotHeld);
    }
    let wallet = token_amount(&a.holder_account)?;
    let (split, from_tb, from_bought, balance_before, owed_after) = {
        let mut l = a.launch.load_mut()?;
        let (split, from_tb, from_bought) = if team_amount > 0 { l.burn_team_buy(i, team_amount, Clock::get()?.unix_timestamp.max(0) as u64)? } else { (None, 0, 0) };


        let mut parts = 0u64;
        for (k, held) in places.iter().enumerate() {
            if *held {
                parts = parts.checked_add(l.team_buy_owed[k]).and_then(|v| v.checked_add(l.slot_bought_owed[k])).ok_or(FloorError::Overflow)?;
            }
        }
        if is_creator {
            parts = parts.checked_add(l.creator_locked).ok_or(FloorError::Overflow)?;
        }
        let before = wallet.checked_add(parts).and_then(|v| v.checked_add(team_amount)).ok_or(FloorError::Overflow)?;
        let left = l.team_buy_owed[i].checked_add(l.slot_bought_owed[i]).ok_or(FloorError::Overflow)?;
        (split, from_tb, from_bought, before, left)
    };
    if wallet_amount > 0 {
        token_interface::burn_checked(
            CpiContext::new(
                a.base_token_program.key(),
                BurnChecked { mint: a.base_mint.to_account_info(), from: a.holder_account.to_account_info(), authority: a.holder.to_account_info() },
            ),
            wallet_amount,
            a.base_mint.decimals,
        )?;
    }
    if team_amount > 0 {
        let mk = mint.to_bytes();
        let seeds: &[&[u8]] = &[LAUNCH_SEED, &mk, &[bump]];
        token_interface::burn_checked(
            CpiContext::new_with_signer(
                a.base_token_program.key(),
                BurnChecked { mint: a.base_mint.to_account_info(), from: a.token_vault.to_account_info(), authority: a.launch.to_account_info() },
                &[seeds],
            ),
            team_amount,
            a.base_mint.decimals,
        )?;
    }
    let live = mint_supply(&a.base_mint.to_account_info())?;
    let (e, swept) = {
        let mut l = a.launch.load_mut()?;
        (l.supply, l.incinerated) = refreshed(l.supply, l.incinerated, live)?;
        require!(token_amount(&a.token_vault.to_account_info())? >= l.tokens_booked().ok_or(FloorError::Overflow)?, FloorError::ClaimsShort);
        let mut b = load_book(&l);
        let (_, s_circ) = snapshot(&l, &b);

        let swept = sweep_all_burned(&mut l, &mut b)?;
        (TokensBurned {
            launch,
            wallet: holder,
            role,
            place: if team_amount > 0 { place } else { 0 },
            from_team_buy: from_tb,
            from_wallet: wallet_amount,
            balance_before,
            owed_after: if team_amount > 0 { owed_after } else { 0 },
            split: split.unwrap_or([0; MAX_MEMBERS]),
            supply: l.supply,
            s_out: s_circ,
            floor_after_x64: floor_math::v2::sqrt::price_x64(b.sqrt_f),
            slot: Clock::get()?.slot,
            from_share_bought: from_bought,
        }, swept)
    };

    if wallet_amount > 0 {
        clamp_position(&a.holder_book, &a.position, &a.holder_account, &a.hook_program)?;
    }
    emit_event!(ctx, e);
    if swept > 0 {
        emit_event!(ctx, PotsSwept { launch, amount: swept, reason: 2 });
    }
    Ok(())
}
