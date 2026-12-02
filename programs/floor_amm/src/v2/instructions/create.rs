









use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::{invoke, invoke_signed};
use anchor_lang::system_program;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token_2022::spl_token_2022::extension::{transfer_hook, ExtensionType};
use anchor_spl::token_2022::spl_token_2022::state::Mint as MintState;
use anchor_spl::token_2022::{self, InitializeMint2, MintTo, SetAuthority, Token2022};
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};
use solana_sha256_hasher::hashv;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, TeamSlotOpened};
use crate::instructions::config::metadata_uri;
use crate::instructions::create_launch::CreateArgs;
use crate::instructions::util::{ata, fixed, mint_tlv, token_amount, transfer, transfer_fee};
use crate::market::total_supply;
use crate::state::{QuoteEntry, TeamSlot, TraderRef, KIND_WALLET, MEMBER_IN, QUOTE_ENTRY_SIZE, SLOT_FREE, TEAM_SLOT_SIZE, TRADER_REF_SIZE, VERSION};
use crate::v2::state::*;
use crate::v2::book_io::{load_book, split_row, store_book, supply_of, zeroed_book};
use crate::v2::events::TradeV2;
use crate::v2::instructions::trade::{add_holder_reward, book_fees, ev_to_f, holder_w, move_holder_fee_to_f, fees64, m, snapshot, to64, TRADE_KIND_TEAM_BUY};
use floor_math::v2::book::Undo;



pub const FLOOR_HOOK_ID: Pubkey = pubkey!("HVo1eRwj5SHtjkmHa4cVSV5KeL2BenN2d5qM2bqFLooR");

const HOOK_IX_INIT: [u8; 8] = *b"flr_init";

const TEAM_BUY_LOCK_SECS: i64 = floor_math::v2::team::CREATOR_BUY_LOCK_SECS as i64;



#[derive(Clone, Copy, Default)]
struct RowConsts {
    ms_class: u8,
    n_bands: u8,
    flags: u8,
    team_buy_rule: u8,
    phi_bps: u16,
    wc_bps: u16,
    psi_tail_bps: u16,
    team_buy_share_bps: u16,
    team_slot_max_bps: u16,
    platform_ms_bps: u16,
    floor_ms_bps: u16,
    ck_bps: u16,
    fee_ppm: [u32; 5],
    band_width_bps: [u16; 4],
    band_share_bps: [u16; 4],
    raise_usd_cents: u64,
    launch_cap_usd_cents: u64,
}


