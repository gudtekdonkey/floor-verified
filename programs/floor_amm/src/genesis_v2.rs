














use floor_math::v2::rows::{self, Row};


pub const FLOOR_PHI_BPS: u16 = rows::FLOOR_GENESIS_PHI_BPS;


pub fn floor_row() -> Row {
    rows::floor_genesis()
}



pub fn split(paid_in: u64, floor_raise: u64) -> (u64, u64) {
    let used = paid_in.min(floor_raise);
    (used, paid_in - used)
}


pub fn wagmi_cap(quote_decimals: u8) -> Option<u128> {
    rows::WAGMI_GENESIS_CAP_USD.checked_mul(10u128.checked_pow(quote_decimals as u32)?)
}





pub fn wagmi_keep(overflow: u64, usdc_decimals: u8, usdc_x64: u128) -> Option<u64> {
    if usdc_x64 == 0 {
        return None;
    }
    let cents = rows::WAGMI_GENESIS_KEEP_USD.checked_mul(100)?.checked_mul(10u128.checked_pow(usdc_decimals as u32)?)?;
    let keep = floor_math::v2::wide::mul_div(cents, 1u128 << 64, usdc_x64, floor_math::v2::wide::Round::Down)?;
    Some(overflow.min(u64::try_from(keep).unwrap_or(u64::MAX)))
}





pub fn wagmi_row(overflow_usd: u128, floor_bought: u128) -> Option<Row> {
    if overflow_usd == 0 || floor_bought == 0 || overflow_usd > rows::WAGMI_GENESIS_KEEP_USD {
        return None;
    }
    let conv = |usd: u128| usd.checked_mul(floor_bought).map(|v| v / overflow_usd);
    let mut r = rows::wagmi_genesis(overflow_usd);
    r.bonding_raise = floor_bought;
    r.launch_cap = conv(r.launch_cap)?;
    for s in r.stacks.iter_mut() {
        s.level = conv(s.level)?;
        s.milestone = conv(s.milestone)?;
    }
    r.validate().ok()?;
    Some(r)
}


pub mod ix;

pub mod claim;

pub mod open {
    use floor_math::v2::book::Book;
    use floor_math::v2::create::create_book_from_bytes;
    pub use floor_math::v2::create::N0;
    use floor_math::v2::preset::{ROW_LEN, ROW_VERSION};
    use floor_math::v2::sqrt::Sqrt;
    use floor_math::v2::wide::{mul_div, Round};
    use floor_math::MathError;


    pub const O_CAP_CENTS: usize = floor_math::v2::preset::off::LAUNCH_CAP_USD_CENTS;


    pub fn cap_cents(row: &[u8; ROW_LEN]) -> u64 {
        u64::from_le_bytes(row[O_CAP_CENTS..O_CAP_CENTS + 8].try_into().unwrap())
    }



    pub fn sqrt_p0(cap_cents: u64, quote_decimals: u8, usd_x64: u128) -> Result<Sqrt, MathError> {
        floor_math::v2::quote::sqrt_p0(cap_cents, usd_x64, quote_decimals)
    }


    pub fn create_book(row: &[u8; ROW_LEN], quote_decimals: u8, usd_x64: u128) -> Result<Box<Book>, MathError> {

        let mut b = unsafe { Box::<Book>::new_zeroed().assume_init() };
        create_into(row, quote_decimals, usd_x64, &mut b)?;
        Ok(b)
    }



    pub fn create_into(row: &[u8; ROW_LEN], quote_decimals: u8, usd_x64: u128, b: &mut Book) -> Result<(), MathError> {
        if row[0] != ROW_VERSION {
            return Err(MathError::RowVersion);
        }
        let p0 = sqrt_p0(cap_cents(row), quote_decimals, usd_x64)?;
        create_book_from_bytes(b, row, p0)?;

        b.own_fees = true;
        Ok(())
    }


    pub fn bonding_money(b: &Book) -> Option<u128> {
        floor_math::v2::sqrt::flat_money_for_tokens(b.ranges[0].sqrt_a, b.ranges[0].ask_left as u128, Round::Up)
    }



