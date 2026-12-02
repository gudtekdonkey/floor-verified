
















use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::{invoke, invoke_signed};
use anchor_lang::system_program::{self, Transfer};
use anchor_lang::Discriminator;
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token::Token;
use anchor_spl::token_2022::spl_token_2022::extension::{transfer_hook, ExtensionType};
use anchor_spl::token_2022::spl_token_2022::state::Mint as MintState;
use anchor_spl::token_2022::{self, InitializeMint2, MintTo, SetAuthority, Token2022};
use anchor_spl::token_interface::Mint;
use floor_math::v2::book::{Book, Undo};
use solana_sha256_hasher::hashv;

use super::open;
use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, self_cpi, Graduated, TeamSlotOpened};
use crate::genesis::{conversion_done, convert_take, GenesisOpened, GenesisSolConverted, GenesisWagmiBought, GenesisWagmiOpened, GENESIS_CONVERT_DISCOUNT_BPS, GENESIS_PRICE_MAX_AGE_SECS, GENESIS_SLOT_RATE_BPS, GENESIS_VAULT, USDC_MINT, WSOL_MINT};
use crate::instructions::config::genesis_uri;
use crate::instructions::genesis::{create_owned, sol_quote};
use crate::instructions::util::{ata, fixed, token_amount, transfer};
use crate::market::total_supply;
use crate::state::*;
use crate::v2::book_io::{split_row, store_book, supply_of, zeroed_book};
use crate::v2::instructions::create::{LaunchCreatedV2, FLOOR_HOOK_ID};
use crate::v2::events::GenesisRaiseBought;
use crate::v2::instructions::trade::{add_holder_reward, emit_trade_events_as, holder_reward, market_buy, snapshot, Done, TRADE_KIND_GENESIS_OVERFLOW, TRADE_KIND_GENESIS_RAISE};
use crate::v2::events::TradeV2;
use crate::v2::state::*;


const HOOK_IX_INIT: [u8; 8] = *b"flr_init";



#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct GenesisOpenArgsV2 {
    pub name: String,
    pub symbol: String,
    pub uri: String,
    pub member: Pubkey,
}


#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct GenesisWagmiOpenArgsV2 {
    pub name: String,
    pub symbol: String,
    pub uri: String,
    pub member: Pubkey,
}






pub(crate) struct Pinned {
    pub id: u8,
    pub version: u32,
    pub hash: [u8; 32],
    pub row: Box<[u8; ROW_LEN]>,
}



pub(crate) fn pinned_v2(ai: &AccountInfo, id: u8) -> Result<Pinned> {
    require!(id != 0, FloorError::BadArgument);
    require_keys_eq!(*ai.owner, crate::ID, FloorError::BadAccount);
    let d = ai.try_borrow_data()?;
    require!(d.len() >= 8 + PRESET_ROW_V2_SIZE && d[..8] == *PresetRowV2::DISCRIMINATOR, FloorError::BadAccount);
    let p: &PresetRowV2 = bytemuck::from_bytes(&d[8..8 + PRESET_ROW_V2_SIZE]);
    let pda = Pubkey::create_program_address(&[PRESET_SEED, &[id], &[p.bump]], &crate::ID).map_err(|_| error!(FloorError::BadAccount))?;
    require_keys_eq!(pda, ai.key(), FloorError::BadAccount);
    require!(p.id == id, FloorError::BadArgument);
    require!(p.deleted == 0, FloorError::PresetDeleted);
    require!(p.checked == 1, FloorError::PresetUnchecked);
    require!(p.genesis_row == 1, FloorError::PresetInvalid);
    let hash = hashv(&[&p.row]).to_bytes();
    require!(hash == p.row_hash, FloorError::BadAccount);
    Ok(Pinned { id, version: p.version, hash, row: Box::new(p.row) })
}


#[inline(never)]
fn book_of(row: &[u8; floor_math::v2::preset::ROW_LEN], quote_decimals: u8, usd_x64: u128) -> Result<Box<Book>> {
    let mut b = zeroed_book();
    open::create_into(row, quote_decimals, usd_x64, &mut b).map_err(|_| error!(FloorError::GenesisBadPreset))?;
    Ok(b)
}

fn to64(v: u128) -> Result<u64> {
    u64::try_from(v).map_err(|_| error!(FloorError::Overflow))
}






#[event_cpi]
#[derive(Accounts)]
pub struct SetGenesisPresetV2<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    pub preset: UncheckedAccount<'info>,
}


pub fn set_genesis_preset(ctx: Context<SetGenesisPresetV2>, preset_id: u8) -> Result<()> {
    pinned_v2(&ctx.accounts.preset.to_account_info(), preset_id)?;
    let mut g = ctx.accounts.genesis_raise.load_mut()?;
    require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
    g.preset_id = preset_id;
    Ok(())
}




pub fn set_genesis_wagmi_preset(ctx: Context<SetGenesisPresetV2>, preset_id: u8) -> Result<()> {
    if preset_id != 0 {
        pinned_v2(&ctx.accounts.preset.to_account_info(), preset_id)?;
    }
    let mut g = ctx.accounts.genesis_raise.load_mut()?;
    require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWagmiWrongState);
    g.wagmi_preset_id = preset_id;
    Ok(())
}






pub const GENESIS_CONVERT_BAND_SEED: &[u8] = b"genesis_convert_band";




#[account]
#[derive(InitSpace)]
pub struct GenesisConvertBand {
    pub bump: u8,
    pub sol_px_min: u128,
    pub sol_px_max: u128,
    pub usdc_px_min: u128,
    pub usdc_px_max: u128,

    pub updated_at: i64,
}

impl GenesisConvertBand {
    pub fn holds(&self, sol_px: u128, usdc_px: u128) -> bool {
        self.sol_px_min > 0 && self.usdc_px_min > 0 && (self.sol_px_min..=self.sol_px_max).contains(&sol_px) && (self.usdc_px_min..=self.usdc_px_max).contains(&usdc_px)
    }
}

#[derive(Accounts)]
pub struct SetGenesisConvertBand<'info> {
    #[account(mut, constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, seeds = [GENESIS_CONVERT_BAND_SEED], bump)]
    pub convert_band: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}



pub fn set_genesis_convert_band(ctx: Context<SetGenesisConvertBand>, sol_px_min: u128, sol_px_max: u128, usdc_px_min: u128, usdc_px_max: u128) -> Result<()> {
    {
        let g = ctx.accounts.genesis_raise.load()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
    }
    require!(sol_px_min > 0 && sol_px_min <= sol_px_max && usdc_px_min > 0 && usdc_px_min <= usdc_px_max, FloorError::BadArgument);
    let bump = ctx.bumps.convert_band;
    let ai = ctx.accounts.convert_band.to_account_info();
    if *ai.owner == system_program::ID {
        create_band(&ctx.accounts.authority.to_account_info(), &ai, &ctx.accounts.system_program.to_account_info(), bump)?;
    }
    require_keys_eq!(*ai.owner, crate::ID, FloorError::BadAccount);
    let band = GenesisConvertBand { bump, sol_px_min, sol_px_max, usdc_px_min, usdc_px_max, updated_at: Clock::get()?.unix_timestamp };
    let mut d = ai.try_borrow_mut_data()?;
    band.try_serialize(&mut &mut d[..])
}


