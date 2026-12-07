











use super::escrow::{check_cancel, check_refund, EscrowError, CANCEL_BY_LAUNCHER as ESC_LAUNCHER, DEAL_ESCROW_MIN_LIFE_SECS, DEAL_ESCROW_STEPS_MAX};
use super::escrow_v3::{check_open_v3, DealError, AGENCY_BPS_MAX, KOL_REF_BPS};
use super::team::{deal_fee, slices};
use crate::u256::U256;


pub const AGENCY_KOLS_MAX: usize = 10;

pub const AGENCY_DEAL_BPS_MAX: u16 = AGENCY_BPS_MAX;

pub const KOL_BPS_TOTAL: u16 = 10_000;

pub const PLACE_AGENCY: u8 = 255;

pub const PAY_BIT_AGENCY: u16 = 1 << 10;

pub const STATUS_OFFERED: u8 = 1;

pub const STATUS_LOCKED: u8 = 2;

pub const END_LIVE: u8 = 0;

pub const END_WITHDRAWN: u8 = 1;

pub const END_REFUNDED: u8 = 2;

pub const END_CANCELLED: u8 = 3;

pub const CANCEL_BY_LAUNCHER: u8 = ESC_LAUNCHER;

pub const CANCEL_BY_AGENCY: u8 = super::escrow::CANCEL_BY_KOL;

pub const EVM_NATIVE_PUSH_GAS: u64 = 50_000;

pub const EVM_TOKEN_PUSH_GAS: u64 = 100_000;



#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgencyError {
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



    Roster = 15,

    State = 16,

    Required = 17,
}

impl From<DealError> for AgencyError {
    fn from(e: DealError) -> AgencyError {
        match e {
            DealError::Steps => AgencyError::Steps,
            DealError::Expiry => AgencyError::Expiry,
            DealError::Target => AgencyError::Target,
            DealError::NotArmed => AgencyError::NotArmed,
            DealError::TooSoon => AgencyError::TooSoon,
            DealError::Done => AgencyError::Done,
            DealError::Expired => AgencyError::Expired,
            DealError::NotExpired => AgencyError::NotExpired,
            DealError::Overflow => AgencyError::Overflow,
            DealError::Agency => AgencyError::Agency,
            DealError::ProofNotRequired => AgencyError::ProofNotRequired,
            DealError::ProofState => AgencyError::ProofState,
            DealError::WindowClosed => AgencyError::WindowClosed,
            DealError::NoObjectionLeft => AgencyError::NoObjectionLeft,
            DealError::NotProven => AgencyError::NotProven,
        }
    }
}

impl From<EscrowError> for AgencyError {
    fn from(e: EscrowError) -> AgencyError {
        AgencyError::from(DealError::from(e))
    }
}




const RC: [u64; 24] = [
    0x0000_0000_0000_0001, 0x0000_0000_0000_8082, 0x8000_0000_0000_808a, 0x8000_0000_8000_8000, 0x0000_0000_0000_808b, 0x0000_0000_8000_0001, 0x8000_0000_8000_8081, 0x8000_0000_0000_8009,
    0x0000_0000_0000_008a, 0x0000_0000_0000_0088, 0x0000_0000_8000_8009, 0x0000_0000_8000_000a, 0x0000_0000_8000_808b, 0x8000_0000_0000_008b, 0x8000_0000_0000_8089, 0x8000_0000_0000_8003,
    0x8000_0000_0000_8002, 0x8000_0000_0000_0080, 0x0000_0000_0000_800a, 0x8000_0000_8000_000a, 0x8000_0000_8000_8081, 0x8000_0000_0000_8080, 0x0000_0000_8000_0001, 0x8000_0000_8000_8008,
];
const ROT: [u32; 25] = [0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56, 14];
const RATE: usize = 136;

