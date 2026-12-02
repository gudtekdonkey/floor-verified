






use anchor_lang::prelude::*;
use floor_math::v2::book::{Book, Range, BIDS_MAX, KIND_BONDING, RANGES_MAX};
use floor_math::v2::preset::{FLAG_FLOOR_MS, FLAG_PLATFORM_MS};
use floor_math::v2::split::SplitRow;
use floor_math::v2::supply::Supply;

use crate::errors::FloorError;
use crate::v2::state::LaunchV2;

fn to64(v: u128) -> Result<u64> {
    u64::try_from(v).map_err(|_| error!(FloorError::Overflow))
}

const _: () = assert!(RANGES_MAX == crate::v2::state::RANGES_MAX);
const _: () = assert!(BIDS_MAX == crate::v2::state::BOOK_BANDS);




pub fn zeroed_book() -> Box<Book> {
    unsafe { Box::<Book>::new_zeroed().assume_init() }
}


#[inline(never)]
pub fn load_book(l: &LaunchV2) -> Box<Book> {
    let mut b = zeroed_book();
    b.sqrt_p = l.sqrt_p;
    b.sqrt_f = l.sqrt_f;
    b.sqrt_l_max = l.sqrt_l_max;
    b.floor = l.floor as u128;
    b.floor_tokens = l.floor_tokens;
    b.n_bands = l.n_bands;
    b.n_c = l.n_c;
    b.band_edge = l.band_edge;
    for i in 0..BIDS_MAX {
        b.band_money[i] = l.band_money[i] as u128;
        b.band_f[i] = l.band_f[i] as u128;
        b.band_f_claim[i] = l.band_f_claim[i] as u128;
    }
    b.band_tokens = l.band_tokens;
    b.ck_at_f = l.ck_at_f as u128;
    b.ck_floor_tokens = l.ck_floor_tokens;
    b.kpot = l.kpot != 0;
    b.k_at_f = l.k_at_f as u128;
    b.k_floor_tokens = l.k_floor_tokens;
    b.k_kept = u32::from_le_bytes([l.k_kept[0], l.k_kept[1], l.k_kept[2], 0]);
    b.fee_ppm = l.fee_ppm;
    b.fee_start_ppm = l.fee_start_ppm;
    b.sqrt_fee_a = l.sqrt_fee_a;
    b.sqrt_fee_b = l.sqrt_fee_b;
    b.graduated = l.graduated != 0;
    b.own_fees = l.own_fees != 0;
    b.n_ranges = l.n_ranges;
    for i in 0..RANGES_MAX {
        b.ranges[i] = Range {
            sqrt_a: l.rng_sqrt_a[i],
            sqrt_b: l.rng_sqrt_b[i],
            tokens: l.rng_tokens[i],
            ask_left: l.rng_ask_left[i],
            back: l.rng_back[i],
            place: l.rng_place[i] as u128,
            theta_bps: l.rng_theta_bps[i],
            psi_bps: l.rng_psi_bps[i],
            kind: l.rng_kind[i],
            class: l.rng_class[i],
            ms_cap_ppm: l.rng_ms_cap_ppm[i],
        };
    }
    b
}


pub fn split_row(l: &LaunchV2) -> SplitRow {
    let mut r = SplitRow::new(l.phi_bps, l.ck_bps, l.ms_class);
    r.wc_bps = l.wc_bps;

    r.platform_ms_bps = if l.flags & FLAG_PLATFORM_MS != 0 { l.platform_ms_bps } else { 0 };
    r.floor_ms_bps = if l.flags & FLAG_FLOOR_MS != 0 { l.floor_ms_bps } else { 0 };
    r
}


pub fn supply_of(l: &LaunchV2) -> Supply {
    Supply { live: l.supply, dead: l.dead_tokens }
}


