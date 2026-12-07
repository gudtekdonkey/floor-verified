



















use super::escrow::{check_arm, EscrowError, DEAL_ESCROW_ARM_SECS, DEAL_ESCROW_MIN_LIFE_SECS, DEAL_ESCROW_STEPS_MAX};




#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DealError {

    Steps = 0,

    Expiry = 1,

    Target = 2,

    NotArmed = 3,

    TooSoon = 4,

    Done = 5,

    Expired = 6,

    NotExpired = 7,

    Overflow = 8,


    Agency = 9,

    ProofNotRequired = 10,

    ProofState = 11,

    WindowClosed = 12,

    NoObjectionLeft = 13,

    NotProven = 14,
}

impl From<EscrowError> for DealError {
    fn from(e: EscrowError) -> DealError {
        match e {
            EscrowError::Steps => DealError::Steps,
            EscrowError::Expiry => DealError::Expiry,
            EscrowError::Target => DealError::Target,
            EscrowError::NotArmed => DealError::NotArmed,
            EscrowError::TooSoon => DealError::TooSoon,
            EscrowError::Done => DealError::Done,
            EscrowError::Expired => DealError::Expired,
            EscrowError::NotExpired => DealError::NotExpired,
            EscrowError::Overflow => DealError::Overflow,
        }
    }
}
use super::team::{deal_fee, slices, TRADER_REF_BPS};




pub const KOL_REF_BPS: [u16; 3] = TRADER_REF_BPS;


pub const STEP_MCAP: u8 = 0;

pub const STEP_VOLUME: u8 = 1;

pub const STEP_UPFRONT: u8 = 2;


pub const AGENCY_BPS_MAX: u16 = 3_000;

pub const PROOF_WINDOW_SECS: i64 = 86_400;


pub const PROOF_NONE: u8 = 0;

pub const PROOF_WAITING: u8 = 1;

pub const PROOF_SUBMITTED: u8 = 2;

pub const PROOF_OBJECTED: u8 = 3;

pub const PROOF_RESUBMITTED: u8 = 4;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofView {

    None,

    Waiting,

    Open,

    Objected,

    Armed,
}


pub const fn proof_initial(needs_proof: bool) -> u8 {
    if needs_proof {
        PROOF_WAITING
    } else {
        PROOF_NONE
    }
}





pub const fn releases_at_lock(kind: u8, needs_proof: bool) -> bool {
    kind == STEP_UPFRONT && !needs_proof
}


pub fn proof_view(state: u8, ends: i64, now: i64) -> ProofView {
    match state {
        PROOF_NONE => ProofView::None,
        PROOF_SUBMITTED | PROOF_RESUBMITTED if now >= ends => ProofView::Armed,
        PROOF_SUBMITTED | PROOF_RESUBMITTED => ProofView::Open,
        PROOF_OBJECTED => ProofView::Objected,
        _ => ProofView::Waiting,
    }
}




pub fn check_submit(state: u8, released: bool, now: i64, expiry: i64) -> Result<(u8, i64), DealError> {
    if released {
        return Err(DealError::Done);
    }
    if now >= expiry {
        return Err(DealError::Expired);
    }
    let next = match state {
        PROOF_NONE => return Err(DealError::ProofNotRequired),
        PROOF_WAITING => PROOF_SUBMITTED,
        PROOF_OBJECTED => PROOF_RESUBMITTED,
        _ => return Err(DealError::ProofState),
    };
    Ok((next, now.saturating_add(PROOF_WINDOW_SECS)))
}




