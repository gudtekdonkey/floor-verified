






use anchor_lang::prelude::*;

pub use floor_math::v2::preset::ROW_LEN;


pub const RANGES_MAX: usize = 48;
pub const BANDS_MAX: usize = 4;
pub const MEMBERS_MAX: usize = 10;

pub const BOOK_BANDS: usize = floor_math::v2::book::BIDS_MAX;


pub const MAX_WALK_STEPS: usize = 24;


pub const V2_VERSION: u8 = 2;

pub const KPOT: u8 = 1;


pub const RANGE_BONDING: u8 = 0;
pub const RANGE_CLIMB: u8 = 1;
pub const RANGE_SALE_BAND: u8 = 2;

pub const RANGE_UNUSED: u8 = 4;
pub const RANGE_TAIL: u8 = 5;

pub const MS_NONE: u8 = 0;
pub const MS_TEAM: u8 = 1;
pub const MS_HOLDER: u8 = 2;
pub const MS_PLATFORM: u8 = 3;
pub const MS_FLOOR: u8 = 4;


pub const DEAD_SEED: &[u8] = b"dead";


pub const CLAIM_HOLDER: u16 = 512;


pub const CLAIM_KNOWN_WIDE: u16 = {
    use crate::constants::*;
    (CLAIM_CREATOR | CLAIM_CREATOR_REF | CLAIM_TEAM_SLOT | CLAIM_TRADER_REF | CLAIM_TEAM_BUY) as u16 | CLAIM_SHARE_BOUGHT | CLAIM_HOLDER
};
const _: () = assert!(CLAIM_KNOWN_WIDE == 911 && CLAIM_KNOWN_WIDE & crate::constants::CLAIM_EXTRA as u16 == 0);

#[account(zero_copy)]
#[derive(Debug)]
pub struct PresetRowV2 {
    pub id: u8,
    pub bump: u8,
    pub enabled: u8,
    pub deleted: u8,

    pub checked: u8,

    pub genesis_row: u8,

    pub pad_version: [u8; 2],
    pub version: u32,
    pub row_hash: [u8; 32],

    pub row: [u8; ROW_LEN],

    pub pad_end: [u8; PRESET_ROW_PAD],
}
pub const PRESET_ROW_PAD: usize = (4 - (44 + ROW_LEN) % 4) % 4;
pub const PRESET_ROW_V2_SIZE: usize = 44 + ROW_LEN + PRESET_ROW_PAD;
const _: () = assert!(core::mem::size_of::<PresetRowV2>() == PRESET_ROW_V2_SIZE);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, id) == 0);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, bump) == 1);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, enabled) == 2);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, deleted) == 3);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, checked) == 4);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, genesis_row) == 5);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, pad_version) == 6);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, version) == 8);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, row_hash) == 12);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, row) == 44);
const _: () = assert!(core::mem::offset_of!(PresetRowV2, pad_end) == 44 + ROW_LEN);



#[account(zero_copy)]
#[derive(Debug)]
pub struct LaunchV2 {

    pub version: u8,
    pub bump: u8,

    pub status: u8,
    pub graduated: u8,
    pub decimals: u8,
    pub quote_decimals: u8,
    pub preset_id: u8,


    pub own_fees: u8,
    pub ms_class: u8,
    pub flags: u8,
    pub n_ranges: u8,
    pub n_bands: u8,

    pub n_c: u8,
    pub team_buy_rule: u8,
    pub listed: u8,

    pub pad_slot_rate: u8,
    pub slot_rate_bps: u16,

    pub pad_preset_version: [u8; 2],
    pub preset_version: u32,
    pub id: u64,
    pub created_at: i64,
    pub created_slot: u64,
    pub creator_unlock_at: i64,
    pub base_mint: Pubkey,
    pub quote_mint: Pubkey,
    pub creator: Pubkey,
    pub quote_token_program: Pubkey,
    pub token_vault: Pubkey,
    pub quote_vault: Pubkey,
    pub preset_hash: [u8; 32],
    pub phi_bps: u16,
    pub wc_bps: u16,
    pub psi_tail_bps: u16,
    pub team_buy_share_bps: u16,
    pub team_slot_max_bps: u16,
    pub platform_ms_bps: u16,
    pub floor_ms_bps: u16,

    pub ck_bps: u16,
    pub fee_ppm: [u32; 5],