fn create_band<'info>(payer: &AccountInfo<'info>, band: &AccountInfo<'info>, system: &AccountInfo<'info>, bump: u8) -> Result<()> {
    let space = 8 + GenesisConvertBand::INIT_SPACE;
    let rent = Rent::get()?.minimum_balance(space);
    let seeds: &[&[u8]] = &[GENESIS_CONVERT_BAND_SEED, &[bump]];
    if band.lamports() == 0 {
        return system_program::create_account(
            CpiContext::new_with_signer(system.key(), system_program::CreateAccount { from: payer.clone(), to: band.clone() }, &[seeds]),
            rent,
            space as u64,
            &crate::ID,
        );
    }
    let top = rent.saturating_sub(band.lamports());
    if top > 0 {
        system_program::transfer(CpiContext::new(system.key(), Transfer { from: payer.clone(), to: band.clone() }), top)?;
    }
    system_program::allocate(CpiContext::new_with_signer(system.key(), system_program::Allocate { account_to_allocate: band.clone() }, &[seeds]), space as u64)?;
    system_program::assign(CpiContext::new_with_signer(system.key(), system_program::Assign { account_to_assign: band.clone() }, &[seeds]), &crate::ID)
}





#[event_cpi]
#[derive(Accounts)]
pub struct ConvertGenesisSolV2<'info> {
    #[account(mut)]
    pub caller: Signer<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    #[account(seeds = [QUOTE_SEED, WSOL_MINT.as_ref()], bump = sol_quote.load()?.bump)]
    pub sol_quote: AccountLoader<'info, QuoteEntry>,
    #[account(seeds = [QUOTE_SEED, USDC_MINT.as_ref()], bump = usdc_quote.load()?.bump)]
    pub usdc_quote: AccountLoader<'info, QuoteEntry>,
    #[account(address = USDC_MINT @ FloorError::QuoteNotListed)]
    pub usdc_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub caller_usdc: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub vault_usdc: UncheckedAccount<'info>,
    /// CHECK:
    pub preset: UncheckedAccount<'info>,
    /// CHECK:

    pub wagmi_preset: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,

    #[account(seeds = [GENESIS_CONVERT_BAND_SEED], bump = convert_band.bump)]
    pub convert_band: Box<Account<'info, GenesisConvertBand>>,
}


#[inline(never)]
fn floor_cap(preset: &AccountInfo, id: u8, usdc_dec: u8, usdc_px: u128) -> Result<u64> {
    let p = pinned_v2(preset, id)?;
    let b = book_of(&p.row, usdc_dec, usdc_px)?;
    to64(open::bonding_money(&b).ok_or(FloorError::Overflow)?)
}

fn vault_pay<'info>(vault: &AccountInfo<'info>, to: &AccountInfo<'info>, system: &AccountInfo<'info>, vault_bump: u8, amount: u64) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    system_program::transfer(CpiContext::new_with_signer(system.key(), Transfer { from: vault.clone(), to: to.clone() }, &[&[GENESIS_VAULT_SEED, &[vault_bump]]]), amount)
}



pub fn convert_genesis_sol(ctx: Context<ConvertGenesisSolV2>, lamports: u64, max_usdc: u64) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let (left, converted, vault_bump, floor_id, wagmi_id) = {
        let g = a.genesis_raise.load()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(g.ended(now), FloorError::GenesisRaiseNotEnded);
        require!(g.preset_id != 0, FloorError::GenesisWrongState);
        (g.sol_left().ok_or(FloorError::Overflow)?, g.usdc_converted, g.vault_bump, g.preset_id, g.wagmi_preset_id)
    };
    let want = lamports.min(left);
    require!(want > 0, FloorError::NothingToDo);
    let (sol_px, sol_dec) = {
        let q = a.sol_quote.load()?;
        require!(now.saturating_sub(q.updated_at) <= GENESIS_PRICE_MAX_AGE_SECS, FloorError::GenesisPriceStale);
        (q.usd_cents_x64(), q.decimals)
    };

    let usdc_px = {
        let q = a.usdc_quote.load()?;
        require!(q.enabled != 0, FloorError::QuoteNotListed);
        q.usd_cents_x64()
    };

    require!(a.convert_band.holds(sol_px, usdc_px), FloorError::GenesisPriceStale);
    let usdc_dec = a.usdc_mint.decimals;
    let cap = floor_cap(&a.preset.to_account_info(), floor_id, usdc_dec, usdc_px)?;
    let all = if wagmi_id != 0 { u64::MAX } else { cap };
    let (take, usdc) = convert_take(want, all.saturating_sub(converted), sol_quote(sol_px, sol_dec, usdc_px, usdc_dec))?;
    require!(take > 0, FloorError::GenesisConvertCapped);
    require!(usdc <= max_usdc, FloorError::GenesisConvertSlippage);
    let (payer, system, token, mint, vault_ata) = (a.caller.to_account_info(), a.system_program.to_account_info(), a.token_program.to_account_info(), a.usdc_mint.to_account_info(), a.vault_usdc.to_account_info());
    let sol_vault = a.migration_vault.to_account_info();
    if vault_ata.data_is_empty() {
        associated_token::create_idempotent(CpiContext::new(
            a.associated_token_program.key(),
            associated_token::Create { payer: payer.clone(), associated_token: vault_ata.clone(), authority: sol_vault.clone(), mint: mint.clone(), system_program: system.clone(), token_program: token.clone() },
        ))?;
    }
    transfer(&token, &a.caller_usdc.to_account_info(), &mint, &vault_ata, &payer, usdc, usdc_dec, None)?;
    let (sol_converted, usdc_converted, left) = {
        let mut g = a.genesis_raise.load_mut()?;
        g.sol_converted = g.sol_converted.checked_add(take).ok_or(FloorError::Overflow)?;
        g.usdc_converted = g.usdc_converted.checked_add(usdc).ok_or(FloorError::Overflow)?;
        (g.sol_converted, g.usdc_converted, g.sol_left().ok_or(FloorError::Overflow)?)
    };
    vault_pay(&sol_vault, &payer, &system, vault_bump, take)?;
    require!(sol_vault.lamports() >= Rent::get()?.minimum_balance(sol_vault.data_len()) + left, FloorError::GenesisVaultShort);
    emit_event!(ctx, GenesisSolConverted {
        caller: a.caller.key(),
        lamports: take,
        usdc,
        sol_usd_cents_x64: sol_px,
        usdc_usd_cents_x64: usdc_px,
        discount_bps: GENESIS_CONVERT_DISCOUNT_BPS,
        sol_converted,
        usdc_converted,
        usdc_caps: all,
    });
    Ok(())
}






