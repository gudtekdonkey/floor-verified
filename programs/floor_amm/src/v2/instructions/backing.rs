




use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenInterface};

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::events::{emit_event, BackingCredited, PlatformCredited};
use crate::instructions::util::token_amount;
use crate::v2::book_io::load_book;
use crate::v2::instructions::trade::snapshot;
use crate::v2::state::LaunchV2;


#[event_cpi]
#[derive(Accounts)]
pub struct CreditBackingV2<'info> {
    pub donor: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(address = launch.load()?.quote_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub donor_quote: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    #[account(address = launch.load()?.quote_token_program @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,
}


#[inline(never)]
fn nobody_backed(l: &LaunchV2) -> bool {
    snapshot(l, &load_book(l)).1 == 0
}


fn book_credit(l: &mut LaunchV2, received: u64) -> Result<u64> {
    l.floor = l.floor.checked_add(received).ok_or(FloorError::Overflow)?;
    l.backing_credited = l.backing_credited.checked_add(received).ok_or(FloorError::Overflow)?;
    Ok(l.floor)
}


pub fn credit_backing_v2<'info>(ctx: Context<'info, CreditBackingV2<'info>>, amount: u64) -> Result<()> {
    let a = &ctx.accounts;
    require!(amount > 0, FloorError::NothingToDo);
    require!(!nobody_backed(&*a.launch.load()?), FloorError::NobodyBacked);
    let qv = a.quote_vault.to_account_info();
    let before = token_amount(&qv)?;
    let qm = a.quote_mint.to_account_info();
    let hooked = crate::v2::books::quote_hooked(&qm);
    crate::v2::books::quote_out(&a.quote_token_program.to_account_info(), &a.donor_quote.to_account_info(), &qm, &qv, &a.donor.to_account_info(), hooked, ctx.remaining_accounts.get(..floor_hook::cpi::EXTRAS), amount, a.quote_mint.decimals, &[])?;
    let received = token_amount(&qv)?.checked_sub(before).ok_or(FloorError::Overflow)?;
    let f_after = book_credit(&mut *a.launch.load_mut()?, received)?;
    emit_event!(ctx, BackingCredited { launch: a.launch.key(), donor: a.donor.key(), amount: received, f_after, slot: Clock::get()?.slot });
    Ok(())
}


#[event_cpi]
#[derive(Accounts)]
pub struct CreditPlatformV2<'info> {
    pub payer: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(address = launch.load()?.quote_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub payer_quote: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    #[account(address = launch.load()?.quote_token_program @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,
}


fn book_platform(l: &mut LaunchV2, received: u64) -> Result<()> {
    l.platform_owed = l.platform_owed.checked_add(received).ok_or(FloorError::Overflow)?;
    Ok(())
}




pub fn credit_platform_v2<'info>(ctx: Context<'info, CreditPlatformV2<'info>>, amount: u64, memo: [u8; 32]) -> Result<()> {
    let a = &ctx.accounts;
    require!(amount > 0, FloorError::NothingToDo);
    let qv = a.quote_vault.to_account_info();
    let before = token_amount(&qv)?;
    let qm = a.quote_mint.to_account_info();
    let hooked = crate::v2::books::quote_hooked(&qm);
    crate::v2::books::quote_out(&a.quote_token_program.to_account_info(), &a.payer_quote.to_account_info(), &qm, &qv, &a.payer.to_account_info(), hooked, ctx.remaining_accounts.get(..floor_hook::cpi::EXTRAS), amount, a.quote_mint.decimals, &[])?;
    let received = token_amount(&qv)?.checked_sub(before).ok_or(FloorError::Overflow)?;
    require!(received > 0, FloorError::NothingToDo);
    book_platform(&mut *a.launch.load_mut()?, received)?;
    emit_event!(ctx, PlatformCredited { launch: a.launch.key(), payer: a.payer.key(), quote_mint: a.quote_mint.key(), amount: received, memo });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credit_joins_f_at_once() {
        let mut l = unsafe { Box::<LaunchV2>::new_zeroed().assume_init() };
        l.floor = 1_000;
        l.backing_credited = 5;
        assert_eq!(book_credit(&mut l, 70).unwrap(), 1_070, "the credit joins F's own in the instruction");
        assert_eq!((l.backing_credited, l.floor), (75, 1_070));
    }

    #[test]
    fn a_platform_credit_joins_the_bucket_only() {
        let mut l = unsafe { Box::<LaunchV2>::new_zeroed().assume_init() };
        l.floor = 1_000;
        l.platform_owed = 5;
        book_platform(&mut l, 70).unwrap();
        assert_eq!((l.platform_owed, l.floor, l.backing_credited), (75, 1_000, 0));
    }
}