    pub fee_start_ppm: [u32; 5],
    pub band_width_bps: [u16; 4],
    pub band_share_bps: [u16; 4],

    pub sqrt_p0: u128,

    pub sqrt_p: u128,

    pub sqrt_f: u128,

    pub sqrt_l_max: u128,
    pub sqrt_fee_a: u128,
    pub sqrt_fee_b: u128,
    pub quote_usd_cents_x64: u128,

    pub band_edge: [u128; BOOK_BANDS + 1],
    pub rng_sqrt_a: [u128; 48],
    pub rng_sqrt_b: [u128; 48],
    pub rng_tokens: [u64; 48],
    pub rng_ask_left: [u64; 48],
    pub rng_back: [u64; 48],
    pub rng_place: [u64; 48],


    pub rng_ms_cap_ppm: [u32; 48],
    pub rng_theta_bps: [u16; 48],
    pub rng_psi_bps: [u16; 48],
    pub rng_kind: [u8; 48],
    pub rng_class: [u8; 48],

    pub supply: u64,

    pub dead_tokens: u64,

    pub floor: u64,

    pub floor_tokens: u64,

    pub band_money: [u64; BOOK_BANDS],

    pub band_tokens: [u64; BOOK_BANDS],

    pub band_f: [u64; BOOK_BANDS],

    pub band_f_claim: [u64; BOOK_BANDS],

    pub ck_at_f: u64,

    pub ck_floor_tokens: u64,

    pub ms_booked: [u64; 4],

    pub ms_paid: [u64; 4],
    pub creator_owed: u64,
    pub platform_owed: u64,

    pub cut_owed: u64,

    pub holder_owed: u64,
    pub slot_owed_total: u64,
    pub slot_owed: [u64; 10],
    pub slot_weight_ppb: [u32; 10],
    pub creator_ref: [Pubkey; 3],
    pub creator_ref_owed: [u64; 3],
    pub team_buy_owed: [u64; 10],
    pub team_buy_claimed: [u64; 10],
    pub slot_bought_owed: [u64; 10],
    pub slot_bought_claimed: [u64; 10],
    pub team_share_buy_day: u64,
    pub window_raised: u64,
    pub raise: u64,
    pub volume_buy: u64,
    pub volume_sell: u64,
    pub trades: u64,
    pub graduated_slot: u64,
    pub creator_locked: u64,
    pub backing_credited: u64,
    pub incinerated: u64,

    pub last_ts: i64,


    pub k_at_f: u64,

    pub k_floor_tokens: u64,

    pub kpot: u8,


    pub k_kept: [u8; 3],




    pub creator_ref_og_until: [u32; 3],
}