struct Minting<'a, 'info> {
    payer: &'a AccountInfo<'info>,
    mint: &'a AccountInfo<'info>,
    launch: &'a AccountInfo<'info>,
    token_vault: &'a AccountInfo<'info>,
    metadata: &'a AccountInfo<'info>,
    metadata_program: &'a AccountInfo<'info>,
    token_program: &'a AccountInfo<'info>,
    ata_program: &'a AccountInfo<'info>,
    system: &'a AccountInfo<'info>,
    instructions: &'a AccountInfo<'info>,
    extra_metas: &'a AccountInfo<'info>,
    holder_book: &'a AccountInfo<'info>,
    hook: &'a AccountInfo<'info>,
}


fn open_ata<'info>(m: &Minting<'_, 'info>, account: &AccountInfo<'info>, authority: &AccountInfo<'info>, mint: &AccountInfo<'info>, program: &AccountInfo<'info>) -> Result<()> {
    associated_token::create_idempotent(CpiContext::new(
        m.ata_program.key(),
        associated_token::Create { payer: m.payer.clone(), associated_token: account.clone(), authority: authority.clone(), mint: mint.clone(), system_program: m.system.clone(), token_program: program.clone() },
    ))
}




#[inline(never)]
fn make_hooked_token(m: &Minting, name: &str, symbol: &str, uri: &str, signer: &[&[&[u8]]]) -> Result<u64> {
    let space = ExtensionType::try_calculate_account_len::<MintState>(&[ExtensionType::TransferHook]).map_err(|_| error!(FloorError::Overflow))?;
    create_owned(m.payer, m.mint, m.system, space, &anchor_spl::token_2022::ID, &[])?;
    invoke(&transfer_hook::instruction::initialize(&anchor_spl::token_2022::ID, m.mint.key, None, Some(FLOOR_HOOK_ID))?, &[m.mint.clone()])?;
    token_2022::initialize_mint2(CpiContext::new(m.token_program.key(), InitializeMint2 { mint: m.mint.clone() }), DECIMALS, m.launch.key, None)?;
    let data = HOOK_IX_INIT.to_vec();
    invoke_signed(
        &Instruction {
            program_id: FLOOR_HOOK_ID,
            accounts: vec![
                AccountMeta::new(m.extra_metas.key(), false),
                AccountMeta::new_readonly(m.mint.key(), false),
                AccountMeta::new_readonly(m.launch.key(), true),
                AccountMeta::new(m.holder_book.key(), false),
                AccountMeta::new(m.payer.key(), true),
                AccountMeta::new_readonly(m.system.key(), false),
            ],
            data,
        },
        &[m.extra_metas.clone(), m.mint.clone(), m.launch.clone(), m.holder_book.clone(), m.payer.clone(), m.system.clone(), m.hook.clone()],
        signer,
    )?;
    open_ata(m, m.token_vault, m.launch, m.mint, m.token_program)?;
    let supply = to64(total_supply(DECIMALS)?)?;
    token_2022::mint_to(CpiContext::new_with_signer(m.token_program.key(), MintTo { mint: m.mint.clone(), to: m.token_vault.clone(), authority: m.launch.clone() }, signer), supply)?;
    let mut md = vec![42u8, 0u8];
    for s in [name, symbol, uri] {
        md.extend_from_slice(&(s.len() as u32).to_le_bytes());
        md.extend_from_slice(s.as_bytes());
    }
    md.extend_from_slice(&0u16.to_le_bytes());
    md.extend_from_slice(&[0, 0, 0, 2, 0, 0, 0, 0, 1, DECIMALS, 0]);
    let ix = Instruction {
        program_id: METADATA_PROGRAM_ID,
        accounts: vec![
            AccountMeta::new(m.metadata.key(), false),
            AccountMeta::new_readonly(METADATA_PROGRAM_ID, false),
            AccountMeta::new(m.mint.key(), false),
            AccountMeta::new_readonly(m.launch.key(), true),
            AccountMeta::new(m.payer.key(), true),
            AccountMeta::new_readonly(m.launch.key(), true),
            AccountMeta::new_readonly(m.system.key(), false),
            AccountMeta::new_readonly(m.instructions.key(), false),
            AccountMeta::new_readonly(m.token_program.key(), false),
        ],
        data: md,
    };
    invoke_signed(&ix, &[m.metadata.clone(), m.mint.clone(), m.launch.clone(), m.payer.clone(), m.system.clone(), m.instructions.clone(), m.token_program.clone(), m.metadata_program.clone()], signer)?;
    token_2022::set_authority(
        CpiContext::new_with_signer(m.token_program.key(), SetAuthority { current_authority: m.launch.clone(), account_or_mint: m.mint.clone() }, signer),
        anchor_spl::token_2022::spl_token_2022::instruction::AuthorityType::MintTokens,
        None,
    )?;
    Ok(supply)
}


struct Ids {
    bump: u8,
    id: u64,
    preset_id: u8,
    preset_version: u32,
    preset_hash: [u8; 32],
    quote_decimals: u8,
    usd: u128,
    supply: u64,
    now: i64,
    slot: u64,
    base_mint: Pubkey,
    quote_mint: Pubkey,
    creator: Pubkey,
    quote_token_program: Pubkey,
    token_vault: Pubkey,
    quote_vault: Pubkey,
}