fn keccak_f(a: &mut [u64; 25]) {
    for rc in RC {
        let mut c = [0u64; 5];
        for x in 0..5 {
            c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20];
        }
        for x in 0..5 {
            let d = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                a[x + 5 * y] ^= d;
            }
        }
        let mut b = [0u64; 25];
        for x in 0..5 {
            for y in 0..5 {
                b[y + 5 * ((2 * x + 3 * y) % 5)] = a[x + 5 * y].rotate_left(ROT[x + 5 * y]);
            }
        }
        for x in 0..5 {
            for y in 0..5 {
                a[x + 5 * y] = b[x + 5 * y] ^ (!b[(x + 1) % 5 + 5 * y] & b[(x + 2) % 5 + 5 * y]);
            }
        }
        a[0] ^= rc;
    }
}


pub fn keccak256(parts: &[&[u8]]) -> [u8; 32] {
    let mut st = [0u64; 25];
    let mut buf = [0u8; RATE];
    let mut fill = 0usize;
    let absorb = |st: &mut [u64; 25], buf: &[u8; RATE]| {
        for i in 0..RATE / 8 {
            let mut w = [0u8; 8];
            w.copy_from_slice(&buf[8 * i..8 * i + 8]);
            st[i] ^= u64::from_le_bytes(w);
        }
        keccak_f(st);
    };
    for p in parts {
        for &byte in p.iter() {
            buf[fill] = byte;
            fill += 1;
            if fill == RATE {
                absorb(&mut st, &buf);
                fill = 0;
            }
        }
    }
    for b in buf.iter_mut().skip(fill) {
        *b = 0;
    }
    buf[fill] ^= 0x01;
    buf[RATE - 1] ^= 0x80;
    absorb(&mut st, &buf);
    let mut out = [0u8; 32];
    for i in 0..4 {
        out[8 * i..8 * i + 8].copy_from_slice(&st[i].to_le_bytes());
    }
    out
}



pub fn required_hash(keys: &[[u8; 32]]) -> Result<[u8; 32], AgencyError> {
    if keys.len() > AGENCY_KOLS_MAX {
        return Err(AgencyError::Required);
    }
    if keys.is_empty() {
        return Ok([0u8; 32]);
    }
    let mut s = [[0u8; 32]; AGENCY_KOLS_MAX];
    let n = keys.len();
    s[..n].copy_from_slice(keys);

    for i in 1..n {
        let mut j = i;
        while j > 0 && s[j - 1] > s[j] {
            s.swap(j - 1, j);
            j -= 1;
        }
    }
    let mut parts: [&[u8]; AGENCY_KOLS_MAX] = [&[]; AGENCY_KOLS_MAX];
    for (p, k) in parts.iter_mut().zip(s.iter()).take(n) {
        *p = &k[..];
    }
    Ok(keccak256(&parts[..n]))
}




#[allow(clippy::too_many_arguments)]
pub fn check_open_agency(kinds: &[u8], targets: &[u128], amounts: &[u128], agency_bps: u16, agency: &[u8; 32], launcher: &[u8; 32], n_required: u8, required_hash: &[u8; 32], now: i64, expiry: i64) -> Result<u128, AgencyError> {
    let total = check_open_v3(kinds, targets, amounts, agency_bps, agency_bps != 0, now, expiry)?;
    if *agency == [0u8; 32] || agency == launcher {
        return Err(AgencyError::Agency);
    }
    if n_required as usize > AGENCY_KOLS_MAX || (*required_hash == [0u8; 32]) != (n_required == 0) {
        return Err(AgencyError::Required);
    }
    Ok(total)
}


fn shares_ok(kol_bps: &[u16]) -> bool {
    let n = kol_bps.len();
    n >= 1 && n <= AGENCY_KOLS_MAX && kol_bps.iter().map(|b| *b as u32).sum::<u32>() == KOL_BPS_TOTAL as u32
}