    pub fn usd_units(amount: u64, usdc_x64: u128) -> Option<u64> {
        u64::try_from(mul_div(amount as u128, usdc_x64, 100u128 << 64, Round::Down)?).ok()
    }



    pub fn wagmi_usd_x64(overflow: u64, usdc_decimals: u8, floor_bought: u64) -> Option<u128> {
        if floor_bought == 0 {
            return None;
        }
        let num = (overflow as u128).checked_mul(100)?.checked_mul(1_000_000)?;
        mul_div(num, 1u128 << 64, (floor_bought as u128).checked_mul(10u128.checked_pow(usdc_decimals as u32)?)?, Round::Down)
    }


    pub fn wagmi_cap_ok(row_cap_cents: u64) -> bool {
        row_cap_cents as u128 == floor_math::v2::rows::WAGMI_GENESIS_CAP_USD * 100
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use floor_math::v2::ask::{self, Ask, Kind};

    pub(super) fn near(got: f64, want: f64, tol: f64, what: &str) {
        let rel = ((got - want) / want).abs();
        assert!(rel <= tol, "{what}: got {got}, want {want} (rel {rel:.5})");
    }



    pub(super) fn buy_up(a: &Ask, mut money: f64) -> (f64, f64) {
        let mut got = 0.0;
        let mut p = a.segs[0].b;
        for g in a.segs.iter().skip(1) {
            if money <= 0.0 {
                break;
            }
            if g.kind == Kind::Tail {

                let t = g.tokens * g.a;
                let q = money / (t + money);
                got += g.tokens * q;
                p = g.a / ((1.0 - q) * (1.0 - q));
                money = 0.0;
                break;
            }
            if money >= g.money {
                money -= g.money;
                got += g.tokens;
                p = g.b;
                continue;
            }
            if g.a == g.b {
                got += money / g.a;
            } else {
                let l = g.money / (g.b.sqrt() - g.a.sqrt());
                let sp = g.a.sqrt() + money / l;
                got += l * (1.0 / g.a.sqrt() - 1.0 / sp);
                p = sp * sp;
            }
            money = 0.0;
        }
        assert!(money <= 1e-6, "ask ran out");
        (got, p)
    }

    #[test]
    fn the_overflow_split_takes_the_raise_first() {
        assert_eq!(split(5_000, 20_000), (5_000, 0));
        assert_eq!(split(20_000, 20_000), (20_000, 0));
        assert_eq!(split(1_020_000, 20_000), (20_000, 1_000_000));
    }

    #[test]
    fn the_wagmi_cap_is_fixed_and_the_overflow_kept_at_most() {
        assert_eq!(wagmi_cap(6), Some(75_530_000 * 1_000_000));
        assert!(wagmi_cap(40).is_none());
        let usd1 = 100u128 << 64;
        assert_eq!(wagmi_keep(1_000_000, 6, usd1), Some(1_000_000), "under the most: all of it");
        assert_eq!(wagmi_keep(30_000_000 * 1_000_000, 6, usd1), Some(1_711_410 * 1_000_000), "over it: the most");
        assert_eq!(wagmi_keep(u64::MAX, 6, 0), None);

        for px in [99u128 << 64, 101u128 << 64, (100u128 << 64) + 12_345] {
            let k = wagmi_keep(u64::MAX, 6, px).unwrap();
            assert!(open_usd(k, px) <= 1_711_410 * 1_000_000 && open_usd(k + 1, px) + 1 >= 1_711_410 * 1_000_000, "{px}");
        }
    }

    fn open_usd(amount: u64, usdc_x64: u128) -> u128 {
        floor_math::v2::wide::mul_div(amount as u128, usdc_x64, 100u128 << 64, floor_math::v2::wide::Round::Down).unwrap()
    }

    #[test]
    fn floor_is_the_owners_row() {
        let a = ask::build(&floor_row()).unwrap();



        let want = [(0.0158614, 125e3), (0.1019861, 1.25e6), (0.9752398, 103.65e6)];
        assert_eq!(a.stacks.len(), want.len());
        for (s, (sup, run)) in a.stacks.iter().zip(want) {
            near(s.supply_after, sup, 1e-5, "supply after");
            near(s.milestone_running, run, 1e-9, "Team running");
        }
        assert_eq!(FLOOR_PHI_BPS, 5_000);


        near(a.unused_share, 0.00476019, 1e-4, "unused");
        near(a.milestones_total(), 104.925461e6, 1e-6, "Milestones by the Tail");
        near(a.tail_start, 535.886731e6, 1e-8, "Tail start");
    }

    #[test]
    fn wagmi_opens_from_the_overflow() {
        let fa = ask::build(&floor_row()).unwrap();



        for (ov, target, ms) in [(10_000u128, 38.513e6, 38.518485e6), (1_000_000, 30.771e6, 30.775618e6), (1_711_410, 25.207e6, 25.211655e6)] {
            let (share, _) = buy_up(&fa, ov as f64);
            let bought = (share * 1e9).floor() as u128;
            let r = wagmi_row(ov, bought).unwrap();
            let a = ask::build(&r).unwrap();
            let usd = ov as f64 / bought as f64;
            println!(
                "overflow ${ov}: ${usd:.6}/$FLOOR, $WAGMI cap ${:.0}, raise ${:.0}, target ${:.0}, Milestones ${:.0}, unused {:.6}",
                r.launch_cap as f64 * usd,
                r.bonding_raise as f64 * usd,
                r.stacks[0].milestone as f64 * usd,
                a.milestones_total() * usd,
                a.unused_share
            );
            assert_eq!((r.id, r.name, r.phi_bps, r.tail_bps, r.team_buy_bps, r.team_slot_max_bps), (5, "wagmi-genesis", 7_500, 1_000, 0, 0));
            assert_eq!(r.bonding_raise, bought);
            near(r.launch_cap as f64 * usd, 75.53e6, 0.001, "cap in $");
            near(r.stacks[0].level as f64 * usd, 177.73e6, 0.001, "Stack level in $");
            near(r.stacks[0].milestone as f64 * usd, target, 0.001, "target in $");
            near(a.milestones_total() * usd, ms, 0.002, "Milestones by the Tail");
            assert!(a.unused_share < 2e-4, "{ov}: the Stack sells the supply out");
        }
        assert!(wagmi_row(0, 1).is_none() && wagmi_row(1, 0).is_none());
        assert!(wagmi_row(1_711_411, 1_000_000).is_none(), "over the kept most");
    }

}


#[cfg(test)]
mod flow {
    use super::*;
    use floor_math::v2::book::Book;
    use floor_math::v2::preset::{from_design, row_to_bytes, ROW_LEN};
    use floor_math::v2::rows;




