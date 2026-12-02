












use super::team::deal_fee;
use super::wide::{mul_w, shr_w, w_u128, Round};
use crate::u256::U256;


pub const DEAL_ESCROW_STEPS_MAX: usize = 8;

pub const DEAL_ESCROW_ARM_SECS: i64 = 3_600;

pub const DEAL_ESCROW_MIN_LIFE_SECS: i64 = 86_400;

pub const DEAL_ESCROW_FEE_BPS: u16 = 1_000;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscrowError {

    Steps = 0,

    Expiry = 1,

    Target = 2,

    NotArmed = 3,

    TooSoon = 4,

    Done = 5,

    Expired = 6,

    NotExpired = 7,

    Overflow = 8,
}




pub fn market_cap(sqrt_p: u128, supply: u64) -> Option<u128> {
    let p2 = U256::mul_u128(sqrt_p, sqrt_p);
    w_u128(shr_w(mul_w(p2, supply as u128), 144, Round::Down))
}



pub fn check_open(targets: &[u128], amounts: &[u128], now: i64, expiry: i64) -> Result<u128, EscrowError> {
    let n = targets.len();
    if n == 0 || n > DEAL_ESCROW_STEPS_MAX || amounts.len() != n {
        return Err(EscrowError::Steps);
    }
    let mut total: u128 = 0;
    for i in 0..n {
        if targets[i] == 0 || amounts[i] == 0 || (i > 0 && targets[i] <= targets[i - 1]) {
            return Err(EscrowError::Steps);
        }
        total = total.checked_add(amounts[i]).ok_or(EscrowError::Steps)?;
    }
    match now.checked_add(DEAL_ESCROW_MIN_LIFE_SECS) {
        Some(min) if expiry >= min => Ok(total),
        _ => Err(EscrowError::Expiry),
    }
}



pub fn check_arm(released: bool, armed_at: i64, now: i64, expiry: i64, mcap: u128, target: u128) -> Result<(), EscrowError> {
    if released || armed_at != 0 {
        return Err(EscrowError::Done);
    }
    if now >= expiry {
        return Err(EscrowError::Expired);
    }
    if mcap < target {
        return Err(EscrowError::Target);
    }
    Ok(())
}



#[allow(clippy::too_many_arguments)]
pub fn check_release(released: bool, armed_at: i64, now: i64, expiry: i64, mcap: u128, target: u128, amount: u128) -> Result<(u128, u128), EscrowError> {
    if released {
        return Err(EscrowError::Done);
    }
    if now >= expiry {
        return Err(EscrowError::Expired);
    }
    if armed_at == 0 {
        return Err(EscrowError::NotArmed);
    }
    if now < armed_at.saturating_add(DEAL_ESCROW_ARM_SECS) {
        return Err(EscrowError::TooSoon);
    }
    if mcap < target {
        return Err(EscrowError::Target);
    }
    deal_fee(amount, DEAL_ESCROW_FEE_BPS).map_err(|_| EscrowError::Overflow)
}



pub fn check_refund(released: u8, refunded: bool, amounts: &[u128], now: i64, expiry: i64) -> Result<u128, EscrowError> {
    if refunded {
        return Err(EscrowError::Done);
    }
    if now < expiry {
        return Err(EscrowError::NotExpired);
    }
    let mut back: u128 = 0;
    for (i, a) in amounts.iter().enumerate().take(DEAL_ESCROW_STEPS_MAX) {
        if released & (1u8 << i) == 0 {
            back = back.checked_add(*a).ok_or(EscrowError::Overflow)?;
        }
    }
    if back == 0 {
        return Err(EscrowError::Done);
    }
    Ok(back)
}


pub const CANCEL_BY_LAUNCHER: u8 = 1;

pub const CANCEL_BY_KOL: u8 = 2;