#[inline(never)]
fn fill(l: &mut LaunchV2, x: &Ids, row: &[u8; ROW_LEN], b: &Book) -> Result<u16> {
    l.version = V2_VERSION;
    l.bump = x.bump;
    l.decimals = DECIMALS;
    l.quote_decimals = x.quote_decimals;
    l.preset_id = x.preset_id;
    l.id = x.id;
    l.created_at = x.now;
    l.created_slot = x.slot;
    l.base_mint = x.base_mint;
    l.quote_mint = x.quote_mint;
    l.creator = x.creator;
    l.quote_token_program = x.quote_token_program;
    l.token_vault = x.token_vault;
    l.quote_vault = x.quote_vault;
    l.preset_hash = x.preset_hash;
    l.preset_version = x.preset_version;
    l.listed = 1;
    l.quote_usd_cents_x64 = x.usd;
    {

        let r = crate::v2::instructions::presets::row_decode_v2(row)?;
        l.ms_class = r.ms_class;
        l.flags = r.flags;
        l.team_buy_rule = r.team_buy_rule;
        l.phi_bps = r.phi_bps;
        l.wc_bps = r.wc_bps;
        l.psi_tail_bps = r.psi_tail_bps;
        l.team_buy_share_bps = r.team_buy_share_bps;
        l.team_slot_max_bps = r.team_slot_max_bps;
        l.platform_ms_bps = r.platform_ms_bps;
        l.floor_ms_bps = r.floor_ms_bps;
        l.ck_bps = r.ck_target_bps;
        for i in 0..BANDS_MAX {
            l.band_width_bps[i] = r.bands[i].width_bps;
            l.band_share_bps[i] = r.bands[i].share_bps;
        }
        l.raise = r.raise_usd_cents;
    }
    l.supply = x.supply;
    l.sqrt_p0 = b.sqrt_p;
    store_book(l, b)?;

    let rate = GENESIS_SLOT_RATE_BPS.min(l.team_slot_max_bps);
    l.slot_rate_bps = rate;
    l.slot_weight_ppb = [floor_math::v2::team::WEIGHT_ONE as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    l.last_ts = x.now;
    Ok(rate)
}



pub(crate) fn open_slot(s: &mut TeamSlot, bump: u8, rate: u16, launch: Pubkey, opener: Pubkey, member: Pubkey, now: i64) {
    s.version = VERSION;
    s.bump = bump;
    s.flags = SLOT_FREE;
    s.rate_bps = rate;
    s.price = 0;
    s.opened_at = now;
    s.launch = launch;
    s.creator = opener;
    s.member_count = 1;
    s.members[0].key = member.to_bytes();
    s.members[0].kind = KIND_WALLET;
    s.members[0].state = MEMBER_IN;
}


pub(crate) struct Raised {

    pub used: u64,
    pub tokens: u64,
    pub ev: TradeV2,
    pub graduated: Option<Graduated>,
}



#[inline(never)]
fn raise_buy(l: &mut LaunchV2, b: &mut Book, launch: Pubkey, trader: Pubkey, offer: u64, clock: &Clock) -> Result<Box<Raised>> {
    let room = to64(open::bonding_money(&b).ok_or(FloorError::Overflow)?)?;
    let money = offer.min(room);
    require!(money > 0, FloorError::NothingToDo);

    let (fees, start) = (b.fee_ppm, b.fee_start_ppm);
    (b.fee_ppm, b.fee_start_ppm) = ([0; 5], [0; 5]);
    let mut undo = Box::new(Undo::EMPTY);
    let r = floor_math::v2::trade::buy_with(b, &split_row(l), supply_of(l), money as u128, 0, &mut undo).map_err(|_| error!(FloorError::GenesisOpenFailed))?;

    drop(undo);
    (b.fee_ppm, b.fee_start_ppm) = (fees, start);
    store_book(l, b)?;
    let used = money.checked_sub(to64(r.refund)?).ok_or(FloorError::Overflow)?;
    l.window_raised = used;
    l.volume_buy = l.volume_buy.saturating_add(used);
    l.trades = l.trades.saturating_add(1);
    l.last_ts = clock.unix_timestamp;
    let graduated = if r.graduated_now {
        l.graduated_slot = clock.slot;
        Some(Graduated { launch, window_price_x64: floor_math::v2::sqrt::price_x64(l.sqrt_f), window_raised: used, window_tokens: l.rng_tokens[0], slot: clock.slot, ts: clock.unix_timestamp, price_x64: floor_math::v2::sqrt::price_x64(l.sqrt_p) })
    } else {
        None
    };
    let (cushion, s_circ) = snapshot(l, b);
    let ev = TradeV2 {
        launch,
        trader,
        is_buy: true,
        quote_gross: used,
        quote_net: to64(r.net)?,
        refund: 0,
        tokens: r.tokens,
        fees: [0; 5],
        trader_ref: 0,
        from_resale: r.from_resale,
        from_first: r.from_first,
        unfilled: 0,
        sqrt_before: r.sqrt_before,
        sqrt_after: r.sqrt_after,
        sqrt_f: l.sqrt_f,
        floor: l.floor,
        cushion,
        s_circ,
        steps: r.steps,
        budget_hit: r.budget_hit,
        slot: clock.slot,
        ts: clock.unix_timestamp,

        kind: TRADE_KIND_GENESIS_RAISE,
        creator_ref: 0,
        recipient: trader,
        bid_money: u64::try_from(b.bid_money()).map_err(|_| error!(FloorError::Overflow))?,
        ms_paid: {
            let mut o = [0u64; 4];
            for i in 0..4 {
                o[i] = to64(r.split.booked[i])?;
            }
            o
        },
    };
    Ok(Box::new(Raised { used, tokens: r.tokens, ev, graduated }))
}


#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub(super) fn hooked<'info>(program: &AccountInfo<'info>, from: &AccountInfo<'info>, mint: &AccountInfo<'info>, to: &AccountInfo<'info>, auth: &AccountInfo<'info>, extras: [&AccountInfo<'info>; 6], amount: u64, seeds: &[&[&[u8]]]) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }


    let meta = |a: &AccountInfo, signer: bool| AccountMeta { pubkey: *a.key, is_signer: signer, is_writable: a.is_writable };
    let mut accounts = Vec::with_capacity(4 + 6);
    accounts.extend([meta(from, false), meta(mint, false), meta(to, false), meta(auth, true)]);
    accounts.extend(extras.iter().map(|e| meta(e, false)));
    let mut data = Vec::with_capacity(10);
    data.push(12u8);
    data.extend_from_slice(&amount.to_le_bytes());
    data.push(DECIMALS);
    let [e0, e1, e2, e3, e4, e5] = extras;
    let infos = [from.clone(), mint.clone(), to.clone(), auth.clone(), e0.clone(), e1.clone(), e2.clone(), e3.clone(), e4.clone(), e5.clone(), program.clone()];
    Ok(invoke_signed(&Instruction { program_id: *program.key, accounts, data }, &infos, seeds)?)
}


pub(super) fn position_of(mint: &Pubkey, owner: &Pubkey) -> Pubkey {
    let launch = floor_hook::state::launch_address(mint).0;
    floor_hook::state::position_address(&launch, owner).0
}








#[event_cpi]
#[derive(Accounts)]
pub struct OpenGenesisLaunchV2<'info> {
    #[account(mut, constraint = authority.key() == genesis_raise.load()?.opener(config.load()?.authority) @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = genesis_raise.load()?.deployer @ FloorError::BadAccount)]
    pub deployer: UncheckedAccount<'info>,
    /// CHECK:
    pub preset: UncheckedAccount<'info>,
    #[account(mut, seeds = [QUOTE_SEED, USDC_MINT.as_ref()], bump = quote.load()?.bump)]
    pub quote: AccountLoader<'info, QuoteEntry>,
    #[account(address = USDC_MINT @ FloorError::QuoteNotListed)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub base_mint: Signer<'info>,
    #[account(init, payer = authority, space = 8 + LAUNCH_V2_SIZE, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    #[account(mut, address = ata(&launch.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub token_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&launch.key(), &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&genesis_raise.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub raise_token_vault: UncheckedAccount<'info>,
    #[account(init, payer = authority, space = 8 + TEAM_SLOT_SIZE, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    /// CHECK:
    #[account(mut, seeds = [b"metadata", METADATA_PROGRAM_ID.as_ref(), base_mint.key().as_ref()], bump, seeds::program = METADATA_PROGRAM_ID)]
    pub metadata: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = METADATA_PROGRAM_ID)]
    pub metadata_program: UncheckedAccount<'info>,
    pub base_token_program: Program<'info, Token2022>,
    #[account(constraint = quote_token_program.key() == quote.load()?.token_program @ FloorError::QuoteNotListed)]
    pub quote_token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    /// CHECK:
    #[account(address = crate::instructions::util::INSTRUCTIONS_SYSVAR_ID @ FloorError::BadAccount)]
    pub instructions: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub vault_usdc: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub vault_floor: UncheckedAccount<'info>,
    /// CHECK:
    pub wagmi_preset: UncheckedAccount<'info>,
    #[account(seeds = [QUOTE_SEED, WSOL_MINT.as_ref()], bump = sol_quote.load()?.bump)]
    pub sol_quote: AccountLoader<'info, QuoteEntry>,

    /// CHECK:
    #[account(mut)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub extra_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = FLOOR_HOOK_ID @ FloorError::BadAccount, executable)]
    pub hook_program: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &launch.key()) @ FloorError::BadAccount)]
    pub pos_launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &genesis_raise.key()) @ FloorError::BadAccount)]
    pub pos_raise: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &GENESIS_VAULT) @ FloorError::BadAccount)]
    pub pos_vault: UncheckedAccount<'info>,
}


