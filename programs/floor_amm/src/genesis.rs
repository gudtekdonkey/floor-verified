


























use anchor_lang::prelude::*;

use crate::errors::FloorError;
use crate::state::*;




pub const OLD_GENESIS_SALE: Pubkey = pubkey!("8WBRdwvA6U6aVWQDARLy83A6bXMcLiDecL4MMMVccnUu");


pub const GENESIS_VAULT: Pubkey = pubkey!("FenEV467fM71yQGPXJneVb2XwA4DRx8gx7QFHJ82M9ve");

pub const WSOL_MINT: Pubkey = pubkey!("So11111111111111111111111111111111111111112");


pub const USDC_MINT: Pubkey = pubkey!("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");


pub const GENESIS_CONVERT_DISCOUNT_BPS: u16 = 100;
const _: () = assert!(GENESIS_CONVERT_DISCOUNT_BPS <= floor_math::v2::genesis::GENESIS_CONVERT_DISCOUNT_MAX_BPS);

pub const GENESIS_PRICE_MAX_AGE_SECS: i64 = 900;







pub const GENESIS_NO_END: i64 = i64::MAX;

pub const GENESIS_CAP_LAMPORTS: u64 = 2_000 * 1_000_000_000;

pub const GENESIS_REFUND_OPT_OUT: bool = true;

pub const GENESIS_CLAIM_LOCK_SECS: i64 = 0;


pub const GENESIS_MIGRATED_DISCOUNT_BPS: u16 = 7_500;




pub const GENESIS_SLOT_RATE_BPS: u16 = 800;

pub const GENESIS_DONATION_TO_DEPLOYER: bool = true;
const _: () = assert!(GENESIS_DONATION_TO_DEPLOYER && GENESIS_MIGRATED_DISCOUNT_BPS < 10_000 && GENESIS_CLAIM_LOCK_SECS == 0);





pub const GENESIS_LIST_FROM_OLD_SALE: bool = true;


pub const GENESIS_LISTED_WALLET_CAP_LAMPORTS: u64 = 5 * 1_000_000_000;


pub const GENESIS_LISTED_PHASE_CAP_LAMPORTS: u64 = 90 * 1_000_000_000;

pub const GENESIS_LISTED_GETS_DISCOUNT: bool = true;


pub const GENESIS_MAX_MIGRATED: u16 = 16;



pub const OLD_GENESIS_SALE_DISC: [u8; 8] = [242, 125, 116, 240, 190, 98, 40, 222];
pub const OLD_GENESIS_CONTRIBUTION_DISC: [u8; 8] = [105, 26, 184, 246, 188, 252, 3, 201];
pub const OLD_GENESIS_SALE_LEN: usize = 440;
pub const OLD_GENESIS_CONTRIBUTION_LEN: usize = 80;
pub const OLD_GENESIS_CONTRIBUTION_SEED: &[u8] = b"genesis_contrib";


pub const OLD_SALE_FF_ROOT_AT: usize = 8 + 376;
pub const OLD_SALE_RAISED_FF_AT: usize = 8 + 416;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OldSale {
    pub graduated: u8,
    pub authority: Pubkey,
    pub raised: u64,
    pub contributor_count: u64,
    pub refunded: u64,

    pub migrated: u8,

    pub ff_root: [u8; 32],
    pub raised_ff: u64,
}

fn rd64(d: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(d[o..o + 8].try_into().expect("8"))
}

