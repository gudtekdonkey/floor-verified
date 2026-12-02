


use anchor_lang::prelude::*;

use crate::constants::{MAX_MEMBERS, MAX_METADATA_BASE_LEN};

pub const VERSION: u8 = 1;


#[account(zero_copy)]
#[derive(Debug)]
pub struct Config {
    pub version: u8,
    pub bump: u8,

    pub create_paused: u8,

    pub next_preset_id: u8,


    pub deal_fee_cap_bps: u16,

    pub pad0: [u8; 2],

    pub authority: Pubkey,

    pub pending_authority: Pubkey,

    pub timelock: Pubkey,

    pub referral_authority: Pubkey,
    pub launch_count: u64,



    pub holder_dest: Pubkey,

    pub native_create_fee: u64,

    pub native_fees_owed: u64,



    pub metadata_base: [u8; MAX_METADATA_BASE_LEN],
    pub metadata_base_len: u8,

    pub pad_metadata_base_len: [u8; 7],



    pub treasury: Pubkey,


    pub price_updater: Pubkey,
}
pub const CONFIG_SIZE: usize = 336;
const _: () = assert!(core::mem::size_of::<Config>() == CONFIG_SIZE);
const _: () = assert!(core::mem::offset_of!(Config, authority) == 8);
const _: () = assert!(core::mem::offset_of!(Config, deal_fee_cap_bps) == 4);
const _: () = assert!(core::mem::offset_of!(Config, timelock) == 72);
const _: () = assert!(core::mem::offset_of!(Config, launch_count) == 136);
const _: () = assert!(core::mem::offset_of!(Config, holder_dest) == 144);
const _: () = assert!(core::mem::offset_of!(Config, native_create_fee) == 176);
const _: () = assert!(core::mem::offset_of!(Config, native_fees_owed) == 184);
const _: () = assert!(core::mem::offset_of!(Config, metadata_base) == 192);
const _: () = assert!(core::mem::offset_of!(Config, metadata_base_len) == 264);
const _: () = assert!(core::mem::offset_of!(Config, pad_metadata_base_len) == 265);
const _: () = assert!(core::mem::offset_of!(Config, treasury) == 272);
const _: () = assert!(core::mem::offset_of!(Config, price_updater) == 304);

impl Config {

    pub fn metadata_base(&self) -> &str {
        let n = (self.metadata_base_len as usize).min(MAX_METADATA_BASE_LEN);
        core::str::from_utf8(&self.metadata_base[..n]).unwrap_or("")
    }
}


#[account(zero_copy)]
#[derive(Debug)]
pub struct QuoteEntry {
    pub version: u8,
    pub bump: u8,
    pub enabled: u8,
    pub decimals: u8,

    pub pad0: [u8; 4],
    pub mint: Pubkey,

    pub token_program: Pubkey,

    pub create_fee: u64,

    pub usd_cents_x64: [u64; 2],
    pub launches: u64,
    pub updated_at: i64,



    pub admitted_caps: u32,

    pub pad1: u32,
    pub reserved: [u8; 56],
}
pub const QUOTE_ENTRY_SIZE: usize = 176;
const _: () = assert!(core::mem::size_of::<QuoteEntry>() == QUOTE_ENTRY_SIZE);
const _: () = assert!(core::mem::offset_of!(QuoteEntry, create_fee) == 72);
const _: () = assert!(core::mem::offset_of!(QuoteEntry, admitted_caps) == 112);

impl QuoteEntry {
    pub fn usd_cents_x64(&self) -> u128 {
        (self.usd_cents_x64[0] as u128) | ((self.usd_cents_x64[1] as u128) << 64)
    }
}

pub const STATUS_LIVE: u8 = 1;


pub const SLOT_ACTIVE: u8 = 1;

pub const SLOT_FREE: u8 = 2;


#[zero_copy]
#[derive(Default, Debug)]
pub struct SlotMember {
    pub key: [u8; 32],

    pub kind: u8,

    pub state: u8,