struct Opened {
    raise: Box<Raised>,
    id: u64,
    sqrt_p0: u128,
    rate: u16,
    preset_id: u8,
    preset_version: u32,
    preset_hash: [u8; 32],
    usd: u128,
}

#[inline(never)]
fn floor_open_market(a: &OpenGenesisLaunchV2, p: &Pinned, b: &mut Book, usd: u128, launch_bump: u8, slot_bump: u8, offer: u64, unbacked: u64, supply: u64, member: Pubkey) -> Result<Box<Opened>> {
    let clock = Clock::get()?;
    require!(a.quote.load()?.enabled != 0, FloorError::QuoteNotListed);
    let id = {
        let mut c = a.config.load_mut()?;
        c.launch_count = c.launch_count.checked_add(1).ok_or(FloorError::Overflow)?;
        c.launch_count
    };
    {
        let mut q = a.quote.load_mut()?;
        q.launches = q.launches.saturating_add(1);
    }
    let launch_key = a.launch.key();
    let ids = Ids {
        bump: launch_bump,
        id,
        preset_id: p.id,
        preset_version: p.version,
        preset_hash: p.hash,
        quote_decimals: a.quote_mint.decimals,
        usd,
        supply,
        now: clock.unix_timestamp,
        slot: clock.slot,
        base_mint: a.base_mint.key(),
        quote_mint: USDC_MINT,
        creator: a.authority.key(),
        quote_token_program: a.quote_token_program.key(),
        token_vault: a.token_vault.key(),
        quote_vault: a.quote_vault.key(),
    };
    let (rate, raise, sqrt_p0) = {
        let mut l = a.launch.load_init()?;
        let rate = fill(&mut l, &ids, &p.row, b)?;
        let raise = raise_buy(&mut l, b, launch_key, a.genesis_raise.key(), offer, &clock)?;


        l.platform_owed = l.platform_owed.checked_add(unbacked).ok_or(FloorError::Overflow)?;
        (rate, raise, l.sqrt_p0)
    };
    open_slot(&mut *a.team_slot.load_init()?, slot_bump, rate, launch_key, a.authority.key(), member, clock.unix_timestamp);
    Ok(Box::new(Opened { raise, id, sqrt_p0, rate, preset_id: p.id, preset_version: p.version, preset_hash: p.hash, usd }))
}



#[inline(never)]
fn floor_move_money(a: &OpenGenesisLaunchV2, unconverted: u64, vault_bump: u8) -> Result<u64> {
    let vault = a.migration_vault.to_account_info();
    let held = vault.lamports().saturating_sub(Rent::get()?.minimum_balance(vault.data_len()));
    let donation = held.checked_sub(unconverted).ok_or(FloorError::GenesisVaultShort)?;
    vault_pay(&vault, &a.deployer.to_account_info(), &a.system_program.to_account_info(), vault_bump, donation)?;
    Ok(donation)
}




fn usdc_to_market(a: &OpenGenesisLaunchV2, amount: u64, vault_bump: u8) -> Result<()> {
    let seeds: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
    transfer(&a.quote_token_program.to_account_info(), &a.vault_usdc.to_account_info(), &a.quote_mint.to_account_info(), &a.quote_vault.to_account_info(), &a.migration_vault.to_account_info(), amount, a.quote_mint.decimals, Some(&[seeds]))
}

#[inline(never)]
fn floor_emit_open(ctx: &Context<OpenGenesisLaunchV2>, x: &Opened, name: &str, symbol: &str, floor_usdc_in: u64) -> Result<()> {
    let a = &ctx.accounts;
    let clock = Clock::get()?;
    let launch_key = a.launch.key();
    emit_event!(ctx, LaunchCreatedV2 {
        launch: launch_key,
        mint: a.base_mint.key(),
        quote_mint: USDC_MINT,
        creator: a.authority.key(),
        id: x.id,
        preset_id: x.preset_id,
        preset_version: x.preset_version,
        preset_hash: x.preset_hash,
        p0_x64: floor_math::v2::sqrt::price_x64(x.sqrt_p0),
        raise: floor_usdc_in,
        window_tokens: x.raise.tokens,
        creator_buy_tokens: 0,
        create_fee: 0,
        name: fixed::<32>(name),
        symbol: fixed::<10>(symbol),
        slot: clock.slot,
        ts: clock.unix_timestamp,
        listed: true,
        quote_usd_cents_x64: x.usd,
        native_create_fee: 0,
        row_version: V2_VERSION,
        sqrt_p0: x.sqrt_p0,
    });

    emit_event!(ctx, GenesisRaiseBought { trade: x.raise.ev });
    if let Some(g) = &x.raise.graduated {
        emit_event!(ctx, *g);
    }
    emit_event!(ctx, TeamSlotOpened { launch: launch_key, rate_bps: x.rate, price: 0 });
    Ok(())
}









#[inline(never)]
fn overflow_buy<'info>(ctx: &Context<'info, OpenGenesisLaunchV2<'info>>, usdc: u64, before: u64, vault_bump: u8) -> Result<(u64, u64, [u64; 5])> {
    let a = &ctx.accounts;
    let clock = Clock::get()?;



    let d: Box<Done> = market_buy(&a.launch, u64::MAX, GENESIS_VAULT, usdc, 0, &clock, &crate::market::TraderCtx::default(), TRADE_KIND_GENESIS_OVERFLOW, floor_math::v2::book::MAX_WALK_STEPS)?;
    require!(d.to_ref == [0; 3], FloorError::BadAccount);
    let used = usdc.checked_sub(d.refund).ok_or(FloorError::Overflow)?;
    usdc_to_market(a, before.checked_add(used).ok_or(FloorError::Overflow)?, vault_bump)?;
    let mk = a.base_mint.key();
    let bump = [d.bump];
    let ls: &[&[u8]] = &[LAUNCH_SEED, mk.as_ref(), &bump];
    let la = a.launch.to_account_info();
    let (em, hb, pl, pv, hp) = (a.extra_metas.to_account_info(), a.holder_book.to_account_info(), a.pos_launch.to_account_info(), a.pos_vault.to_account_info(), a.hook_program.to_account_info());
    hooked(&a.base_token_program.to_account_info(), &a.token_vault.to_account_info(), &a.base_mint.to_account_info(), &a.vault_floor.to_account_info(), &la, [&em, &la, &hb, &pl, &pv, &hp], d.out, &[ls])?;
    add_holder_reward(&la, &hb, &hp, holder_reward(&d), d.ev.s_circ, ls, &a.event_authority.to_account_info())?;
    emit_trade_events_as(&a.event_authority.to_account_info(), &d, true)?;
    self_cpi(&a.event_authority.to_account_info(), &GenesisWagmiBought { floor_launch: a.launch.key(), usdc_in: used, floor_out: d.out })?;
    Ok((used, d.out, d.ev.fees))
}