pub const LAUNCH_V2_SIZE: usize = 6016;
const _: () = assert!(core::mem::size_of::<LaunchV2>() == LAUNCH_V2_SIZE);
const _: () = assert!(LAUNCH_V2_SIZE % 16 == 0);
const _: () = assert!(BOOK_BANDS == 24);
const _: () = assert!(core::mem::offset_of!(LaunchV2, version) == 0);
const _: () = assert!(core::mem::offset_of!(LaunchV2, bump) == 1);
const _: () = assert!(core::mem::offset_of!(LaunchV2, status) == 2);
const _: () = assert!(core::mem::offset_of!(LaunchV2, graduated) == 3);
const _: () = assert!(core::mem::offset_of!(LaunchV2, decimals) == 4);
const _: () = assert!(core::mem::offset_of!(LaunchV2, quote_decimals) == 5);
const _: () = assert!(core::mem::offset_of!(LaunchV2, preset_id) == 6);
const _: () = assert!(core::mem::offset_of!(LaunchV2, own_fees) == 7);
const _: () = assert!(core::mem::offset_of!(LaunchV2, ms_class) == 8);
const _: () = assert!(core::mem::offset_of!(LaunchV2, flags) == 9);
const _: () = assert!(core::mem::offset_of!(LaunchV2, n_ranges) == 10);
const _: () = assert!(core::mem::offset_of!(LaunchV2, n_bands) == 11);
const _: () = assert!(core::mem::offset_of!(LaunchV2, n_c) == 12);
const _: () = assert!(core::mem::offset_of!(LaunchV2, team_buy_rule) == 13);
const _: () = assert!(core::mem::offset_of!(LaunchV2, listed) == 14);
const _: () = assert!(core::mem::offset_of!(LaunchV2, pad_slot_rate) == 15);
const _: () = assert!(core::mem::offset_of!(LaunchV2, slot_rate_bps) == 16);
const _: () = assert!(core::mem::offset_of!(LaunchV2, pad_preset_version) == 18);
const _: () = assert!(core::mem::offset_of!(LaunchV2, preset_version) == 20);
const _: () = assert!(core::mem::offset_of!(LaunchV2, id) == 24);
const _: () = assert!(core::mem::offset_of!(LaunchV2, created_at) == 32);
const _: () = assert!(core::mem::offset_of!(LaunchV2, created_slot) == 40);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator_unlock_at) == 48);
const _: () = assert!(core::mem::offset_of!(LaunchV2, base_mint) == 56);
const _: () = assert!(core::mem::offset_of!(LaunchV2, quote_mint) == 88);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator) == 120);
const _: () = assert!(core::mem::offset_of!(LaunchV2, quote_token_program) == 152);
const _: () = assert!(core::mem::offset_of!(LaunchV2, token_vault) == 184);
const _: () = assert!(core::mem::offset_of!(LaunchV2, quote_vault) == 216);
const _: () = assert!(core::mem::offset_of!(LaunchV2, preset_hash) == 248);
const _: () = assert!(core::mem::offset_of!(LaunchV2, phi_bps) == 280);
const _: () = assert!(core::mem::offset_of!(LaunchV2, wc_bps) == 282);
const _: () = assert!(core::mem::offset_of!(LaunchV2, psi_tail_bps) == 284);
const _: () = assert!(core::mem::offset_of!(LaunchV2, team_buy_share_bps) == 286);
const _: () = assert!(core::mem::offset_of!(LaunchV2, team_slot_max_bps) == 288);
const _: () = assert!(core::mem::offset_of!(LaunchV2, platform_ms_bps) == 290);
const _: () = assert!(core::mem::offset_of!(LaunchV2, floor_ms_bps) == 292);
const _: () = assert!(core::mem::offset_of!(LaunchV2, ck_bps) == 294);
const _: () = assert!(core::mem::offset_of!(LaunchV2, fee_ppm) == 296);
const _: () = assert!(core::mem::offset_of!(LaunchV2, fee_start_ppm) == 316);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_width_bps) == 336);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_share_bps) == 344);
const _: () = assert!(core::mem::offset_of!(LaunchV2, sqrt_p0) == 352);
const _: () = assert!(core::mem::offset_of!(LaunchV2, sqrt_p) == 368);
const _: () = assert!(core::mem::offset_of!(LaunchV2, sqrt_f) == 384);
const _: () = assert!(core::mem::offset_of!(LaunchV2, sqrt_l_max) == 400);
const _: () = assert!(core::mem::offset_of!(LaunchV2, sqrt_fee_a) == 416);
const _: () = assert!(core::mem::offset_of!(LaunchV2, sqrt_fee_b) == 432);
const _: () = assert!(core::mem::offset_of!(LaunchV2, quote_usd_cents_x64) == 448);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_edge) == 464);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_sqrt_a) == 864);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_sqrt_b) == 1632);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_tokens) == 2400);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_ask_left) == 2784);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_back) == 3168);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_place) == 3552);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_ms_cap_ppm) == 3936);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_theta_bps) == 4128);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_psi_bps) == 4224);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_kind) == 4320);
const _: () = assert!(core::mem::offset_of!(LaunchV2, rng_class) == 4368);
const _: () = assert!(core::mem::offset_of!(LaunchV2, supply) == 4416);
const _: () = assert!(core::mem::offset_of!(LaunchV2, dead_tokens) == 4424);
const _: () = assert!(core::mem::offset_of!(LaunchV2, floor) == 4432);
const _: () = assert!(core::mem::offset_of!(LaunchV2, floor_tokens) == 4440);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_money) == 4448);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_tokens) == 4640);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_f) == 4832);
const _: () = assert!(core::mem::offset_of!(LaunchV2, band_f_claim) == 5024);
const _: () = assert!(core::mem::offset_of!(LaunchV2, ck_at_f) == 5216);
const _: () = assert!(core::mem::offset_of!(LaunchV2, ck_floor_tokens) == 5224);
const _: () = assert!(core::mem::offset_of!(LaunchV2, ms_booked) == 5232);
const _: () = assert!(core::mem::offset_of!(LaunchV2, ms_paid) == 5264);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator_owed) == 5296);
const _: () = assert!(core::mem::offset_of!(LaunchV2, platform_owed) == 5304);
const _: () = assert!(core::mem::offset_of!(LaunchV2, cut_owed) == 5312);
const _: () = assert!(core::mem::offset_of!(LaunchV2, holder_owed) == 5320);
const _: () = assert!(core::mem::offset_of!(LaunchV2, slot_owed_total) == 5328);
const _: () = assert!(core::mem::offset_of!(LaunchV2, slot_owed) == 5336);
const _: () = assert!(core::mem::offset_of!(LaunchV2, slot_weight_ppb) == 5416);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator_ref) == 5456);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator_ref_owed) == 5552);
const _: () = assert!(core::mem::offset_of!(LaunchV2, team_buy_owed) == 5576);
const _: () = assert!(core::mem::offset_of!(LaunchV2, team_buy_claimed) == 5656);
const _: () = assert!(core::mem::offset_of!(LaunchV2, slot_bought_owed) == 5736);
const _: () = assert!(core::mem::offset_of!(LaunchV2, slot_bought_claimed) == 5816);
const _: () = assert!(core::mem::offset_of!(LaunchV2, team_share_buy_day) == 5896);
const _: () = assert!(core::mem::offset_of!(LaunchV2, window_raised) == 5904);
const _: () = assert!(core::mem::offset_of!(LaunchV2, raise) == 5912);
const _: () = assert!(core::mem::offset_of!(LaunchV2, volume_buy) == 5920);
const _: () = assert!(core::mem::offset_of!(LaunchV2, volume_sell) == 5928);
const _: () = assert!(core::mem::offset_of!(LaunchV2, trades) == 5936);
const _: () = assert!(core::mem::offset_of!(LaunchV2, graduated_slot) == 5944);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator_locked) == 5952);
const _: () = assert!(core::mem::offset_of!(LaunchV2, backing_credited) == 5960);
const _: () = assert!(core::mem::offset_of!(LaunchV2, incinerated) == 5968);
const _: () = assert!(core::mem::offset_of!(LaunchV2, last_ts) == 5976);
const _: () = assert!(core::mem::offset_of!(LaunchV2, k_at_f) == 5984);
const _: () = assert!(core::mem::offset_of!(LaunchV2, k_floor_tokens) == 5992);
const _: () = assert!(core::mem::offset_of!(LaunchV2, kpot) == 6000);
const _: () = assert!(core::mem::offset_of!(LaunchV2, k_kept) == 6001);
const _: () = assert!(core::mem::offset_of!(LaunchV2, creator_ref_og_until) == 6004);