    pub pad: [u8; 6],
    pub paid: u64,
    pub requested: u64,
    pub earned: u64,
    pub withdrawn: u64,


    pub deal_fee_bps: u16,


    pub agency_bps: u16,
    pub reserved: [u8; 4],
}

pub const MEMBER_EMPTY: u8 = 0;
pub const MEMBER_REQUESTED: u8 = 1;
pub const MEMBER_IN: u8 = 2;
pub const KIND_WALLET: u8 = 0;
pub const KIND_PENDING: u8 = 1;


#[account(zero_copy)]
pub struct TeamSlot {
    pub version: u8,
    pub bump: u8,
    pub member_count: u8,
    pub flags: u8,
    pub rate_bps: u16,

    pub pad0: [u8; 2],

    pub price: u64,

    pub bought: u64,

    pub reserved_total: u64,
    pub opened_at: i64,
    pub launch: Pubkey,
    pub creator: Pubkey,
    pub members: [SlotMember; MAX_MEMBERS],
    pub reserved: [u8; 64],
}
pub const TEAM_SLOT_SIZE: usize = 968;
const _: () = assert!(core::mem::size_of::<SlotMember>() == 80);
const _: () = assert!(core::mem::offset_of!(SlotMember, deal_fee_bps) == 72);
const _: () = assert!(core::mem::offset_of!(SlotMember, agency_bps) == 74);
const _: () = assert!(core::mem::size_of::<TeamSlot>() == TEAM_SLOT_SIZE);
const _: () = assert!(core::mem::offset_of!(TeamSlot, members) == 104);

impl TeamSlot {
    pub fn paid(&self) -> [u64; MAX_MEMBERS] {
        let mut v = [0u64; MAX_MEMBERS];
        for (i, m) in self.members.iter().enumerate() {
            if m.state == MEMBER_IN {
                v[i] = m.paid;
            }
        }
        v
    }

    pub fn bought_ppm(&self) -> u32 {
        if self.flags & SLOT_FREE != 0 {
            return floor_math::v2::team::PPM as u32;
        }
        crate::market::bought_ppm(self.bought, self.price)
    }
}





#[account(zero_copy)]
#[derive(Debug)]
pub struct TraderRef {
    pub trader: Pubkey,
    pub quote_mint: Pubkey,
    pub tiers: [Pubkey; 3],

    pub owed: [u64; 3],

    pub rolled: [u64; 3],
    pub bump: u8,

    pub escrow_bump: u8,


    pub revoked: u8,

    pub pad0: [u8; 5],



    pub og_until: [u64; 3],
}
pub const TRADER_REF_SIZE: usize = 240;
const _: () = assert!(core::mem::offset_of!(TraderRef, bump) == 208);
const _: () = assert!(core::mem::offset_of!(TraderRef, escrow_bump) == 209);
const _: () = assert!(core::mem::offset_of!(TraderRef, revoked) == 210);
const _: () = assert!(core::mem::size_of::<TraderRef>() == TRADER_REF_SIZE);
const _: () = assert!(core::mem::offset_of!(TraderRef, owed) == 160);
const _: () = assert!(core::mem::offset_of!(TraderRef, og_until) == 216);




#[account(zero_copy)]
#[derive(Debug)]
pub struct TraderLink {
    pub wallet: Pubkey,
    pub tiers: [Pubkey; 3],
    pub bump: u8,


    pub og_until: [u8; 24],
}
pub const TRADER_LINK_SIZE: usize = 153;

impl TraderLink {

    pub fn og(&self) -> [u64; 3] {
        core::array::from_fn(|i| u64::from_le_bytes(self.og_until[8 * i..8 * i + 8].try_into().unwrap()))
    }

    pub fn set_og(&mut self, i: usize, until: u64) {
        self.og_until[8 * i..8 * i + 8].copy_from_slice(&until.to_le_bytes());
    }
}
const _: () = assert!(core::mem::size_of::<TraderLink>() == TRADER_LINK_SIZE);
const _: () = assert!(core::mem::offset_of!(TraderLink, tiers) == 32);
const _: () = assert!(core::mem::offset_of!(TraderLink, bump) == 128);
const _: () = assert!(core::mem::offset_of!(TraderLink, og_until) == 129);