#[inline(never)]
fn row_consts(b: &[u8; ROW_LEN]) -> Result<RowConsts> {
    let r = crate::v2::instructions::presets::row_decode_v2(b)?;
    let mut c = RowConsts {
        ms_class: r.ms_class,
        n_bands: r.n_bands,
        flags: r.flags,
        team_buy_rule: r.team_buy_rule,
        phi_bps: r.phi_bps,
        wc_bps: r.wc_bps,
        psi_tail_bps: r.psi_tail_bps,
        team_buy_share_bps: r.team_buy_share_bps,
        team_slot_max_bps: r.team_slot_max_bps,
        platform_ms_bps: r.platform_ms_bps,
        floor_ms_bps: r.floor_ms_bps,
        ck_bps: r.ck_target_bps,
        fee_ppm: r.fee_ppm,
        raise_usd_cents: r.raise_usd_cents,
        launch_cap_usd_cents: r.launch_cap_usd_cents,
        ..Default::default()
    };
    for i in 0..BANDS_MAX {
        c.band_width_bps[i] = r.bands[i].width_bps;
        c.band_share_bps[i] = r.bands[i].share_bps;
    }
    Ok(c)
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(args: CreateArgs)]
pub struct CreateLaunchV2<'info> {
    #[account(mut)]
    pub creator: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, crate::state::Config>,
    #[account(seeds = [PRESET_SEED, &[preset.load()?.id]], bump = preset.load()?.bump)]
    pub preset: AccountLoader<'info, PresetRowV2>,
    /// CHECK:
    #[account(constraint = crate::instructions::quotes::quote_slot_is_pda(&quote, &quote_mint.key()) @ anchor_lang::error::ErrorCode::ConstraintSeeds)]
    pub quote: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, seeds = [MINT_SEED, creator.key().as_ref(), &args.mint_nonce.to_le_bytes()], bump)]
    pub base_mint: UncheckedAccount<'info>,
    #[account(init, payer = creator, space = 8 + LAUNCH_V2_SIZE, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    #[account(mut, address = ata(&launch.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub token_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&launch.key(), &quote_mint.key(), &quote_token_program.key()) @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    #[account(mut, token::mint = quote_mint, token::authority = creator)]
    pub creator_quote: Box<InterfaceAccount<'info, TokenAccount>>,
    /// CHECK:
    #[account(mut, seeds = [b"metadata", METADATA_PROGRAM_ID.as_ref(), base_mint.key().as_ref()], bump, seeds::program = METADATA_PROGRAM_ID)]
    pub metadata: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = METADATA_PROGRAM_ID)]
    pub metadata_program: UncheckedAccount<'info>,
    /// CHECK:


    #[account(seeds = [TRADER_REF_SEED, creator.key().as_ref(), quote_mint.key().as_ref()], bump)]
    pub creator_ref: UncheckedAccount<'info>,
    /// CHECK:

    #[account(seeds = [TRADER_LINK_SEED, creator.key().as_ref()], bump)]
    pub creator_link: UncheckedAccount<'info>,
    pub base_token_program: Program<'info, Token2022>,
    #[account(address = *quote_mint.to_account_info().owner @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    /// CHECK:
    #[account(address = crate::instructions::util::INSTRUCTIONS_SYSVAR_ID @ FloorError::BadAccount)]
    pub instructions: UncheckedAccount<'info>,
    #[account(init, payer = creator, space = 8 + TEAM_SLOT_SIZE, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    /// CHECK:
    #[account(mut)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub extra_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = FLOOR_HOOK_ID @ FloorError::BadAccount, executable)]
    pub hook_program: UncheckedAccount<'info>,
}



#[derive(Default)]
struct Market {
    sqrt_p0: u128,
    raise: u64,
    window_tokens: u64,
    team_buy_tokens: u64,
    team_buy_refund: u64,
    holder_fee: u64,

    team_buy_ev: Option<Box<TradeV2>>,

    to_f: u64,
}





#[inline(never)]
fn market_from_math(l: &mut LaunchV2, row_bytes: &[u8; ROW_LEN], rc: &RowConsts, quote_decimals: u8, usd: u128, team_buy: u64) -> Result<Market> {
    use floor_math::v2::create as mc;
    let sqrt_p0 = m(floor_math::v2::quote::sqrt_p0(rc.launch_cap_usd_cents, usd, quote_decimals))?;
    let mut b = zeroed_book();
    let raise = m(mc::create_book_from_bytes(&mut b, row_bytes, sqrt_p0))?;
    let ctx = mc::CreateCtx { quote_decimals, quote_usd_cents_x64: usd, token_decimals: DECIMALS, clock: mc::Clock::default() };

    let cents = rc.raise_usd_cents as u128 * rc.team_buy_share_bps as u128 / 10_000;
    let max = m(mc::usd_cents_to_units(u64::try_from(cents).map_err(|_| error!(FloorError::Overflow))?, &ctx))?;
    require!(team_buy as u128 <= max, FloorError::CreatorBuyTooLarge);
    let mut undo = Box::new(Undo::EMPTY);
    let r = m(mc::team_buy_into(&mut b, &split_row(l), supply_of(l), team_buy as u128, max, &mut undo))?;
    let window_tokens = b.ranges[0].tokens;
    l.sqrt_p0 = sqrt_p0;
    store_book(l, &b)?;
    let fees = fees64(&r.fees)?;

    let creator_ref = book_fees(l, &fees, &crate::market::TraderCtx::default(), l.created_at.max(0) as u64)?.creator_sum();
    let team_buy_ev = if r.tokens > 0 {
        l.volume_buy = l.volume_buy.saturating_add(team_buy - to64(r.refund)?);
        l.trades = l.trades.saturating_add(1);
        let (cushion, s_circ) = snapshot(l, &b);
        Some(Box::new(TradeV2 {
            launch: Pubkey::default(),
            trader: Pubkey::default(),
            is_buy: true,
            quote_gross: team_buy,
            quote_net: to64(r.net)?,
            refund: to64(r.refund)?,
            tokens: r.tokens,
            fees,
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
            slot: 0,
            ts: 0,
            kind: TRADE_KIND_TEAM_BUY,
            creator_ref,
            recipient: Pubkey::default(),
            bid_money: u64::try_from(b.bid_money()).map_err(|_| error!(FloorError::Overflow))?,
            ms_paid: [0; 4],
        }))
    } else {
        None
    };
    Ok(Market { sqrt_p0, raise: to64(raise)?, window_tokens, team_buy_tokens: r.tokens, team_buy_refund: to64(r.refund)?, holder_fee: fees[4], team_buy_ev, to_f: 0 })
}



