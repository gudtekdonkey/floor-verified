

use anchor_lang::prelude::*;

pub const CONFIG_SEED: &[u8] = b"config";
pub const PRESET_SEED: &[u8] = b"preset";
pub const QUOTE_SEED: &[u8] = b"quote";
pub const LAUNCH_SEED: &[u8] = b"launch";
pub const TEAM_SLOT_SEED: &[u8] = b"team_slot";

pub const MINT_SEED: &[u8] = b"mint";

pub const MAX_MEMBERS: usize = floor_math::v2::team::MAX_MEMBERS;
const _: () = assert!(MAX_MEMBERS == 10);
pub const TRADER_REF_SEED: &[u8] = b"trader_ref";

pub const TRADER_LINK_SEED: &[u8] = b"trader_link";

pub const REF_OWED_SEED: &[u8] = b"ref_owed";

pub const OG_USER_SEED: &[u8] = b"og_user";

pub const OG_COUNT_SEED: &[u8] = b"og_count";


pub const DECIMALS: u8 = 6;



pub const METADATA_PROGRAM_ID: Pubkey = pubkey!("metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s");
pub const MAX_NAME_LEN: usize = 32;
pub const MAX_SYMBOL_LEN: usize = 10;
pub const MAX_URI_LEN: usize = 200;

pub const MAX_METADATA_BASE_LEN: usize = 72;
pub const METADATA_URI_SUFFIX: &str = ".json";

pub const METADATA_BASE_SCHEMES: [&str; 3] = ["https://", "ipfs://", "ar://"];
const _: () = assert!(MAX_METADATA_BASE_LEN + 1 + 44 + METADATA_URI_SUFFIX.len() <= MAX_URI_LEN);


pub const MAX_QUOTE_DECIMALS: u8 = 30;


pub const CLAIM_CREATOR: u8 = 1;
pub const CLAIM_CREATOR_REF: u8 = 2;
pub const CLAIM_TEAM_SLOT: u8 = 4;
pub const CLAIM_TRADER_REF: u8 = 8;


pub const RESERVED_HOLDER_BIT: u8 = 16;

pub const CLAIM_EXTRA: u8 = 32;



pub const CLAIM_TEAM_BUY: u8 = 128;


pub const CLAIM_SHARE_BOUGHT: u16 = 256;

pub const RESERVED_PAYOUT_BIT: u8 = 64;

pub const RESERVED_EXTRA_BIT: u8 = CLAIM_EXTRA;
pub const CLAIM_KNOWN: u8 = CLAIM_CREATOR | CLAIM_CREATOR_REF | CLAIM_TEAM_SLOT | CLAIM_TRADER_REF | CLAIM_TEAM_BUY;
const _: () = assert!(CLAIM_KNOWN & (RESERVED_PAYOUT_BIT | RESERVED_HOLDER_BIT | RESERVED_EXTRA_BIT) == 0 && CLAIM_KNOWN == 143);

pub const CLAIM_KNOWN_WIDE: u16 = CLAIM_KNOWN as u16 | CLAIM_SHARE_BOUGHT;
const _: () = assert!(CLAIM_KNOWN_WIDE == 399);



pub const GENESIS_VAULT_SEED: &[u8] = b"genesis_migration_vault";
pub const GENESIS_RAISE_SEED: &[u8] = b"genesis_raise";
pub const GENESIS_ALLOC_SEED: &[u8] = b"genesis_alloc";


pub const OLD_FLOOR_LAUNCH_PROGRAM: Pubkey = pubkey!("8vfdPWfaA3b9GtJoFUwc36JKDaMfVCJ4oT9HrCrQ6Tdi");