impl OldSale {
    pub fn parse(d: &[u8]) -> Result<OldSale> {
        require!(d.len() >= OLD_GENESIS_SALE_LEN && d[..8] == OLD_GENESIS_SALE_DISC, FloorError::GenesisBadRecord);
        Ok(OldSale {
            graduated: d[8 + 2],
            authority: Pubkey::new_from_array(d[8 + 16..8 + 48].try_into().expect("32")),
            raised: rd64(d, 8 + 160),
            contributor_count: rd64(d, 8 + 168),
            refunded: rd64(d, 8 + 296),
            migrated: d[8 + 304],
            ff_root: d[OLD_SALE_FF_ROOT_AT..OLD_SALE_FF_ROOT_AT + 32].try_into().expect("32"),
            raised_ff: rd64(d, OLD_SALE_RAISED_FF_AT),
        })
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OldContribution {
    pub bump: u8,
    pub wallet: Pubkey,
    pub contributed: u64,
    pub claimed: u64,

    pub contributed_ff: u64,
    pub refunded: u64,
}

impl OldContribution {
    pub fn parse(d: &[u8]) -> Result<OldContribution> {
        require!(d.len() >= OLD_GENESIS_CONTRIBUTION_LEN && d[..8] == OLD_GENESIS_CONTRIBUTION_DISC, FloorError::GenesisBadRecord);
        Ok(OldContribution {
            bump: d[8],
            wallet: Pubkey::new_from_array(d[16..48].try_into().expect("32")),
            contributed: rd64(d, 48),
            claimed: rd64(d, 56),
            contributed_ff: rd64(d, 64),
            refunded: rd64(d, 72),
        })
    }


    pub fn credit(&self) -> u64 {
        self.contributed.saturating_sub(self.refunded)
    }


    pub fn listed_used(&self) -> u64 {
        if self.refunded > 0 {
            0
        } else {
            self.contributed_ff
        }
    }
}



impl GenesisRaise {


    pub fn opener(&self, authority: Pubkey) -> Pubkey {
        if self.creator == Pubkey::default() { authority } else { self.creator }
    }


    pub fn live_total(&self) -> Option<u64> {
        self.total_migrated.checked_sub(self.migrated_refunded)?.checked_add(self.phase3_total)?.checked_add(self.listed_total)
    }


    pub fn listed_reserve_left(&self) -> u64 {
        self.listed_reserve.saturating_sub(self.listed_total)
    }


    pub fn listed_room(&self) -> u64 {
        self.cap.saturating_sub(self.live_total().unwrap_or(u64::MAX))
    }


    pub fn room(&self) -> u64 {
        self.listed_room().saturating_sub(self.listed_reserve_left())
    }



    pub fn ended(&self, now: i64) -> bool {
        now >= self.ends_at
    }


    pub fn sol_left(&self) -> Option<u64> {
        self.live_total()?.checked_sub(self.sol_converted)
    }


    pub fn usdc_room(&self, caps: u64) -> u64 {
        caps.saturating_sub(self.usdc_converted)
    }


    pub fn weights(&self) -> Option<u64> {
        weight(self.total_migrated.checked_sub(self.migrated_refunded)?, self.phase3_total, self.listed_total)
    }


    pub fn tokens_for(&self, w: u64) -> Result<u64> {
        if self.weight_total == 0 {
            return Ok(0);
        }
        u64::try_from((self.tokens_out as u128) * (w as u128) / (self.weight_total as u128)).map_err(|_| error!(FloorError::Overflow))
    }
}




pub fn weight(migrated: u64, phase3: u64, listed: u64) -> Option<u64> {
    u64::try_from(floor_math::v2::genesis::genesis_weight_listed(migrated as u128, phase3 as u128, listed as u128, GENESIS_LISTED_GETS_DISCOUNT)?).ok()
}
const _: () = assert!(GENESIS_MIGRATED_DISCOUNT_BPS == floor_math::v2::genesis::GENESIS_MIGRATED_DISCOUNT_BPS);


pub fn listed_allowance(listed_old: u64, listed: u64) -> u64 {
    GENESIS_LISTED_WALLET_CAP_LAMPORTS.saturating_sub(listed_old.saturating_add(listed))
}

impl GenesisAllocation {

    pub fn migrated_live(&self) -> u64 {
        if self.flags & GENESIS_ALLOC_MIGRATED != 0 && self.flags & GENESIS_ALLOC_REFUNDED == 0 {
            self.migrated
        } else {
            0
        }
    }


    pub fn phase3(&self) -> u64 {
        self.contributed.saturating_sub(self.migrated_live()).saturating_sub(self.listed)
    }
}



#[event]
pub struct GenesisContributed {
    pub wallet: Pubkey,
    pub amount: u64,
    pub wallet_total: u64,
    pub live_total: u64,
}


#[event]
pub struct GenesisListedContributed {
    pub wallet: Pubkey,
    pub amount: u64,

    pub wallet_listed: u64,
    pub allowance_left: u64,
    pub live_total: u64,
}


#[event]
pub struct GenesisListRootSet {
    pub signer: Pubkey,
    pub old_root: [u8; 32],
    pub new_root: [u8; 32],
}

#[event]
pub struct GenesisMigratedRefunded {
    pub wallet: Pubkey,
    pub amount: u64,
    pub live_total: u64,
}

#[event]
pub struct GenesisOpened {
    pub launch: Pubkey,
    pub mint: Pubkey,

    pub raised: u64,
    pub tokens: u64,

    pub donation: u64,

    pub p0_x64: u128,
    pub weight_total: u64,
    pub slot_rate_bps: u16,


    pub quote_mint: Pubkey,

    pub floor_usdc_in: u64,
    pub refund: u64,

    pub usdc_excess: u64,
    pub sol_converted: u64,
    pub usdc_converted: u64,


    pub sol_unconverted: u64,
    pub usdc_refund: u64,
}

#[event]
pub struct GenesisClaimed {
    pub wallet: Pubkey,
    pub migrated_credit: u64,
    pub phase3_credit: u64,
    pub tokens: u64,


    pub refund: u64,

    pub listed_credit: u64,

    pub usdc_refund: u64,
}



#[event]
pub struct GenesisRefundOwed {
    pub wallet: Pubkey,
    pub amount: u64,

    pub usdc: u64,
}


#[event]
pub struct GenesisRefundPaid {
    pub wallet: Pubkey,
    pub to: Pubkey,
    pub amount: u64,

    pub usdc: u64,
    pub usdc_to: Pubkey,
}


#[event]
pub struct GenesisDustSwept {
    pub launch: Pubkey,

    pub amount: u64,

    pub usdc: u64,
}



#[event]
pub struct GenesisSolConverted {
    pub caller: Pubkey,
    pub lamports: u64,
    pub usdc: u64,
    pub sol_usd_cents_x64: u128,
    pub usdc_usd_cents_x64: u128,
    pub discount_bps: u16,
    pub sol_converted: u64,
    pub usdc_converted: u64,

    pub usdc_caps: u64,
}




pub fn convert_take(want: u64, room: u64, quote: impl Fn(u64) -> Result<u64>) -> Result<(u64, u64)> {
    if want == 0 {
        return Ok((0, 0));
    }
    let full = quote(want)?;
    if full <= room {
        return Ok((want, full));
    }
    let take = u64::try_from((want as u128) * (room as u128) / (full as u128)).map_err(|_| error!(FloorError::Overflow))?;
    if take == 0 {
        return Ok((0, 0));
    }
    let usdc = quote(take)?;
    require!(usdc <= room, FloorError::Overflow);
    Ok((take, usdc))
}



pub fn conversion_done(sol_left: u64, room: u64, quote: impl Fn(u64) -> Result<u64>) -> Result<bool> {
    Ok(sol_left == 0 || convert_take(1, room, quote)?.0 == 0)
}





#[event]
pub struct GenesisWagmiBought {
    pub floor_launch: Pubkey,
    pub usdc_in: u64,
    pub floor_out: u64,
}



#[event]
pub struct GenesisWagmiOpened {
    pub launch: Pubkey,
    pub mint: Pubkey,
    pub floor_in: u64,
    pub tokens: u64,
    pub floor_refund: u64,
    pub p0_x64: u128,


    pub quote_usd_cents_x64: u128,

    pub cap_tokens: u64,
    pub over_cap_floor: u64,
    pub over_cap_tokens: u64,
}


#[event]
pub struct GenesisWagmiClaimed {
    pub wallet: Pubkey,
    pub tokens: u64,
    pub floor_back: u64,
}



#[event]
pub struct GenesisWagmiDustSwept {
    pub launch: Pubkey,
    pub floor: u64,
}


#[event]
pub struct GenesisPublicStarted {
    pub signer: Pubkey,
    pub at: i64,
}



#[event]
pub struct GenesisEndSet {
    pub signer: Pubkey,
    pub old_ends_at: i64,
    pub new_ends_at: i64,
}





#[cfg(test)]
mod tests {
    use super::*;

    const USD_SOL: u128 = 18_500u128 << 64;

    #[test]
    fn the_vault_is_the_pda_the_old_program_pays() {
        let (pda, _) = Pubkey::find_program_address(&[crate::constants::GENESIS_VAULT_SEED], &crate::ID);
        assert_eq!(pda, GENESIS_VAULT);
        assert_eq!(Pubkey::find_program_address(&[b"genesis_sale"], &crate::constants::OLD_FLOOR_LAUNCH_PROGRAM).0, OLD_GENESIS_SALE);
    }



    #[test]
    fn the_named_creator_opens_genesis_and_holds_its_slot() {
        let (gov, named) = (Pubkey::new_unique(), Pubkey::new_unique());
        let mut g: GenesisRaise = bytemuck::Zeroable::zeroed();
        assert_eq!(g.opener(gov), gov);
        g.creator = named;
        assert_eq!(g.opener(gov), named);
        let open = include_str!("genesis_v2/ix.rs");
        let open = &open[open.find("pub struct OpenGenesisLaunchV2").unwrap()..];
        assert!(open.contains("authority.key() == genesis_raise.load()?.opener(config.load()?.authority)"), "the open's signer is not the opener");
        let src = include_str!("instructions/genesis.rs");
        let set = &src[src.find("pub struct SetGenesisCreator").unwrap()..src.find("pub fn set_genesis_creator").unwrap()];
        assert!(set.contains("authority.key() == config.load()?.authority"), "set_genesis_creator is not governance's");
    }





    #[test]
    fn phase_2_then_public_both_closed_by_governance() {
        let src = include_str!("instructions/genesis.rs");
        let c = &src[src.find("pub fn contribute_genesis(").unwrap()..src.find("// contribute_genesis_listed").unwrap()];
        let l = &src[src.find("pub fn contribute_genesis_listed(").unwrap()..src.find("// the conversion price").unwrap()];
        for (name, f) in [("public", c), ("listed", l)] {
            assert!(f.contains("g.accepted == 1 && g.opened == 0") && f.contains("now < g.ends_at"), "{name}: not stopped by the close");
            assert!(!f.contains("accepted_at"), "{name}: gated on a clock from accept");
        }
        assert!(c.contains("g.public_open == 1"), "the public lane is open in phase 2");
        assert!(!l.contains("public_open"), "the listed lane must run in phase 2 and the public phase");
        assert!(!c.contains("listed_total") && !c.contains("list_root"), "public reads the listed lane");
        assert!(!l.contains("phase3_total"), "listed reads the public lane");
        let acc = &src[src.find("pub fn accept_genesis_migration").unwrap()..src.find("// set_genesis_creator").unwrap()];
        assert!(acc.contains("g.ends_at = GENESIS_NO_END") && acc.contains("g.public_open = 0"), "accept must open phase 2 with no end");
        assert_eq!(src.matches("g.ends_at =").count(), 2, "only accept and set_genesis_end write ends_at");
        let sp = &src[src.find("pub struct StartGenesisPublic").unwrap()..src.find("// set_genesis_end").unwrap()];
        assert!(sp.contains("authority.key() == config.load()?.authority"), "start_genesis_public is not governance's");
        assert!(sp.contains("g.public_open == 0") && sp.contains("!g.ended(now)") && sp.contains("GenesisPublicStarted"));
        let se = &src[src.find("pub struct SetGenesisEnd").unwrap()..src.find("// set_genesis_list_root").unwrap()];
        assert!(se.contains("authority.key() == config.load()?.authority"), "set_genesis_end is not governance's");
        assert!(se.contains("g.accepted == 1 && g.opened == 0") && se.contains("!g.ended(now)"));
        assert!(se.contains("let ends_at = ends_at.max(now);"), "a past time must close now, never store a past ends_at");
        assert!(!se.contains("public_open"), "the close is allowed from phase 2");
        assert!(se.contains("GenesisEndSet"), "no event");
        let set = &src[src.find("pub struct SetGenesisListRoot").unwrap()..src.find("// contribute_genesis\n").unwrap()];
        assert!(set.contains("authority.key() == genesis_raise.load()?.opener(config.load()?.authority)"), "not the opener's");
        assert!(set.contains("g.accepted == 1 && g.opened == 0") && set.contains("now < g.ends_at"), "not refused after the end or the open");
        assert!(set.contains("list_root != [0u8; 32]"), "a zero root would unlist everyone");
        assert!(set.contains("GenesisListRootSet"), "no event");
        let mut r: GenesisRaise = bytemuck::Zeroable::zeroed();
        r.ends_at = GENESIS_NO_END;
        assert!(!r.ended(i64::MAX - 1), "no clock ends an unclosed raise");
    }

    #[test]
    fn the_12_weigh_four_to_one_and_the_shares_add_up() {
        let mut r: GenesisRaise = bytemuck::Zeroable::zeroed();
        r.total_migrated = 130_000_000_000;
        r.phase3_total = 270_000_000_000;
        r.weight_total = r.weights().unwrap();
        r.tokens_out = 10_000_000_000_000;
        assert_eq!(weight(1, 0, 0).unwrap(), 4 * weight(0, 1, 0).unwrap(), "F1: 75 % off");

        assert_eq!(r.tokens_for(weight(130_000_000_000, 0, 0).unwrap()).unwrap(), 10_000_000_000_000 * 520 / 790);
        let parts = [25u64, 25, 20, 20, 5, 5, 5, 5, 5, 5, 5, 5].map(|s| weight(s * 1_000_000_000, 0, 0).unwrap());
        let sum: u64 = parts.iter().map(|&w| r.tokens_for(w).unwrap()).sum::<u64>() + r.tokens_for(weight(0, 270_000_000_000, 0).unwrap()).unwrap();
        assert!(sum <= r.tokens_out && r.tokens_out - sum < 16);
    }

    #[test]
    fn the_room_is_under_the_total_cap() {
        let mut r: GenesisRaise = bytemuck::Zeroable::zeroed();
        r.cap = GENESIS_CAP_LAMPORTS;
        r.total_migrated = 130_000_000_000;
        r.ends_at = 100;
        assert_eq!(r.room(), 1_870_000_000_000);
        r.migrated_refunded = 30_000_000_000;
        assert_eq!(r.room(), 1_900_000_000_000);
        r.phase3_total = 1_900_000_000_000;
        assert_eq!(r.room(), 0);

        assert!(!r.ended(0) && !r.ended(99), "the cap is full but the M7 refund window still runs");
        assert!(r.ended(100));
    }



    #[test]
    fn the_listed_reserve_is_held_from_phase_3() {
        let mut r: GenesisRaise = bytemuck::Zeroable::zeroed();
        r.cap = GENESIS_CAP_LAMPORTS;
        r.total_migrated = 130_000_000_000;
        r.listed_reserve = GENESIS_LISTED_PHASE_CAP_LAMPORTS - 50_000_000_000;
        assert_eq!(r.listed_reserve, 40_000_000_000);
        assert_eq!((r.listed_room(), r.room()), (1_870_000_000_000, 1_830_000_000_000));

        r.phase3_total = r.room();
        assert_eq!((r.room(), r.listed_room()), (0, 40_000_000_000));

        r.listed_total = 5_000_000_000;
        assert_eq!((r.room(), r.listed_room(), r.listed_reserve_left()), (0, 35_000_000_000, 35_000_000_000));
        assert_eq!(r.live_total().unwrap(), 130_000_000_000 + 1_830_000_000_000 + 5_000_000_000);

        r.migrated_refunded = 20_000_000_000;
        assert_eq!(r.room(), 20_000_000_000);

        let mut z: GenesisRaise = bytemuck::Zeroable::zeroed();
        z.cap = GENESIS_CAP_LAMPORTS;
        assert_eq!(z.room(), z.listed_room());
    }


    #[test]
    fn a_listed_wallet_has_five_sol_over_both_raises_at_the_migrated_weight() {
        assert_eq!(listed_allowance(0, 0), 5_000_000_000);
        assert_eq!(listed_allowance(5_000_000_000, 0), 0, "a wallet that put its 5 SOL into the old phase 2");
        assert_eq!(listed_allowance(2_000_000_000, 1_000_000_000), 2_000_000_000);
        assert_eq!(listed_allowance(0, 9_000_000_000), 0);
        assert_eq!(weight(0, 0, 1).unwrap(), if GENESIS_LISTED_GETS_DISCOUNT { weight(1, 0, 0).unwrap() } else { weight(0, 1, 0).unwrap() });
        let mut r: GenesisRaise = bytemuck::Zeroable::zeroed();
        r.total_migrated = 130_000_000_000;
        r.phase3_total = 230_000_000_000;
        r.listed_total = 40_000_000_000;
        assert_eq!(r.weights().unwrap(), weight(130_000_000_000, 230_000_000_000, 40_000_000_000).unwrap());

        r.weight_total = r.weights().unwrap();
        r.tokens_out = 10_000_000_000_000;
        let migrated = [25u64, 25, 20, 20, 5, 5, 5, 5, 5, 5, 5, 5].map(|s| r.tokens_for(weight(s * 1_000_000_000, 0, 0).unwrap()).unwrap());
        let listed = [5u64; 8].map(|s| r.tokens_for(weight(0, 0, s * 1_000_000_000).unwrap()).unwrap());
        let sum = migrated.iter().sum::<u64>() + listed.iter().sum::<u64>() + r.tokens_for(weight(0, 230_000_000_000, 0).unwrap()).unwrap();
        assert!(sum <= r.tokens_out && r.tokens_out - sum < 32);
    }


    #[test]
    fn the_old_list_fields_parse() {
        let mut d = vec![0u8; OLD_GENESIS_SALE_LEN];
        d[..8].copy_from_slice(&OLD_GENESIS_SALE_DISC);
        d[OLD_SALE_FF_ROOT_AT..OLD_SALE_FF_ROOT_AT + 32].copy_from_slice(&[0x27; 32]);
        d[OLD_SALE_RAISED_FF_AT..OLD_SALE_RAISED_FF_AT + 8].copy_from_slice(&50_000_000_000u64.to_le_bytes());
        let s = OldSale::parse(&d).unwrap();
        assert_eq!((s.ff_root, s.raised_ff), ([0x27; 32], 50_000_000_000));
        let mut c = vec![0u8; OLD_GENESIS_CONTRIBUTION_LEN];
        c[..8].copy_from_slice(&OLD_GENESIS_CONTRIBUTION_DISC);
        c[48..56].copy_from_slice(&25_000_000_000u64.to_le_bytes());
        c[64..72].copy_from_slice(&5_000_000_000u64.to_le_bytes());
        let r = OldContribution::parse(&c).unwrap();
        assert_eq!((r.contributed_ff, r.listed_used()), (5_000_000_000, 5_000_000_000));
        c[72..80].copy_from_slice(&25_000_000_000u64.to_le_bytes());
        assert_eq!(OldContribution::parse(&c).unwrap().listed_used(), 0, "refunded: nothing used");
    }



    #[test]
    fn the_mainnet_snapshot_holds_the_list() {
        let j = include_str!("../fixtures/genesis-snapshot.json");
        let b64 = |s: &str| -> Vec<u8> {
            let val = |c: u8| -> u32 {
                match c {
                    b'A'..=b'Z' => (c - b'A') as u32,
                    b'a'..=b'z' => (c - b'a' + 26) as u32,
                    b'0'..=b'9' => (c - b'0' + 52) as u32,
                    b'+' => 62,
                    _ => 63,
                }
            };
            let b: Vec<u8> = s.bytes().filter(|&c| c != b'=').collect();
            let mut out = vec![];
            for ch in b.chunks(4) {
                let mut n = 0u32;
                for (i, &c) in ch.iter().enumerate() {
                    n |= val(c) << (18 - 6 * i);
                }
                out.push((n >> 16) as u8);
                if ch.len() > 2 {
                    out.push((n >> 8) as u8);
                }
                if ch.len() > 3 {
                    out.push(n as u8);
                }
            }
            out
        };
        let mut ff = 0u64;
        let mut sale = None;
        for part in j.split("\"data_b64\": \"").skip(1) {
            let d = b64(&part[..part.find('"').unwrap()]);
            if d.len() >= 8 && d[..8] == OLD_GENESIS_SALE_DISC {
                sale = Some(OldSale::parse(&d).unwrap());
            } else if d.len() >= 8 && d[..8] == OLD_GENESIS_CONTRIBUTION_DISC {
                ff += OldContribution::parse(&d).unwrap().listed_used();
            }
        }
        let s = sale.expect("the old sale");
        assert_eq!((s.raised_ff, ff), (50_000_000_000, 50_000_000_000));
        assert_ne!(s.ff_root, [0u8; 32]);
        assert_eq!(GENESIS_LISTED_PHASE_CAP_LAMPORTS - s.raised_ff, 40_000_000_000, "8 listed wallets × 5 SOL held");
    }

    const USDC_ONE: u128 = 100u128 << 64;

    fn q(lamports: u64) -> Result<u64> {
        Ok(floor_math::v2::genesis::genesis_convert_quote(lamports as u128, USD_SOL, 9, USDC_ONE, 6, GENESIS_CONVERT_DISCOUNT_BPS).unwrap() as u64)
    }





    #[test]
    fn the_conversion_stops_at_the_caps() {
        let sol = 1_000_000_000u64;
        assert_eq!(q(sol).unwrap(), 183_150_000, "$185 less 1 % = $183.15 a SOL");
        assert_eq!(convert_take(10 * sol, u64::MAX, q).unwrap(), (10 * sol, q(10 * sol).unwrap()));
        let room = 1_000 * 1_000_000;
        let (t, u) = convert_take(100 * sol, room, q).unwrap();
        assert!(u <= room && room - u <= 1 && t < 100 * sol, "trimmed to the room: {t} lamports for {u}");
        assert_eq!(convert_take(sol, 0, q).unwrap().0, 0);
        assert_eq!(convert_take(sol, 0, q).unwrap(), (0, 0));
        assert!(!conversion_done(sol, room, q).unwrap() && conversion_done(0, room, q).unwrap() && conversion_done(sol, 0, q).unwrap());


        let caps = 200_000 * 1_000_000 + 2_000 * 1_000_000u64;
        let mut rng = 0x5eed_u64;
        let (mut left, mut got) = (5_000 * sol, 0u64);
        let mut calls = 0;
        while !conversion_done(left, caps - got, q).unwrap() {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let want = (rng >> 20) % (300 * sol) + 1;
            let (t, u) = convert_take(want.min(left), caps - got, q).unwrap();
            assert!(t > 0 || want.min(left) == 0);
            left -= t;
            got += u;
            assert!(got <= caps);
            calls += 1;
        }
        assert!(caps - got < q(1).unwrap().max(1) && left > 3_700 * sol, "complete at the caps after {calls} calls: {got} of {caps}, {left} lamports left");
    }



    #[test]
    fn contributions_are_uncapped_and_the_open_waits_for_the_conversion() {
        let src = include_str!("instructions/genesis.rs");
        let c = &src[src.find("pub fn contribute_genesis(").unwrap()..src.find("// contribute_genesis_listed").unwrap()];
        assert!(!c.contains("room()") && !c.contains("GenesisCapFull"), "contribute_genesis is trimmed");
        let l = &src[src.find("pub fn contribute_genesis_listed(").unwrap()..src.find("// the conversion price").unwrap()];
        assert!(!l.contains("room()") && l.contains("amount.min(allowance)"), "contribute_genesis_listed is trimmed to a total");

        let v2 = include_str!("genesis_v2/ix.rs");
        let o = &v2[v2.find("pub fn open_genesis_launch").unwrap()..v2.find("// open_genesis_wagmi (v2)").unwrap()];
        assert!(o.contains("conversion_done(") && o.contains("FloorError::GenesisSolNotConverted"), "the open does not wait for the conversion");
    }



    #[test]
    fn the_two_refunds_add_up_by_contribution() {
        let wallets: Vec<(u64, u64)> = (1..60u64).map(|i| if i % 5 == 0 { (i * 1_234_567_891, 0) } else { (0, i * 987_654_321 + 13) }).collect();
        let raised: u64 = wallets.iter().map(|&(m, p)| m + p).sum();
        let (sol_unconverted, usdc_refund) = (raised / 3 + 7, 777_777u64);
        let wt: u64 = wallets.iter().map(|&(m, p)| weight(m, p, 0).unwrap()).sum();
        let out = 10_000_000_000_000u128;
        let (mut t, mut sq, mut uq) = (0u128, 0u128, 0u128);
        for &(m, p) in &wallets {
            let c = (m + p) as u128;
            let (a, b) = floor_math::v2::genesis::genesis_claim(c, weight(m, p, 0).unwrap() as u128, raised as u128, wt as u128, out, sol_unconverted as u128).unwrap();
            let (_, u) = floor_math::v2::genesis::fixed_raise_claim(c, raised as u128, 0, usdc_refund as u128).unwrap();
            assert!(b <= c, "never back more SOL than put in");
            t += a;
            sq += b;
            uq += u;
        }
        assert!(t <= out && sq <= sol_unconverted as u128 && uq <= usdc_refund as u128);
        assert!(sol_unconverted as u128 - sq < 60 && usdc_refund as u128 - uq < 60, "the dust is under a unit a claim");
    }

    #[test]
    fn an_allocation_splits_its_parts() {
        let mut a: GenesisAllocation = bytemuck::Zeroable::zeroed();
        a.flags = GENESIS_ALLOC_MIGRATED;
        a.migrated = 5;
        a.contributed = 12;
        assert_eq!((a.migrated_live(), a.phase3()), (5, 7));
        a.flags |= GENESIS_ALLOC_REFUNDED;
        a.contributed = 7;
        assert_eq!((a.migrated_live(), a.phase3()), (0, 7));
    }

    #[test]
    fn the_old_layouts_parse() {
        let mut d = vec![0u8; OLD_GENESIS_SALE_LEN];
        d[..8].copy_from_slice(&OLD_GENESIS_SALE_DISC);
        d[8 + 16..8 + 48].copy_from_slice(&[9u8; 32]);
        d[8 + 160..8 + 168].copy_from_slice(&130_000_000_000u64.to_le_bytes());
        d[8 + 168..8 + 176].copy_from_slice(&12u64.to_le_bytes());
        d[8 + 304] = 1;
        let s = OldSale::parse(&d).unwrap();
        assert_eq!((s.raised, s.contributor_count, s.refunded, s.migrated, s.graduated, s.authority), (130_000_000_000, 12, 0, 1, 0, Pubkey::new_from_array([9; 32])));
        d[0] ^= 1;
        assert!(OldSale::parse(&d).is_err());
        let mut c = vec![0u8; OLD_GENESIS_CONTRIBUTION_LEN];
        c[..8].copy_from_slice(&OLD_GENESIS_CONTRIBUTION_DISC);
        c[8] = 254;
        c[16..48].copy_from_slice(&[7u8; 32]);
        c[48..56].copy_from_slice(&5_000_000_000u64.to_le_bytes());
        let r = OldContribution::parse(&c).unwrap();
        assert_eq!((r.bump, r.wallet, r.credit()), (254, Pubkey::new_from_array([7; 32]), 5_000_000_000));
    }
}