#[allow(clippy::too_many_arguments)]
pub fn check_roster(status: u8, end: u8, now: i64, expiry: i64, agency: &[u8; 32], launcher: &[u8; 32], kols: &[[u8; 32]], kol_bps: &[u16], required_mask: u16, n_required: u8, required: &[u8; 32]) -> Result<(), AgencyError> {
    check_offered(status, end)?;
    match now.checked_add(DEAL_ESCROW_MIN_LIFE_SECS) {
        Some(min) if min <= expiry => {}
        _ => return Err(AgencyError::Expiry),
    }
    let n = kols.len();
    if n == 0 || n > AGENCY_KOLS_MAX || kol_bps.len() != n || !shares_ok(kol_bps) || kol_bps.contains(&0) {
        return Err(AgencyError::Roster);
    }
    for (i, k) in kols.iter().enumerate() {
        if *k == [0u8; 32] || k == agency || k == launcher || kols[..i].contains(k) {
            return Err(AgencyError::Roster);
        }
    }
    if (required_mask as u32) >> n != 0 || required_mask.count_ones() != n_required as u32 {
        return Err(AgencyError::Roster);
    }
    let mut req = [[0u8; 32]; AGENCY_KOLS_MAX];
    let mut m = 0;
    for (k, key) in kols.iter().enumerate() {
        if required_mask & (1 << k) != 0 {
            req[m] = *key;
            m += 1;
        }
    }
    if required_hash(&req[..m])? != *required {
        return Err(AgencyError::Roster);
    }
    Ok(())
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgencyRelease {

    pub fee: u128,

    pub refs: [u128; 3],

    pub fee_rest: u128,

    pub agency: u128,

    pub dust: u128,

    pub parts: [u128; AGENCY_KOLS_MAX],

    pub n: u8,
}

impl AgencyRelease {

    pub fn agency_total(&self) -> u128 {
        self.agency + self.dust
    }
}

fn bps_part(x: u128, bps: u16) -> Result<u128, AgencyError> {
    if x == 0 || bps == 0 {
        return Ok(0);
    }
    U256::mul_u128(x, bps as u128).div_rem_u128(10_000).0.to_u128().ok_or(AgencyError::Overflow)
}




pub fn split_agency_release(amount: u128, fee_bps: u16, agency_bps: u16, present: [bool; 3], kol_bps: &[u16]) -> Result<AgencyRelease, AgencyError> {
    if !shares_ok(kol_bps) {
        return Err(AgencyError::Roster);
    }
    if agency_bps > AGENCY_DEAL_BPS_MAX {
        return Err(AgencyError::Agency);
    }
    let (fee, rest) = deal_fee(amount, fee_bps).map_err(|_| AgencyError::Overflow)?;
    let (refs, fee_rest) = slices(fee, present, KOL_REF_BPS).map_err(|_| AgencyError::Overflow)?;
    let (agency, pool) = deal_fee(rest, agency_bps).map_err(|_| AgencyError::Overflow)?;
    let mut parts = [0u128; AGENCY_KOLS_MAX];
    let mut paid: u128 = 0;
    for (p, b) in parts.iter_mut().zip(kol_bps.iter()) {
        *p = bps_part(pool, *b)?;
        paid += *p;
    }
    Ok(AgencyRelease { fee, refs, fee_rest, agency, dust: pool - paid, parts, n: kol_bps.len() as u8 })
}





pub fn leave_roster(kol_bps: &[u16], place: usize) -> Result<[u16; AGENCY_KOLS_MAX], AgencyError> {
    if !shares_ok(kol_bps) || place >= kol_bps.len() || kol_bps[place] == 0 {
        return Err(AgencyError::Roster);
    }
    let b = kol_bps[place] as u32;
    let s = KOL_BPS_TOTAL as u32 - b;
    if s == 0 {
        return Err(AgencyError::Roster);
    }
    let mut out = [0u16; AGENCY_KOLS_MAX];
    let mut given = 0u32;
    for (k, old) in kol_bps.iter().enumerate() {
        if k != place && *old > 0 {
            let add = b * *old as u32 / s;
            out[k] = *old + add as u16;
            given += add;
        }
    }
    let mut rest = b - given;
    for (k, o) in out.iter_mut().enumerate().take(kol_bps.len()) {
        if rest == 0 {
            break;
        }
        if k != place && *o > 0 {
            *o += 1;
            rest -= 1;
        }
    }
    Ok(out)
}

fn all_released(released: u8, n: u8) -> bool {
    let n = (n as usize).min(DEAL_ESCROW_STEPS_MAX);
    let mask = if n >= 8 { 0xff } else { (1u16 << n) as u8 - 1 };
    released & mask == mask
}


pub fn check_leave(status: u8, end: u8, released: u8, n: u8) -> Result<(), AgencyError> {
    check_locked(status, end)?;
    if all_released(released, n) {
        return Err(AgencyError::Done);
    }
    Ok(())
}


pub fn check_offered(status: u8, end: u8) -> Result<(), AgencyError> {
    if status != STATUS_OFFERED || end != END_LIVE {
        return Err(AgencyError::State);
    }
    Ok(())
}


pub fn check_locked(status: u8, end: u8) -> Result<(), AgencyError> {
    if status != STATUS_LOCKED || end != END_LIVE {
        return Err(AgencyError::State);
    }
    Ok(())
}


pub fn check_withdraw(status: u8, end: u8, amounts: &[u128]) -> Result<u128, AgencyError> {
    check_offered(status, end)?;
    let mut t: u128 = 0;
    for a in amounts {
        t = t.checked_add(*a).ok_or(AgencyError::Overflow)?;
    }
    Ok(t)
}



pub fn check_refund_agency(status: u8, end: u8, released: u8, amounts: &[u128], now: i64, expiry: i64) -> Result<u128, AgencyError> {
    if (status != STATUS_OFFERED && status != STATUS_LOCKED) || end != END_LIVE {
        return Err(AgencyError::State);
    }
    Ok(check_refund(released, false, amounts, now, expiry)?)
}



pub fn check_cancel_agency(status: u8, end: u8, agreed: u8, by: u8, released: u8, amounts: &[u128]) -> Result<(u8, u128), AgencyError> {
    check_locked(status, end)?;
    Ok(check_cancel(agreed, by, released, false, amounts)?)
}


pub fn check_close(end: u8, released: u8, n: u8, owed_any: bool) -> Result<(), AgencyError> {
    if (end == END_LIVE && !all_released(released, n)) || owed_any {
        return Err(AgencyError::State);
    }
    Ok(())
}


pub fn roster_volume(vols: &[u128]) -> u128 {
    vols.iter().fold(0u128, |a, v| a.saturating_add(*v))
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgencyState {
    Offered = 0,
    Withdrawn = 1,
    ExpiredOffer = 2,
    Locked = 3,
    ExpiredLocked = 4,

    ReleasedAll = 5,
    Settled = 6,
    Cancelled = 7,
    Refunded = 8,

    Closed = 9,

    Unknown = 10,
}


pub fn agency_state(status: u8, end: u8, released: u8, n: u8, now: i64, expiry: i64, owed_any: bool) -> AgencyState {
    match (status, end) {
        (STATUS_OFFERED, END_WITHDRAWN) => AgencyState::Withdrawn,
        (STATUS_OFFERED, END_REFUNDED) => AgencyState::ExpiredOffer,
        (STATUS_OFFERED, END_LIVE) if now < expiry => AgencyState::Offered,
        (STATUS_OFFERED, END_LIVE) => AgencyState::ExpiredOffer,
        (STATUS_LOCKED, END_CANCELLED) => AgencyState::Cancelled,
        (STATUS_LOCKED, END_REFUNDED) => AgencyState::Refunded,
        (STATUS_LOCKED, END_LIVE) if all_released(released, n) => {
            if owed_any {
                AgencyState::ReleasedAll
            } else {
                AgencyState::Settled
            }
        }
        (STATUS_LOCKED, END_LIVE) if now < expiry => AgencyState::Locked,
        (STATUS_LOCKED, END_LIVE) => AgencyState::ExpiredLocked,
        _ => AgencyState::Unknown,
    }
}