#[account(zero_copy)]
#[derive(Debug)]
pub struct DeadMark {
    pub version: u8,
    pub bump: u8,

    pub pad: [u8; 6],

    pub counted: u64,
}
pub const DEAD_MARK_SIZE: usize = 16;
const _: () = assert!(core::mem::size_of::<DeadMark>() == DEAD_MARK_SIZE);
const _: () = assert!(core::mem::offset_of!(DeadMark, version) == 0);
const _: () = assert!(core::mem::offset_of!(DeadMark, bump) == 1);
const _: () = assert!(core::mem::offset_of!(DeadMark, pad) == 2);
const _: () = assert!(core::mem::offset_of!(DeadMark, counted) == 8);





#[account(zero_copy)]
#[derive(Debug)]
pub struct DealEscrow {
    pub version: u8,
    pub bump: u8,

    pub n: u8,

    pub kind: u8,

    pub released: u8,

    pub refunded: u8,

    pub decimals: u8,

    pub pad_fee_bps: u8,

    pub fee_bps: u16,

    pub cancel: u8,

    pub pad_expiry: [u8; 5],
    pub expiry: i64,
    pub opened_at: i64,
    pub launch: Pubkey,
    pub launcher: Pubkey,
    pub kol: Pubkey,
    pub asset_mint: Pubkey,
    pub asset_token_program: Pubkey,
    pub vault: Pubkey,
    pub ref32: [u8; 32],

    pub targets: [u128; 8],

    pub amounts: [u64; 8],

    pub armed_at: [i64; 8],