pub fn open_genesis_launch<'info>(ctx: Context<'info, OpenGenesisLaunchV2<'info>>, args: GenesisOpenArgsV2) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    require!(!args.name.is_empty() && args.name.len() <= MAX_NAME_LEN, FloorError::BadArgument);
    require!(!args.symbol.is_empty() && args.symbol.len() <= MAX_SYMBOL_LEN, FloorError::BadArgument);
    require!(args.member != Pubkey::default(), FloorError::BadArgument);
    let (raised, weight_total, vault_bump, sol_left, sol_converted, usdc_converted, floor_id, wagmi_id) = {
        let g = a.genesis_raise.load()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(g.ended(now), FloorError::GenesisRaiseNotEnded);
        require!(g.preset_id != 0, FloorError::GenesisWrongState);
        (g.live_total().ok_or(FloorError::Overflow)?, g.weights().ok_or(FloorError::Overflow)?, g.vault_bump, g.sol_left().ok_or(FloorError::Overflow)?, g.sol_converted, g.usdc_converted, g.preset_id, g.wagmi_preset_id)
    };
    let p = pinned_v2(&a.preset.to_account_info(), floor_id)?;
    let usdc_px = a.quote.load()?.usd_cents_x64();
    let usdc_dec = a.quote_mint.decimals;

    let mut book = book_of(&p.row, usdc_dec, usdc_px)?;
    let cap = to64(open::bonding_money(&book).ok_or(FloorError::Overflow)?)?;
    let all = if wagmi_id != 0 { u64::MAX } else { cap };
    {
        let q = a.sol_quote.load()?;
        require!(conversion_done(sol_left, all.saturating_sub(usdc_converted), sol_quote(q.usd_cents_x64(), q.decimals, usdc_px, usdc_dec))?, FloorError::GenesisSolNotConverted);
    }
    let held_usdc = if a.vault_usdc.data_is_empty() { 0 } else { token_amount(&a.vault_usdc.to_account_info())? };
    let excess = held_usdc.checked_sub(usdc_converted).ok_or(FloorError::GenesisVaultShort)?;
    let floor_usdc_in = usdc_converted.min(cap);
    require!(floor_usdc_in > 0, FloorError::NothingToDo);
    let uri = {
        let base = a.config.load()?.metadata_base().to_owned();
        require!(!base.is_empty(), FloorError::MetadataBaseUnset);
        genesis_uri(&base, &a.base_mint.key(), &args.uri).ok_or(FloorError::BadArgument)?
    };
    let bump = ctx.bumps.launch;
    let mk = a.base_mint.key().to_bytes();
    let seeds: &[&[u8]] = &[LAUNCH_SEED, &mk, &[bump]];
    let signer = &[seeds];
    let (payer, mint, la, tv) = (a.authority.to_account_info(), a.base_mint.to_account_info(), a.launch.to_account_info(), a.token_vault.to_account_info());
    let (md, mp, tp, atp, sys, ins) = (a.metadata.to_account_info(), a.metadata_program.to_account_info(), a.base_token_program.to_account_info(), a.associated_token_program.to_account_info(), a.system_program.to_account_info(), a.instructions.to_account_info());
    let (em, hb, hp) = (a.extra_metas.to_account_info(), a.holder_book.to_account_info(), a.hook_program.to_account_info());
    let m = Minting { payer: &payer, mint: &mint, launch: &la, token_vault: &tv, metadata: &md, metadata_program: &mp, token_program: &tp, ata_program: &atp, system: &sys, instructions: &ins, extra_metas: &em, holder_book: &hb, hook: &hp };
    let supply = make_hooked_token(&m, &args.name, &args.symbol, &uri, signer)?;
    let (qv, qm, qtp) = (a.quote_vault.to_account_info(), a.quote_mint.to_account_info(), a.quote_token_program.to_account_info());
    open_ata(&m, &qv, &la, &qm, &qtp)?;


    let seed = token_amount(&qv)?;
    open_ata(&m, &a.raise_token_vault.to_account_info(), &a.genesis_raise.to_account_info(), &mint, &tp)?;
    open_ata(&m, &a.vault_floor.to_account_info(), &a.migration_vault.to_account_info(), &mint, &tp)?;
    let unbacked = excess.checked_add(seed).ok_or(FloorError::Overflow)?;
    let x = floor_open_market(a, &p, &mut book, usdc_px, bump, ctx.bumps.team_slot, floor_usdc_in, unbacked, supply, args.member)?;
    drop(book);
    let donation = floor_move_money(a, sol_left, vault_bump)?;

    let (rv, pl, pr) = (a.raise_token_vault.to_account_info(), a.pos_launch.to_account_info(), a.pos_raise.to_account_info());
    hooked(&tp, &tv, &mint, &rv, &la, [&em, &la, &hb, &pl, &pr, &hp], x.raise.tokens, signer)?;


    require!(token_amount(&qv)? == seed, FloorError::ClaimsShort);
    require!(token_amount(&tv)? == supply - x.raise.tokens, FloorError::ClaimsShort);
    require!(token_amount(&rv)? == x.raise.tokens, FloorError::ClaimsShort);

    la.try_borrow_mut_data()?[..8].copy_from_slice(LaunchV2::DISCRIMINATOR);
    floor_emit_open(&ctx, &x, &args.name, &args.symbol, floor_usdc_in)?;
    let usdc_left = usdc_converted.checked_sub(x.raise.used).ok_or(FloorError::Overflow)?;

    let before = x.raise.used.checked_add(excess).ok_or(FloorError::Overflow)?;
    let (wagmi_usdc, wagmi_floor_in, wagmi_buy_fees) = if wagmi_id != 0 && usdc_left > 0 && x.raise.graduated.is_some() {
        let keep = super::wagmi_keep(usdc_left, usdc_dec, usdc_px).ok_or(FloorError::Overflow)?;
        overflow_buy(&ctx, keep, before, vault_bump)?
    } else {
        usdc_to_market(&ctx.accounts, before, vault_bump)?;
        (0, 0, [0; 5])
    };
    let usdc_refund = usdc_left.checked_sub(wagmi_usdc).ok_or(FloorError::Overflow)?;
    let a = &ctx.accounts;

    let want = x.raise.used.checked_add(unbacked).and_then(|v| v.checked_add(wagmi_usdc)).ok_or(FloorError::Overflow)?;
    require!(token_amount(&a.quote_vault.to_account_info())? == want, FloorError::ClaimsShort);
    require!(token_amount(&a.vault_usdc.to_account_info())? == usdc_refund, FloorError::ClaimsShort);
    {
        let mut g = a.genesis_raise.load_mut()?;
        g.opened = 1;
        g.raised_final = raised;
        g.tokens_out = x.raise.tokens;
        g.weight_total = weight_total;
        g.sol_unconverted = sol_left;
        g.refund_total = sol_left;
        g.floor_usdc_in = floor_usdc_in;
        g.usdc_excess = excess;
        g.usdc_refund_total = usdc_refund;
        g.wagmi_usdc = wagmi_usdc;
        g.wagmi_floor_in = wagmi_floor_in;
        g.wagmi_buy_fees = wagmi_buy_fees;
        g.launch = a.launch.key();
        g.base_mint = a.base_mint.key();
    }
    emit_event!(ctx, GenesisOpened {
        launch: a.launch.key(),
        mint: a.base_mint.key(),
        raised,
        tokens: x.raise.tokens,
        donation,
        p0_x64: floor_math::v2::sqrt::price_x64(x.sqrt_p0),
        weight_total,
        slot_rate_bps: x.rate,
        quote_mint: USDC_MINT,
        floor_usdc_in,
        refund: floor_usdc_in - x.raise.used,
        usdc_excess: excess,
        sol_converted,
        usdc_converted,
        sol_unconverted: sol_left,
        usdc_refund,
    });
    Ok(())
}









