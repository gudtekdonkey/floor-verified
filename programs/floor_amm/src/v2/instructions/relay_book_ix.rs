




use anchor_lang::prelude::*;
use floor_math::v2::supply::s_circ;

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::v2::book_io::{load_book, split_row, store_book, supply_of};
use crate::v2::state::*;

#[derive(Accounts)]
pub struct RelayBook<'info> {
    pub payer: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, launch.load()?.base_mint.as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
}

#[inline(never)]
pub fn relay_book(ctx: Context<RelayBook>) -> Result<()> {
    let mut l = ctx.accounts.launch.load_mut()?;
    let mut b = load_book(&l);
    if !b.kpot || !b.graduated {
        return Ok(());
    }
    let circ = s_circ(&b, supply_of(&l)).map_err(|_| FloorError::Overflow)?;
    floor_math::v2::relay::relay_book(&mut b, &split_row(&l), circ).map_err(|_| FloorError::Overflow)?;
    store_book(&mut l, &b)
}