    pub armed_slot: [u64; 8],


    pub agency: Pubkey,

    pub vol_at_lock: u128,

    pub proof_ends: [i64; 8],

    pub proof_hash: [[u8; 32]; 8],

    pub kinds: [u8; 8],

    pub proof: [u8; 8],

    pub agency_bps: u16,


    pub vol_src: u8,

    pub pad_size: [u8; 13],
}

pub const VOL_SRC_REF_VOLUME: u8 = 0;

pub const VOL_SRC_BOOK: u8 = 1;
pub const DEAL_ESCROW_SIZE: usize = 976;

pub const DEAL_ESCROW_V3_VERSION: u8 = 3;
pub const DEAL_ESCROW_SEED: &[u8] = b"deal_escrow";
const _: () = assert!(core::mem::size_of::<DealEscrow>() == DEAL_ESCROW_SIZE);
const _: () = assert!(core::mem::offset_of!(DealEscrow, fee_bps) == 8);
const _: () = assert!(core::mem::offset_of!(DealEscrow, cancel) == 10);
const _: () = assert!(core::mem::offset_of!(DealEscrow, expiry) == 16);
const _: () = assert!(core::mem::offset_of!(DealEscrow, opened_at) == 24);
const _: () = assert!(core::mem::offset_of!(DealEscrow, launch) == 32);
const _: () = assert!(core::mem::offset_of!(DealEscrow, launcher) == 64);
const _: () = assert!(core::mem::offset_of!(DealEscrow, kol) == 96);
const _: () = assert!(core::mem::offset_of!(DealEscrow, asset_mint) == 128);
const _: () = assert!(core::mem::offset_of!(DealEscrow, asset_token_program) == 160);
const _: () = assert!(core::mem::offset_of!(DealEscrow, vault) == 192);
const _: () = assert!(core::mem::offset_of!(DealEscrow, ref32) == 224);
const _: () = assert!(core::mem::offset_of!(DealEscrow, targets) == 256);
const _: () = assert!(core::mem::offset_of!(DealEscrow, amounts) == 384);
const _: () = assert!(core::mem::offset_of!(DealEscrow, armed_at) == 448);
const _: () = assert!(core::mem::offset_of!(DealEscrow, armed_slot) == 512);
const _: () = assert!(core::mem::offset_of!(DealEscrow, agency) == 576);
const _: () = assert!(core::mem::offset_of!(DealEscrow, vol_at_lock) == 608);
const _: () = assert!(core::mem::offset_of!(DealEscrow, proof_ends) == 624);
const _: () = assert!(core::mem::offset_of!(DealEscrow, proof_hash) == 688);
const _: () = assert!(core::mem::offset_of!(DealEscrow, kinds) == 944);
const _: () = assert!(core::mem::offset_of!(DealEscrow, proof) == 952);
const _: () = assert!(core::mem::offset_of!(DealEscrow, agency_bps) == 960);
const _: () = assert!(core::mem::offset_of!(DealEscrow, vol_src) == 962);
const _: () = assert!(core::mem::offset_of!(DealEscrow, pad_size) == 963);




#[account(zero_copy)]
#[derive(Debug)]
pub struct RefVolume {
    pub launch: Pubkey,
    pub referrer: Pubkey,
    pub volume: u128,
    pub bump: u8,

    pub pad_size: [u8; 15],
}
pub const REF_VOLUME_SIZE: usize = 96;
pub const REF_VOLUME_SEED: &[u8] = b"ref_volume";
const _: () = assert!(core::mem::size_of::<RefVolume>() == REF_VOLUME_SIZE);
const _: () = assert!(core::mem::offset_of!(RefVolume, launch) == 0);
const _: () = assert!(core::mem::offset_of!(RefVolume, referrer) == 32);
const _: () = assert!(core::mem::offset_of!(RefVolume, volume) == 64);
const _: () = assert!(core::mem::offset_of!(RefVolume, bump) == 80);
const _: () = assert!(core::mem::offset_of!(RefVolume, pad_size) == 81);


#[zero_copy]
#[derive(Debug)]
pub struct RefVolumeEntry {
    pub referrer: Pubkey,
    pub volume: u128,
}
pub const REF_VOLUME_ENTRY_SIZE: usize = 48;
const _: () = assert!(core::mem::size_of::<RefVolumeEntry>() == REF_VOLUME_ENTRY_SIZE);
const _: () = assert!(core::mem::offset_of!(RefVolumeEntry, referrer) == 0);
const _: () = assert!(core::mem::offset_of!(RefVolumeEntry, volume) == 32);