#[event_cpi]
#[derive(Accounts)]
pub struct OpenGenesisWagmiV2<'info> {
    #[account(mut, constraint = authority.key() == genesis_raise.load()?.opener(config.load()?.authority) @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    pub preset: UncheckedAccount<'info>,
    /// CHECK:

    #[account(mut, seeds = [QUOTE_SEED, genesis_raise.load()?.base_mint.as_ref()], bump)]
    pub quote: UncheckedAccount<'info>,
    #[account(address = genesis_raise.load()?.base_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub base_mint: Signer<'info>,
    #[account(init, payer = authority, space = 8 + LAUNCH_V2_SIZE, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    #[account(mut, address = ata(&launch.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub token_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&launch.key(), &quote_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&genesis_raise.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub raise_token_vault: UncheckedAccount<'info>,
    #[account(init, payer = authority, space = 8 + TEAM_SLOT_SIZE, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    /// CHECK:
    #[account(address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &quote_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub vault_floor: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, seeds = [b"metadata", METADATA_PROGRAM_ID.as_ref(), base_mint.key().as_ref()], bump, seeds::program = METADATA_PROGRAM_ID)]
    pub metadata: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = METADATA_PROGRAM_ID)]
    pub metadata_program: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    /// CHECK:
    #[account(address = crate::instructions::util::INSTRUCTIONS_SYSVAR_ID @ FloorError::BadAccount)]
    pub instructions: UncheckedAccount<'info>,


    #[account(address = genesis_raise.load()?.launch @ FloorError::BadAccount)]
    pub floor_launch: AccountLoader<'info, LaunchV2>,

    #[account(seeds = [QUOTE_SEED, USDC_MINT.as_ref()], bump = usdc_quote.load()?.bump)]
    pub usdc_quote: AccountLoader<'info, QuoteEntry>,

    /// CHECK:
    #[account(mut)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub extra_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = FLOOR_HOOK_ID @ FloorError::BadAccount, executable)]
    pub hook_program: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &launch.key()) @ FloorError::BadAccount)]
    pub pos_launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &genesis_raise.key()) @ FloorError::BadAccount)]
    pub pos_raise: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = floor_hook::state::metas_address(&quote_mint.key()).0 @ FloorError::BadAccount)]
    pub floor_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = floor_hook::state::book_address(&floor_launch.key()).0 @ FloorError::BadAccount)]
    pub floor_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&quote_mint.key(), &GENESIS_VAULT) @ FloorError::BadAccount)]
    pub floor_pos_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&quote_mint.key(), &launch.key()) @ FloorError::BadAccount)]
    pub floor_pos_launch: UncheckedAccount<'info>,
}


fn floor_quote(ai: &AccountInfo, mint: &Pubkey) -> Result<()> {
    const N: usize = core::mem::size_of::<QuoteEntry>();
    require!(*ai.owner == crate::ID, FloorError::GenesisWagmiQuoteNotListed);
    let mut d = ai.try_borrow_mut_data()?;
    require!(d.len() >= 8 + N && d[..8] == *QuoteEntry::DISCRIMINATOR, FloorError::GenesisWagmiQuoteNotListed);
    let q: &mut QuoteEntry = bytemuck::from_bytes_mut(&mut d[8..8 + N]);
    q.launches = q.launches.saturating_add(1);
    require!(q.enabled != 0 && q.mint == *mint && q.token_program == anchor_spl::token_2022::ID, FloorError::GenesisWagmiQuoteNotListed);
    Ok(())
}



fn wagmi_terms(row: &[u8; floor_math::v2::preset::ROW_LEN], overflow: u64, floor_in: u64, usdc_px: u128, usdc_dec: u8) -> Result<u128> {
    let ov = open::usd_units(overflow, usdc_px).ok_or(FloorError::Overflow)?;
    require!(open::wagmi_cap_ok(open::cap_cents(row)), FloorError::GenesisBadPreset);
    open::wagmi_usd_x64(ov, usdc_dec, floor_in).ok_or_else(|| error!(FloorError::Overflow))
}

#[inline(never)]
fn wagmi_open_market(a: &OpenGenesisWagmiV2, p: &Pinned, usd: u128, launch_bump: u8, slot_bump: u8, offer: u64, seed: u64, supply: u64, member: Pubkey) -> Result<Box<Opened>> {
    let clock = Clock::get()?;
    let mut b = book_of(&p.row, a.quote_mint.decimals, usd)?;
    let b = &mut *b;
    floor_quote(&a.quote.to_account_info(), &a.quote_mint.key())?;
    let id = {
        let mut c = a.config.load_mut()?;
        c.launch_count = c.launch_count.checked_add(1).ok_or(FloorError::Overflow)?;
        c.launch_count
    };
    let launch_key = a.launch.key();
    let ids = Ids {
        bump: launch_bump,
        id,
        preset_id: p.id,
        preset_version: p.version,
        preset_hash: p.hash,
        quote_decimals: a.quote_mint.decimals,
        usd,
        supply,
        now: clock.unix_timestamp,
        slot: clock.slot,
        base_mint: a.base_mint.key(),
        quote_mint: a.quote_mint.key(),
        creator: a.authority.key(),
        quote_token_program: a.token_program.key(),
        token_vault: a.token_vault.key(),
        quote_vault: a.quote_vault.key(),
    };
    let (rate, raise, sqrt_p0) = {
        let mut l = a.launch.load_init()?;
        let rate = fill(&mut l, &ids, &p.row, b)?;
        let raise = raise_buy(&mut l, b, launch_key, a.genesis_raise.key(), offer, &clock)?;
        l.platform_owed = l.platform_owed.checked_add(seed).ok_or(FloorError::Overflow)?;
        (rate, raise, l.sqrt_p0)
    };
    open_slot(&mut *a.team_slot.load_init()?, slot_bump, rate, launch_key, a.authority.key(), member, clock.unix_timestamp);
    Ok(Box::new(Opened { raise, id, sqrt_p0, rate, preset_id: p.id, preset_version: p.version, preset_hash: p.hash, usd }))
}