    fn row_bytes(r: &Row) -> Box<[u8; ROW_LEN]> {
        Box::new(row_to_bytes(&from_design(r).unwrap()))
    }

    const USDC_X64: u128 = 100u128 << 64;



    #[test]
    fn a12_a_genesis_open_keeps_its_rows_fees() {
        for r in [rows::floor_genesis(), rows::wagmi_genesis(10_000)] {
            let b: Box<Book> = open::create_book(&row_bytes(&r), 6, USDC_X64).unwrap();
            let v = from_design(&r).unwrap();
            assert!(b.own_fees && !b.graduated, "{}", r.name);
            assert_eq!(b.fees_now(), v.fee_start_ppm, "{}: the row's own start rates before graduation", r.name);
            assert_ne!(b.fees_now(), floor_math::v2::fees::PREGRAD_PPM, "{}", r.name);
            let mut l = crate::v2::book_io::tests::zeroed_launch();
            crate::v2::book_io::store_book(&mut l, &b).unwrap();
            assert_eq!(l.own_fees, 1, "{}: stored for the trades", r.name);
            assert_eq!(*crate::v2::book_io::load_book(&l), *b);
        }
    }

    #[test]
    fn the_wagmi_cap_check_is_the_fixed_cap() {

        let cap = (rows::WAGMI_GENESIS_CAP_USD * 100) as u64;
        assert!(open::wagmi_cap_ok(cap));
        assert!(!open::wagmi_cap_ok(cap - 1) && !open::wagmi_cap_ok(cap + 1));
        assert_eq!(open::cap_cents(&row_bytes(&rows::wagmi_genesis(10_000))), cap, "the built row's cap is the fixed cap");
    }
}
