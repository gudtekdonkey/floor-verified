












use super::book::{Book, Undo};
use super::split::SplitRow;
use super::supply::Supply;
use super::trade::quote_sell_mut;
use super::wide::{div_w_wide, mul_div, mul_w, Round};
use crate::u256::U256;


pub const OFFICE_MEMBERS_MAX: u16 = 50;




pub const OFFICE_MEMBERS_CEIL: u16 = 10_000;


pub const OFFICE_MERGE_PAGE: u16 = 25;


pub const OFFICE_POSITIONS_MAX: usize = 6;

pub const OFFICE_SHARE_MAX_BPS: u16 = 10_000;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficeError {

    NotMember = 0,

    NotController = 1,

    Full = 2,

    AlreadyMember = 3,

    ShareSum = 4,

    OverShare = 5,

    NoCash = 6,

    Positions = 7,

    ZeroAmount = 8,

    ZeroUnits = 9,

    ZeroValue = 10,

    NotHeld = 11,

    MergeSize = 12,

    NotMergeable = 13,

    MergeMismatch = 14,

    NotSeller = 15,

    WrongQuote = 16,

    ControllerLeaves = 17,

    Slippage = 18,

    Overflow = 19,

    OfficeExists = 20,


    MergeLocked = 21,

    NoMerge = 22,
}


pub fn pool_value(cash: u128, values: &[u128]) -> Result<u128, OfficeError> {
    values.iter().try_fold(cash, |a, v| a.checked_add(*v)).ok_or(OfficeError::Overflow)
}




pub fn position_value_mut(book: &mut Book, row: &SplitRow, sup: Supply, tokens: u64, u: &mut Undo) -> u128 {
    if tokens == 0 {
        return 0;
    }
    match quote_sell_mut(book, row, sup, tokens, u) {
        Ok(s) => s.out,
        Err(_) => 0,
    }
}


#[cfg(not(target_os = "solana"))]
pub fn position_value(book: &Book, row: &SplitRow, sup: Supply, tokens: u64) -> u128 {
    let mut c = *book;
    let mut u = Undo::EMPTY;
    position_value_mut(&mut c, row, sup, tokens, &mut u)
}




pub fn mint_units(d: u128, units_total: u128, value: u128) -> Result<u128, OfficeError> {
    if d == 0 {
        return Err(OfficeError::ZeroAmount);
    }
    if units_total == 0 {
        return Ok(d);
    }
    if value == 0 {
        return Err(OfficeError::ZeroValue);
    }
    match mul_div(d, units_total, value, Round::Down) {
        None => Err(OfficeError::Overflow),
        Some(0) => Err(OfficeError::ZeroUnits),
        Some(m) => Ok(m),
    }
}



pub fn slice(x: u128, units: u128, units_total: u128) -> Result<u128, OfficeError> {
    if units_total == 0 {
        return Err(OfficeError::ZeroUnits);
    }
    if units > units_total {
        return Err(OfficeError::NotHeld);
    }

    mul_div(x, units, units_total, Round::Down).ok_or(OfficeError::Overflow)
}




pub fn leave_slices(cash: u128, tokens: &[u64], units: u128, units_total: u128, out: &mut [u64]) -> Result<u128, OfficeError> {
    if tokens.len() > OFFICE_POSITIONS_MAX || tokens.len() > out.len() {
        return Err(OfficeError::Positions);
    }
    let c = slice(cash, units, units_total)?;
    for (o, t) in out.iter_mut().zip(tokens) {
        *o = slice(*t as u128, units, units_total)? as u64;
    }
    Ok(c)
}




pub fn cost_release(cost: u128, tokens: u64, part: u64) -> Result<u128, OfficeError> {
    if part > tokens {
        return Err(OfficeError::NotHeld);
    }
    if part == tokens {
        return Ok(if tokens == 0 { 0 } else { cost });
    }
    mul_div(cost, part as u128, tokens as u128, Round::Down).ok_or(OfficeError::Overflow)
}