pub fn open_genesis_wagmi<'info>(ctx: Context<'info, OpenGenesisWagmiV2<'info>>, args: GenesisWagmiOpenArgsV2) -> Result<()> {
    let a = &ctx.accounts;
    require!(!args.name.is_empty() && args.name.len() <= MAX_NAME_LEN, FloorError::BadArgument);
    require!(!args.symbol.is_empty() && args.symbol.len() <= MAX_SYMBOL_LEN, FloorError::BadArgument);
    require!(args.member != Pubkey::default(), FloorError::BadArgument);
    let (raised, overflow, vault_bump, wagmi_id) = {
        let g = a.genesis_raise.load()?;
        require!(g.wagmi_preset_id != 0, FloorError::GenesisWagmiNoPreset);
        require!(g.opened == 1 && g.wagmi_opened == 0 && g.wagmi_floor_in > 0, FloorError::GenesisWagmiWrongState);
        (g.wagmi_floor_in, g.wagmi_usdc, g.vault_bump, g.wagmi_preset_id)
    };
    require!(token_amount(&a.vault_floor.to_account_info())? >= raised, FloorError::GenesisVaultShort);
    let p = pinned_v2(&a.preset.to_account_info(), wagmi_id)?;
    let usd = wagmi_terms(&p.row, overflow, raised, a.usdc_quote.load()?.usd_cents_x64(), a.floor_launch.load()?.quote_decimals)?;
    let uri = {
        let base = a.config.load()?.metadata_base().to_owned();
        require!(!base.is_empty(), FloorError::MetadataBaseUnset);
        genesis_uri(&base, &a.base_mint.key(), &args.uri).ok_or(FloorError::BadArgument)?
    };
    let bump = ctx.bumps.launch;
    let mk = a.base_mint.key().to_bytes();
    let seeds: &[&[u8]] = &[LAUNCH_SEED, &mk, &[bump]];
    let signer = &[seeds];
    let (payer, mint, la, tv) = (a.authority.to_account_info(), a.base_mint.to_account_info(), a.launch.to_account_info(), a.token_vault.to_account_info());
    let (md, mp, tp, atp, sys, ins) = (a.metadata.to_account_info(), a.metadata_program.to_account_info(), a.token_program.to_account_info(), a.associated_token_program.to_account_info(), a.system_program.to_account_info(), a.instructions.to_account_info());
    let (em, hb, hp) = (a.extra_metas.to_account_info(), a.holder_book.to_account_info(), a.hook_program.to_account_info());
    let m = Minting { payer: &payer, mint: &mint, launch: &la, token_vault: &tv, metadata: &md, metadata_program: &mp, token_program: &tp, ata_program: &atp, system: &sys, instructions: &ins, extra_metas: &em, holder_book: &hb, hook: &hp };
    let supply = make_hooked_token(&m, &args.name, &args.symbol, &uri, signer)?;
    let (qv, fm, rv) = (a.quote_vault.to_account_info(), a.quote_mint.to_account_info(), a.raise_token_vault.to_account_info());
    open_ata(&m, &qv, &la, &fm, &tp)?;

    let seed = token_amount(&qv)?;
    open_ata(&m, &rv, &a.genesis_raise.to_account_info(), &mint, &tp)?;
    let x = wagmi_open_market(a, &p, usd, bump, ctx.bumps.team_slot, raised, seed, supply, args.member)?;

    let vs: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
    let (fmeta, fl, fb, fpv, fpl, vf, v) = (a.floor_metas.to_account_info(), a.floor_launch.to_account_info(), a.floor_book.to_account_info(), a.floor_pos_vault.to_account_info(), a.floor_pos_launch.to_account_info(), a.vault_floor.to_account_info(), a.vault.to_account_info());
    hooked(&tp, &vf, &fm, &qv, &v, [&fmeta, &fl, &fb, &fpv, &fpl, &hp], x.raise.used, &[vs])?;

    let (pl, pr) = (a.pos_launch.to_account_info(), a.pos_raise.to_account_info());
    hooked(&tp, &tv, &mint, &rv, &la, [&em, &la, &hb, &pl, &pr, &hp], x.raise.tokens, signer)?;
    require!(token_amount(&qv)? == x.raise.used.checked_add(seed).ok_or(FloorError::Overflow)?, FloorError::ClaimsShort);
    require!(token_amount(&tv)? == supply - x.raise.tokens, FloorError::ClaimsShort);
    require!(token_amount(&rv)? == x.raise.tokens, FloorError::ClaimsShort);

    let dust = raised - x.raise.used;
    {
        let mut g = a.genesis_raise.load_mut()?;
        g.wagmi_opened = 1;
        g.wagmi_launch = a.launch.key();
        g.wagmi_mint = a.base_mint.key();
        g.wagmi_tokens_out = x.raise.tokens;
        g.wagmi_floor_refund = dust;
        (g.wagmi_over_cap_floor, g.wagmi_over_cap_out) = (0, 0);
    }
    let clock = Clock::get()?;
    emit_event!(ctx, LaunchCreatedV2 {
        launch: a.launch.key(),
        mint: a.base_mint.key(),
        quote_mint: a.quote_mint.key(),
        creator: a.authority.key(),
        id: x.id,
        preset_id: x.preset_id,
        preset_version: x.preset_version,
        preset_hash: x.preset_hash,
        p0_x64: floor_math::v2::sqrt::price_x64(x.sqrt_p0),
        raise: raised,
        window_tokens: x.raise.tokens,
        creator_buy_tokens: 0,
        create_fee: 0,
        name: fixed::<32>(&args.name),
        symbol: fixed::<10>(&args.symbol),
        slot: clock.slot,
        ts: clock.unix_timestamp,
        listed: true,
        quote_usd_cents_x64: usd,
        native_create_fee: 0,
        row_version: V2_VERSION,
        sqrt_p0: x.sqrt_p0,
    });

    emit_event!(ctx, GenesisRaiseBought { trade: x.raise.ev });
    if let Some(g) = &x.raise.graduated {
        emit_event!(ctx, *g);
    }
    emit_event!(ctx, TeamSlotOpened { launch: a.launch.key(), rate_bps: x.rate, price: 0 });
    emit_event!(ctx, GenesisWagmiOpened {
        launch: a.launch.key(),
        mint: a.base_mint.key(),
        floor_in: raised,
        tokens: x.raise.tokens,
        floor_refund: dust,
        p0_x64: floor_math::v2::sqrt::price_x64(x.sqrt_p0),
        quote_usd_cents_x64: usd,
        cap_tokens: 0,
        over_cap_floor: 0,
        over_cap_tokens: 0,
    });
    Ok(())
}