#[account(zero_copy)]
#[derive(Debug)]
pub struct RefVolumeBook {
    pub launch: Pubkey,

    pub len: u8,
    pub bump: u8,

    pub pad_entries: [u8; 14],
    pub entries: [RefVolumeEntry; 32],
}
pub const REF_VOLUME_BOOK_CAP: usize = 32;
pub const REF_VOLUME_BOOK_SIZE: usize = 1_584;
pub const REF_VOLUME_BOOK_SEED: &[u8] = b"ref_volume_book";
const _: () = assert!(core::mem::size_of::<RefVolumeBook>() == REF_VOLUME_BOOK_SIZE);
const _: () = assert!(core::mem::offset_of!(RefVolumeBook, launch) == 0);
const _: () = assert!(core::mem::offset_of!(RefVolumeBook, len) == 32);
const _: () = assert!(core::mem::offset_of!(RefVolumeBook, bump) == 33);
const _: () = assert!(core::mem::offset_of!(RefVolumeBook, pad_entries) == 34);
const _: () = assert!(core::mem::offset_of!(RefVolumeBook, entries) == 48);






#[account(zero_copy)]
#[derive(Debug)]
pub struct AgencyDeal {
    pub version: u8,
    pub bump: u8,

    pub n: u8,

    pub kind: u8,

    pub released: u8,

    pub end: u8,

    pub decimals: u8,

    pub status: u8,

    pub fee_bps: u16,

    pub agency_bps: u16,

    pub cancel: u8,

    pub n_kols: u8,

    pub required_mask: u16,

    pub vol_src_mask: u16,
    pub n_required: u8,

    pub pad_expiry: [u8; 5],
    pub expiry: i64,
    pub opened_at: i64,

    pub locked_at: i64,
    pub launch: Pubkey,
    pub launcher: Pubkey,

    pub agency: Pubkey,
    pub asset_mint: Pubkey,
    pub asset_token_program: Pubkey,
    pub vault: Pubkey,

    pub ref32: [u8; 32],

    pub required_hash: [u8; 32],

    pub targets: [u128; 8],

    pub vol_at_lock: u128,

    pub amounts: [u64; 8],
    pub armed_at: [i64; 8],
    pub armed_slot: [u64; 8],
    pub proof_ends: [i64; 8],

    pub kol_owed: [u64; 10],

    pub agency_owed: u64,
    pub proof_hash: [[u8; 32]; 8],
    pub kols: [Pubkey; 10],

    pub kol_bps: [u16; 10],

    pub kinds: [u8; 8],

    pub proof: [u8; 8],

    pub pad_size: [u8; 4],
}
pub const AGENCY_DEAL_SIZE: usize = 1_408;
pub const AGENCY_DEAL_VERSION: u8 = 1;
pub const AGENCY_DEAL_SEED: &[u8] = b"agency_deal";
const _: () = assert!(core::mem::size_of::<AgencyDeal>() == AGENCY_DEAL_SIZE);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, version) == 0);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, bump) == 1);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, n) == 2);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, kind) == 3);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, released) == 4);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, end) == 5);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, decimals) == 6);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, status) == 7);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, fee_bps) == 8);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, agency_bps) == 10);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, cancel) == 12);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, n_kols) == 13);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, required_mask) == 14);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, vol_src_mask) == 16);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, n_required) == 18);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, pad_expiry) == 19);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, expiry) == 24);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, opened_at) == 32);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, locked_at) == 40);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, launch) == 48);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, launcher) == 80);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, agency) == 112);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, asset_mint) == 144);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, asset_token_program) == 176);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, vault) == 208);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, ref32) == 240);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, required_hash) == 272);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, targets) == 304);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, vol_at_lock) == 432);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, amounts) == 448);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, armed_at) == 512);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, armed_slot) == 576);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, proof_ends) == 640);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, kol_owed) == 704);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, agency_owed) == 784);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, proof_hash) == 792);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, kols) == 1048);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, kol_bps) == 1368);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, kinds) == 1388);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, proof) == 1396);
const _: () = assert!(core::mem::offset_of!(AgencyDeal, pad_size) == 1404);