#[account(zero_copy)]
#[derive(Debug)]
pub struct OgUser {
    pub referrer: Pubkey,

    pub from: i64,

    pub until: i64,
    pub bump: u8,

    pub revoked: u8,
    pub pad0: [u8; 6],
    pub reserved: [u8; 32],
}
pub const OG_USER_SIZE: usize = 88;
const _: () = assert!(core::mem::size_of::<OgUser>() == OG_USER_SIZE);
const _: () = assert!(core::mem::offset_of!(OgUser, from) == 32);
const _: () = assert!(core::mem::offset_of!(OgUser, until) == 40);
const _: () = assert!(core::mem::offset_of!(OgUser, bump) == 48);


#[account(zero_copy)]
#[derive(Debug)]
pub struct OgCount {
    pub count: u16,
    pub bump: u8,
    pub pad0: [u8; 5],

    pub total: u64,
    pub reserved: [u8; 16],
}
pub const OG_COUNT_SIZE: usize = 32;
const _: () = assert!(core::mem::size_of::<OgCount>() == OG_COUNT_SIZE);



#[account(zero_copy)]
#[derive(Debug)]
pub struct RefOwed {
    pub referrer: Pubkey,
    pub quote_mint: Pubkey,
    pub owed: u64,
    pub paid: u64,
    pub bump: u8,

    pub pad0: [u8; 7],
    pub reserved: [u8; 24],
}
pub const REF_OWED_SIZE: usize = 112;
const _: () = assert!(core::mem::size_of::<RefOwed>() == REF_OWED_SIZE);
const _: () = assert!(core::mem::offset_of!(RefOwed, owed) == 64);




#[account(zero_copy)]
#[derive(Debug)]
pub struct GenesisRaise {
    pub version: u8,
    pub bump: u8,

    pub accepted: u8,
    pub vault_bump: u8,

    pub count: u16,

    pub pad0: [u8; 2],

    pub old_sale: Pubkey,

    pub total_migrated: u64,

    pub donation: u64,
    pub accepted_at: i64,
    pub accepted_slot: u64,


    pub preset_id: u8,

    pub opened: u8,


    pub public_open: u8,

    pub pad1: [u8; 5],

    pub cap: u64,


    pub ends_at: i64,

    pub migrated_refunded: u64,

    pub phase3_total: u64,



    pub raised_final: u64,
    pub tokens_out: u64,
    pub tokens_claimed: u64,
    pub weight_total: u64,
    pub launch: Pubkey,
    pub base_mint: Pubkey,

    pub deployer: Pubkey,



    pub refund_total: u64,

    pub refund_claimed: u64,


    pub credit_claimed: u64,


    pub refund_owed: u64,


    pub refund_dust: u64,


    pub creator: Pubkey,



    pub list_root: [u8; 32],

    pub listed_reserve: u64,

    pub listed_total: u64,





    pub wagmi_preset_id: u8,

    pub wagmi_opened: u8,

    pub pad2: [u8; 6],

    pub usdc_converted: u64,


    pub sol_unconverted: u64,


    pub wagmi_usdc: u64,
    pub wagmi_floor_in: u64,

    pub wagmi_floor_refund: u64,
    pub wagmi_floor_refund_claimed: u64,

    pub wagmi_tokens_out: u64,
    pub wagmi_tokens_claimed: u64,
    pub wagmi_launch: Pubkey,
    pub wagmi_mint: Pubkey,

    pub sol_converted: u64,

    pub floor_usdc_in: u64,


    pub usdc_refund_total: u64,
    pub usdc_refund_claimed: u64,
    pub usdc_refund_owed: u64,

    pub usdc_excess: u64,


    pub wagmi_credit_claimed: u64,

    pub wagmi_floor_dust: u64,