fn create_mint_account(a: &CreateLaunchV2, nonce: u64, bump: u8) -> Result<()> {
    let space = ExtensionType::try_calculate_account_len::<MintState>(&[ExtensionType::TransferHook]).map_err(|_| error!(FloorError::Overflow))?;
    let (ck, nk) = (a.creator.key(), nonce.to_le_bytes());
    let seeds: &[&[u8]] = &[MINT_SEED, ck.as_ref(), &nk, &[bump]];
    crate::instructions::create_launch::create_pda_mint(&a.base_mint.to_account_info(), &a.creator.to_account_info(), &a.system_program.to_account_info(), space, seeds)
}


fn metadata_ix(a: &CreateLaunchV2, name: &str, symbol: &str, uri: &str) -> Instruction {
    let mut data = vec![42u8, 0u8];
    for s in [name, symbol, uri] {
        data.extend_from_slice(&(s.len() as u32).to_le_bytes());
        data.extend_from_slice(s.as_bytes());
    }
    data.extend_from_slice(&0u16.to_le_bytes());
    data.push(0);
    data.push(0);
    data.push(0);
    data.push(2);
    data.extend_from_slice(&[0, 0, 0, 0]);
    data.extend_from_slice(&[1, DECIMALS]);
    data.push(0);
    Instruction {
        program_id: METADATA_PROGRAM_ID,
        accounts: vec![
            AccountMeta::new(a.metadata.key(), false),
            AccountMeta::new_readonly(METADATA_PROGRAM_ID, false),
            AccountMeta::new(a.base_mint.key(), false),
            AccountMeta::new_readonly(a.launch.key(), true),
            AccountMeta::new(a.creator.key(), true),
            AccountMeta::new_readonly(a.launch.key(), true),
            AccountMeta::new_readonly(a.system_program.key(), false),
            AccountMeta::new_readonly(a.instructions.key(), false),
            AccountMeta::new_readonly(a.base_token_program.key(), false),
        ],
        data,
    }
}


fn is_listed(quote: &AccountInfo) -> Result<bool> {
    if quote.data_is_empty() && *quote.owner == system_program::ID {
        return Ok(false);
    }
    require_keys_eq!(*quote.owner, crate::ID, FloorError::BadAccount);
    require!(quote.is_writable, FloorError::BadAccount);
    let d = quote.try_borrow_data()?;
    require!(d.len() >= 8 + QUOTE_ENTRY_SIZE && d[..8] == *QuoteEntry::DISCRIMINATOR, FloorError::BadAccount);
    Ok(true)
}

