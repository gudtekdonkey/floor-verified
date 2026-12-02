











use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;
use floor_math::v2::book::Book;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, BurnsSynced, PotsSwept};
use crate::instructions::util::{ata, mint_supply};
use crate::v2::book_io::{load_book, store_book};
use crate::v2::instructions::trade::snapshot;
use crate::v2::state::LaunchV2;


pub const INCINERATOR: Pubkey = pubkey!("1nc1nerator11111111111111111111111111111111");

#[event_cpi]
#[derive(Accounts)]
pub struct SyncBurnsV2<'info> {
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(address = ata(&INCINERATOR, &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub incinerator_ata: UncheckedAccount<'info>,
}


pub fn refreshed(supply: u64, incinerated: u64, mint: u64) -> Result<(u64, u64)> {
    if mint >= supply {
        return Ok((supply, incinerated));
    }
    Ok((mint, incinerated.checked_add(supply - mint).ok_or(FloorError::Overflow)?))
}






#[inline(never)]
pub fn sweep_all_burned(l: &mut LaunchV2, b: &mut Book) -> Result<u64> {
    let Ok(s) = floor_math::v2::supply::s_circ(b, floor_math::v2::supply::Supply { live: l.supply, dead: l.dead_tokens }) else {
        return Ok(0);
    };
    if s != 0 {
        return Ok(0);
    }
    let nb = b.n_bands as usize;
    let c = b.band_money[..nb].iter().try_fold(0u128, |a, &x| a.checked_add(x)).ok_or(FloorError::Overflow)?;

    let place = floor_math::v2::circulating::sweep_unsettled(b).map_err(|_| error!(FloorError::Overflow))?;
    let moved = b.floor.checked_add(c).and_then(|x| x.checked_add(place)).ok_or(FloorError::Overflow)?;
    if moved == 0 {
        return Ok(0);
    }
    b.floor = 0;
    b.ck_at_f = 0;
    b.k_at_f = 0;
    b.band_money[..nb].iter_mut().for_each(|m| *m = 0);
    b.band_f[..nb].iter_mut().for_each(|m| *m = 0);


    store_book(l, b)?;
    let moved = u64::try_from(moved).map_err(|_| error!(FloorError::Overflow))?;
    l.platform_owed = l.platform_owed.checked_add(moved).ok_or(FloorError::Overflow)?;
    Ok(moved)
}



pub fn sync_supply(l: &mut LaunchV2, mint: u64) -> Result<()> {
    (l.supply, l.incinerated) = refreshed(l.supply, l.incinerated, mint)?;
    Ok(())
}

#[inline(never)]
pub fn sync_burns_v2<'info>(ctx: Context<'info, SyncBurnsV2<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    let mint = mint_supply(&a.base_mint.to_account_info())?;
    let (e, swept) = {
        let mut l = a.launch.load_mut()?;
        sync_supply(&mut l, mint)?;
        let mut b = load_book(&l);
        let (_, s_circ) = snapshot(&l, &b);
        let swept = sweep_all_burned(&mut l, &mut b)?;
        let floor_after_x64 = floor_math::v2::sqrt::price_x64(b.sqrt_f);
        (BurnsSynced { launch: a.launch.key(), incinerated: l.incinerated, supply: l.supply, s_out: s_circ, floor_after_x64, slot: Clock::get()?.slot }, swept)
    };
    emit_event!(ctx, e);
    if swept > 0 {
        emit_event!(ctx, PotsSwept { launch: a.launch.key(), amount: swept, reason: 2 });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{refreshed, sweep_all_burned};
    use crate::v2::book_io::zeroed_book;
    use crate::v2::state::LaunchV2;

    #[test]
    fn nothing_circulating_sends_f_and_c_k_to_the_platform_bucket() {
        let mut l: Box<LaunchV2> = Box::new(bytemuck::Zeroable::zeroed());
        let mut b = zeroed_book();
        b.n_bands = 2;
        (b.floor, b.ck_at_f, b.band_money[0], b.band_money[1], b.band_f[0]) = (5, 2, 3, 4, 1);
        (b.kpot, b.k_at_f) = (true, 1);
        l.platform_owed = 100;

        l.supply = 1;
        assert_eq!(sweep_all_burned(&mut l, &mut b).unwrap(), 0);
        assert_eq!((b.floor, l.platform_owed), (5, 100));

        (l.supply, b.floor_tokens) = (0, 1);
        assert_eq!(sweep_all_burned(&mut l, &mut b).unwrap(), 0);
        b.floor_tokens = 0;

        assert_eq!(sweep_all_burned(&mut l, &mut b).unwrap(), 12);
        assert_eq!((l.floor, l.ck_at_f, l.band_money[0], l.band_money[1], l.band_f[0], l.platform_owed), (0, 0, 0, 0, 0, 112));
        assert_eq!((l.k_at_f, l.kpot), (0, 1), "kpot: K's parked money left with F's (counted once, inside `floor`)");

        assert_eq!(sweep_all_burned(&mut l, &mut b).unwrap(), 0);
        assert_eq!(l.platform_owed, 112);
    }

    #[test]
    fn all_burned_before_graduation_sweeps_the_bonding_place() {


        let mut l: Box<LaunchV2> = Box::new(bytemuck::Zeroable::zeroed());
        let mut b = zeroed_book();
        b.n_ranges = 1;
        (b.ranges[0].sqrt_a, b.ranges[0].sqrt_b, b.ranges[0].place) = (7, 7, 40);
        (b.sqrt_p, b.sqrt_l_max, b.floor) = (7, 0, 2);
        assert_eq!(sweep_all_burned(&mut l, &mut b).unwrap(), 42);
        assert_eq!((l.rng_place[0], l.floor, l.platform_owed, l.sqrt_l_max), (0, 0, 42, 7));
        assert_eq!(sweep_all_burned(&mut l, &mut b).unwrap(), 0);
    }

    #[test]
    fn supply_only_falls_and_the_fall_is_counted() {
        assert_eq!(refreshed(1_000, 0, 1_000).unwrap(), (1_000, 0));
        assert_eq!(refreshed(1_000, 5, 700).unwrap(), (700, 305));

        assert_eq!(refreshed(700, 305, 900).unwrap(), (700, 305));
        assert!(refreshed(10, u64::MAX, 0).is_err());
    }
}