#[inline(never)]
pub fn store_book(l: &mut LaunchV2, b: &Book) -> Result<()> {
    l.sqrt_p = b.sqrt_p;
    l.sqrt_f = b.sqrt_f;
    l.sqrt_l_max = b.sqrt_l_max;
    l.floor = to64(b.floor)?;
    l.floor_tokens = b.floor_tokens;
    l.n_bands = b.n_bands;
    l.n_c = b.n_c;
    l.band_edge = b.band_edge;
    for i in 0..BIDS_MAX {
        l.band_money[i] = to64(b.band_money[i])?;
        l.band_f[i] = to64(b.band_f[i])?;
        l.band_f_claim[i] = to64(b.band_f_claim[i])?;
    }
    l.band_tokens = b.band_tokens;
    l.ck_at_f = to64(b.ck_at_f)?;
    l.ck_floor_tokens = b.ck_floor_tokens;
    l.kpot = b.kpot as u8;
    l.k_at_f = to64(b.k_at_f)?;
    l.k_floor_tokens = b.k_floor_tokens;

    if b.k_kept >> 24 != 0 {
        return Err(error!(FloorError::Overflow));
    }
    l.k_kept.copy_from_slice(&b.k_kept.to_le_bytes()[..3]);
    l.fee_ppm = b.fee_ppm;
    l.fee_start_ppm = b.fee_start_ppm;
    l.sqrt_fee_a = b.sqrt_fee_a;
    l.sqrt_fee_b = b.sqrt_fee_b;
    l.graduated = b.graduated as u8;
    l.own_fees = b.own_fees as u8;
    l.n_ranges = b.n_ranges;
    for (i, r) in b.ranges.iter().enumerate() {
        l.rng_sqrt_a[i] = r.sqrt_a;
        l.rng_sqrt_b[i] = r.sqrt_b;
        l.rng_tokens[i] = r.tokens;
        l.rng_ask_left[i] = r.ask_left;
        l.rng_back[i] = r.back;
        l.rng_place[i] = to64(r.place)?;
        l.rng_theta_bps[i] = r.theta_bps;
        l.rng_psi_bps[i] = r.psi_bps;
        l.rng_kind[i] = r.kind;
        l.rng_class[i] = r.class;
        l.rng_ms_cap_ppm[i] = r.ms_cap_ppm;
    }


    if !b.graduated && b.ranges[0].kind == KIND_BONDING {
        l.window_raised = to64(b.floor.checked_add(b.ranges[0].place).ok_or(FloorError::Overflow)?)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn zeroed_launch() -> Box<LaunchV2> {

        unsafe { Box::<LaunchV2>::new_zeroed().assume_init() }
    }



    #[test]
    fn a_pre_upgrade_launch_loads_as_one_pot_and_a_new_one_stores_two() {
        let l = zeroed_launch();
        let b = load_book(&l);
        assert_eq!((b.kpot, b.k_at_f, b.k_floor_tokens), (false, 0, 0));
        let mut m = zeroed_launch();
        store_book(&mut m, &Book::empty(0, [0; 5])).unwrap();
        assert_eq!(m.kpot, crate::v2::state::KPOT, "Book::empty is a two-pot book");
    }

    #[test]
    fn a_zeroed_book_is_empty() {
        let mut empty = Book::empty(0, [0; 5]);
        assert!(empty.kpot, "kpot: a new book keeps two pots");
        empty.kpot = false;
        assert_eq!(*zeroed_book(), empty);
    }


    #[test]
    fn the_layout_copy_round_trips_field_by_field() {
        let mut l = zeroed_launch();
        let mut k = 1u128;
        let mut next = || {
            k = k.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            k
        };
        l.sqrt_p = next();
        l.sqrt_f = next();
        l.sqrt_l_max = next();
        l.floor = next() as u64;
        l.floor_tokens = next() as u64;
        l.n_bands = 3;
        l.n_c = 2;
        l.ck_at_f = next() as u64;
        l.ck_floor_tokens = next() as u64;
        l.k_at_f = next() as u64;
        l.k_floor_tokens = next() as u64;
        l.kpot = 1;
        l.k_kept = [0b10, 0, 0];
        for i in 0..=BIDS_MAX {
            l.band_edge[i] = next();
        }
        for i in 0..BIDS_MAX {
            l.band_money[i] = next() as u64;
            l.band_tokens[i] = next() as u64;
            l.band_f[i] = next() as u64;
            l.band_f_claim[i] = next() as u64;
        }
        l.fee_ppm = [1, 2, 3, 4, 5];
        l.fee_start_ppm = [6, 7, 8, 9, 10];
        l.sqrt_fee_a = next();
        l.sqrt_fee_b = next();
        l.graduated = 1;
        l.own_fees = 1;
        l.n_ranges = 48;
        for i in 0..RANGES_MAX {
            l.rng_sqrt_a[i] = next();
            l.rng_sqrt_b[i] = next();
            l.rng_tokens[i] = next() as u64;
            l.rng_ask_left[i] = next() as u64;
            l.rng_back[i] = next() as u64;
            l.rng_place[i] = next() as u64;
            l.rng_theta_bps[i] = next() as u16;
            l.rng_psi_bps[i] = next() as u16;
            l.rng_kind[i] = next() as u8;
            l.rng_class[i] = next() as u8;
            l.rng_ms_cap_ppm[i] = next() as u32;
        }
        let before: Vec<u8> = bytemuck::bytes_of(&*l).to_vec();
        let b = load_book(&l);
        assert_eq!(b.ranges[47].sqrt_b, l.rng_sqrt_b[47]);
        assert_eq!(b.ranges[47].ms_cap_ppm, l.rng_ms_cap_ppm[47]);
        assert_eq!((b.band_edge[11], b.band_money[10] as u64, b.band_tokens[4]), (l.band_edge[11], l.band_money[10], l.band_tokens[4]));
        assert!(b.graduated && b.own_fees, "`own_fees` is the book's");
        assert_eq!((b.kpot, b.k_at_f as u64, b.k_floor_tokens), (true, l.k_at_f, l.k_floor_tokens), "kpot: K's own parked money and tokens");
        assert_eq!(b.k_kept, 0b10, "cushion slot: K's kept parts, u24 LE");
        assert_eq!((b.fee_start_ppm, b.sqrt_fee_a, b.sqrt_fee_b), (l.fee_start_ppm, l.sqrt_fee_a, l.sqrt_fee_b));
        let mut m = zeroed_launch();
        store_book(&mut m, &b).unwrap();
        assert_eq!(*load_book(&m), *b, "load(store(b)) == b");
        store_book(&mut m, &b).unwrap();
        store_book(&mut l, &b).unwrap();
        let mut wide = b.clone();
        wide.floor = u64::MAX as u128 + 1;
        assert!(store_book(&mut m, &wide).is_err(), "a money value past u64 is refused, never truncated");
        let mut wide_k = b.clone();
        wide_k.k_at_f = u64::MAX as u128 + 1;
        assert!(store_book(&mut m, &wide_k).is_err(), "kpot: K's parked money past u64 is refused too");
        assert_eq!(bytemuck::bytes_of(&*l), &before[..], "store(load(l)) == l");

    }




    #[test]
    fn a_created_launch_keeps_the_rows_fee_curve() {
        use floor_math::v2::{create::create_book_from_bytes, preset, quote, rows};
        for (name, row) in [("moonshot", rows::moonshot()), ("hodl", rows::hodl()), ("wagmi", rows::wagmi())] {
            let r = preset::from_design(&row).unwrap();
            assert!(r.fee_b_rel > r.fee_a_rel && r.fee_a_rel > 0, "{name}: the row has a curve");
            let bytes = preset::row_to_bytes(&r);
            let p0 = quote::sqrt_p0(r.launch_cap_usd_cents, 100u128 << 64, 6).unwrap();
            let mut b = zeroed_book();
            create_book_from_bytes(&mut b, &bytes, p0).unwrap();
            let mut l = zeroed_launch();
            store_book(&mut l, &b).unwrap();
            assert_eq!((l.fee_ppm, l.fee_start_ppm), (r.fee_ppm, r.fee_start_ppm), "{name}");
            assert!(l.sqrt_fee_b > l.sqrt_fee_a && l.sqrt_fee_a == p0, "{name}: the curve starts at graduation (the open) and ends above it");
            let mut back = load_book(&l);
            assert_eq!(*back, *b, "{name}: load(store(created)) == created");
            assert!(!back.own_fees && l.own_fees == 0, "{name}: a preset launch");
            assert_eq!(back.fees_now(), floor_math::v2::fees::PREGRAD_PPM, "{name}: the open (before graduation) pays the flat legs");
            back.graduated = true;
            assert_eq!(back.fees_now(), r.fee_start_ppm, "{name}: from graduation, the start rates");
            back.sqrt_p = l.sqrt_fee_b;
            assert_eq!(back.fees_now(), r.fee_ppm, "{name}: from the far knot, the row's rates");
        }
    }


    #[test]
    fn the_window_raise_follows_bonding_until_graduation() {
        let mut l = zeroed_launch();
        let mut b = zeroed_book();
        b.n_ranges = 1;
        b.ranges[0].kind = KIND_BONDING;
        b.ranges[0].place = 1_000;
        b.floor = 7;
        store_book(&mut l, &b).unwrap();
        assert_eq!(l.window_raised, 1_007);
        b.ranges[0].place = 400;
        store_book(&mut l, &b).unwrap();
        assert_eq!(l.window_raised, 407);
        b.graduated = true;
        b.ranges[0].place = 0;
        store_book(&mut l, &b).unwrap();
        assert_eq!(l.window_raised, 407, "after graduation only `market_buy` writes it");
    }
}