pub fn check_set_share(share_sum: u16, old: u16, new: u16) -> Result<u16, OfficeError> {
    let rest = share_sum.checked_sub(old).ok_or(OfficeError::Overflow)?;
    if new > OFFICE_SHARE_MAX_BPS {
        return Err(OfficeError::ShareSum);
    }
    let s = rest as u32 + new as u32;
    if s > OFFICE_SHARE_MAX_BPS as u32 {
        return Err(OfficeError::ShareSum);
    }
    Ok(s as u16)
}


pub fn spend_limit(share_bps: u16, value: u128) -> Result<u128, OfficeError> {
    mul_div(value, share_bps as u128, OFFICE_SHARE_MAX_BPS as u128, Round::Down).ok_or(OfficeError::Overflow)
}




pub fn check_buy(share_bps: u16, open_cost: u128, gross: u128, cash: u128, value: u128) -> Result<(), OfficeError> {
    if gross == 0 {
        return Err(OfficeError::ZeroAmount);
    }
    if gross > cash {
        return Err(OfficeError::NoCash);
    }
    let lim = spend_limit(share_bps, value)?;
    match open_cost.checked_add(gross) {
        Some(c) if c <= lim => Ok(()),
        _ => Err(OfficeError::OverShare),
    }
}


pub fn check_positions(n: usize, new: bool) -> Result<(), OfficeError> {
    if new && n >= OFFICE_POSITIONS_MAX {
        return Err(OfficeError::Positions);
    }
    Ok(())
}


pub fn check_add_member(n: u16, cap: u16) -> Result<(), OfficeError> {
    if n >= cap {
        return Err(OfficeError::Full);
    }
    Ok(())
}





pub fn check_merge(n_a: u16, cap_a: u16, n_b: u16, cap_b: u16, positions_a: usize, positions_b: usize) -> Result<u16, OfficeError> {
    if cap_a == 0 || cap_a != cap_b || n_a != cap_a || n_b != cap_b {
        return Err(OfficeError::MergeSize);
    }
    let cap = cap_a as u32 + cap_b as u32;
    if cap > OFFICE_MEMBERS_CEIL as u32 {
        return Err(OfficeError::NotMergeable);
    }
    if positions_a + positions_b > OFFICE_POSITIONS_MAX {
        return Err(OfficeError::Positions);
    }
    Ok(cap as u16)
}









pub fn check_merge_value(units_from: u128, value_from: u128, units_to: u128, value_to: u128) -> Result<(), OfficeError> {
    if units_to > 0 && value_to == 0 {
        return Err(OfficeError::ZeroValue);
    }
    let all = merge_units(units_from, units_from, value_from, units_to, value_to)?;
    units_to.checked_add(all).ok_or(OfficeError::Overflow)?;
    Ok(())
}



pub fn check_unlocked(merging: bool) -> Result<(), OfficeError> {
    if merging {
        return Err(OfficeError::MergeLocked);
    }
    Ok(())
}



#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MergePage {


    pub moved: u16,


    pub share_from: u16,

    pub left_after: u16,

    pub last: bool,
}


pub fn merge_step(cap_b: u16, left: u16) -> Result<MergePage, OfficeError> {
    if left == 0 || left > cap_b {
        return Err(OfficeError::NoMerge);
    }
    let moved = if left < OFFICE_MERGE_PAGE { left } else { OFFICE_MERGE_PAGE };
    Ok(MergePage { moved, share_from: cap_b - left, left_after: left - moved, last: left == moved })
}


pub fn merge_steps(n_b: u16) -> u16 {
    n_b.div_ceil(OFFICE_MERGE_PAGE)
}





pub fn merge_units(units: u128, units_total_from: u128, value_from: u128, units_total_to: u128, value_to: u128) -> Result<u128, OfficeError> {
    if units > units_total_from {
        return Err(OfficeError::NotHeld);
    }
    if units_total_to == 0 {
        return Ok(units);
    }
    if value_to == 0 {
        return Err(OfficeError::ZeroValue);
    }
    if units == 0 || value_from == 0 {
        return Ok(0);
    }
    let n = mul_w(U256::mul_u128(units, value_from), units_total_to);
    let d = U256::mul_u128(units_total_from, value_to);
    div_w_wide(n, d, Round::Down).and_then(|q| q.to_u128()).ok_or(OfficeError::Overflow)
}