fn with_entry<R>(quote: &AccountInfo, f: impl FnOnce(&mut QuoteEntry) -> R) -> Result<R> {
    let mut d = quote.try_borrow_mut_data()?;
    Ok(f(bytemuck::from_bytes_mut(&mut d[8..8 + QUOTE_ENTRY_SIZE])))
}





fn creator_tiers(a: &CreateLaunchV2, now: i64) -> ([Pubkey; 3], [u32; 3]) {
    let none = ([Pubkey::default(); 3], [0; 3]);
    let live = |og: [u64; 3]| og.map(|u| if floor_math::v2::team::og_live(u, now.max(0) as u64) { u32::try_from(u).unwrap_or(u32::MAX) } else { 0 });
    let rec = a.creator_ref.to_account_info();
    if *rec.owner == crate::ID {
        if let Ok(d) = rec.try_borrow_data() {
            if d.len() >= 8 + TRADER_REF_SIZE && d[..8] == *TraderRef::DISCRIMINATOR {
                let t: &TraderRef = bytemuck::from_bytes(&d[8..8 + TRADER_REF_SIZE]);
                if t.trader == a.creator.key() && t.quote_mint == a.quote_mint.key() && t.revoked == 0 {
                    return (t.tiers, live(t.og_until));
                }
            }
        }
    }
    match crate::instructions::referrals::read_link(&a.creator_link.to_account_info()) {
        Some(l) if l.wallet == a.creator.key() => (l.tiers, live(l.og_until)),
        _ => none,
    }
}



#[event]
pub struct LaunchCreatedV2 {
    pub launch: Pubkey,
    pub mint: Pubkey,
    pub quote_mint: Pubkey,
    pub creator: Pubkey,
    pub id: u64,
    pub preset_id: u8,
    pub preset_version: u32,
    pub preset_hash: [u8; 32],
    pub p0_x64: u128,
    pub raise: u64,
    pub window_tokens: u64,
    pub creator_buy_tokens: u64,
    pub create_fee: u64,
    pub name: [u8; 32],
    pub symbol: [u8; 10],
    pub slot: u64,
    pub ts: i64,
    pub listed: bool,
    pub quote_usd_cents_x64: u128,
    pub native_create_fee: u64,
    pub row_version: u8,
    pub sqrt_p0: u128,
}

