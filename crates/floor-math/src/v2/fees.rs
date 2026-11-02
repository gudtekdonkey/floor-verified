



pub const FEE_LEGS: usize = 5;

pub const FEE_DEFAULT_PPM: u32 = 100;
pub const DEFAULT_FEE_PPM: [u32; FEE_LEGS] = [FEE_DEFAULT_PPM; FEE_LEGS];

pub const LEG_BACKING: usize = 0;
pub const LEG_TEAM: usize = 1;
pub const LEG_PLATFORM: usize = 2;
pub const LEG_FLOOR: usize = 3;
pub const LEG_HOLDER: usize = 4;
const PPM: u128 = 1_000_000;


pub fn fee_leg(amount: u128, ppm: u32) -> u128 {

    super::wide::mul_div(amount, ppm as u128, PPM, super::wide::Round::Up).unwrap_or(amount)
}





pub fn ppm_at(end: &[u32; FEE_LEGS], start: &[u32; FEE_LEGS], sqrt_a: u128, sqrt_b: u128, sqrt_p: u128) -> [u32; FEE_LEGS] {
    ppm_at_cached(end, start, sqrt_a, sqrt_b, sqrt_p, &mut LgMemo::default())
}






#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LgMemo {
    pub knots: Option<(u128, u128)>,
    pub last: Option<(u128, u128)>,
}


pub fn ppm_at_cached(end: &[u32; FEE_LEGS], start: &[u32; FEE_LEGS], sqrt_a: u128, sqrt_b: u128, sqrt_p: u128, memo: &mut LgMemo) -> [u32; FEE_LEGS] {
    if sqrt_b == 0 || sqrt_p >= sqrt_b {
        return *end;
    }
    if sqrt_p <= sqrt_a {
        return *start;
    }
    let lg = |x: u128| crate::fixed::log2_x64(x).unwrap_or(0);
    let (la, lb) = *memo.knots.get_or_insert_with(|| (lg(sqrt_a), lg(sqrt_b)));
    let lp = match memo.last {
        Some((p, l)) if p == sqrt_p => l,
        _ => {
            let l = lg(sqrt_p);
            memo.last = Some((sqrt_p, l));
            l
        }
    };
    let one = 1u128 << 64;
    let w = if lb <= la { 0 } else { super::wide::mul_div(lb.saturating_sub(lp), one, lb - la, super::wide::Round::Down).unwrap_or(0).min(one) };
    let mut f = [0u32; FEE_LEGS];
    for i in 0..FEE_LEGS {
        let x = start[i] as u128 * w + end[i] as u128 * (one - w);
        f[i] = x.div_ceil(one) as u32;
    }
    f
}



pub const PREGRAD_PPM: [u32; FEE_LEGS] = [0, 0, 4_000, 1_000, 0];




#[allow(clippy::too_many_arguments)]
pub fn rates_at(graduated: bool, own: bool, end: &[u32; FEE_LEGS], start: &[u32; FEE_LEGS], sqrt_a: u128, sqrt_b: u128, sqrt_p: u128, memo: &mut LgMemo) -> [u32; FEE_LEGS] {
    if !graduated && !own {
        return PREGRAD_PPM;
    }
    ppm_at_cached(end, start, sqrt_a, sqrt_b, sqrt_p, memo)
}



pub fn cheaper(a: &[u32; FEE_LEGS], b: &[u32; FEE_LEGS]) -> [u32; FEE_LEGS] {
    let mut f = *a;
    for i in 0..FEE_LEGS {
        f[i] = a[i].min(b[i]);
    }
    f
}







#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeeAcc {
    pub pre: [u32; FEE_LEGS],
    pub whole: [u128; FEE_LEGS],
    pub rem: [u32; FEE_LEGS],

    pub memo: LgMemo,
}

impl FeeAcc {
    pub fn new(pre: [u32; FEE_LEGS]) -> FeeAcc {
        FeeAcc { pre, whole: [0; FEE_LEGS], rem: [0; FEE_LEGS], memo: LgMemo::default() }
    }


    pub fn add(&mut self, q: u128, at: &[u32; FEE_LEGS]) -> Option<()> {
        let (qh, ql) = (q / PPM, q % PPM);
        for i in 0..FEE_LEGS {
            let r = self.pre[i].min(at[i]) as u128;

            let lo = ql * r;
            let rem = self.rem[i] as u128 + lo % PPM;
            self.whole[i] = self.whole[i].checked_add(qh.checked_mul(r)?)?.checked_add(lo / PPM + rem / PPM)?;
            self.rem[i] = (rem % PPM) as u32;
        }
        Some(())
    }


    pub fn legs(&self) -> [u128; FEE_LEGS] {
        let mut f = [0u128; FEE_LEGS];
        for i in 0..FEE_LEGS {
            f[i] = self.whole[i].saturating_add((self.rem[i] > 0) as u128);
        }
        f
    }
}


pub fn fee_legs(amount: u128, ppm: &[u32; FEE_LEGS]) -> [u128; FEE_LEGS] {
    let mut f = [0u128; FEE_LEGS];
    for i in 0..FEE_LEGS {
        f[i] = fee_leg(amount, ppm[i]);
    }
    f
}


pub fn fee_total(f: &[u128; FEE_LEGS]) -> u128 {
    f.iter().fold(0u128, |t, x| t.saturating_add(*x))
}


