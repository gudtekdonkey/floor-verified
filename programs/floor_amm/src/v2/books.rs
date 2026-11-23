










use anchor_lang::prelude::*;

use crate::constants::MAX_MEMBERS;
use crate::errors::FloorError;
use crate::v2::state::LaunchV2;


pub const BASE_EXTRAS: usize = 6;




#[allow(clippy::too_many_arguments)]
pub fn base_out<'info>(
    t22: &AccountInfo<'info>,
    from: &AccountInfo<'info>,
    mint: &AccountInfo<'info>,
    to: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    extras: &[AccountInfo<'info>],
    amount: u64,
    decimals: u8,
    seeds: &[&[&[u8]]],
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    require!(extras.len() == BASE_EXTRAS, FloorError::HookAccountsMissing);
    require_keys_eq!(*extras[BASE_EXTRAS - 1].key, floor_hook::ID, FloorError::HookAccountsMissing);
    Ok(floor_hook::cpi::transfer_checked(t22, from, mint, to, authority, extras, amount, decimals, seeds)?)
}


pub fn quote_hooked(mint: &AccountInfo) -> bool {
    use crate::instructions::util::{mint_tlv, EXT_TRANSFER_HOOK};
    *mint.owner == anchor_spl::token_2022::ID
        && mint.try_borrow_data().is_ok_and(|d| mint_tlv(&d).iter().any(|(t, v)| *t == EXT_TRANSFER_HOOK && v.get(32..64) == Some(floor_hook::ID.as_ref())))
}



pub fn quote_six<'info>(x: &[AccountInfo<'info>], hook: &AccountInfo<'info>, src: &AccountInfo<'info>, dst: &AccountInfo<'info>) -> [AccountInfo<'info>; 6] {
    [x[0].clone(), x[1].clone(), x[2].clone(), src.clone(), dst.clone(), hook.clone()]
}



#[allow(clippy::too_many_arguments)]
pub fn quote_out<'info>(
    token_program: &AccountInfo<'info>,
    from: &AccountInfo<'info>,
    mint: &AccountInfo<'info>,
    to: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    hooked: bool,
    extras: Option<&[AccountInfo<'info>]>,
    amount: u64,
    decimals: u8,
    seeds: &[&[&[u8]]],
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    if !hooked {
        return crate::instructions::util::transfer(token_program, from, mint, to, authority, amount, decimals, Some(seeds));
    }
    let x = extras.filter(|x| x.len() == floor_hook::cpi::EXTRAS && *x[5].key == floor_hook::ID).ok_or(FloorError::HookAccountsMissing)?;
    Ok(floor_hook::cpi::transfer_checked(token_program, from, mint, to, authority, x, amount, decimals, seeds)?)
}




pub fn quote_block<'a, 'info>(rem: &'a [AccountInfo<'info>], at: usize, hooked: bool, payers: usize) -> Result<Option<&'a [AccountInfo<'info>]>> {
    if !hooked {
        return Ok(None);
    }
    let x = rem.get(at..at + QUOTE_BLOCK + payers).ok_or(FloorError::HookAccountsMissing)?;
    require_keys_eq!(*x[4].key, floor_hook::ID, FloorError::HookAccountsMissing);
    Ok(Some(x))
}


pub const QUOTE_BLOCK: usize = 5;

fn sum(v: &[u64]) -> Option<u64> {
    v.iter().try_fold(0u64, |a, x| a.checked_add(*x))
}

impl LaunchV2 {

    pub fn team_buy_unlock_at(&self) -> u64 {
        (self.created_at.max(0) as u64).saturating_add(floor_math::v2::team::CREATOR_BUY_LOCK_SECS)
    }


    pub fn team_buy_due(&self, now: u64) -> bool {
        now >= self.team_buy_unlock_at()
    }



    pub fn split_team_buy(&mut self, now: u64, best_effort: bool) -> Result<Option<[u64; MAX_MEMBERS]>> {
        if self.creator_locked == 0 {
            return Ok(None);
        }
        let parts = match floor_math::v2::team::split_team_buy(self.creator_locked as u128, &self.slot_weight_ppb, self.created_at.max(0) as u64, now) {
            Err(floor_math::MathError::NotDue) if best_effort => return Ok(None),
            Err(floor_math::MathError::NotDue) => return err!(FloorError::Locked),
            Err(_) => return err!(FloorError::MathFailed),
            Ok(p) => p,
        };

        let mut members = [0u64; MAX_MEMBERS];
        let mut owed = self.team_buy_owed;
        for i in 0..MAX_MEMBERS {
            members[i] = u64::try_from(parts[i]).map_err(|_| FloorError::Overflow)?;
            owed[i] = owed[i].checked_add(members[i]).ok_or(FloorError::Overflow)?;
        }
        require!(sum(&members) == Some(self.creator_locked), FloorError::Overflow);
        self.team_buy_owed = owed;
        self.creator_locked = 0;
        Ok(Some(members))
    }