pub fn create_launch_v2<'info>(ctx: Context<'info, CreateLaunchV2<'info>>, args: CreateArgs) -> Result<()> {
    let a = &ctx.accounts;
    require!(a.config.load()?.create_paused == 0, FloorError::CreatesPaused);
    require!(!args.name.is_empty() && args.name.len() <= MAX_NAME_LEN, FloorError::BadArgument);
    require!(!args.symbol.is_empty() && args.symbol.len() <= MAX_SYMBOL_LEN, FloorError::BadArgument);
    let base = a.config.load()?.metadata_base().to_owned();
    require!(!base.is_empty(), FloorError::MetadataBaseUnset);
    let (preset_id, preset_version, preset_hash, rc) = {
        let p = a.preset.load()?;
        require!(p.deleted == 0, FloorError::PresetDeleted);
        require!(p.enabled != 0, FloorError::PresetDisabled);

        let h = hashv(&[&p.row]).to_bytes();
        require!(h == p.row_hash, FloorError::BadAccount);
        (p.id, p.version, h, row_consts(&p.row)?)
    };
    let qa = a.quote.to_account_info();
    let listed = is_listed(&qa)?;
    let (usd, create_fee, native_fee) = match listed {
        true => {
            let (enabled, program, usd, fee) = with_entry(&qa, |q| (q.enabled, q.token_program, q.usd_cents_x64(), q.create_fee))?;
            require!(enabled != 0, FloorError::QuoteNotListed);
            require_keys_eq!(program, a.quote_token_program.key(), FloorError::BadAccount);
            require!(args.quote_usd_cents_x64 == 0, FloorError::BadArgument);
            (usd, fee, 0)
        }
        false => {
            require!(args.quote_usd_cents_x64 > 0, FloorError::BadArgument);
            require!(a.quote_mint.decimals <= MAX_QUOTE_DECIMALS, FloorError::BadDecimals);
            require_keys_neq!(a.quote_mint.key(), a.base_mint.key(), FloorError::BadAccount);
            (args.quote_usd_cents_x64, 0, a.config.load()?.native_create_fee)
        }
    };

    let (fee_cf, fee_cb) = {
        let m = a.quote_mint.to_account_info();
        let d = m.try_borrow_data()?;
        let epoch = Clock::get()?.epoch;
        (transfer_fee(&d, epoch, create_fee), transfer_fee(&d, epoch, args.creator_buy))
    };
    require!(create_fee == 0 || fee_cf < create_fee, FloorError::QuoteTransferShort);
    require!(args.creator_buy == 0 || fee_cb < args.creator_buy, FloorError::QuoteTransferShort);


    let rate = args.team_slot_rate_bps;
    require!(rate == rc.team_slot_max_bps, FloorError::TeamSlotRateOverMax);
    let launch_key = a.launch.key();
    let mint_key = a.base_mint.key();
    let bump = ctx.bumps.launch;
    let mk = mint_key.to_bytes();
    let seeds: &[&[u8]] = &[LAUNCH_SEED, &mk, &[bump]];
    let signer = &[seeds];


    create_mint_account(a, args.mint_nonce, ctx.bumps.base_mint)?;
    invoke(
        &transfer_hook::instruction::initialize(&anchor_spl::token_2022::ID, &mint_key, None, Some(FLOOR_HOOK_ID))?,
        &[a.base_mint.to_account_info()],
    )?;
    token_2022::initialize_mint2(CpiContext::new(a.base_token_program.key(), InitializeMint2 { mint: a.base_mint.to_account_info() }), DECIMALS, &launch_key, None)?;

    hook_init(a, signer)?;
    for (vault, mint, program) in [
        (a.token_vault.to_account_info(), a.base_mint.to_account_info(), a.base_token_program.to_account_info()),
        (a.quote_vault.to_account_info(), a.quote_mint.to_account_info(), a.quote_token_program.to_account_info()),
    ] {
        associated_token::create_idempotent(CpiContext::new(
            a.associated_token_program.key(),
            associated_token::Create {
                payer: a.creator.to_account_info(),
                associated_token: vault,
                authority: a.launch.to_account_info(),
                mint,
                system_program: a.system_program.to_account_info(),
                token_program: program,
            },
        ))?;
    }
    let supply = u64::try_from(total_supply(DECIMALS)?).map_err(|_| error!(FloorError::Overflow))?;
    token_2022::mint_to(
        CpiContext::new_with_signer(a.base_token_program.key(), MintTo { mint: a.base_mint.to_account_info(), to: a.token_vault.to_account_info(), authority: a.launch.to_account_info() }, signer),
        supply,
    )?;
    let uri = metadata_uri(&base, &mint_key);
    invoke_signed(
        &metadata_ix(a, &args.name, &args.symbol, &uri),
        &[
            a.metadata.to_account_info(),
            a.base_mint.to_account_info(),
            a.launch.to_account_info(),
            a.creator.to_account_info(),
            a.system_program.to_account_info(),
            a.instructions.to_account_info(),
            a.base_token_program.to_account_info(),
            a.metadata_program.to_account_info(),
        ],
        signer,
    )?;
    token_2022::set_authority(
        CpiContext::new_with_signer(a.base_token_program.key(), SetAuthority { current_authority: a.launch.to_account_info(), account_or_mint: a.base_mint.to_account_info() }, signer),
        anchor_spl::token_2022::spl_token_2022::instruction::AuthorityType::MintTokens,
        None,
    )?;

    let clock = Clock::get()?;
    let id = {
        let mut c = a.config.load_mut()?;
        c.launch_count = c.launch_count.checked_add(1).ok_or(FloorError::Overflow)?;
        c.launch_count
    };
    match listed {
        true => with_entry(&qa, |q| q.launches = q.launches.saturating_add(1))?,
        false if native_fee > 0 => {
            system_program::transfer(CpiContext::new(a.system_program.key(), system_program::Transfer { from: a.creator.to_account_info(), to: a.config.to_account_info() }), native_fee)?;
            let mut c = a.config.load_mut()?;
            c.native_fees_owed = c.native_fees_owed.checked_add(native_fee).ok_or(FloorError::Overflow)?;
        }
        false => {}
    }
    let tiers = creator_tiers(a, clock.unix_timestamp);
    let qd = a.quote_mint.decimals;
    let (m, booked_quote, booked_tokens, s_circ) = {
        let mut l = a.launch.load_init()?;
        fill(&mut l, &FillIds { bump, id, preset_id, preset_version, preset_hash, listed, quote_decimals: qd, usd, rate, supply, now: clock.unix_timestamp, slot: clock.slot }, &rc, a, tiers)?;
        l.platform_owed = l.platform_owed.checked_add(create_fee - fee_cf).ok_or(FloorError::Overflow)?;
        let mut m = market_from_math(&mut l, &a.preset.load()?.row, &rc, qd, usd, args.creator_buy - fee_cb)?;


        if m.holder_fee > 0 && holder_w(&launch_key, &a.holder_book.to_account_info())? == 0 {
            move_holder_fee_to_f(&mut l, m.holder_fee)?;
            m.to_f = m.holder_fee;
            if let Some(ev) = m.team_buy_ev.as_mut() {
                ev_to_f(ev, m.to_f);
            }
        }
        if m.team_buy_tokens > 0 {
            require!(m.team_buy_tokens >= args.creator_buy_min_tokens, FloorError::SlippageExceeded);
            l.creator_locked = m.team_buy_tokens;
            l.creator_unlock_at = clock.unix_timestamp + TEAM_BUY_LOCK_SECS;
        }
        let s_circ = snapshot(&l, &load_book(&l)).1;
        (m, l.quote_booked().ok_or(FloorError::Overflow)?, l.tokens_booked().ok_or(FloorError::Overflow)?, s_circ)
    };
    open_slot_account(a, ctx.bumps.team_slot, rate, launch_key, clock.unix_timestamp)?;

    let rem = ctx.remaining_accounts;
    let (qx, pages) = match quote_hooked(&a.quote_mint.to_account_info())? {
        true => (Some(crate::v2::instructions::trade::hook_extras_at(rem, 0)?), &rem[floor_hook::cpi::EXTRAS..]),
        false => (None, rem),
    };
    pay_in(a, qx, create_fee, args.creator_buy, fee_cf + fee_cb > 0, m.team_buy_refund, qd, signer)?;

    add_holder_reward(&a.launch.to_account_info(), &a.holder_book.to_account_info(), &a.hook_program.to_account_info(), m.holder_fee - m.to_f, s_circ, seeds, &ctx.accounts.event_authority)?;
    let mut m = m;
    require!(token_amount(&a.quote_vault.to_account_info())? >= booked_quote, FloorError::ClaimsShort);
    require!(token_amount(&a.token_vault.to_account_info())? >= booked_tokens, FloorError::ClaimsShort);

    if let Some(ev) = m.team_buy_ev.as_mut() {
        ev.launch = launch_key;
        ev.trader = a.creator.key();

        ev.recipient = launch_key;
        ev.slot = clock.slot;
        ev.ts = clock.unix_timestamp;
        emit_event!(ctx, **ev);
    }
    emit_event!(ctx, LaunchCreatedV2 {
        launch: launch_key,
        mint: mint_key,
        quote_mint: a.quote_mint.key(),
        creator: a.creator.key(),
        id,
        preset_id,
        preset_version,
        preset_hash,
        p0_x64: floor_math::v2::sqrt::price_x64(m.sqrt_p0),
        raise: m.raise,
        window_tokens: m.window_tokens,
        creator_buy_tokens: m.team_buy_tokens,
        create_fee,
        name: fixed::<32>(&args.name),
        symbol: fixed::<10>(&args.symbol),
        slot: clock.slot,
        ts: clock.unix_timestamp,
        listed,
        quote_usd_cents_x64: usd,
        native_create_fee: native_fee,
        row_version: V2_VERSION,
        sqrt_p0: m.sqrt_p0,
    });
    emit_event!(ctx, TeamSlotOpened { launch: launch_key, rate_bps: rate, price: 0 });


    for w in crate::instructions::registry::hook(pages, &launch_key, &crate::instructions::registry::create_holders(&ctx.accounts.creator.key(), &tiers.0))? {
        emit_event!(ctx, crate::instructions::registry::role_event(w));
    }
    Ok(())
}