pub fn gross_for_net(net: u128, ppm: &[u32; FEE_LEGS]) -> Option<u128> {
    net.checked_add(fee_total(&fee_legs(net, ppm)))
}


pub fn net_from_gross(gross: u128, ppm: &[u32; FEE_LEGS]) -> u128 {
    let sum: u128 = ppm.iter().map(|p| *p as u128).sum();
    let mut net = super::wide::mul_div(gross, PPM, PPM + sum, super::wide::Round::Down).unwrap_or(0);
    while net < gross && gross_for_net(net + 1, ppm).is_some_and(|g| g <= gross) {
        net += 1;
    }
    while net > 0 && gross_for_net(net, ppm).is_none_or(|g| g > gross) {
        net -= 1;
    }
    net
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a12_rates_at_is_flat_before_graduation_unless_own() {
        let (start, end) = ([2_000, 9_000, 2_000, 500, 0], [1_000, 2_000, 500, 100, 0]);
        let (a, b) = (47_223_664_828_696_452_136u128, 1_299_743_739_601_393_633_171u128);
        for p in [a / 2, a, (a + b) / 2, b, b * 2] {
            let curve = ppm_at(&end, &start, a, b, p);
            assert_eq!(rates_at(false, false, &end, &start, a, b, p, &mut LgMemo::default()), PREGRAD_PPM, "a preset before graduation");
            assert_eq!(rates_at(false, true, &end, &start, a, b, p, &mut LgMemo::default()), curve, "a genesis book keeps its curve");
            assert_eq!(rates_at(true, false, &end, &start, a, b, p, &mut LgMemo::default()), curve, "graduated: the curve");
            assert_eq!(rates_at(true, true, &end, &start, a, b, p, &mut LgMemo::default()), curve);
        }

        assert_eq!(PREGRAD_PPM.iter().sum::<u32>(), 5_000);
        assert_eq!(fee_legs(1_000_001, &PREGRAD_PPM), [0, 0, 4_001, 1_001, 0]);
    }

    #[test]
    fn ppm_at_cached_is_ppm_at_bit_for_bit() {
        let (start, end) = ([2_000, 9_000, 2_000, 500, 0], [1_000, 2_000, 500, 100, 0]);
        let (a, b) = (47_223_664_828_696_452_136u128, 1_299_743_739_601_393_633_171u128);

        let mut memo = LgMemo::default();
        for k in 0..=64u128 {
            let p = a / 2 + (b * 2 - a / 2) * k / 64;
            assert_eq!(ppm_at_cached(&end, &start, a, b, p, &mut memo), ppm_at(&end, &start, a, b, p), "at {p}");

            assert_eq!(ppm_at_cached(&end, &start, a, b, p, &mut memo), ppm_at(&end, &start, a, b, p), "again at {p}");
            assert_eq!(ppm_at_cached(&end, &start, a, 0, p, &mut LgMemo::default()), end);
        }
        assert!(memo.knots.is_some() && memo.last.is_some(), "a price inside the curve filled the memo");
    }

    #[test]
    fn fee_acc_is_one_rounding_of_the_steps() {
        let pre = [100, 10_000, 500, 2_000, 0];

        for q in [0u128, 1, 999_999, 1_000_000, 1_234_567_891, u128::MAX / 20_000] {
            let mut a = FeeAcc::new(pre);
            a.add(q, &pre).unwrap();
            assert_eq!(a.legs(), fee_legs(q, &pre));
        }
        let mut a = FeeAcc::new(pre);
        let steps = [3u128, 999_999, 7, 1_000_001, 123_456_789];
        steps.iter().for_each(|q| a.add(*q, &[u32::MAX; FEE_LEGS]).unwrap());
        assert_eq!(a.legs(), fee_legs(steps.iter().sum(), &pre));

        let mut a = FeeAcc::new(pre);
        a.add(1_000_001, &[200, 5_000, 600, 1_000, 7]).unwrap();
        a.add(500_000, &[50, 20_000, 500, 3_000, 7]).unwrap();
        let want = |r0: u128, r1: u128| (1_000_001 * r0 + 500_000 * r1).div_ceil(1_000_000);
        assert_eq!(a.legs(), [want(100, 50), want(5_000, 10_000), want(500, 500), want(1_000, 2_000), 0]);
    }

    #[test]
    fn legs_round_up_and_net_is_largest() {
        let p = DEFAULT_FEE_PPM;
        assert_eq!(fee_legs(1, &p), [1; 5]);
        assert_eq!(fee_legs(10_000, &p), [1; 5]);
        assert_eq!(fee_legs(10_001, &p), [2; 5]);
        assert_eq!(fee_legs(0, &p), [0; 5]);
        assert_eq!(net_from_gross(5, &p), 0);
        assert_eq!(net_from_gross(6, &p), 1);
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..20_000 {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let g = ((s as u128) << 64 | s.rotate_left(17) as u128) >> (s % 127);
            let q = [s as u32 % 5_001, 100, 0, 7, 5_000];
            for ppm in [p, q] {
                let n = net_from_gross(g, &ppm);
                assert!(gross_for_net(n, &ppm).unwrap() <= g);
                assert!(gross_for_net(n + 1, &ppm).is_none_or(|x| x > g));
            }
        }
    }
}
