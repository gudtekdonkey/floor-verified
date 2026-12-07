











#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;

pub mod constants;
pub mod errors;
pub mod events;

pub mod genesis;
pub mod genesis_v2;
pub mod heap;
pub mod instructions;
pub mod market;
pub mod state;

pub mod v2;

pub mod whitelist;

use instructions::*;
use v2::instructions::*;
use genesis_v2::ix::*;
use genesis_v2::claim::*;

declare_id!("GUhcaRccPyjdXtXmRWWopvsERfTEweqSS1Sa1FsFLooR");

#[program]
pub mod floor_amm {
    use super::*;

    pub fn initialize_config(ctx: Context<InitializeConfig>, authority: Pubkey, timelock: Pubkey, referral_authority: Pubkey) -> Result<()> {
        instructions::config::initialize_config(ctx, authority, timelock, referral_authority)
    }

    pub fn transfer_authority(ctx: Context<Govern>, new: Pubkey) -> Result<()> {
        instructions::config::transfer_authority(ctx, new)
    }

    pub fn accept_authority(ctx: Context<ConfigSigner>) -> Result<()> {
        instructions::config::accept_authority(ctx)
    }

    pub fn set_timelock(ctx: Context<ConfigSigner>, timelock: Pubkey) -> Result<()> {
        instructions::config::set_timelock(ctx, timelock)
    }


    pub fn set_create_paused(ctx: Context<ConfigSigner>, paused: bool) -> Result<()> {
        instructions::config::set_create_paused(ctx, paused)
    }


    pub fn set_treasury(ctx: Context<ConfigSigner>, treasury: Pubkey) -> Result<()> {
        instructions::config::set_treasury(ctx, treasury)
    }


    pub fn set_native_create_fee(ctx: Context<Govern>, lamports: u64) -> Result<()> {
        instructions::config::set_native_create_fee(ctx, lamports)
    }


    pub fn set_metadata_base(ctx: Context<Govern>, base: String) -> Result<()> {
        instructions::config::set_metadata_base(ctx, base)
    }

    pub fn set_referral_authority(ctx: Context<Govern>, referral_authority: Pubkey) -> Result<()> {
        instructions::config::set_referral_authority(ctx, referral_authority)
    }


    pub fn set_holder_dest(ctx: Context<Govern>, holder_dest: Pubkey) -> Result<()> {
        instructions::config::set_holder_dest(ctx, holder_dest)
    }






    pub fn add_quote(ctx: Context<AddQuote>, create_fee: u64, usd_cents_x64: u128, admitted_caps: u32) -> Result<()> {
        instructions::quotes::add_quote(ctx, create_fee, usd_cents_x64, admitted_caps)
    }


    pub fn set_quote_caps(ctx: Context<EditQuote>, admitted_caps: u32) -> Result<()> {
        instructions::quotes::set_quote_caps(ctx, admitted_caps)
    }

    pub fn update_quote(ctx: Context<EditQuote>, enabled: bool, create_fee: u64, usd_cents_x64: u128) -> Result<()> {
        instructions::quotes::update_quote(ctx, enabled, create_fee, usd_cents_x64)
    }





    pub fn init_team_slot(ctx: Context<InitTeamSlot>, rate_bps: u16) -> Result<()> {
        instructions::team_slot::init_team_slot(ctx, rate_bps)
    }