pub fn check_object(state: u8, ends: i64, released: bool, now: i64) -> Result<u8, DealError> {
    if released {
        return Err(DealError::Done);
    }
    match state {
        PROOF_NONE => Err(DealError::ProofNotRequired),
        PROOF_RESUBMITTED => Err(DealError::NoObjectionLeft),
        PROOF_SUBMITTED if now < ends => Ok(PROOF_OBJECTED),
        PROOF_SUBMITTED => Err(DealError::WindowClosed),
        _ => Err(DealError::ProofState),
    }
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Release {

    pub fee: u128,

    pub refs: [u128; 3],

    pub fee_rest: u128,

    pub agency: u128,

    pub kol: u128,
}



pub fn ref_present(bound: [bool; 3]) -> [bool; 3] {
    if bound[0] {
        bound
    } else {
        [false; 3]
    }
}



pub fn split_release(amount: u128, fee_bps: u16, agency_bps: u16, present: [bool; 3]) -> Result<Release, DealError> {
    if agency_bps > AGENCY_BPS_MAX {
        return Err(DealError::Agency);
    }
    let (fee, rest) = deal_fee(amount, fee_bps).map_err(|_| DealError::Overflow)?;

    let (agency, kol) = deal_fee(rest, agency_bps).map_err(|_| DealError::Overflow)?;
    let (refs, fee_rest) = slices(fee, present, KOL_REF_BPS).map_err(|_| DealError::Overflow)?;
    Ok(Release { fee, refs, fee_rest, agency, kol })
}



pub const fn buy_volume(gross: u128, refund: u128) -> u128 {
    gross.saturating_sub(refund)
}


pub const fn ref_volume_add(counter: u128, volume: u128) -> u128 {
    counter.saturating_add(volume)
}


pub const fn volume_since(now: u128, at_lock: u128) -> u128 {
    now.saturating_sub(at_lock)
}






#[allow(clippy::too_many_arguments)]
pub fn check_open_v3(kinds: &[u8], targets: &[u128], amounts: &[u128], agency_bps: u16, has_agency: bool, now: i64, expiry: i64) -> Result<u128, DealError> {
    let n = kinds.len();
    if n == 0 || n > DEAL_ESCROW_STEPS_MAX || targets.len() != n || amounts.len() != n {
        return Err(DealError::Steps);
    }
    let (mut last_m, mut last_v, mut upfront) = (0u128, 0u128, false);
    let mut total: u128 = 0;
    for i in 0..n {
        let t = targets[i];
        if amounts[i] == 0 {
            return Err(DealError::Steps);
        }
        match kinds[i] {
            STEP_MCAP if t > last_m => last_m = t,
            STEP_VOLUME if t > last_v => last_v = t,
            STEP_UPFRONT if t == 0 && !upfront => upfront = true,
            _ => return Err(DealError::Steps),
        }
        total = total.checked_add(amounts[i]).ok_or(DealError::Steps)?;
    }
    if has_agency != (agency_bps != 0) || agency_bps > AGENCY_BPS_MAX {
        return Err(DealError::Agency);
    }
    match now.checked_add(DEAL_ESCROW_MIN_LIFE_SECS) {
        Some(min) if expiry >= min => Ok(total),
        _ => Err(DealError::Expiry),
    }
}



pub fn check_arm_v3(kind: u8, released: bool, armed_at: i64, now: i64, expiry: i64, value: u128, target: u128) -> Result<(), DealError> {
    match kind {
        STEP_MCAP | STEP_VOLUME => check_arm(released, armed_at, now, expiry, value, target).map_err(DealError::from),
        _ => Err(DealError::Steps),
    }
}





#[allow(clippy::too_many_arguments)]
pub fn check_release_v3(
    kind: u8,
    released: bool,
    armed_at: i64,
    proof: u8,
    proof_ends: i64,
    now: i64,
    expiry: i64,
    value: u128,
    target: u128,
    amount: u128,
    fee_bps: u16,
    agency_bps: u16,
    present: [bool; 3],
) -> Result<Release, DealError> {
    if released {
        return Err(DealError::Done);
    }
    if now >= expiry {
        return Err(DealError::Expired);
    }
    if kind != STEP_MCAP && kind != STEP_VOLUME && kind != STEP_UPFRONT {
        return Err(DealError::Steps);
    }
    if !matches!(proof_view(proof, proof_ends, now), ProofView::None | ProofView::Armed) {
        return Err(DealError::NotProven);
    }
    if kind != STEP_UPFRONT {
        if armed_at == 0 {
            return Err(DealError::NotArmed);
        }
        if now < armed_at.saturating_add(DEAL_ESCROW_ARM_SECS) {
            return Err(DealError::TooSoon);
        }
        if value < target {
            return Err(DealError::Target);
        }
    }
    split_release(amount, fee_bps, agency_bps, present)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v2::escrow::{check_release, DEAL_ESCROW_FEE_BPS};

    #[test]
    fn a_plain_market_cap_step_releases_what_v2_releases() {

        for (released, armed, now, m, amount) in [(false, 100, 3_700, 1_000u128, 19u128), (false, 100, 3_699, 1_000, 19), (false, 0, 3_700, 1_000, 19), (false, 100, 3_700, 999, 7), (true, 100, 3_700, 1_000, 7), (false, 100, 9_999, 1_000, 7)] {
            let v2 = check_release(released, armed, now, 9_999, m, 1_000, amount);
            let v3 = check_release_v3(STEP_MCAP, released, armed, PROOF_NONE, 0, now, 9_999, m, 1_000, amount, DEAL_ESCROW_FEE_BPS, 0, [false; 3]);
            assert_eq!(v2.map_err(DealError::from), v3.map(|r| (r.fee, r.kol)));
        }
    }

    #[test]
    fn only_an_up_front_step_without_proof_releases_at_the_lock() {
        assert!(releases_at_lock(STEP_UPFRONT, false));
        assert!(!releases_at_lock(STEP_UPFRONT, true));
        for k in [STEP_MCAP, STEP_VOLUME, 3, 255] {
            assert!(!releases_at_lock(k, false) && !releases_at_lock(k, true));
        }

        let r = check_release_v3(STEP_UPFRONT, false, 0, proof_initial(false), 0, 100, 100 + 86_400, 0, 0, 50_000_000, DEAL_ESCROW_FEE_BPS, 2_000, [true; 3]);
        let r = r.expect("released at the lock");
        assert_eq!(r.fee + r.agency + r.kol, 50_000_000);
        assert_eq!((r.fee, r.agency), (5_000_000, 9_000_000));
    }

    #[test]
    fn an_unknown_stored_proof_state_never_arms() {
        assert_eq!(proof_view(9, 0, i64::MAX), ProofView::Waiting);
        assert_eq!(check_submit(9, false, 0, 1), Err(DealError::ProofState));
        assert_eq!(check_object(9, 10, false, 0), Err(DealError::ProofState));
    }
}