pub fn check_cancel(agreed: u8, by: u8, released: u8, refunded: bool, amounts: &[u128]) -> Result<(u8, u128), EscrowError> {
    if by != CANCEL_BY_LAUNCHER && by != CANCEL_BY_KOL {
        return Err(EscrowError::Steps);
    }
    if refunded || agreed & by != 0 {
        return Err(EscrowError::Done);
    }
    let a = agreed | by;
    if a != CANCEL_BY_LAUNCHER | CANCEL_BY_KOL {
        return Ok((a, 0));
    }
    let mut back: u128 = 0;
    for (i, x) in amounts.iter().enumerate().take(DEAL_ESCROW_STEPS_MAX) {
        if released & (1u8 << i) == 0 {
            back = back.checked_add(*x).ok_or(EscrowError::Overflow)?;
        }
    }
    if back == 0 {
        return Err(EscrowError::Done);
    }
    Ok((a, back))
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q72: u128 = 1 << 72;

    #[test]
    fn market_cap_is_price_times_live_supply() {

        assert_eq!(market_cap(Q72, 1_000_000), Some(1_000_000));

        assert_eq!(market_cap(2 * Q72, 5), Some(20));

        assert_eq!(market_cap(Q72 / 2, 7), Some(1));
        assert_eq!(market_cap(0, u64::MAX), Some(0));
        assert_eq!(market_cap(u128::MAX, u64::MAX), None);
    }

    #[test]
    fn open_checks_the_steps_and_the_life() {
        assert_eq!(check_open(&[10, 20], &[5, 6], 100, 100 + 86_400), Ok(11));
        assert_eq!(check_open(&[10, 20], &[5, 6], 100, 100 + 86_399), Err(EscrowError::Expiry));
        assert_eq!(check_open(&[], &[], 0, i64::MAX), Err(EscrowError::Steps));
        assert_eq!(check_open(&[20, 20], &[5, 6], 0, i64::MAX), Err(EscrowError::Steps), "strictly ascending");
        assert_eq!(check_open(&[20, 10], &[5, 6], 0, i64::MAX), Err(EscrowError::Steps));
        assert_eq!(check_open(&[0], &[5], 0, i64::MAX), Err(EscrowError::Steps));
        assert_eq!(check_open(&[1], &[0], 0, i64::MAX), Err(EscrowError::Steps));
        assert_eq!(check_open(&[1, 2], &[u128::MAX, 1], 0, i64::MAX), Err(EscrowError::Steps));
        assert_eq!(check_open(&[1; 9], &[1; 9], 0, i64::MAX), Err(EscrowError::Steps));
        assert_eq!(check_open(&[1], &[1], i64::MAX, i64::MAX), Err(EscrowError::Expiry));
    }

    #[test]
    fn a_pump_inside_the_hour_releases_nothing() {
        let (t, exp) = (1_000u128, 1_000_000i64);

        assert_eq!(check_arm(false, 0, 100, exp, 1_000, t), Ok(()));

        assert_eq!(check_release(false, 100, 100 + 3_599, exp, 5_000, t, 100), Err(EscrowError::TooSoon));

        assert_eq!(check_release(false, 100, 100 + 3_600, exp, 999, t, 100), Err(EscrowError::Target));

        assert_eq!(check_release(false, 100, 100 + 3_600, exp, 1_000, t, 100), Ok((10, 90)));
        assert_eq!(check_release(false, 100, 100 + 3_600, exp, 1_000, t, 19), Ok((1, 18)), "fee floored");
        assert_eq!(check_release(true, 100, 100 + 3_600, exp, 1_000, t, 19), Err(EscrowError::Done));
        assert_eq!(check_release(false, 0, 100 + 3_600, exp, 1_000, t, 19), Err(EscrowError::NotArmed));
        assert_eq!(check_release(false, 100, exp, exp, 1_000, t, 19), Err(EscrowError::Expired));
        assert_eq!(check_arm(false, 100, 200, exp, 1_000, t), Err(EscrowError::Done), "armed once");
        assert_eq!(check_arm(false, 0, 200, exp, 999, t), Err(EscrowError::Target));
    }

    #[test]
    fn refund_returns_the_unreleased_after_expiry() {
        assert_eq!(check_refund(0b01, false, &[5, 6, 7], 10, 10), Ok(13));
        assert_eq!(check_refund(0b01, false, &[5, 6, 7], 9, 10), Err(EscrowError::NotExpired));
        assert_eq!(check_refund(0b111, false, &[5, 6, 7], 10, 10), Err(EscrowError::Done));
        assert_eq!(check_refund(0, true, &[5], 10, 10), Err(EscrowError::Done));
    }

    #[test]
    fn a_cancel_needs_both_parties() {
        assert_eq!(check_cancel(0, CANCEL_BY_LAUNCHER, 0b01, false, &[5, 6]), Ok((1, 0)), "one consent moves nothing");
        assert_eq!(check_cancel(1, CANCEL_BY_LAUNCHER, 0b01, false, &[5, 6]), Err(EscrowError::Done), "never twice");
        assert_eq!(check_cancel(1, CANCEL_BY_KOL, 0b01, false, &[5, 6]), Ok((3, 6)), "both: the unreleased back");
        assert_eq!(check_cancel(0, CANCEL_BY_KOL, 0, false, &[5, 6]), Ok((2, 0)));
        assert_eq!(check_cancel(2, CANCEL_BY_LAUNCHER, 0b11, false, &[5, 6]), Err(EscrowError::Done), "nothing left");
        assert_eq!(check_cancel(1, CANCEL_BY_KOL, 0, true, &[5]), Err(EscrowError::Done), "refunded");
        assert_eq!(check_cancel(0, 3, 0, false, &[5]), Err(EscrowError::Steps));
        assert_eq!(check_cancel(0, 0, 0, false, &[5]), Err(EscrowError::Steps));
    }
}
