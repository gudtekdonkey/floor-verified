
















use super::book::{Book, Range, KIND_BONDING};
use super::split::SplitRow;
use super::sqrt::{
    flat_money_for_tokens, flat_tokens_for_money, liquidity_for_money, liquidity_for_tokens, money_between, sqrt_after_tokens, tokens_between,
    Sqrt, FRAC,
};
use super::wide::{div_u256, mul_div, shl_div, Round};
use crate::u256::U256;
use crate::MathError;


pub use super::book::BIDS_MAX;

pub const CUT_NUDGES: u32 = 8;

fn ovf<T>(x: Option<T>) -> Result<T, MathError> {
    x.ok_or(MathError::Overflow)
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seg {
    pub lo: Sqrt,
    pub hi: Sqrt,
    pub money: u128,
    pub f_in: u128,
}


fn slice(l: u128, a: Sqrt, hi: Sqrt, sqrt_f: Sqrt) -> Result<(u128, u128, u128), MathError> {
    let money = ovf(money_between(l, a, hi, Round::Down))?;
    let tok = ovf(tokens_between(l, a, hi, Round::Up))?;
    let f_in = ovf(flat_money_for_tokens(sqrt_f, tok, Round::Up))?.min(money);
    Ok((money, tok, f_in))
}




fn cut_root(l: u128, hi: Sqrt, sqrt_f: Sqrt, left: u128) -> Option<Sqrt> {
    let f2 = U256::sqr_u128(sqrt_f);
    let f_hi = div_u256(f2, hi, Round::Up)?.to_u128()?;
    let lt = shl_div(U256::from_u128(left), FRAC, l, Round::Down)?.to_u128()?;
    let beta = hi.checked_add(f_hi)?.checked_sub(lt)?;
    let two_f = f2.checked_add(f2)?;
    let disc = U256::sqr_u128(beta)
        .checked_sub(two_f.checked_add(two_f)?)
        .unwrap_or(U256::ZERO);
    let s = beta.checked_add(isqrt_near(disc))?;
    Some(s / 2 + (s & 1))
}


fn isqrt_u64(m: u64) -> u64 {
    if m < 2 {
        return m;
    }
    let mut x = 1u64 << (64 - m.leading_zeros()).div_ceil(2);
    loop {
        let y = (x + m / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}




fn isqrt_near(n: U256) -> u128 {
    if n.hi == 0 && n.lo < 2 {
        return n.lo;
    }
    if U256::sqr_u128(u128::MAX) <= n {
        return u128::MAX;
    }
    let bits = if n.hi != 0 { 256 - n.hi.leading_zeros() } else { 128 - n.lo.leading_zeros() };
    let sh = (bits.saturating_sub(64) + 1) & !1;

    let m = match sh {
        0 => n.lo as u64,
        1..=127 => ((n.lo >> sh) | (n.hi << (128 - sh))) as u64,
        _ => (n.hi >> (sh - 128)) as u64,
    };
    let r = isqrt_u64(m);
    if sh == 0 {
        return r as u128;
    }

    let r1 = r as u128 + 1;
    let mut x = if 128 - r1.leading_zeros() + sh / 2 > 128 { u128::MAX } else { r1 << (sh / 2) };
    loop {
        let q = match n.div_rem_u128(x).0.to_u128() {
            Some(q) if q < x => q,
            _ => return x,
        };
        let y = q + (x - q) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}



fn absorb(sqrt_f: Sqrt, edge: Sqrt, left: u128) -> Result<Seg, MathError> {
    if edge <= sqrt_f {
        return Ok(Seg::default());
    }
    let money = ovf(mul_div(left, edge, edge - sqrt_f, Round::Down))?;
    let f_in = ovf(mul_div(money, sqrt_f, edge, Round::Up))?.min(money);
    Ok(Seg {
        lo: sqrt_f,
        hi: edge,
        money,
        f_in,
    })
}





pub fn mirror_into(
    ranges: &[Range],
    sqrt_f: Sqrt,
    top: Sqrt,
    premium: u128,
    tok_cap: u64,
    absorb_last: bool,
    out: &mut [Seg],
) -> Result<(u8, u64, u128), MathError> {
    let (n, t, l, _) = mirror_memo(ranges, sqrt_f, top, premium, tok_cap, absorb_last, None, out, &mut (0, 0))?;
    Ok((n, t, l))
}




#[allow(clippy::too_many_arguments)]
fn mirror_memo(
    ranges: &[Range],
    sqrt_f: Sqrt,
    top: Sqrt,
    premium: u128,
    tok_cap: u64,
    absorb_last: bool,
    tail: Option<u128>,
    out: &mut [Seg],
    lm: &mut (usize, u128),
) -> Result<(u8, u64, u128, bool), MathError> {
    let (mut left, mut tok_left, mut top, mut n) = (premium, tok_cap as u128, top, 0usize);
    if left == 0 || tok_left == 0 || out.is_empty() || top <= sqrt_f {
        return Ok((0, 0, left, false));
    }
    let mut tailed = false;
    let mut cut_done = false;

    let mut skipped: Option<(Seg, u128)> = None;
    let below = ranges.partition_point(|r| r.sqrt_a < top);
    for (ri, r) in ranges[..below].iter().enumerate().rev() {
        if r.kind == KIND_BONDING || r.is_flat() || r.sqrt_a >= top {
            continue;
        }
        let hi = top.min(r.sqrt_b);
        let lo = r.sqrt_a.max(sqrt_f);
        if hi <= lo {
            continue;
        }
        let l = if lm.0 == ri + 1 { lm.1 } else { ovf(r.liquidity())? };
        *lm = (ri + 1, l);
        if l == 0 {
            continue;
        }
        if absorb_last && n + 1 == out.len() {
            break;
        }
        let (money, tok, f_in) = slice(l, lo, hi, sqrt_f)?;
        if money - f_in <= left && tok <= tok_left {


            if tail.is_some() && n + 1 == out.len() && money - f_in < left && tok < tok_left {
                skipped = Some((Seg { lo, hi, money, f_in }, tok));
                break;
            }
            out[n] = Seg {
                lo,
                hi,
                money,
                f_in,
            };
            n += 1;
            left -= money - f_in;
            tok_left -= tok;
            top = lo;
            if left == 0 || tok_left == 0 || n == out.len() {
                break;
            }
            continue;
        }
        if let Some((sg, t)) = cut(l, lo, hi, sqrt_f, left, tok_left, tok)? {
            out[n] = sg;
            n += 1;
            left -= sg.money - sg.f_in;
            tok_left -= t;
            top = sg.lo;
        }
        cut_done = true;
        break;
    }


    if let Some(kpool) = tail {
        if !cut_done && left > 0 && tok_left > 0 && top > sqrt_f && n < out.len() {
            let ct = c_tail(sqrt_f, top, left, kpool, tok_left)?;
            tailed = ct.is_some();
            if let Some((sg, t)) = ct.or(skipped) {
                out[n] = sg;
                n += 1;
                left -= sg.money - sg.f_in;
                tok_left -= t;
            }
        }
    }

    if absorb_last && !cut_done && left > 0 && tok_left > 0 && n + 1 == out.len() && top > sqrt_f {
        let s = absorb(sqrt_f, top, left)?;

        let tok = match s.money {
            0 => 0,
            m => ovf(tokens_between(ovf(liquidity_for_money(s.lo, s.hi, m))?, s.lo, s.hi, Round::Up))?,
        };
        if s.money > 0 && tok <= tok_left {
            tok_left -= tok;
            left -= s.money - s.f_in;
            out[n] = s;
            n += 1;
        }
    }
    Ok((n as u8, (tok_cap as u128 - tok_left) as u64, left, tailed))
}




fn cut(l: u128, lo: Sqrt, hi: Sqrt, sqrt_f: Sqrt, left: u128, tok_left: u128, tok: u128) -> Result<Option<(Seg, u128)>, MathError> {


    let at = if tok > tok_left { sqrt_after_tokens(l, hi, tok_left).unwrap_or(lo) } else { lo };
    let ap = cut_root(l, hi, sqrt_f, left).unwrap_or(lo);
    let a0 = ap.max(at).max(lo).min(hi);
    for a in (a0..hi).take(CUT_NUDGES as usize + 1) {
        let (money, tok, f_in) = slice(l, a, hi, sqrt_f)?;
        if money - f_in <= left && tok <= tok_left {
            return Ok(Some((Seg { lo: a, hi, money, f_in }, tok)));
        }
    }
    Ok(None)
}






fn c_tail(sqrt_f: Sqrt, top: Sqrt, left: u128, kpool: u128, tok_left: u128) -> Result<Option<(Seg, u128)>, MathError> {
    match c_tail_in(sqrt_f, top, left, kpool, tok_left) {
        Err(MathError::Overflow) => Ok(None),
        r => r,
    }
}

fn c_tail_in(sqrt_f: Sqrt, top: Sqrt, left: u128, kpool: u128, tok_left: u128) -> Result<Option<(Seg, u128)>, MathError> {
    if kpool == 0 {

        let s = absorb(sqrt_f, top, left)?;
        let t = seg_tokens(&s)?;
        if s.money > 0 && t <= tok_left {
            return Ok(Some((s, t)));
        }
    }
    let m = absorb(sqrt_f, top, ovf(left.checked_add(kpool))?)?.money;
    if m == 0 {
        return Ok(None);
    }
    let ls = ovf(liquidity_for_money(sqrt_f, top, m))?;
    if ls == 0 {
        return Ok(None);
    }
    let tok = ovf(tokens_between(ls, sqrt_f, top, Round::Up))?;
    cut(ls, sqrt_f, top, sqrt_f, left, tok_left, tok)
}


pub fn mirror(
    ranges: &[Range],
    sqrt_f: Sqrt,
    top: Sqrt,
    premium: u128,
    tok_cap: u64,
    out: &mut [Seg; BIDS_MAX],
) -> Result<(u8, u64, u128), MathError> {
    mirror_into(ranges, sqrt_f, top, premium, tok_cap, false, out)
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relay {
    pub n_c: u8,
    pub n_k: u8,

    pub laid_c: u128,
    pub laid_k: u128,

    pub at_f: u128,

    pub k_at_f: u128,

    pub merges: u8,


    pub tiers: u8,

    pub tail: bool,
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pots {
    pub c: u128,
    pub k: u128,
}



pub fn kpot_upgrade(b: &mut Book, row: &SplitRow, circ: u64) -> Result<(), MathError> {
    if b.kpot {
        return Ok(());
    }
    b.kpot = true;
    if !b.graduated {
        return Ok(());
    }

    let half = b.ck_at_f / 2;
    b.k_at_f = half;
    b.k_floor_tokens = 0;


    let (nc, nb) = (b.n_c as usize, b.n_bands as usize);
    for i in nc..nb {
        let fi = b.band_f[i].min(b.band_money[i]);
        let prem = b.band_money[i] - fi;
        b.floor = ovf(b.floor.checked_add(b.band_money[i]))?;
        b.ck_at_f = ovf(b.ck_at_f.checked_add(prem))?;
        b.k_at_f = ovf(b.k_at_f.checked_add(prem))?;
        b.band_money[i] = 0;
        b.band_f[i] = 0;
    }
    b.n_c = b.n_bands;
    relay_pots(b, row, Pots::default(), Pots::default(), circ)?;
    Ok(())
}

















pub fn relay_pots(b: &mut Book, row: &SplitRow, add: Pots, take: Pots, circ: u64) -> Result<Relay, MathError> {
    if !b.kpot {

        let ex = ovf(add.c.checked_add(add.k))?;
        let tk = ovf(take.c.checked_add(take.k))?;
        return relay(b, row, ex, tk, circ);
    }
    let (p, f) = (b.sqrt_p, b.sqrt_f);
    let (nc0, nb0) = (b.n_c as usize, b.n_bands as usize);
    if nb0 > nc0 + 1 {
        return Err(MathError::SqrtRange);
    }
    let mut floor = b.floor - b.ck_at_f;
    let mut cpool = ovf((b.ck_at_f - b.k_at_f).checked_add(add.c))?;
    let mut kpool = ovf(b.k_at_f.checked_add(add.k))?;
    let mut edge = [0 as Sqrt; BIDS_MAX + 1];
    let mut segs = [Seg::default(); BIDS_MAX];
    let mut tok = [0u64; BIDS_MAX];
    let mut claim = [0u128; BIDS_MAX];
    let mut kmask = 0u32;
    let mut n = 0usize;


    for i in 0..nb0 {
        let is_k = b.is_k(i);
        let (lo, hi) = (b.band_edge[i + 1], b.band_edge[i]);
        let fi = b.band_f[i].min(b.band_money[i]);
        let prem = b.band_money[i] - fi;
        if is_k {
            kpool = ovf(kpool.checked_add(prem))?;
        } else {
            cpool = ovf(cpool.checked_add(prem))?;
        }
        floor = ovf(floor.checked_add(fi))?;
        let klo = lo.max(p);
        if hi > klo && (b.band_tokens[i] > 0 || b.band_f_claim[i] > 0) {
            if n > 0 && edge[n] != hi {
                segs[n] = Seg { lo: hi, hi: edge[n], money: 0, f_in: 0 };
                edge[n + 1] = hi;
                n += 1;
            }
            edge[n] = hi;
            segs[n] = Seg { lo: klo, hi, money: 0, f_in: 0 };
            tok[n] = b.band_tokens[i];
            claim[n] = b.band_f_claim[i];
            edge[n + 1] = klo;
            kmask |= (is_k as u32) << n;
            n += 1;
        } else if b.band_tokens[i] > 0 {


            let t = b.band_tokens[i];
            let mine = if f == 0 {
                t
            } else {
                ovf(flat_tokens_for_money(f, b.band_f_claim[i], Round::Up))?.min(t as u128) as u64
            };
            b.floor_tokens = ovf(b.floor_tokens.checked_add(t))?;
            b.ck_floor_tokens = ovf(b.ck_floor_tokens.checked_add(t - mine))?;
            if is_k {
                b.k_floor_tokens = ovf(b.k_floor_tokens.checked_add(t - mine))?;
            }
        }
    }
    cpool = ovf(cpool.checked_sub(take.c))?;
    kpool = ovf(kpool.checked_sub(take.k))?;
    let mut r = Relay::default();
    let room = p > f && f > 0;


    let pf = (room && n > 0 && edge[n] > p) as usize;
    let target = BIDS_MAX - 3 - pf;
    if room && n > target && worth_laying(f, p, ovf(cpool.checked_add(kpool))?, circ)? {
        let mut pools = (cpool, kpool);
        let (m, t) = make_room(&mut edge, &mut segs, &mut tok, &mut claim, &mut kmask, &mut n, target, &mut pools)?;
        (r.merges, r.tiers) = (m as u8, t);
        (cpool, kpool) = pools;
    }
    if room && pf == 1 && n < BIDS_MAX {
        segs[n] = Seg { lo: p, hi: edge[n], money: 0, f_in: 0 };
        edge[n + 1] = p;
        n += 1;
    }
    let n_top = n;
    let mut n_c = n;
    let mut k_out = false;
    if room && n + 1 < BIDS_MAX {
        if U256::mul_u128(floor, 1 << 16) >= U256::sqr_u128(f) {
            return Err(MathError::Overflow);
        }
        let mut backed = None;
        let mut cap = circ;
        let mut lm = (0usize, 0u128);
        let (nc, kl) = loop {

            let (nc, xc, lc, tailed) = mirror_memo(ranges_of(b), f, p, cpool, cap, false, Some(kpool), &mut segs[n..BIDS_MAX - 1], &mut lm)?;
            r.tail = tailed;
            let nc = nc as usize;
            let ktop = if nc > 0 { segs[n + nc - 1].lo } else { p };

            let ks = k_piece(f, ktop, kpool, cap - xc)?;
            let fi: u128 = segs[n..n + nc].iter().map(|s| s.f_in).sum::<u128>() + ks.f_in;
            if fi <= floor || cap == 0 {
                break (nc, (ks, lc));
            }
            segs[n..].fill(Seg::default());
            let backed = match backed {
                Some(x) => x,
                None => *backed.insert(ovf(flat_tokens_for_money(f, floor, Round::Down))?),
            };
            cap = if (cap as u128) > backed {
                backed as u64
            } else {
                let short = ovf(flat_tokens_for_money(f, fi - floor, Round::Up))?;
                (cap as u128).saturating_sub(short + (nc + 1) as u128 + 1) as u64
            };
        };
        let (ks, lc) = kl;
        if n == 0 && (nc > 0 || ks.money > 0) {
            edge[0] = p;
        }
        for j in 0..nc {
            edge[n + j + 1] = segs[n + j].lo;
            r.laid_c += segs[n + j].money - segs[n + j].f_in;
        }
        n += nc;
        n_c = n;
        cpool = lc;
        if ks.money > 0 {
            segs[n] = ks;
            edge[n + 1] = ks.lo;
            r.laid_k = ks.money - ks.f_in;
            kpool -= r.laid_k;
            n += 1;
            k_out = true;
        }
    }

    let f_in: u128 = segs[n_top..n].iter().map(|s| s.f_in).sum::<u128>();
    let at_f = ovf(cpool.checked_add(kpool))?;
    b.floor = ovf(ovf(floor.checked_sub(f_in))?.checked_add(at_f))?;
    b.ck_at_f = at_f;
    b.k_at_f = kpool;
    b.n_bands = n as u8;
    b.n_c = if k_out { (n - 1) as u8 } else { n_c as u8 };
    b.k_kept = kmask;
    b.band_edge = [0; BIDS_MAX + 1];
    if n > 0 {
        b.band_edge[..=n].copy_from_slice(&edge[..=n]);
    }
    for i in 0..BIDS_MAX {
        let live = i < n;
        b.band_money[i] = if live { segs[i].money } else { 0 };
        b.band_f[i] = if live { segs[i].f_in } else { 0 };
        b.band_tokens[i] = if live { tok[i] } else { 0 };
        b.band_f_claim[i] = if live { claim[i] } else { 0 };
    }
    r.n_c = b.n_c;
    r.n_k = k_out as u8;
    r.at_f = at_f;
    r.k_at_f = kpool;
    Ok(r)
}



pub const ROOM_MIN_SHARE_LOG2: u32 = 20;




pub fn worth_laying(f: Sqrt, p: Sqrt, m: u128, circ: u64) -> Result<bool, MathError> {
    if circ == 0 || m == 0 || p <= f {
        return Ok(false);
    }

    let Ok(s) = absorb(f, p, m) else { return Ok(false) };
    if s.money == 0 {
        return Ok(false);
    }
    let Some(l) = liquidity_for_money(f, p, s.money) else { return Ok(false) };
    let Some(t_ub) = tokens_between(l, f, p, Round::Down) else { return Ok(true) };

    Ok(t_ub >= (circ as u128 + (1 << ROOM_MIN_SHARE_LOG2) - 1) >> ROOM_MIN_SHARE_LOG2)
}





pub fn relay_book(b: &mut Book, row: &SplitRow, circ: u64) -> Result<Relay, MathError> {
    if !b.kpot || !b.graduated {
        return Ok(Relay::default());
    }
    relay_pots(b, row, Pots::default(), Pots::default(), circ)
}


#[derive(Clone, Copy)]
struct Pair {
    u: usize,
    d: usize,

    tier: u8,
    b: Sqrt,
    c: Sqrt,
}

impl Pair {

    fn key_beats(&self, o: &Pair) -> bool {
        let (w, wo) = (U256::mul_u128(self.b, o.c), U256::mul_u128(o.b, self.c));
        if w != wo {
            return w < wo;
        }
        self.d > o.d
    }
}








fn vs_pair(a: Sqrt, b: Sqrt, c: Sqrt, dh: Sqrt, t_u: u64, t_d: u64) -> bool {
    let t = (t_u as u128 + t_d as u128).saturating_sub(1) << 32;
    let td = (t_d as u128) << 32;

    let vs1 = match (mul_div(t, dh - c, dh, Round::Up), mul_div(td, b - c, b, Round::Down)) {
        (Some(x), Some(y)) => x <= y,
        _ => false,
    };
    let vs2 = match (mul_div((t_u.saturating_sub(1) as u128) << 32, a - c, c, Round::Up), mul_div(td, b - dh, b, Round::Down)) {
        (Some(x), Some(y)) => x <= y,
        _ => false,
    };
    vs1 && vs2
}



fn settle_value(t: u64, claim: u128, lo: Sqrt, hi: Sqrt) -> Result<u128, MathError> {
    let l = ovf(liquidity_for_tokens(lo, hi, t as u128))?;
    Ok(ovf(money_between(l, lo, hi, Round::Up))?.saturating_sub(claim))
}








#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn make_room(
    edge: &mut [Sqrt; BIDS_MAX + 1],
    segs: &mut [Seg; BIDS_MAX],
    tok: &mut [u64; BIDS_MAX],
    claim: &mut [u128; BIDS_MAX],
    kmask: &mut u32,
    n: &mut usize,
    target: usize,
    pools: &mut (u128, u128),
) -> Result<(u32, u8), MathError> {
    let kept = |tok: &[u64; BIDS_MAX], claim: &[u128; BIDS_MAX], i: usize| tok[i] > 0 || claim[i] > 0;
    let (mut merges, mut tiers) = (0, 0u8);

    let mut i = 0;
    while i < *n && *n > target {
        if !kept(tok, claim, i) && segs[i].lo == segs[i].hi {
            drop_entries(edge, segs, tok, claim, kmask, n, i, 1);
        } else {
            i += 1;
        }
    }
    while *n > target {

        let mut best: Option<Pair> = None;
        let mut up: Option<usize> = None;
        for j in 0..*n {
            if !kept(tok, claim, j) {
                continue;
            }
            if let Some(u) = up.filter(|u| j - u <= 2) {
                let same = (*kmask >> u & 1) == (*kmask >> j & 1);
                let mut c = Pair { u, d: j, tier: !same as u8, b: segs[u].hi, c: segs[j].lo };

                let beats = |c: &Pair, b: &Pair| c.tier < b.tier || (c.tier == b.tier && c.key_beats(b));
                if best.is_none_or(|b| beats(&c, &b)) {
                    if !vs_pair(segs[u].lo, segs[u].hi, segs[j].lo, segs[j].hi, tok[u], tok[j]) {
                        c.tier += 2;
                    }
                    if best.is_none_or(|b| beats(&c, &b)) {
                        best = Some(c);
                    }
                }
            }
            up = Some(j);
        }
        let Some(m) = best else {
            debug_assert!(false, "make_room: no pair with {} entries over the target {target}", *n);
            break;
        };

        let (u, d) = (m.u, m.d);
        tiers |= 1 << m.tier;
        let (bu, bd) = (*kmask >> u & 1, *kmask >> d & 1);
        let owner = if bu == bd || tok[u] > tok[d] {
            bu
        } else if tok[d] > tok[u] {
            bd
        } else {
            0
        };
        if bu != bd {

            let x = if owner == bu { d } else { u };
            let v = settle_value(tok[x], claim[x], segs[x].lo, segs[x].hi)?;
            let (payer, payee) = if owner == 1 { (&mut pools.1, &mut pools.0) } else { (&mut pools.0, &mut pools.1) };
            let v = v.min(*payer);
            *payer -= v;
            *payee = ovf(payee.checked_add(v))?;
        }
        segs[u] = Seg { lo: segs[d].lo, hi: segs[u].hi, money: 0, f_in: 0 };
        tok[u] = ovf(tok[u].checked_add(tok[d]))?;
        claim[u] = ovf(claim[u].checked_add(claim[d]))?;
        *kmask = (*kmask & !(1u32 << u)) | (owner << u);
        drop_entries(edge, segs, tok, claim, kmask, n, u + 1, d - u);
        merges += 1;
    }
    Ok((merges, tiers))
}


#[allow(clippy::too_many_arguments)]
fn drop_entries(
    edge: &mut [Sqrt; BIDS_MAX + 1],
    segs: &mut [Seg; BIDS_MAX],
    tok: &mut [u64; BIDS_MAX],
    claim: &mut [u128; BIDS_MAX],
    kmask: &mut u32,
    n: &mut usize,
    at: usize,
    w: usize,
) {
    for k in at..*n - w {
        segs[k] = segs[k + w];
        tok[k] = tok[k + w];
        claim[k] = claim[k + w];
    }
    for k in at..=*n - w {
        edge[k] = edge[k + w];
    }
    for k in *n - w..*n {
        segs[k] = Seg::default();
        tok[k] = 0;
        claim[k] = 0;
        edge[k + 1] = 0;
    }
    *kmask = (*kmask & ((1u32 << at) - 1)) | ((*kmask >> (at + w)) << at);
    *n -= w;
}


fn seg_tokens(s: &Seg) -> Result<u128, MathError> {
    if s.money == 0 {
        return Ok(0);
    }
    ovf(tokens_between(ovf(liquidity_for_money(s.lo, s.hi, s.money))?, s.lo, s.hi, Round::Up))
}

fn ranges_of(b: &Book) -> &[Range] {
    &b.ranges[..b.n_ranges as usize]
}





pub fn k_piece(sqrt_f: Sqrt, top: Sqrt, left: u128, cap: u64) -> Result<Seg, MathError> {

    match k_piece_in(sqrt_f, top, left, cap) {
        Err(MathError::Overflow) => Ok(Seg::default()),
        r => r,
    }
}

fn k_piece_in(sqrt_f: Sqrt, top: Sqrt, left: u128, cap: u64) -> Result<Seg, MathError> {
    if left == 0 || cap == 0 || top <= sqrt_f {
        return Ok(Seg::default());
    }
    let toks = seg_tokens;
    let s = absorb(sqrt_f, top, left)?;
    let t = toks(&s)?;
    if t <= cap as u128 {
        return Ok(s);
    }
    let mut l2 = ovf(mul_div(left, cap as u128, t, Round::Down))?;

    let mut bad = left;
    for _ in 0..=CUT_NUDGES {
        if l2 == 0 {
            break;
        }
        let s = absorb(sqrt_f, top, l2)?;
        if toks(&s)? <= cap as u128 {
            return Ok(s);
        }
        bad = l2;
        l2 -= 1;
    }
    k_piece_search(sqrt_f, top, bad, cap)
}









fn k_piece_search(sqrt_f: Sqrt, top: Sqrt, bad: u128, cap: u64) -> Result<Seg, MathError> {
    let d = top - sqrt_f;
    let mut l = ovf(liquidity_for_tokens(sqrt_f, top, cap as u128))?;
    let mut nudges = 0;
    while l > 0 && ovf(tokens_between(l, sqrt_f, top, Round::Up))? > cap as u128 {
        if nudges == CUT_NUDGES {
            return Ok(Seg::default());
        }
        l -= 1;
        nudges += 1;
    }
    if l == 0 {
        return Ok(Seg::default());
    }
    let money = ovf(money_between(ovf(l.checked_add(1))?, sqrt_f, top, Round::Up))? - 1;
    let m = (ovf(mul_div(ovf(money.checked_add(1))?, d, top, Round::Up))? - 1).min(bad - 1);
    let s = absorb(sqrt_f, top, m)?;
    if s.money == 0 || seg_tokens(&s)? > cap as u128 {
        return Ok(Seg::default());
    }
    Ok(s)
}





#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bid {
    pub sqrt_p: Sqrt,
    pub sqrt_f: Sqrt,

    pub floor: u128,
    pub floor_tokens: u64,
    pub n_bands: u8,
    pub n_c: u8,
    pub band_edge: [Sqrt; BIDS_MAX + 1],
    pub band_money: [u128; BIDS_MAX],
    pub band_tokens: [u64; BIDS_MAX],
    pub band_f: [u128; BIDS_MAX],
    pub band_f_claim: [u128; BIDS_MAX],

    pub band_c: [bool; BIDS_MAX],
    pub ck_at_f: u128,
    pub ck_floor_tokens: u64,
}

impl Bid {
    pub fn new(sqrt_p: Sqrt, sqrt_f: Sqrt, floor: u128) -> Bid {
        Bid {
            sqrt_p,
            sqrt_f,
            floor,
            floor_tokens: 0,
            n_bands: 0,
            n_c: 0,
            band_edge: [0; BIDS_MAX + 1],
            band_money: [0; BIDS_MAX],
            band_tokens: [0; BIDS_MAX],
            band_f: [0; BIDS_MAX],
            band_f_claim: [0; BIDS_MAX],
            band_c: [false; BIDS_MAX],
            ck_at_f: 0,
            ck_floor_tokens: 0,
        }
    }
    fn n(&self) -> usize {
        self.n_bands as usize
    }

    pub fn f_own(&self) -> u128 {
        self.floor - self.ck_at_f
            + (0..self.n())
                .map(|i| self.band_f[i].min(self.band_money[i]))
                .sum::<u128>()
    }
    pub fn f_claims(&self) -> u128 {
        self.band_f_claim[..self.n()].iter().sum()
    }

    pub fn ck_money(&self) -> u128 {
        (0..self.n())
            .map(|i| self.band_money[i].saturating_sub(self.band_f[i]))
            .sum::<u128>()
            + self.ck_at_f
    }
    pub fn ck_held(&self) -> u128 {
        self.band_tokens[..self.n()]
            .iter()
            .map(|t| *t as u128)
            .sum::<u128>()
            + self.ck_floor_tokens as u128
    }

    pub fn bid_money(&self) -> u128 {
        self.floor + self.band_money[..self.n()].iter().sum::<u128>()
    }
}



pub fn relay(b: &mut Book, row: &SplitRow, extra_ck: u128, ck_out: u128, circ: u64) -> Result<Relay, MathError> {
    let mut bid = Bid {
        sqrt_p: b.sqrt_p,
        sqrt_f: b.sqrt_f,
        floor: b.floor,
        floor_tokens: b.floor_tokens,
        n_bands: b.n_bands,
        n_c: b.n_c,
        band_edge: b.band_edge,
        band_money: b.band_money,
        band_tokens: b.band_tokens,
        band_f: b.band_f,
        band_f_claim: b.band_f_claim,
        band_c: core::array::from_fn(|i| i < b.n_c as usize),
        ck_at_f: b.ck_at_f,
        ck_floor_tokens: b.ck_floor_tokens,
    };
    let n_ranges = b.n_ranges as usize;
    let r = relay_bid(&mut bid, &b.ranges[..n_ranges], row.c_share_bps, extra_ck, ck_out, circ)?;
    b.floor = bid.floor;
    b.floor_tokens = bid.floor_tokens;
    b.n_bands = bid.n_bands;
    b.n_c = bid.band_c[..bid.n_bands as usize].iter().filter(|c| **c).count() as u8;
    b.band_edge = bid.band_edge;
    b.band_money = bid.band_money;
    b.band_tokens = bid.band_tokens;
    b.band_f = bid.band_f;
    b.band_f_claim = bid.band_f_claim;
    b.ck_at_f = bid.ck_at_f;
    b.ck_floor_tokens = bid.ck_floor_tokens;
    Ok(r)
}





pub fn relay_bid(
    bid: &mut Bid,
    ranges: &[Range],
    c_share_bps: u16,
    extra_ck: u128,
    ck_out: u128,
    circ: u64,
) -> Result<Relay, MathError> {
    let (p, f) = (bid.sqrt_p, bid.sqrt_f);

    let mut pool = ovf(bid.ck_at_f.checked_add(extra_ck))?;
    let mut floor = bid.floor - bid.ck_at_f;
    let mut edge = [0 as Sqrt; BIDS_MAX + 1];
    let mut segs = [Seg::default(); BIDS_MAX];
    let mut tok = [0u64; BIDS_MAX];
    let mut claim = [0u128; BIDS_MAX];
    let mut cflag = [false; BIDS_MAX];
    let mut n = 0usize;
    for i in 0..bid.n() {
        let (lo, hi) = (bid.band_edge[i + 1], bid.band_edge[i]);

        let fi = bid.band_f[i].min(bid.band_money[i]);
        pool = ovf(pool.checked_add(bid.band_money[i] - fi))?;
        floor = ovf(floor.checked_add(fi))?;
        let klo = lo.max(p);
        if hi > klo && (bid.band_tokens[i] > 0 || bid.band_f_claim[i] > 0) {

            if n > 0 && edge[n] != hi {
                segs[n] = Seg {
                    lo: hi,
                    hi: edge[n],
                    money: 0,
                    f_in: 0,
                };
                edge[n + 1] = hi;
                n += 1;
            }
            edge[n] = hi;
            segs[n] = Seg {
                lo: klo,
                hi,
                money: 0,
                f_in: 0,
            };
            tok[n] = bid.band_tokens[i];
            claim[n] = bid.band_f_claim[i];
            cflag[n] = bid.band_c[i];
            edge[n + 1] = klo;
            n += 1;
        } else if bid.band_tokens[i] > 0 {



            let t = bid.band_tokens[i];
            let mine = if f == 0 {
                t
            } else {
                ovf(flat_tokens_for_money(f, bid.band_f_claim[i], Round::Up))?.min(t as u128) as u64
            };
            bid.floor_tokens = ovf(bid.floor_tokens.checked_add(t))?;
            bid.ck_floor_tokens = ovf(bid.ck_floor_tokens.checked_add(t - mine))?;
        }
    }

    pool = ovf(pool.checked_sub(ck_out))?;
    let room = p > f && f > 0;
    if room && n > 0 && edge[n] > p {
        segs[n] = Seg {
            lo: p,
            hi: edge[n],
            money: 0,
            f_in: 0,
        };
        edge[n + 1] = p;
        n += 1;
    }
    let n_top = n;
    let mut r = Relay::default();
    let mut lk = pool;
    if room && n + 1 < BIDS_MAX {


        let cp = ovf(mul_div(pool, c_share_bps as u128, 10_000, Round::Down))?;


        if U256::mul_u128(floor, 1 << 16) >= U256::sqr_u128(f) {
            return Err(MathError::Overflow);
        }
        let mut backed = None;
        let mut cap = circ;
        let mut lm = (0usize, 0u128);
        let (nc, nkk, l2) = loop {
            let (nc, xc, lc, _) = mirror_memo(ranges, f, p, cp, cap, false, None, &mut segs[n..BIDS_MAX - 1], &mut lm)?;
            let nc = nc as usize;
            let ktop = if nc > 0 { segs[n + nc - 1].lo } else { p };
            let (nkk, _, l2, _) = mirror_memo(
                ranges,
                f,
                ktop,
                pool - cp + lc,
                cap - xc,
                true,
                None,
                &mut segs[n + nc..],
                &mut lm,
            )?;
            let nkk = nkk as usize;
            let fi: u128 = segs[n..n + nc + nkk].iter().map(|s| s.f_in).sum();
            if fi <= floor || cap == 0 {
                break (nc, nkk, l2);
            }
            segs[n..].fill(Seg::default());

            let backed = match backed {
                Some(x) => x,
                None => *backed.insert(ovf(flat_tokens_for_money(f, floor, Round::Down))?),
            };
            cap = if (cap as u128) > backed {
                backed as u64
            } else {
                let short = ovf(flat_tokens_for_money(f, fi - floor, Round::Up))?;
                (cap as u128).saturating_sub(short + (nc + nkk) as u128 + 1) as u64
            };
        };
        r.n_c = nc as u8;
        r.n_k = nkk as u8;
        if n == 0 && nc + nkk > 0 {
            edge[0] = p;
        }
        for (j, s) in segs[n..n + nc + nkk].iter().enumerate() {
            edge[n + j + 1] = s.lo;
            cflag[n + j] = j < nc;
            if j < nc {
                r.laid_c += s.money - s.f_in;
            } else {
                r.laid_k += s.money - s.f_in;
            }
        }
        n += nc + nkk;
        lk = l2;
    }

    let f_in: u128 = segs[n_top..n].iter().map(|s| s.f_in).sum();
    bid.floor = ovf(floor.checked_sub(f_in))? + lk;
    bid.ck_at_f = lk;
    bid.n_bands = n as u8;
    bid.n_c = cflag[..n].iter().filter(|c| **c).count() as u8;
    bid.band_edge = [0; BIDS_MAX + 1];
    if n > 0 {
        bid.band_edge[..=n].copy_from_slice(&edge[..=n]);
    }
    for i in 0..BIDS_MAX {
        let live = i < n;
        bid.band_money[i] = if live { segs[i].money } else { 0 };
        bid.band_f[i] = if live { segs[i].f_in } else { 0 };
        bid.band_tokens[i] = if live { tok[i] } else { 0 };
        bid.band_f_claim[i] = if live { claim[i] } else { 0 };
        bid.band_c[i] = live && cflag[i];
    }
    r.at_f = lk;
    Ok(r)
}

#[cfg(test)]
#[path = "../../tests/common/json.rs"]
mod json;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v2::book::{KIND_CLIMB, KIND_TAIL};
    use crate::v2::sqrt::{liquidity_for_money, ONE};


    const S0: Sqrt = ONE / 64;
    const TOK: u64 = 100_000_000_000_000;

    fn ranges() -> [Range; 6] {
        let mut r = [Range::default(); 6];
        r[0] = Range {
            sqrt_a: S0,
            sqrt_b: S0,
            tokens: TOK,
            kind: KIND_BONDING,
            ..Range::default()
        };
        for i in 0..5 {
            r[i + 1] = Range {
                sqrt_a: S0 << i,
                sqrt_b: S0 << (i + 1),
                tokens: TOK,
                kind: if i == 4 { KIND_TAIL } else { KIND_CLIMB },
                ..Range::default()
            };
        }
        r
    }


    fn k_piece_nudges_only(f: Sqrt, top: Sqrt, left: u128, cap: u64) -> Result<Seg, MathError> {
        if left == 0 || cap == 0 || top <= f {
            return Ok(Seg::default());
        }
        let s = absorb(f, top, left)?;
        let t = seg_tokens(&s)?;
        if t <= cap as u128 {
            return Ok(s);
        }
        let mut l2 = ovf(mul_div(left, cap as u128, t, Round::Down))?;
        for _ in 0..=CUT_NUDGES {
            if l2 == 0 {
                break;
            }
            let s = absorb(f, top, l2)?;
            if seg_tokens(&s)? <= cap as u128 {
                return Ok(s);
            }
            l2 -= 1;
        }
        Ok(Seg::default())
    }


    fn k_best(f: Sqrt, top: Sqrt, hi: u128, cap: u64) -> Option<u128> {
        let fits = |m: u128| absorb(f, top, m).ok().and_then(|s| seg_tokens(&s).ok()).map(|t| t <= cap as u128);
        let (mut lo, mut hi) = (0u128, hi);
        while lo < hi {
            let mid = hi - (hi - lo) / 2;
            if fits(mid)? {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        Some(lo)
    }




    #[test]
    fn k_piece_lays_the_largest_fitting_premium() {

        let (f, top, left, cap) = (28017605732615304773632u128, 499018464999431664041984u128, 1236186u128, 1462u64);
        assert_eq!(k_piece_nudges_only(f, top, left, cap).unwrap().money, 0, "the nudges gave up");
        let s = k_piece(f, top, left, cap).unwrap();
        assert_eq!(s, absorb(f, top, 865_133).unwrap());
        assert!(seg_tokens(&s).unwrap() <= cap as u128);

        let (f, top, left, cap) = (803539833067538087936u128, 25410160631649044267008u128, 1062660873835762292466215u128, 1u64);
        assert_eq!(k_piece_nudges_only(f, top, left, cap).unwrap().money, 0);
        let best = absorb(f, top, k_best(f, top, left, cap).unwrap()).unwrap();
        let laid = k_piece(f, top, left, cap).unwrap();
        if seg_tokens(&best).unwrap() == 0 {
            assert_eq!(laid.money, 0, "its best bids for no token: no piece");
        } else {
            assert_eq!(laid, best);
        }


        let mut seed = 0x5107_1a7e_u64;
        let (mut same, mut fixed, mut none) = (0u32, 0u32, 0u32);
        for _ in 0..200_000 {
            let r = rng(&mut seed);
            let fe = (r % 54) as u32;
            let f = (1u128 << (57 + fe / 2)) + (rng(&mut seed) as u128 % (1u128 << (56 + fe / 2)));
            let w = 1 + rng(&mut seed) % 5_000;
            let top = f + (f / 1_000) * w as u128 + rng(&mut seed) as u128 % 1_000;
            let left = (rng(&mut seed) as u128 >> (rng(&mut seed) % 64)) * (1 + (rng(&mut seed) as u128 >> (rng(&mut seed) % 64)));
            let cap = (rng(&mut seed) >> (14 + rng(&mut seed) % 50)).max(1);
            let (Ok(old), Ok(new)) = (k_piece_nudges_only(f, top, left, cap), k_piece(f, top, left, cap)) else { continue };
            if old.money > 0 {
                assert_eq!(new, old, "f {f} top {top} left {left} cap {cap}");
                same += 1;
                continue;
            }
            match k_best(f, top, left, cap) {
                Some(0) => {
                    assert_eq!(new.money, 0);
                    none += 1;
                }
                Some(m) => {
                    let best = absorb(f, top, m).unwrap();
                    if seg_tokens(&best).unwrap() == 0 {

                        assert_eq!(new.money, 0, "f {f} top {top} left {left} cap {cap} best {m}");
                        none += 1;
                    } else {
                        assert_eq!(new, best, "f {f} top {top} left {left} cap {cap} best {m}");
                        fixed += 1;
                    }
                }
                None => {}
            }
        }
        println!("k_piece fuzz: same as the nudges {same}, fixed {fixed}, none {none}");
        assert!(same > 1_000 && fixed > 1_000, "same {same} fixed {fixed} none {none}");
    }

    fn rng(seed: &mut u64) -> u64 {
        *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn check(b: &Bid) {
        let n = b.n();
        for i in 0..n {
            assert!(
                b.band_edge[i + 1] < b.band_edge[i],
                "descending, non-empty: {i}"
            );
            assert!(b.band_f[i] <= b.band_money[i]);
            assert!(b.band_edge[i + 1] >= b.sqrt_f);
        }
        assert!(b.ck_at_f <= b.floor);
        assert!(b.ck_floor_tokens <= b.floor_tokens);
        assert!(b.n_c as usize <= n);
    }


    fn backed(b: &Bid, circ: u64) -> bool {
        b.f_own() + b.f_claims()
            >= flat_money_for_tokens(b.sqrt_f, circ as u128 + b.ck_held(), Round::Up).unwrap()
    }

    fn state(pool: u128) -> (Bid, [Range; 6], u64) {
        let circ = 3 * TOK;
        let f = S0 * 2;
        let f_own = flat_money_for_tokens(f, circ as u128, Round::Up).unwrap() * 11 / 10;
        let mut b = Bid::new(S0 * 24, f, f_own + pool);
        b.ck_at_f = pool;
        let r = ranges();
        relay_bid(&mut b, &r, 5_000, 0, 0, circ).unwrap();
        (b, r, circ)
    }


    fn sell(b: &mut Bid, mut t: u64) -> (u128, u128, u64) {
        let (mut paid, mut from_f, mut sold) = (0u128, 0u128, 0u64);
        for i in 0..b.n() {
            if t == 0 {
                break;
            }
            let (lo, hi) = (b.band_edge[i + 1], b.band_edge[i]);
            let top = hi.min(b.sqrt_p);
            if top <= lo || b.band_money[i] == 0 {
                continue;
            }
            let l = liquidity_for_money(lo, top, b.band_money[i]).unwrap();
            let cap = tokens_between(l, lo, top, Round::Down).unwrap() as u64;
            let (took, u1) = if t >= cap {
                (cap, lo)
            } else {
                (
                    t,
                    sqrt_after_tokens(l, top, t as u128).unwrap().clamp(lo, top),
                )
            };
            let q = if u1 == lo {
                b.band_money[i]
            } else {
                money_between(l, u1, top, Round::Down)
                    .unwrap()
                    .min(b.band_money[i])
            };

            let df = q
                .min(b.band_f[i])
                .min(flat_money_for_tokens(b.sqrt_f, took as u128, Round::Down).unwrap())
                .max(q.saturating_sub(b.band_money[i] - b.band_f[i]));
            b.band_money[i] -= q;
            b.band_tokens[i] += took;
            b.band_f[i] -= df;
            b.band_f_claim[i] += df;
            paid += q;
            from_f += df;
            sold += took;
            t -= took;
            b.sqrt_p = u1;
        }
        (paid, from_f, sold)
    }

    #[test]
    fn isqrt_near_is_wide_isqrt() {
        use crate::v2::wide::isqrt;
        let mut seed = 11u64;
        let check = |n: U256| assert_eq!(isqrt_near(n), isqrt(n), "{n:?}");
        for k in 0..256u32 {
            let p = if k < 128 { U256 { hi: 0, lo: 1u128 << k } } else { U256 { hi: 1u128 << (k - 128), lo: 0 } };
            check(p);
            if let Some(m) = p.checked_sub(U256::from_u128(1)) {
                check(m);
            }
            check(p.checked_add(U256::from_u128(1)).unwrap());
        }
        for x in [0u128, 1, 2, 3, u64::MAX as u128, u64::MAX as u128 + 1, u128::MAX - 1, u128::MAX] {
            let sq = U256::sqr_u128(x);
            check(sq);
            if let Some(m) = sq.checked_sub(U256::from_u128(1)) {
                check(m);
            }
            if let Some(p) = sq.checked_add(U256::from_u128(1)) {
                check(p);
            }
        }
        check(U256 { hi: u128::MAX, lo: u128::MAX });
        for _ in 0..200_000 {
            let sh = rng(&mut seed) % 256;
            let mut w = || (rng(&mut seed) as u128) << 64 | rng(&mut seed) as u128;
            let n = U256 { hi: w(), lo: w() };
            let n = if sh >= 128 { U256 { hi: 0, lo: n.lo >> (sh - 128) } } else { U256 { hi: n.hi >> sh, lo: n.lo } };
            check(n);
            let x = (rng(&mut seed) as u128) << 64 | rng(&mut seed) as u128;
            let x = x >> (rng(&mut seed) % 128);
            check(U256::sqr_u128(x));
            if x > 0 {
                check(U256::sqr_u128(x).checked_sub(U256::from_u128(1)).unwrap());
            }
        }
    }

    #[test]
    fn cut_root_never_over_lays() {
        let r = ranges()[3];
        let l = r.liquidity().unwrap();
        let f = S0;
        let (m, _, fi) = slice(l, r.sqrt_a, r.sqrt_b, f).unwrap();
        let mut seed = 5u64;
        for _ in 0..200 {
            let left = rng(&mut seed) as u128 % (m - fi);
            let a = cut_root(l, r.sqrt_b, f, left).unwrap();
            let (m2, _, f2) = slice(l, a, r.sqrt_b, f).unwrap();
            assert!(m2 - f2 <= left, "the closed form never over-lays");
            assert!(
                left - (m2 - f2) <= 2,
                "and lands within the roundings of the premium: {} {}",
                left,
                m2 - f2
            );
        }
    }

    #[test]
    fn mirror_skips_bonding_and_takes_whole_slices_top_down() {
        let r = ranges();
        let mut out = [Seg::default(); BIDS_MAX];
        let (n, tok, left) = mirror(&r, S0, S0 * 32, u128::MAX / 4, u64::MAX, &mut out).unwrap();
        assert_eq!(
            n, 5,
            "every issuance range under the top, never the Bonding"
        );
        assert_eq!(
            left,
            u128::MAX / 4 - out[..5].iter().map(|s| s.money - s.f_in).sum::<u128>()
        );
        assert!((5 * TOK..=5 * TOK + 5).contains(&tok));
        for (i, s) in out[..5].iter().enumerate() {
            assert_eq!((s.lo, s.hi), (S0 << (4 - i), S0 << (5 - i)));
        }
    }

    #[test]
    fn mirror_cut_fits_and_stops() {
        let r = ranges();
        let mut out = [Seg::default(); BIDS_MAX];
        let mut seed = 11u64;
        for _ in 0..100 {
            let prem = rng(&mut seed) as u128 % 2_000_000_000_000;
            let cap = if rng(&mut seed).is_multiple_of(4) {
                rng(&mut seed) % (2 * TOK)
            } else {
                u64::MAX
            };
            let (n, tok, left) = mirror(&r, S0 * 3 / 2, S0 * 24, prem, cap, &mut out).unwrap();
            let spent: u128 = out[..n as usize].iter().map(|s| s.money - s.f_in).sum();
            assert_eq!(spent + left, prem, "premium conserved");
            assert!(tok <= cap);
            for w in out[..n as usize].windows(2) {
                assert_eq!(w[0].lo, w[1].hi, "contiguous");
            }
        }
    }

    #[test]
    fn lay_is_c_on_top_then_k_premium_only() {
        let pool = 40_000_000_000;
        let (b, r, circ) = state(pool);
        check(&b);
        assert!(b.n_bands >= 2 && b.n_c >= 1);
        assert_eq!(b.band_edge[0], b.sqrt_p, "C starts at the price");
        assert_eq!(b.ck_money(), pool, "all of C + K's money");
        let c: u128 = (0..b.n_c as usize)
            .map(|i| b.band_money[i] - b.band_f[i])
            .sum();
        assert!(
            c <= pool / 2 && pool / 2 - c < 1_000,
            "C is the top half: {c}"
        );
        assert!(
            b.ck_at_f < 1_000,
            "nothing waits at f while the mirror has room: {}",
            b.ck_at_f
        );
        assert!(backed(&b, circ));

        for i in 0..b.n_bands as usize {
            let (lo, hi) = (b.band_edge[i + 1], b.band_edge[i]);
            let rr = r
                .iter()
                .find(|x| x.sqrt_a <= lo && hi <= x.sqrt_b && !x.is_flat())
                .unwrap();
            assert_eq!(
                b.band_money[i],
                money_between(rr.liquidity().unwrap(), lo, hi, Round::Down).unwrap()
            );
        }
    }


    #[test]
    fn matches_the_model_in_f64() {
        let pool = 40_000_000_000u128;
        let (b, r, _) = state(pool);
        let q = |x: Sqrt| x as f64 / ONE as f64;
        let fnn = q(b.sqrt_f) * q(b.sqrt_f);
        let (mut left, mut top, mut c_lo) = (pool as f64 / 2.0, q(b.sqrt_p), 0.0);
        for x in r.iter().rev().filter(|x| !x.is_flat()) {
            let (va, vb, l) = (q(x.sqrt_a), q(x.sqrt_b), x.liquidity().unwrap() as f64);
            if va >= top {
                continue;
            }
            let (hi, lo) = (top.min(vb), va.max(q(b.sqrt_f)));
            let p = l * (hi - lo) - fnn * l * (1.0 / lo - 1.0 / hi);
            if p <= left {
                left -= p;
                top = lo;
                c_lo = lo;
                continue;
            }
            let be = l * hi + fnn * l / hi - left;
            c_lo = (be + (be * be - 4.0 * l * l * fnn).sqrt()) / (2.0 * l);
            break;
        }
        let rust = q(b.band_edge[b.n_c as usize]);
        assert!(
            (rust / c_lo - 1.0).abs() < 1e-9,
            "C's lower edge: rust {rust} model {c_lo}"
        );
    }

    #[test]
    fn relay_conserves_f_and_ck_separately() {
        let (mut b, r, circ) = state(40_000_000_000);
        let (f0, ck0, v0) = (b.f_own(), b.ck_money(), b.bid_money());
        for extra in [0u128, 0, 123_456_789] {
            let (f1, ck1) = (b.f_own(), b.ck_money());
            relay_bid(&mut b, &r, 5_000, extra, 0, circ).unwrap();
            check(&b);
            assert_eq!(b.f_own(), f1);
            assert_eq!(b.ck_money(), ck1 + extra);
        }
        assert_eq!(
            (b.f_own(), b.ck_money(), b.bid_money()),
            (f0, ck0 + 123_456_789, v0 + 123_456_789)
        );
    }

    #[test]
    fn sells_then_relays_conserve_and_stay_backed() {
        let (mut b, r, mut circ) = state(40_000_000_000);
        let mut seed = 99u64;
        let mut ops = 0;
        for i in 0..80 {
            let (f0, cl0, ck0) = (b.f_own(), b.f_claims(), b.ck_money());
            let t = (rng(&mut seed) % (circ / 200)).max(1_000_000);
            let (paid, from_f, sold) = sell(&mut b, t);
            if sold == 0 {
                break;
            }
            assert_eq!(f0 - b.f_own(), from_f, "F pays its f per token, op {i}");
            assert_eq!(b.f_claims() - cl0, from_f, "and holds the claim, op {i}");
            assert_eq!(
                ck0 - b.ck_money(),
                paid - from_f,
                "C + K pays the premium, op {i}"
            );
            circ -= sold;
            let (f1, cl1, ck1, held1) = (b.f_own(), b.f_claims(), b.ck_money(), b.ck_held());
            relay_bid(&mut b, &r, 5_000, 0, 0, circ).unwrap();
            check(&b);
            assert_eq!(
                (b.f_own(), b.f_claims(), b.ck_money(), b.ck_held()),
                (f1, cl1, ck1, held1),
                "relay, op {i}"
            );
            assert!(backed(&b, circ), "backed, op {i}");
            assert!(b.n_bands == 0 || b.band_edge[0] >= b.sqrt_p);
            ops += 1;
        }
        assert!(ops >= 10, "the walk ran {ops} sells");
    }

    #[test]
    fn no_room_waits_at_f() {
        let r = ranges();
        let mut b = Bid::new(S0 * 4, S0 * 4, 1_000 + 77);
        b.ck_at_f = 77;
        let x = relay_bid(&mut b, &r, 5_000, 0, 0, TOK).unwrap();
        assert_eq!((b.n_bands, b.ck_at_f, b.floor, x.at_f), (0, 77, 1_077, 77));
    }

    #[test]
    fn tokens_cap_at_circulating() {
        let r = ranges();
        let circ = TOK / 1_000;
        let mut b = Bid::new(S0 * 24, S0 * 2, u64::MAX as u128 + 1_000_000_000_000_000);
        b.ck_at_f = 1_000_000_000_000_000;
        relay_bid(&mut b, &r, 5_000, 0, 0, circ).unwrap();
        let mut laid = 0u128;
        for i in 0..b.n_bands as usize {
            let (lo, hi) = (b.band_edge[i + 1], b.band_edge[i]);
            let rr = r
                .iter()
                .find(|x| !x.is_flat() && x.sqrt_a <= lo && hi <= x.sqrt_b)
                .unwrap();
            laid += tokens_between(rr.liquidity().unwrap(), lo, hi, Round::Up).unwrap();
        }
        assert!(laid <= circ as u128, "laid {laid} of {circ}");
        assert!(b.ck_at_f > 0, "the rest waits at f");
    }

    #[test]
    fn full_list_absorbs_the_rest_of_k() {

        let mut r = [Range::default(); 40];
        let mut a = S0;
        for x in r.iter_mut() {
            let b = a + a / 32;
            *x = Range {
                sqrt_a: a,
                sqrt_b: b,
                tokens: TOK / 100,
                kind: KIND_CLIMB,
                ..Range::default()
            };
            a = b;
        }
        let top = r[39].sqrt_b;
        let mut b = Bid::new(top, S0, u64::MAX as u128 * 4 + 10_000_000_000_000);
        b.ck_at_f = 10_000_000_000_000;
        let ck = b.ck_money();
        let f = b.f_own();
        let b0 = b;

        let x = relay_bid(&mut b, &r, 5_000, 0, 0, u64::MAX).unwrap();
        check(&b);

        let mut c = b0;
        let y = relay_bid(&mut c, &r, 5_000, 0, 0, 50 * TOK).unwrap();
        check(&c);
        assert!(y.at_f > 1, "the rest past the cap waits at f");
        assert_eq!((c.ck_money(), c.f_own()), (ck, f));
        assert_eq!(b.n_bands as usize, BIDS_MAX);
        assert_eq!(b.band_edge[BIDS_MAX], S0, "the last K piece reaches f");
        assert!(
            x.at_f <= 1,
            "the absorb piece takes the rest but its rounding: {}",
            x.at_f
        );
        assert_eq!((b.ck_money(), b.f_own()), (ck, f));
    }




    #[test]
    fn relay_unit_golden() {
        use super::json::{parse, J};
        let dir = std::env::var("FLOOR_SPLIT_GOLDEN")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/golden/split").into());
        let Ok(text) = std::fs::read_to_string(format!("{dir}/relay_unit.json")) else {
            eprintln!("relay_unit_golden: no {dir}/relay_unit.json, skipped");
            return;
        };
        let u = |j: &J| j.u128();
        let mut scen: Vec<(String, Vec<Range>)> = Vec::new();
        let cases = parse(&text);
        let cases = cases.at("cases").arr();
        assert!(!cases.is_empty());
        for (k, c) in cases.iter().enumerate() {
            let from = c.at("ranges_from").s().to_string();
            if !scen.iter().any(|(n, _)| *n == from) {
                let sj = parse(&std::fs::read_to_string(format!("{dir}/{from}")).unwrap());
                let rs = sj
                    .at("ranges")
                    .arr()
                    .iter()
                    .map(|r| Range {
                        sqrt_a: u(r.at("a")),
                        sqrt_b: u(r.at("b")),
                        tokens: u(r.at("tokens")) as u64,
                        kind: u(r.at("kind")) as u8,
                        ..Range::default()
                    })
                    .collect();
                scen.push((from.clone(), rs));
            }
            let ranges = &scen.iter().find(|(n, _)| *n == from).unwrap().1;
            let (bj, aj) = (c.at("before"), c.at("after"));
            let mut b = Bid::new(u(bj.at("sqrt_p")), u(bj.at("sqrt_f")), u(bj.at("floor")));
            b.floor_tokens = u(bj.at("floor_tokens")) as u64;
            b.ck_at_f = u(bj.at("ck_at_f"));
            b.ck_floor_tokens = u(bj.at("ck_floor_tokens")) as u64;
            let load = |b: &mut Bid, segs: &[J]| {
                assert!(segs.len() <= BIDS_MAX);
                b.n_bands = segs.len() as u8;
                for (i, s) in segs.iter().enumerate() {
                    b.band_edge[i] = u(s.at("hi"));
                    b.band_edge[i + 1] = u(s.at("lo"));
                    b.band_money[i] = u(s.at("money"));
                    b.band_tokens[i] = u(s.at("tokens")) as u64;
                    b.band_f[i] = u(s.at("f"));
                    b.band_f_claim[i] = u(s.at("claim"));
                    b.band_c[i] = s.at("c").bool();
                }
                b.n_c = b.band_c.iter().filter(|c| **c).count() as u8;
            };
            load(&mut b, bj.at("segs").arr());
            let cs = &c.at("consts");
            let r = relay_bid(
                &mut b,
                ranges,
                u(cs.at("c_share_bps")) as u16,
                u(c.at("extra_ck")),
                c.get("ck_out").map(u).unwrap_or(0),
                u(bj.at("circ")) as u64,
            )
            .unwrap_or_else(|e| panic!("case {k}: {e:?}"));
            let mut want = Bid::new(u(aj.at("sqrt_p")), u(aj.at("sqrt_f")), u(aj.at("floor")));
            want.floor_tokens = u(aj.at("floor_tokens")) as u64;
            want.ck_at_f = u(aj.at("ck_at_f"));
            want.ck_floor_tokens = u(aj.at("ck_floor_tokens")) as u64;
            load(&mut want, aj.at("segs").arr());
            assert_eq!(want.n_c as u128, u(aj.at("n_c")), "case {k}: n_c");
            assert_eq!(b, want, "case {k}: the bid");
            let rj = c.at("relay");
            let got = [r.n_c as u128, r.n_k as u128, r.laid_c, r.laid_k, r.at_f];
            let exp = ["n_c", "n_k", "laid_c", "laid_k", "at_f"].map(|x| u(rj.at(x)));
            assert_eq!(got, exp, "case {k}: relay");
            assert_eq!(
                (b.f_own(), b.f_claims(), b.ck_money(), b.ck_held(), b.bid_money()),
                (
                    u(aj.at("f_own")),
                    u(aj.at("f_claims")),
                    u(aj.at("ck_money")),
                    u(aj.at("ck_held")),
                    u(aj.at("bid_money"))
                ),
                "case {k}: reads"
            );
        }
        eprintln!("relay_unit_golden: {} cases bit for bit", cases.len());
    }


    type Parts = ([Sqrt; BIDS_MAX + 1], [Seg; BIDS_MAX], [u64; BIDS_MAX], [u128; BIDS_MAX], u32, usize);


    fn parts(list: &[(Sqrt, Sqrt, u64, u128, bool)]) -> Parts {
        let (mut edge, mut segs, mut tok, mut claim, mut km, mut n) = ([0; BIDS_MAX + 1], [Seg::default(); BIDS_MAX], [0u64; BIDS_MAX], [0u128; BIDS_MAX], 0u32, 0usize);
        for &(lo, hi, t, c, k) in list {
            if n > 0 && edge[n] != hi {
                segs[n] = Seg { lo: hi, hi: edge[n], money: 0, f_in: 0 };
                edge[n + 1] = hi;
                n += 1;
            }
            edge[n] = hi;
            segs[n] = Seg { lo, hi, money: 0, f_in: 0 };
            (tok[n], claim[n]) = (t, c);
            edge[n + 1] = lo;
            km |= (k as u32) << n;
            n += 1;
        }
        (edge, segs, tok, claim, km, n)
    }

    fn room(p: &mut Parts, target: usize, pools: &mut (u128, u128)) -> u32 {
        let (edge, segs, tok, claim, km, n) = p;
        make_room(edge, segs, tok, claim, km, n, target, pools).unwrap().0
    }


    fn ladder(l: u128, edges: &[Sqrt]) -> Vec<(Sqrt, Sqrt, u64)> {
        edges.windows(2).map(|w| (w[1], w[0], tokens_between(l, w[1], w[0], Round::Up).unwrap() as u64)).collect()
    }

    #[test]
    fn vs_touching_same_l_is_safe_and_thin_under_fat_is_not() {
        let l = 1u128 << 50;
        for k in 1..400u32 {
            let e = [S0 * 4 + (k as u128) * 977, S0 * 3 + (k as u128) * 131, S0 * 2 + (k as u128) * 7];
            let s = ladder(l, &e);
            assert!(vs_pair(s[0].0, s[0].1, s[1].0, s[1].1, s[0].2, s[1].2), "touching same-L ladder step {k}");
        }

        assert!(!vs_pair(S0 * 3, S0 * 4, S0, S0 * 3, 1_000_000_000, 1_000));

        assert!(vs_pair(S0 * 3, S0 * 4, S0 * 2, S0 * 3, 1_000, 1_000_000_000));
    }

    #[test]
    fn vs_matches_exact_rationals() {


        let mut seed = 7u64;
        for _ in 0..20_000 {
            let mut v: Vec<u128> = (0..4).map(|_| S0 + (rng(&mut seed) as u128 % (S0 * 8))).collect();
            v.sort();
            v.dedup();
            if v.len() < 4 {
                continue;
            }
            let (c, dh, a, b) = (v[0], v[1], v[2], v[3]);
            let (tu, td) = (rng(&mut seed) % 1_000_000_000 + 1, rng(&mut seed) % 1_000_000_000 + 1);

            let t = (tu + td - 1) as u128;
            let vs1 = U256::mul_u128(t * (dh - c), b) <= U256::mul_u128(td as u128 * dh, b - c);
            let vs2 = U256::mul_u128(td as u128 * (b - dh), c) >= U256::mul_u128((tu - 1) as u128 * b, a - c);
            if vs_pair(a, b, c, dh, tu, td) {
                assert!(vs1 && vs2, "unsafe pair called safe: {a} {b} {c} {dh} {tu} {td}");
            }
        }
    }




    #[test]
    fn vs_merge_cheapens_no_buyer_at_any_quantity() {

        fn cost(lo: f64, hi: f64, t: f64, q: f64) -> f64 {
            let l = t / (1.0 / lo - 1.0 / hi);
            let y = 1.0 / (1.0 / lo - q.min(t) / l);
            l * (y - lo)
        }
        let mut seed = 11u64;
        let (mut safe, mut checked) = (0, 0);
        for _ in 0..20_000 {
            let mut v: Vec<u128> = (0..4).map(|_| S0 + (rng(&mut seed) as u128 % (S0 * 8))).collect();
            v.sort();
            v.dedup();
            if v.len() < 4 {
                continue;
            }
            let (c, dh, a, b) = (v[0], v[1], v[2], v[3]);
            let (tu, td) = (rng(&mut seed) % 1_000_000_000 + 2, rng(&mut seed) % 1_000_000_000 + 2);
            if !vs_pair(a, b, c, dh, tu, td) {
                continue;
            }
            safe += 1;
            let f = |x: u128| x as f64 / S0 as f64;
            let (c, dh, a, b) = (f(c), f(dh), f(a), f(b));
            let (tu, td) = (tu as f64, td as f64);
            for k in 1..=16 {
                let q = (tu + td) * k as f64 / 16.0;

                let qs = (q - 2.0).max(0.0);
                let un = cost(c, dh, td, qs) + if qs > td { cost(a, b, tu, qs - td) } else { 0.0 };
                let m = cost(c, b, tu + td, q);
                assert!(m >= un * (1.0 - 1e-12), "merged {m} under unmerged {un} at q {q} ({a} {b} {c} {dh} {tu} {td})");
                checked += 1;
            }
        }
        assert!(safe > 100 && checked > 1000, "{safe} safe pairs");
    }

    #[test]
    fn make_room_touching_ladder_merges_narrowest_then_nearest() {

        let l = 1u128 << 50;
        let e = [S0 * 64, S0 * 48, S0 * 40, S0 * 36, S0 * 34, S0 * 33, S0 * 32 + S0 / 2];
        let s = ladder(l, &e);
        let list: Vec<_> = s.iter().map(|&(lo, hi, t)| (lo, hi, t, 0u128, false)).collect();
        let mut p = parts(&list);
        let before = p.2.iter().sum::<u64>();
        let mut pools = (0, 0);
        assert_eq!(room(&mut p, 5, &mut pools), 1);
        assert_eq!(p.5, 5);
        assert_eq!((p.1[4].lo, p.1[4].hi), (e[6], e[4]), "the bottom pair merged");
        assert_eq!(p.2.iter().sum::<u64>(), before, "tokens conserved");
        assert_eq!(p.0[5], e[6], "edge[n] never moves");

        let e = [S0 * 16, S0 * 8, S0 * 4, S0 * 2];
        let list: Vec<_> = e.windows(2).map(|w| (w[1], w[0], 1_000_000u64, 0u128, false)).collect();
        let mut p = parts(&list);

        room(&mut p, 2, &mut (0, 0));
        assert_eq!((p.1[1].lo, p.1[1].hi), (S0 * 2, S0 * 8));
    }

    #[test]
    fn make_room_across_a_filler_frees_two_and_drops_zero_width() {
        let mut p = parts(&[(S0 * 10, S0 * 11, 1_000, 0, false), (S0 * 8, S0 * 9, 1_000_000, 0, false)]);
        assert_eq!(p.5, 3, "two parts and a filler");
        room(&mut p, 1, &mut (0, 0));
        assert_eq!(p.5, 1);
        assert_eq!((p.1[0].lo, p.1[0].hi, p.2[0]), (S0 * 8, S0 * 11, 1_001_000));
        assert_eq!((p.0[0], p.0[1], p.0[2]), (S0 * 11, S0 * 8, 0));

        let mut p = parts(&[(S0 * 10, S0 * 11, 1_000, 0, false), (S0 * 8, S0 * 10, 1_000, 0, true)]);
        p.1.copy_within(1..2, 2);
        p.0[3] = p.0[2];
        p.1[1] = Seg { lo: S0 * 10, hi: S0 * 10, money: 0, f_in: 0 };
        p.0[2] = S0 * 10;
        (p.2[2], p.2[1]) = (p.2[1], 0);
        p.4 = 0b100;
        p.5 = 3;
        assert_eq!(room(&mut p, 2, &mut (0, 0)), 0, "no merge");
        assert_eq!((p.5, p.4, p.2[1]), (2, 0b10, 1_000));
    }

    #[test]
    fn make_room_tiers_a_b_c_d() {

        let (thin, fat) = (1_000u64, 1_000_000_000u64);

        let mut p = parts(&[(S0 * 30, S0 * 31, thin, 0, true), (S0 * 29, S0 * 30, fat, 0, false), (S0 * 10, S0 * 29, thin, 0, false), (S0 * 9, S0 * 10, fat, 0, false)]);
        room(&mut p, 3, &mut (0, 0));
        assert_eq!((p.1[2].lo, p.1[2].hi), (S0 * 9, S0 * 29), "tier A");

        let mut p = parts(&[(S0 * 30, S0 * 31, thin, 0, true), (S0 * 29, S0 * 30, fat, 0, false), (S0 * 2, S0 * 29, thin, 0, false)]);
        room(&mut p, 2, &mut (u128::MAX / 4, u128::MAX / 4));
        assert_eq!((p.1[0].lo, p.1[0].hi), (S0 * 29, S0 * 31), "tier B");

        let mut p = parts(&[(S0 * 30, S0 * 31, fat, 0, true), (S0 * 29, S0 * 30, thin, 0, false), (S0 * 20, S0 * 29, fat, 0, false), (S0 * 2, S0 * 20, thin, 0, false)]);
        room(&mut p, 3, &mut (u128::MAX / 4, u128::MAX / 4));
        assert!(p.1[0].lo == S0 * 30 && p.4 & 1 == 1, "the K part is untouched");
    }

    #[test]
    fn make_room_cross_pot_settles_against_the_payer() {

        let (lo, hi) = (S0 * 29, S0 * 30);
        let mut p = parts(&[(S0 * 30, S0 * 31, 2_000_000, 0, true), (lo, hi, 1_000_000, 77, false)]);
        let want = settle_value(1_000_000, 77, lo, hi).unwrap();
        assert!(want > 0);
        let mut pools = (5, want + 9);
        room(&mut p, 1, &mut pools);
        assert_eq!((pools, p.4), ((5 + want, 9), 1), "K paid C; the part is K's");

        let mut p = parts(&[(S0 * 30, S0 * 31, 2_000_000, 0, true), (lo, hi, 1_000_000, 77, false)]);
        let mut pools = (5, 3);
        room(&mut p, 1, &mut pools);
        assert_eq!(pools, (8, 0));

        let mut p = parts(&[(S0 * 30, S0 * 31, 1_000_000, 0, true), (lo, hi, 1_000_000, 0, false)]);
        room(&mut p, 1, &mut (u128::MAX / 4, u128::MAX / 4));
        assert_eq!(p.4, 0);
    }

    #[test]
    fn drop_entries_shifts_the_mask() {
        for w in 1..=2usize {
            for at in 1..BIDS_MAX - w {
                let mut p = parts(&[]);
                p.5 = BIDS_MAX;
                for i in 0..BIDS_MAX {
                    p.0[i] = (BIDS_MAX - i) as u128 * S0;
                    p.2[i] = i as u64 + 1;
                }
                let km: u32 = 0b1011_0110_1101_0011_0101_1001;
                p.4 = km;
                let (edge, segs, tok, claim, kmask, n) = (&mut p.0, &mut p.1, &mut p.2, &mut p.3, &mut p.4, &mut p.5);
                drop_entries(edge, segs, tok, claim, kmask, n, at, w);
                assert_eq!(*n, BIDS_MAX - w);
                for i in 0..*n {
                    let j = if i < at { i } else { i + w };
                    assert_eq!((tok[i], *kmask >> i & 1), (j as u64 + 1, km >> j & 1), "w {w} at {at} entry {i}");
                }
                assert_eq!(*kmask >> *n, 0);
            }
        }
    }



    #[test]
    fn c_tail_kpool_zero_caps_the_tokens() {
        let (f, top) = (S0 * 3 / 2, S0 * 24);
        let left = 1u128 << 50;
        let whole = c_tail(f, top, left, 0, u128::MAX).unwrap().expect("uncapped tail");
        assert_eq!(whole.0.lo, f, "uncapped: the tail reaches f");
        for k in [1u128, 0] {
            let cap = whole.1 / 2;
            let (sg, t) = c_tail(f, top, left, k, cap).unwrap().unwrap_or_else(|| panic!("kpool {k}: the capped tail refused"));
            assert!(t <= cap && t * 100 >= cap * 99, "kpool {k}: {t} tokens of the cap {cap}");
            assert!(sg.lo > f && sg.hi == top && sg.money - sg.f_in < left, "kpool {k}: the capped tail [x, top], x > f");
        }
    }


    #[test]
    fn near_f_never_overflows() {
        let f = S0 * 3 / 2;
        for d in [1u128, 2, 1 << 8, 1 << 16, 1 << 24, 1 << 32, 1 << 40] {
            let p = f + d;
            for m in [1u128, 1 << 40, 1 << 64, 1 << 100] {
                worth_laying(f, p, m, u64::MAX).unwrap_or_else(|e| panic!("worth_laying d {d} m {m}: {e:?}"));
                c_tail(f, p, m, 0, u128::MAX).unwrap_or_else(|e| panic!("c_tail d {d} m {m}: {e:?}"));
                c_tail(f, p, m, m, u128::MAX).unwrap_or_else(|e| panic!("c_tail k d {d} m {m}: {e:?}"));
                let mut out = [Seg::default(); 4];
                mirror_memo(&ranges(), f, p, m, u64::MAX, false, Some(m), &mut out, &mut (0, 0)).unwrap_or_else(|e| panic!("mirror d {d} m {m}: {e:?}"));
                k_piece(f, p, m, u64::MAX).unwrap_or_else(|e| panic!("k_piece d {d} m {m}: {e:?}"));
            }
        }
    }

    #[test]
    fn mirror_c_finishing_c_is_the_mirror_and_the_tail_lays_to_f() {
        let r = ranges();
        let (f, top) = (S0 * 3 / 2, S0 * 24);
        let (mut tails, mut at_f) = (0, 0);
        for prem in [1u128 << 40, 1 << 50, 1 << 56, 1 << 60, 1 << 64, 1 << 70] {
            let mut a = [Seg::default(); 4];
            let mut b = [Seg::default(); 4];
            let x = mirror_memo(&r, f, top, prem, u64::MAX, false, None, &mut a, &mut (0, 0)).unwrap();
            let y = mirror_memo(&r, f, top, prem, u64::MAX, false, Some(0), &mut b, &mut (0, 0)).unwrap();
            if x.2 == 0 || (x, a) == (y, b) {

            } else {
                tails += 1;

                assert!(y.2 < x.2 && y.1 >= x.1, "the tail lays C's rest ({prem})");
                let t = b[y.0 as usize - 1];

                assert!(t.lo >= f, "kpool 0: the tail stays at or above f");
                if t.lo == f {
                    at_f += 1;
                }
            }
        }
        assert!(tails > 0, "a premium ran the ranges out");
        assert!(at_f > 0, "an uncapped kpool-0 tail lays to f");


        let mut a = [Seg::default(); 2];
        let (nc, _, left, tailed) = mirror_memo(&r, f, top, 1 << 48, u64::MAX, false, Some(1 << 47), &mut a, &mut (0, 0)).unwrap();
        assert_eq!(nc, 2);
        assert!(tailed, "the tail flag");
        let t = a[1];
        assert!(t.lo > f && t.hi == a[0].lo, "the tail [x, C's last lo], x > f");
        assert!(left < 1 << 20, "C's rest laid but rounding: {left}");
        let ks = k_piece(f, t.lo, 1 << 47, u64::MAX).unwrap();
        let (lt, lk) = (liquidity_for_money(t.lo, t.hi, t.money).unwrap(), liquidity_for_money(ks.lo, ks.hi, ks.money).unwrap());
        assert!(lt.abs_diff(lk) * 1000 < lt, "one density: {lt} vs {lk}");
        assert_eq!(ks.hi, t.lo, "no gap between the tail and K");
    }
}