    pub wagmi_cap_tokens: u64,

    pub wagmi_over_cap_floor: u64,
    pub wagmi_over_cap_out: u64,


    pub wagmi_buy_fees: [u64; 5],
}
pub const GENESIS_RAISE_SIZE: usize = 624;
const _: () = assert!(core::mem::size_of::<GenesisRaise>() == GENESIS_RAISE_SIZE);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, total_migrated) == 40);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, preset_id) == 72);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, public_open) == 74);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, cap) == 80);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, raised_final) == 112);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_buy_fees) == 584);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, launch) == 144);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, deployer) == 208);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, refund_total) == 240);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, refund_claimed) == 248);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, credit_claimed) == 256);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, refund_owed) == 264);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, refund_dust) == 272);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, creator) == 280);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, list_root) == 312);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, listed_reserve) == 344);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, listed_total) == 352);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_preset_id) == 360);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_opened) == 361);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, usdc_converted) == 368);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, sol_unconverted) == 376);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_usdc) == 384);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_floor_in) == 392);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_floor_refund) == 400);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_floor_refund_claimed) == 408);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_tokens_out) == 416);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_tokens_claimed) == 424);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_launch) == 432);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_mint) == 464);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, sol_converted) == 496);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, floor_usdc_in) == 504);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, usdc_refund_total) == 512);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, usdc_refund_claimed) == 520);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, usdc_refund_owed) == 528);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, usdc_excess) == 536);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_credit_claimed) == 544);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_floor_dust) == 552);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_cap_tokens) == 560);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_over_cap_floor) == 568);
const _: () = assert!(core::mem::offset_of!(GenesisRaise, wagmi_over_cap_out) == 576);


#[account(zero_copy)]
#[derive(Debug)]
pub struct GenesisAllocation {
    pub wallet: Pubkey,

    pub contributed: u64,

    pub claimed_tokens: u64,
    pub refunded: u64,
    pub bump: u8,

    pub flags: u8,

    pub pad0: [u8; 6],


    pub migrated: u64,


    pub raise_refund: u64,

    pub refund_owed: u64,


    pub listed_old: u64,

    pub listed: u64,

    pub wagmi_claimed: u64,


    pub usdc_refund: u64,
    pub usdc_owed: u64,
}
pub const GENESIS_ALLOC_MIGRATED: u8 = 1;

pub const GENESIS_ALLOC_REFUNDED: u8 = 2;
pub const GENESIS_ALLOC_CLAIMED: u8 = 4;

pub const GENESIS_ALLOC_WAGMI_CLAIMED: u8 = 8;
pub const GENESIS_ALLOCATION_SIZE: usize = 128;
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, migrated) == 64);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, raise_refund) == 72);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, refund_owed) == 80);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, listed_old) == 88);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, listed) == 96);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, wagmi_claimed) == 104);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, usdc_refund) == 112);
const _: () = assert!(core::mem::offset_of!(GenesisAllocation, usdc_owed) == 120);
const _: () = assert!(core::mem::size_of::<GenesisAllocation>() == GENESIS_ALLOCATION_SIZE);



#[account(zero_copy)]
pub struct SeatAgency {
    pub launch: Pubkey,

    pub agency: Pubkey,

    pub agency_bps: u16,
    pub index: u8,
    pub bump: u8,

    pub pad_size: [u8; 4],
}
pub const SEAT_AGENCY_SIZE: usize = 72;
pub const SEAT_AGENCY_SEED: &[u8] = b"seat_agency";
const _: () = assert!(core::mem::size_of::<SeatAgency>() == SEAT_AGENCY_SIZE);
const _: () = assert!(core::mem::offset_of!(SeatAgency, agency) == 32);
const _: () = assert!(core::mem::offset_of!(SeatAgency, agency_bps) == 64);
const _: () = assert!(core::mem::offset_of!(SeatAgency, index) == 66);
const _: () = assert!(core::mem::offset_of!(SeatAgency, bump) == 67);