    pub fn team_slot_add<'info>(ctx: Context<'info, TeamSlotPayment<'info>>, key: Pubkey, kind: u8, amount: u64, pay_now: bool) -> Result<()> {
        instructions::team_slot::team_slot_add(ctx, key, kind, amount, pay_now)
    }




    pub fn bind_handle<'info>(ctx: Context<'info, BindHandle<'info>>, index: u8, handle: [u8; 32], wallet: Pubkey) -> Result<()> {
        instructions::team_slot::bind_handle(ctx, index, handle, wallet)
    }


    pub fn open_trader_ref<'info>(ctx: Context<'info, OpenTraderRef<'info>>, trader: Pubkey, tiers: [Pubkey; 3]) -> Result<()> {
        instructions::referrals::open_trader_ref(ctx, trader, tiers)
    }

    pub fn open_ref_owed(ctx: Context<OpenRefOwed>, referrer: Pubkey) -> Result<()> {
        instructions::referrals::open_ref_owed(ctx, referrer)
    }


    pub fn roll_up_refs<'info>(ctx: Context<'info, RollUpRefs<'info>>, trader_refs: u8) -> Result<()> {
        instructions::referrals::roll_up_refs(ctx, trader_refs)
    }



    pub fn register_role(ctx: Context<RegisterRole>, wallet: Pubkey, page: u16, role: u8) -> Result<()> {
        instructions::registry::register_role(ctx, wallet, page, role)
    }

    pub fn set_claims_lut(ctx: Context<SetClaimsLut>, lookup_table: Pubkey) -> Result<()> {
        instructions::registry::set_claims_lut(ctx, lookup_table)
    }

    pub fn claim<'info>(ctx: Context<'info, Claim<'info>>, wallet: Pubkey, types: u8, launches: u8) -> Result<()> {
        instructions::claim::claim(ctx, wallet, types, launches)
    }



    pub fn accept_genesis_migration<'info>(ctx: Context<'info, AcceptGenesisMigration<'info>>, count: u16, expected_total: u64) -> Result<()> {
        instructions::genesis::accept_genesis_migration(ctx, count, expected_total)
    }

    pub fn contribute_genesis(ctx: Context<ContributeGenesis>, amount: u64) -> Result<()> {
        instructions::genesis::contribute_genesis(ctx, amount)
    }


    pub fn contribute_genesis_listed(ctx: Context<ContributeGenesisListed>, amount: u64, proof: Vec<[u8; 32]>) -> Result<()> {
        instructions::genesis::contribute_genesis_listed(ctx, amount, proof)
    }


    pub fn refund_genesis_migrated(ctx: Context<RefundGenesisMigrated>) -> Result<()> {
        instructions::genesis::refund_genesis_migrated(ctx)
    }



    pub fn set_genesis_creator(ctx: Context<SetGenesisCreator>, creator: Pubkey) -> Result<()> {
        instructions::genesis::set_genesis_creator(ctx, creator)
    }




    pub fn claim_genesis_refund(ctx: Context<ClaimGenesisRefund>, wallet: Pubkey) -> Result<()> {
        instructions::genesis::claim_genesis_refund(ctx, wallet)
    }


    pub fn sweep_genesis_dust(ctx: Context<SweepGenesisDust>) -> Result<()> {
        instructions::genesis::sweep_genesis_dust(ctx)
    }

    pub fn withdraw_platform<'info>(ctx: Context<'info, WithdrawPlatform<'info>>, amount: u64) -> Result<()> {
        instructions::platform::withdraw_platform(ctx, amount)
    }



    pub fn withdraw_platform_many<'info>(ctx: Context<'info, WithdrawPlatformMany<'info>>, launches: u8) -> Result<()> {
        instructions::platform::withdraw_platform_many(ctx, launches)
    }

    pub fn unlock_creator_buy<'info>(ctx: Context<'info, UnlockCreatorBuy<'info>>) -> Result<()> {
        instructions::platform::unlock_creator_buy(ctx)
    }



    pub fn set_price_updater(ctx: Context<Govern>, price_updater: Pubkey) -> Result<()> {
        instructions::config::set_price_updater(ctx, price_updater)
    }


    pub fn set_quote_price<'info>(ctx: Context<'info, SetQuotePrice<'info>>, usd_cents_x64: u128) -> Result<()> {
        instructions::quotes::set_quote_price(ctx, usd_cents_x64)
    }



    pub fn open_trader_link(ctx: Context<OpenTraderLink>, trader: Pubkey, tiers: [Pubkey; 3]) -> Result<()> {
        instructions::referrals::open_trader_link(ctx, trader, tiers)
    }



    pub fn withdraw_holder(ctx: Context<WithdrawPlatform>, amount: u64) -> Result<()> {
        instructions::platform::withdraw_holder(ctx, amount)
    }


    pub fn withdraw_holder_many<'info>(ctx: Context<'info, WithdrawPlatformMany<'info>>, launches: u8) -> Result<()> {
        instructions::platform::withdraw_holder_many(ctx, launches)
    }










    pub fn set_genesis_list_root(ctx: Context<SetGenesisListRoot>, list_root: [u8; 32]) -> Result<()> {
        instructions::genesis::set_genesis_list_root(ctx, list_root)
    }


    pub fn claim_wide<'info>(ctx: Context<'info, Claim<'info>>, wallet: Pubkey, types: u16, launches: u8) -> Result<()> {
        instructions::claim::claim_wide(ctx, wallet, types, launches)
    }



    pub fn set_genesis_wagmi_cap(ctx: Context<SetGenesisWagmiCap>, cap_tokens: u64) -> Result<()> {
        instructions::genesis_wagmi::set_genesis_wagmi_cap(ctx, cap_tokens)
    }


    pub fn clear_trader_ref<'info>(ctx: Context<'info, ClearTraderRef<'info>>) -> Result<()> {
        instructions::referrals::clear_trader_ref(ctx)
    }



    pub fn sync_dead<'info>(ctx: Context<'info, SyncDead<'info>>) -> Result<()> {
        v2::instructions::sync_dead::sync_dead(ctx)
    }


    pub fn open_holder_position<'info>(ctx: Context<'info, OpenHolderPosition<'info>>) -> Result<()> {
        v2::instructions::holder::open_holder_position(ctx)
    }



    pub fn close_holder_position<'info>(ctx: Context<'info, CloseHolderPosition<'info>>) -> Result<()> {
        v2::instructions::holder::close_holder_position(ctx)
    }




    pub fn add_preset(ctx: Context<AddPresetV2>, id: u8) -> Result<()> {
        v2::instructions::presets::add_preset_v2(ctx, id)
    }


    pub fn update_preset(ctx: Context<EditPresetV2>, id: u8) -> Result<()> {
        v2::instructions::presets::update_preset_v2(ctx, id)
    }


    pub fn set_preset_enabled(ctx: Context<EditPresetV2>, id: u8, enabled: bool) -> Result<()> {
        v2::instructions::presets::set_preset_enabled_v2(ctx, id, enabled)
    }


    pub fn delete_preset(ctx: Context<EditPresetV2>, id: u8) -> Result<()> {
        v2::instructions::presets::delete_preset_v2(ctx, id)
    }


    pub fn check_preset(ctx: Context<EditPresetV2>, id: u8) -> Result<()> {
        v2::instructions::presets::check_preset_v2(ctx, id)
    }


    pub fn add_genesis_preset(ctx: Context<AddPresetV2>, id: u8) -> Result<()> {
        v2::instructions::presets::add_genesis_preset_v2(ctx, id)
    }



    pub fn create_launch<'info>(ctx: Context<'info, CreateLaunchV2<'info>>, args: CreateArgs) -> Result<()> {
        v2::instructions::create::create_launch_v2(ctx, args)
    }



    pub fn buy<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, amount: u64, min_tokens_out: u64) -> Result<()> {
        v2::instructions::trade::buy_v2(ctx, amount, min_tokens_out)
    }


    pub fn buy_from_balance<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, keep: u64, min_tokens_out: u64) -> Result<()> {
        v2::instructions::trade::buy_from_balance_v2(ctx, keep, min_tokens_out)
    }


    pub fn sell<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, tokens: u64, min_quote_out: u64) -> Result<()> {
        v2::instructions::trade::sell_v2(ctx, tokens, min_quote_out)
    }


    pub fn sell_from_balance<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, keep: u64, min_quote_out: u64) -> Result<()> {
        v2::instructions::trade::sell_from_balance_v2(ctx, keep, min_quote_out)
    }


    pub fn team_share_buy<'info>(ctx: Context<'info, TeamShareBuyV2<'info>>, amount: u64, min_tokens_out: u64) -> Result<()> {
        v2::instructions::team_share::team_share_buy_v2(ctx, amount, min_tokens_out)
    }


    pub fn credit_backing<'info>(ctx: Context<'info, CreditBackingV2<'info>>, amount: u64) -> Result<()> {
        v2::instructions::backing::credit_backing_v2(ctx, amount)
    }



    pub fn write_preset_chunk(ctx: Context<WritePresetChunk>, id: u8, offset: u16, data: Vec<u8>) -> Result<()> {
        v2::instructions::presets::write_preset_chunk_v2(ctx, id, offset, data)
    }


    pub fn set_genesis_preset(ctx: Context<SetGenesisPresetV2>, preset_id: u8) -> Result<()> {
        genesis_v2::ix::set_genesis_preset(ctx, preset_id)
    }


    pub fn set_genesis_wagmi_preset(ctx: Context<SetGenesisPresetV2>, preset_id: u8) -> Result<()> {
        genesis_v2::ix::set_genesis_wagmi_preset(ctx, preset_id)
    }


    pub fn set_genesis_convert_band(ctx: Context<SetGenesisConvertBand>, sol_px_min: u128, sol_px_max: u128, usdc_px_min: u128, usdc_px_max: u128) -> Result<()> {
        genesis_v2::ix::set_genesis_convert_band(ctx, sol_px_min, sol_px_max, usdc_px_min, usdc_px_max)
    }


    pub fn convert_genesis_sol(ctx: Context<ConvertGenesisSolV2>, lamports: u64, max_usdc: u64) -> Result<()> {
        genesis_v2::ix::convert_genesis_sol(ctx, lamports, max_usdc)
    }


    pub fn open_genesis_launch<'info>(ctx: Context<'info, OpenGenesisLaunchV2<'info>>, args: GenesisOpenArgsV2) -> Result<()> {
        genesis_v2::ix::open_genesis_launch(ctx, args)
    }


    pub fn open_genesis_wagmi<'info>(ctx: Context<'info, OpenGenesisWagmiV2<'info>>, args: GenesisWagmiOpenArgsV2) -> Result<()> {
        genesis_v2::ix::open_genesis_wagmi(ctx, args)
    }


    pub fn claim_genesis(ctx: Context<ClaimGenesisV2>, wallet: Pubkey) -> Result<()> {
        genesis_v2::claim::claim_genesis(ctx, wallet)
    }


    pub fn claim_genesis_wagmi(ctx: Context<ClaimGenesisWagmiV2>, wallet: Pubkey) -> Result<()> {
        genesis_v2::claim::claim_genesis_wagmi(ctx, wallet)
    }


    pub fn sweep_genesis_wagmi_dust(ctx: Context<SweepGenesisWagmiDustV2>) -> Result<()> {
        genesis_v2::claim::sweep_genesis_wagmi_dust(ctx)
    }


    pub fn sync_burns<'info>(ctx: Context<'info, SyncBurnsV2<'info>>) -> Result<()> {
        v2::instructions::sync_burns::sync_burns_v2(ctx)
    }


    pub fn burn_tokens<'info>(ctx: Context<'info, BurnTokensV2<'info>>, place: u8, team_amount: u64, wallet_amount: u64) -> Result<()> {
        v2::instructions::burn::burn_tokens_v2(ctx, place, team_amount, wallet_amount)
    }




    pub fn team_slot_add_deal<'info>(ctx: Context<'info, TeamSlotAddDeal<'info>>, key: Pubkey, kind: u8, amount: u64, deal_fee_bps: u16) -> Result<()> {
        instructions::team_slot::team_slot_add_deal(ctx, key, kind, amount, deal_fee_bps)
    }


    pub fn credit_platform<'info>(ctx: Context<'info, CreditPlatformV2<'info>>, amount: u64, memo: [u8; 32]) -> Result<()> {
        v2::instructions::backing::credit_platform_v2(ctx, amount, memo)
    }


    pub fn set_deal_fee_cap(ctx: Context<Govern>, cap_bps: u16) -> Result<()> {
        instructions::config::set_deal_fee_cap(ctx, cap_bps)
    }



    #[allow(clippy::too_many_arguments)]
    pub fn deal_escrow_open<'info>(ctx: Context<'info, DealEscrowOpen<'info>>, kol: Pubkey, ref32: [u8; 32], kind: u8, targets: [u128; 8], amounts: [u64; 8], n: u8, expiry: i64) -> Result<()> {
        v2::instructions::deal_escrow::deal_escrow_open(ctx, kol, ref32, kind, targets, amounts, n, expiry)
    }


    pub fn deal_escrow_arm<'info>(ctx: Context<'info, DealEscrowArm<'info>>, step: u8) -> Result<()> {
        v2::instructions::deal_escrow::deal_escrow_arm(ctx, step)
    }


    pub fn deal_escrow_release<'info>(ctx: Context<'info, DealEscrowRelease<'info>>, step: u8) -> Result<()> {
        v2::instructions::deal_escrow::deal_escrow_release(ctx, step)
    }


    pub fn deal_escrow_refund<'info>(ctx: Context<'info, DealEscrowRefund<'info>>) -> Result<()> {
        v2::instructions::deal_escrow::deal_escrow_refund(ctx)
    }



    pub fn deal_escrow_cancel<'info>(ctx: Context<'info, DealEscrowCancel<'info>>) -> Result<()> {
        v2::instructions::deal_escrow::deal_escrow_cancel(ctx)
    }




    pub fn open_ref_volume<'info>(ctx: Context<'info, OpenRefVolume<'info>>, referrer: Pubkey) -> Result<()> {
        v2::instructions::deal_escrow_v3::open_ref_volume(ctx, referrer)
    }



    #[allow(clippy::too_many_arguments)]
    pub fn deal_escrow_open_v3<'info>(
        ctx: Context<'info, DealEscrowOpenV3<'info>>,
        kol: Pubkey,
        ref32: [u8; 32],
        kind: u8,
        targets: [u128; 8],
        amounts: [u64; 8],
        n: u8,
        expiry: i64,
        step_kinds: [u8; 8],
        proof_mask: u8,
        agency: Pubkey,
        agency_bps: u16,
    ) -> Result<()> {
        v2::instructions::deal_escrow_v3::deal_escrow_open_v3(ctx, kol, ref32, kind, targets, amounts, n, expiry, step_kinds, proof_mask, agency, agency_bps)
    }


    pub fn deal_escrow_arm_v3<'info>(ctx: Context<'info, DealEscrowArmV3<'info>>, step: u8) -> Result<()> {
        v2::instructions::deal_escrow_v3::deal_escrow_arm_v3(ctx, step)
    }




    pub fn deal_escrow_release_v3<'info>(ctx: Context<'info, DealEscrowReleaseV3<'info>>, step: u8) -> Result<()> {
        v2::instructions::deal_escrow_v3::deal_escrow_release_v3(ctx, step)
    }


    pub fn deal_escrow_submit_proof<'info>(ctx: Context<'info, DealEscrowSubmitProof<'info>>, step: u8, proof_hash: [u8; 32]) -> Result<()> {
        v2::instructions::deal_escrow_v3::deal_escrow_submit_proof(ctx, step, proof_hash)
    }


    pub fn deal_escrow_object<'info>(ctx: Context<'info, DealEscrowObject<'info>>, step: u8) -> Result<()> {
        v2::instructions::deal_escrow_v3::deal_escrow_object(ctx, step)
    }



    #[allow(clippy::too_many_arguments)]
    pub fn team_slot_add_deal_v3<'info>(ctx: Context<'info, TeamSlotAddDealV3<'info>>, key: Pubkey, kind: u8, amount: u64, deal_fee_bps: u16, agency: Pubkey, agency_bps: u16) -> Result<()> {
        instructions::team_slot::team_slot_add_deal_v3(ctx, key, kind, amount, deal_fee_bps, agency, agency_bps)
    }



    pub fn start_genesis_public(ctx: Context<StartGenesisPublic>) -> Result<()> {
        instructions::genesis::start_genesis_public(ctx)
    }



    pub fn set_genesis_end(ctx: Context<SetGenesisEnd>, ends_at: i64) -> Result<()> {
        instructions::genesis::set_genesis_end(ctx, ends_at)
    }




    pub fn set_og_user(ctx: Context<SetOgUser>, referrer: Pubkey) -> Result<()> {
        instructions::og::set_og_user(ctx, referrer)
    }


    pub fn revoke_og_user(ctx: Context<RevokeOgUser>, referrer: Pubkey) -> Result<()> {
        instructions::og::revoke_og_user(ctx, referrer)
    }


    pub fn sync_og<'info>(ctx: Context<'info, SyncOg<'info>>, referrer: Pubkey) -> Result<()> {
        instructions::og::sync_og(ctx, referrer)
    }



    pub fn office_open<'info>(ctx: Context<'info, OfficeOpen<'info>>, office_id: [u8; 32]) -> Result<()> {
        v2::instructions::office::office_open(ctx, office_id)
    }


    pub fn office_add_member<'info>(ctx: Context<'info, OfficeAdmin<'info>>, member: Pubkey) -> Result<()> {
        v2::instructions::office::office_add_member(ctx, member)
    }


    pub fn office_remove_member<'info>(ctx: Context<'info, OfficeLeaveAccounts<'info>>, member: Pubkey) -> Result<()> {
        v2::instructions::office::office_remove_member(ctx, member)
    }


    pub fn office_leave<'info>(ctx: Context<'info, OfficeLeaveAccounts<'info>>) -> Result<()> {
        v2::instructions::office::office_leave(ctx)
    }


    pub fn office_deposit<'info>(ctx: Context<'info, OfficeDepositAccounts<'info>>, amount: u64) -> Result<()> {
        v2::instructions::office::office_deposit(ctx, amount)
    }


    pub fn office_set_share<'info>(ctx: Context<'info, OfficeAdmin<'info>>, member: Pubkey, share_bps: u16) -> Result<()> {
        v2::instructions::office::office_set_share(ctx, member, share_bps)
    }


    pub fn office_buy<'info>(ctx: Context<'info, OfficeTrade<'info>>, gross: u64, min_tokens: u64) -> Result<()> {
        v2::instructions::office_trade::office_buy(ctx, gross, min_tokens)
    }


    pub fn office_sell<'info>(ctx: Context<'info, OfficeTrade<'info>>, buyer: Pubkey, tokens: u64, min_out: u64) -> Result<()> {
        v2::instructions::office_trade::office_sell(ctx, buyer, tokens, min_out)
    }


    pub fn office_propose_controller<'info>(ctx: Context<'info, OfficeAdmin<'info>>, member: Pubkey) -> Result<()> {
        v2::instructions::office::office_propose_controller(ctx, member)
    }


    pub fn office_accept_controller<'info>(ctx: Context<'info, OfficeAdmin<'info>>) -> Result<()> {
        v2::instructions::office::office_accept_controller(ctx)
    }


    pub fn office_propose_merge<'info>(ctx: Context<'info, OfficeAdmin<'info>>, other_office_id: [u8; 32], new_controller: Pubkey) -> Result<()> {
        v2::instructions::office_merge::office_propose_merge(ctx, other_office_id, new_controller)
    }


    pub fn office_accept_merge<'info>(ctx: Context<'info, OfficeAcceptMerge<'info>>, other_office_id: [u8; 32], new_controller: Pubkey) -> Result<()> {
        v2::instructions::office_merge::office_accept_merge(ctx, other_office_id, new_controller)
    }


    pub fn office_cancel_merge<'info>(ctx: Context<'info, OfficeAdmin<'info>>) -> Result<()> {
        v2::instructions::office_merge::office_cancel_merge(ctx)
    }



    pub fn office_merge_step<'info>(ctx: Context<'info, OfficeMergeStepAccounts<'info>>) -> Result<()> {
        v2::instructions::office_merge::office_merge_step(ctx)
    }



    #[allow(clippy::too_many_arguments)]
    pub fn agency_deal_open<'info>(
        ctx: Context<'info, AgencyDealOpen<'info>>,
        agency: Pubkey,
        ref32: [u8; 32],
        kind: u8,
        kinds: [u8; 8],
        targets: [u128; 8],
        amounts: [u64; 8],
        n: u8,
        proof_mask: u8,
        agency_bps: u16,
        required_hash: [u8; 32],
        n_required: u8,
        expiry: i64,
    ) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_open(ctx, agency, ref32, kind, kinds, targets, amounts, n, proof_mask, agency_bps, required_hash, n_required, expiry)
    }


    pub fn agency_deal_withdraw<'info>(ctx: Context<'info, AgencyDealBack<'info>>) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_withdraw(ctx)
    }


    pub fn agency_deal_set_roster<'info>(ctx: Context<'info, AgencyDealSetRoster<'info>>, kols: Vec<Pubkey>, kol_bps: Vec<u16>, required_mask: u16) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_set_roster(ctx, kols, kol_bps, required_mask)
    }


    pub fn agency_deal_arm<'info>(ctx: Context<'info, AgencyDealArm<'info>>, step: u8) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_arm(ctx, step)
    }


    pub fn agency_deal_release<'info>(ctx: Context<'info, AgencyDealRelease<'info>>, step: u8) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_release(ctx, step)
    }


    pub fn agency_deal_pay<'info>(ctx: Context<'info, AgencyDealPay<'info>>, places: u16) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_pay(ctx, places)
    }


    pub fn agency_deal_claim<'info>(ctx: Context<'info, AgencyDealClaim<'info>>, place: u8) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_claim(ctx, place)
    }


    pub fn agency_deal_refund<'info>(ctx: Context<'info, AgencyDealBack<'info>>) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_refund(ctx)
    }


    pub fn agency_deal_cancel<'info>(ctx: Context<'info, AgencyDealBack<'info>>) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_cancel(ctx)
    }


    pub fn agency_deal_submit_proof<'info>(ctx: Context<'info, AgencyDealParty<'info>>, step: u8, proof_hash: [u8; 32]) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_submit_proof(ctx, step, proof_hash)
    }


    pub fn agency_deal_object<'info>(ctx: Context<'info, AgencyDealParty<'info>>, step: u8) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_object(ctx, step)
    }


    pub fn agency_deal_close<'info>(ctx: Context<'info, AgencyDealClose<'info>>) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_close(ctx)
    }


    pub fn agency_deal_leave<'info>(ctx: Context<'info, AgencyDealParty<'info>>, place: u8) -> Result<()> {
        v2::instructions::agency_deal::agency_deal_leave(ctx, place)
    }




    pub fn relay_book(ctx: Context<RelayBook>) -> Result<()> {
        v2::instructions::relay_book_ix::relay_book(ctx)
    }



    pub fn office_propose_merge_into<'info>(ctx: Context<'info, OfficeAdmin<'info>>, other_office_id: [u8; 32], new_controller: Pubkey) -> Result<()> {
        v2::instructions::office_merge::office_propose_merge_into(ctx, other_office_id, new_controller)
    }


    pub fn office_merge_absent_b<'info>(ctx: Context<'info, OfficeMergeAbsentB<'info>>, other_office_id: [u8; 32]) -> Result<()> {
        v2::instructions::office_merge::office_merge_absent_b(ctx, other_office_id)
    }


    pub fn office_merge_absent_a<'info>(ctx: Context<'info, OfficeAcceptMerge<'info>>, other_office_id: [u8; 32]) -> Result<()> {
        v2::instructions::office_merge::office_merge_absent_a(ctx, other_office_id)
    }
}