struct FillIds {
    bump: u8,
    id: u64,
    preset_id: u8,
    preset_version: u32,
    preset_hash: [u8; 32],
    listed: bool,
    quote_decimals: u8,
    usd: u128,
    rate: u16,
    supply: u64,
    now: i64,
    slot: u64,
}


#[inline(never)]
fn fill(l: &mut LaunchV2, f: &FillIds, rc: &RowConsts, a: &CreateLaunchV2, tiers: ([Pubkey; 3], [u32; 3])) -> Result<()> {
    l.version = V2_VERSION;
    l.bump = f.bump;
    l.decimals = DECIMALS;
    l.quote_decimals = f.quote_decimals;
    l.preset_id = f.preset_id;
    l.id = f.id;
    l.created_at = f.now;
    l.created_slot = f.slot;

    l.creator_unlock_at = 0;
    l.base_mint = a.base_mint.key();
    l.quote_mint = a.quote_mint.key();
    l.creator = a.creator.key();
    l.quote_token_program = a.quote_token_program.key();
    l.token_vault = a.token_vault.key();
    l.quote_vault = a.quote_vault.key();
    l.preset_hash = f.preset_hash;
    l.preset_version = f.preset_version;
    l.listed = f.listed as u8;
    l.quote_usd_cents_x64 = f.usd;
    (l.creator_ref, l.creator_ref_og_until) = tiers;
    copy_row(l, rc);

    l.supply = f.supply;

    l.slot_rate_bps = f.rate;
    l.slot_weight_ppb = [floor_math::v2::team::WEIGHT_ONE as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    Ok(())
}


fn copy_row(l: &mut LaunchV2, rc: &RowConsts) {
    l.ms_class = rc.ms_class;
    l.flags = rc.flags;
    l.n_bands = rc.n_bands;
    l.team_buy_rule = rc.team_buy_rule;
    l.phi_bps = rc.phi_bps;
    l.wc_bps = rc.wc_bps;
    l.psi_tail_bps = rc.psi_tail_bps;
    l.team_buy_share_bps = rc.team_buy_share_bps;
    l.team_slot_max_bps = rc.team_slot_max_bps;
    l.platform_ms_bps = rc.platform_ms_bps;
    l.floor_ms_bps = rc.floor_ms_bps;
    l.ck_bps = rc.ck_bps;
    l.fee_ppm = rc.fee_ppm;
    l.band_width_bps = rc.band_width_bps;
    l.band_share_bps = rc.band_share_bps;
}



#[cfg(test)]
pub(crate) fn host_launch(row_bytes: &[u8; ROW_LEN], usd: u128) -> Box<LaunchV2> {
    let mut l = unsafe { Box::<LaunchV2>::new_zeroed().assume_init() };
    l.version = V2_VERSION;
    l.quote_decimals = 6;
    l.quote_usd_cents_x64 = usd;
    let rc = row_consts(row_bytes).unwrap();
    market_from_math(&mut l, row_bytes, &rc, 6, usd, 0).unwrap();
    copy_row(&mut l, &rc);

    let b = load_book(&l);
    l.supply = b.ranges[..b.n_ranges as usize].iter().map(|r| r.tokens).sum();
    l.slot_weight_ppb = [floor_math::v2::team::WEIGHT_ONE as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    l
}


#[inline(never)]
fn hook_init<'info>(a: &CreateLaunchV2<'info>, signer: &[&[&[u8]]]) -> Result<()> {
    let data = HOOK_IX_INIT.to_vec();
    let ix = Instruction {
        program_id: FLOOR_HOOK_ID,
        accounts: vec![
            AccountMeta::new(a.extra_metas.key(), false),
            AccountMeta::new_readonly(a.base_mint.key(), false),
            AccountMeta::new_readonly(a.launch.key(), true),
            AccountMeta::new(a.holder_book.key(), false),
            AccountMeta::new(a.creator.key(), true),
            AccountMeta::new_readonly(a.system_program.key(), false),
        ],
        data,
    };
    invoke_signed(
        &ix,
        &[
            a.extra_metas.to_account_info(),
            a.base_mint.to_account_info(),
            a.launch.to_account_info(),
            a.holder_book.to_account_info(),
            a.creator.to_account_info(),
            a.system_program.to_account_info(),
            a.hook_program.to_account_info(),
        ],
        signer,
    )?;
    Ok(())
}


#[inline(never)]
fn open_slot_account(a: &CreateLaunchV2, bump: u8, rate_bps: u16, launch: Pubkey, now: i64) -> Result<()> {
    let mut s = a.team_slot.load_init()?;
    s.version = VERSION;
    s.bump = bump;
    s.rate_bps = rate_bps;
    s.flags |= SLOT_FREE;
    s.price = 0;
    s.opened_at = now;
    s.launch = launch;
    s.creator = a.creator.key();
    s.member_count = 1;
    s.members[0].key = a.creator.key().to_bytes();
    s.members[0].kind = KIND_WALLET;
    s.members[0].state = MEMBER_IN;
    Ok(())
}


fn quote_hooked(mint: &AccountInfo) -> Result<bool> {
    if *mint.owner != token_2022::ID {
        return Ok(false);
    }
    let d = mint.try_borrow_data()?;

    Ok(mint_tlv(&d).into_iter().any(|(t, v)| t == 14 && v.get(32..64) == Some(floor_hook::ID.as_ref())))
}



#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn pay_in<'info>(a: &CreateLaunchV2<'info>, qx: Option<&[AccountInfo<'info>]>, create_fee: u64, offer: u64, taxed: bool, refund: u64, qd: u8, signer: &[&[&[u8]]]) -> Result<()> {
    let (qp, qm, qv, cq, cr) = (a.quote_token_program.to_account_info(), a.quote_mint.to_account_info(), a.quote_vault.to_account_info(), a.creator_quote.to_account_info(), a.creator.to_account_info());
    let send = |from: &AccountInfo<'info>, to: &AccountInfo<'info>, auth: &AccountInfo<'info>, x: u64, seeds: Option<&[&[&[u8]]]>| -> Result<()> {
        match qx {
            Some(e) => Ok(floor_hook::cpi::transfer_checked(&qp, from, &qm, to, auth, e, x, qd, seeds.unwrap_or(&[]))?),
            None => transfer(&qp, from, &qm, to, auth, x, qd, seeds),
        }
    };
    let parts = if taxed { [create_fee, offer] } else { [create_fee.checked_add(offer).ok_or(FloorError::Overflow)?, 0] };
    for x in parts {
        if x > 0 {
            send(&cq, &qv, &cr, x, None)?;
        }
    }
    if refund > 0 {
        send(&qv, &cq, &a.launch.to_account_info(), refund, Some(signer))?;
    }
    Ok(())
}