    pub fn burn_team_buy(&mut self, i: usize, amount: u64, now: u64) -> Result<(Option<[u64; MAX_MEMBERS]>, u64, u64)> {
        require!(amount > 0, FloorError::NothingToDo);
        require!(i < MAX_MEMBERS, FloorError::BadAccount);
        let split = if self.team_buy_due(now) { self.split_team_buy(now, false)? } else { None };
        let (owed, bought) = (self.team_buy_owed[i], self.slot_bought_owed[i]);
        require!(owed.checked_add(bought).is_some_and(|v| amount <= v), FloorError::BurnTooLarge);
        let from_tb = amount.min(owed);
        let from_bought = amount - from_tb;
        self.team_buy_owed[i] = owed - from_tb;
        self.slot_bought_owed[i] = bought - from_bought;
        Ok((split, from_tb, from_bought))
    }


    pub fn take_team_buy(&mut self, i: usize) -> Result<u64> {
        let v = core::mem::take(&mut self.team_buy_owed[i]);
        self.team_buy_claimed[i] = self.team_buy_claimed[i].checked_add(v).ok_or(FloorError::Overflow)?;
        Ok(v)
    }


    pub fn take_share_bought(&mut self, i: usize) -> Result<u64> {
        let v = core::mem::take(&mut self.slot_bought_owed[i]);
        self.slot_bought_claimed[i] = self.slot_bought_claimed[i].checked_add(v).ok_or(FloorError::Overflow)?;
        Ok(v)
    }


    pub fn team_tokens(&self) -> Option<u64> {
        sum(&self.team_buy_owed)?.checked_add(sum(&self.slot_bought_owed)?)?.checked_add(self.creator_locked)
    }



    pub fn quote_booked(&self) -> Option<u64> {
        let pots = self.floor.checked_add(sum(&self.band_money)?)?.checked_add(sum(&self.rng_place)?)?;
        let ms = sum(&self.ms_booked)?.checked_sub(sum(&self.ms_paid)?)?;
        let owed = [self.creator_owed, self.platform_owed, self.cut_owed, self.holder_owed, self.slot_owed_total];
        pots.checked_add(ms)?.checked_add(sum(&owed)?)?.checked_add(sum(&self.creator_ref_owed)?)
    }



    pub fn tokens_booked(&self) -> Option<u64> {
        let book = sum(&self.rng_ask_left)?.checked_add(sum(&self.rng_back)?)?.checked_add(self.floor_tokens)?;
        book.checked_add(sum(&self.band_tokens)?)?.checked_add(self.team_tokens()?)
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch() -> Box<LaunchV2> {
        let mut l = unsafe { Box::<LaunchV2>::new_zeroed().assume_init() };
        l.created_at = 1_000;
        l.creator_locked = 1_000;
        l
    }

    #[test]
    fn a_locked_lot_is_never_burned_a_due_one_splits_and_goes_first() {
        let mut l = launch();
        l.slot_bought_owed[0] = 50;
        let (locked, due) = (l.team_buy_unlock_at() - 1, l.team_buy_unlock_at());

        assert!(l.burn_team_buy(0, 51, locked).is_err());
        assert_eq!(l.burn_team_buy(0, 10, locked).unwrap(), (None, 0, 10));
        assert_eq!((l.creator_locked, l.team_buy_owed[0], l.slot_bought_owed[0]), (1_000, 0, 40));

        let (split, tb, bought) = l.burn_team_buy(0, 1_020, due).unwrap();
        assert_eq!(split.unwrap()[0], 1_000);
        assert_eq!((tb, bought), (1_000, 20));
        assert_eq!((l.creator_locked, l.team_buy_owed[0], l.slot_bought_owed[0]), (0, 0, 20));
        assert!(l.burn_team_buy(0, 21, due).is_err());
        assert!(!l.team_buy_due(l.team_buy_unlock_at() - 1));
        assert!(l.team_buy_due(l.team_buy_unlock_at()));
    }

    #[test]
    fn the_split_waits_for_the_lock_unless_best_effort() {
        let mut l = launch();
        let now = l.team_buy_unlock_at() - 1;
        assert!(l.split_team_buy(now, false).is_err());
        assert_eq!(l.split_team_buy(now, true).unwrap(), None);
        assert_eq!(l.creator_locked, 1_000);
        assert!(l.split_team_buy(now + 1, false).unwrap().is_some());
        assert_eq!(l.take_team_buy(0).unwrap(), 1_000);
        assert_eq!((l.team_buy_owed[0], l.team_buy_claimed[0]), (0, 1_000));
    }

    #[test]
    fn the_books_count_every_pot_and_bucket() {
        let mut l = launch();
        l.floor = 1;
        l.band_money[1] = 8;
        l.band_money[10] = 16;
        l.rng_place[47] = 32;
        (l.ms_booked[2], l.ms_paid[2]) = (100, 36);
        (l.creator_owed, l.platform_owed, l.cut_owed, l.holder_owed, l.slot_owed_total) = (128, 256, 512, 1024, 2048);
        l.creator_ref_owed[2] = 4096;
        assert_eq!(l.quote_booked(), Some(8_185));
        (l.rng_ask_left[0], l.rng_back[1], l.floor_tokens, l.band_tokens[3], l.band_tokens[4]) = (1, 2, 4, 16, 32);
        (l.team_buy_owed[9], l.slot_bought_owed[4]) = (64, 128);
        assert_eq!(l.tokens_booked(), Some(1_000 + 247));
        l.ms_paid[2] = 101;
        assert_eq!(l.quote_booked(), None, "paid past booked is a broken book");
    }
}
