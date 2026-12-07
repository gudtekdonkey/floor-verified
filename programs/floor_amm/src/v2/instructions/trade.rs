




















use anchor_lang::prelude::*;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};
use floor_math::v2::book::{Book, Undo};

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::events::{emit_event, self_cpi, Graduated, TraderRefOpened};
use crate::instructions::referrals::{credit, open_ref_from_link, trade_ctx};
use crate::instructions::util::{above_keep, token_amount, transfer, transfer_fee, trim_slices};
use crate::market::TraderCtx;
use crate::market::cu;
use crate::v2::book_io::{load_book, split_row, store_book, supply_of};
use crate::v2::events::{HolderIndexRolled, RefSlices, TradeV2};
use crate::v2::instructions::sync_burns::sync_supply;
use crate::v2::state::LaunchV2;




pub const TRADE_KIND_ORDINARY: u8 = 0;
pub const TRADE_KIND_TEAM_BUY: u8 = 1;
pub const TRADE_KIND_TEAM_SHARE: u8 = 2;
pub const TRADE_KIND_GENESIS_RAISE: u8 = 3;
pub const TRADE_KIND_GENESIS_SHARE: u8 = 4;


pub const TRADE_KIND_GENESIS_OVERFLOW: u8 = 5;
pub const TRADE_KIND_GENESIS_OVERFLOW_SHARE: u8 = 6;


pub const HOOK_EXTRAS_AT: usize = 5;


#[event_cpi]
#[derive(Accounts)]
pub struct TradeV2Accounts<'info> {
    #[account(mut)]
    pub trader: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(address = launch.load()?.quote_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut, address = launch.load()?.token_vault @ FloorError::BadAccount)]
    pub token_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = base_mint, constraint = trader_base.key() != token_vault.key() @ FloorError::BadAccount)]
    pub trader_base: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = quote_mint, constraint = trader_quote.key() != quote_vault.key() @ FloorError::BadAccount)]
    pub trader_quote: Box<InterfaceAccount<'info, TokenAccount>>,
    pub base_token_program: Program<'info, Token2022>,
    #[account(address = launch.load()?.quote_token_program @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,
    /// CHECK:
    pub trader_ref: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub escrow: Option<UncheckedAccount<'info>>,
}


fn traders(a: &TradeV2Accounts, rem: &[AccountInfo], is_buy: bool) -> [Pubkey; 3] {
    let recipient = if is_buy { a.trader_base.owner } else { a.trader_quote.owner };
    let user = rem.first().filter(|u| u.is_signer).map(|u| u.key()).unwrap_or_default();
    [recipient, a.trader.key(), user]
}




fn referral(a: &TradeV2Accounts, rem: &[AccountInfo], who: &[Pubkey; 3]) -> (TraderCtx, bool) {
    let tr = a.trader_ref.as_ref().map(|t| t.to_account_info());
    let ev = a.escrow.as_ref().map(|v| v.to_account_info());
    let (mut c, ok) = trade_ctx(tr.as_ref(), ev.as_ref(), rem.get(4), who, &a.quote_mint.key(), &a.quote_token_program.key());
    if c.tiers.iter().any(|t| *t) && !ref_position_ok(a, rem) {
        c.tiers = [false; 3];
        return (c, false);
    }
    (c, ok)
}


fn open_from_link<'info>(a: &TradeV2Accounts<'info>, rem: &'info [AccountInfo<'info>], who: &[Pubkey; 3]) -> Result<Option<TraderRefOpened>> {
    let (Some(tr), Some(ev)) = (a.trader_ref.as_ref(), a.escrow.as_ref()) else { return Ok(None) };
    let [user, link, system, ata_prog, ..] = rem else { return Ok(None) };
    let opened = open_ref_from_link(&tr.to_account_info(), &ev.to_account_info(), link, user, system, ata_prog, &a.quote_mint.to_account_info(), &a.quote_token_program.to_account_info(), rem.get(4), who)?;
    Ok(opened.map(|(trader, tiers)| TraderRefOpened { trader, quote_mint: a.quote_mint.key(), tiers }))
}


fn tier1_of(trader_ref: &AccountInfo) -> Option<Pubkey> {
    use anchor_lang::Discriminator;
    let d = trader_ref.try_borrow_data().ok()?;
    if d.len() < 8 + crate::state::TRADER_REF_SIZE || d[..8] != *crate::state::TraderRef::DISCRIMINATOR {
        return None;
    }
    let r: &crate::state::TraderRef = bytemuck::from_bytes(&d[8..8 + crate::state::TRADER_REF_SIZE]);
    Some(r.tiers[0]).filter(|t| *t != Pubkey::default())
}

fn credit_ref(a: &TradeV2Accounts, slices: [u64; 3]) -> Result<()> {
    match a.trader_ref.as_ref() {
        Some(t) => credit(&t.to_account_info(), slices),
        None => {
            require!(slices == [0; 3], FloorError::BadAccount);
            Ok(())
        }
    }
}


pub const QUOTE_EXTRAS_AT: usize = HOOK_EXTRAS_AT + floor_hook::cpi::EXTRAS;

fn quote_extras<'a, 'info>(rem: &'a [AccountInfo<'info>]) -> Option<&'a [AccountInfo<'info>]> {
    rem.get(QUOTE_EXTRAS_AT..QUOTE_EXTRAS_AT + floor_hook::cpi::EXTRAS).filter(|x| *x[5].key == floor_hook::ID)
}


pub const REF_POSITION_AT: usize = QUOTE_EXTRAS_AT + floor_hook::cpi::EXTRAS;



fn ref_extras<'a, 'info>(rem: &'a [AccountInfo<'info>]) -> Option<&'a [AccountInfo<'info>]> {
    match quote_extras(rem) {
        None => Some(&[]),
        Some(_) => rem.get(QUOTE_EXTRAS_AT..=REF_POSITION_AT),
    }
}



fn ref_position_ok(a: &TradeV2Accounts, rem: &[AccountInfo]) -> bool {
    let Some(x) = quote_extras(rem) else { return true };
    let (Some(t), Some(p)) = (a.trader_ref.as_ref(), rem.get(REF_POSITION_AT)) else { return false };
    p.is_writable && *p.key == floor_hook::state::position_address(x[1].key, t.key).0
}


#[allow(clippy::too_many_arguments)]
fn quote_transfer<'info>(a: &TradeV2Accounts<'info>, rem: &[AccountInfo<'info>], from: &AccountInfo<'info>, to: &AccountInfo<'info>, auth: &AccountInfo<'info>, amount: u64, seeds: Option<&[&[&[u8]]]>) -> Result<()> {
    quote_transfer_x(a, quote_extras(rem), from, to, auth, amount, seeds)
}

#[allow(clippy::too_many_arguments)]
fn quote_transfer_x<'info>(a: &TradeV2Accounts<'info>, extras: Option<&[AccountInfo<'info>]>, from: &AccountInfo<'info>, to: &AccountInfo<'info>, auth: &AccountInfo<'info>, amount: u64, seeds: Option<&[&[&[u8]]]>) -> Result<()> {
    let (qp, qm, qd) = (a.quote_token_program.to_account_info(), a.quote_mint.to_account_info(), a.quote_mint.decimals);
    match extras {
        Some(x) if amount > 0 => Ok(floor_hook::cpi::transfer_checked(&qp, from, &qm, to, auth, x, amount, qd, seeds.unwrap_or(&[]))?),
        Some(_) => Ok(()),
        None => transfer(&qp, from, &qm, to, auth, amount, qd, seeds),
    }
}


fn hook_extras<'a, 'info>(rem: &'a [AccountInfo<'info>]) -> Result<&'a [AccountInfo<'info>]> {
    hook_extras_at(rem, HOOK_EXTRAS_AT)
}


pub(crate) fn hook_extras_at<'a, 'info>(rem: &'a [AccountInfo<'info>], at: usize) -> Result<&'a [AccountInfo<'info>]> {
    let x = rem.get(at..at + floor_hook::cpi::EXTRAS).ok_or(FloorError::HookAccountsMissing)?;
    require_keys_eq!(*x[5].key, floor_hook::ID, FloorError::HookAccountsMissing);
    Ok(x)
}


pub(crate) fn m<T>(r: core::result::Result<T, floor_math::MathError>) -> Result<T> {
    r.map_err(|e| match e {
        floor_math::MathError::QuoteRowCannotOpen => error!(FloorError::QuoteRowCannotOpen),
        floor_math::MathError::SlippageExceeded => error!(FloorError::SlippageExceeded),
        floor_math::MathError::NothingToDo => error!(FloorError::NothingToDo),
        _ => error!(FloorError::MathFailed),
    })
}

pub(crate) fn to64(v: u128) -> Result<u64> {
    u64::try_from(v).map_err(|_| error!(FloorError::Overflow))
}


pub(crate) fn fees64(f: &[u128; 5]) -> Result<[u64; 5]> {
    Ok([to64(f[0])?, to64(f[1])?, to64(f[2])?, to64(f[3])?, to64(f[4])?])
}

fn add(x: &mut u64, v: u64) -> Result<()> {
    *x = x.checked_add(v).ok_or(FloorError::Overflow)?;
    Ok(())
}





pub struct SplitDone {
    pub paid: [u64; 4],
    pub holder: u64,

    pub creator_ref: [u64; 3],
}


pub(crate) fn split_books(l: &mut LaunchV2, b: &mut Book, legs: &[u64; 4], now: u64) -> Result<Option<SplitDone>> {
    if legs.iter().all(|&x| x == 0) {
        return Ok(None);
    }
    let (holder, creator_ref) = pay_ms(l, b, legs, now)?;
    Ok(Some(SplitDone { paid: *legs, holder, creator_ref }))
}




fn pay_ms(l: &mut LaunchV2, b: &mut Book, legs: &[u64; 4], now: u64) -> Result<(u64, [u64; 3])> {
    for i in 0..4 {
        add(&mut l.ms_booked[i], legs[i])?;
        add(&mut l.ms_paid[i], legs[i])?;
    }
    let (dust, creator_ref) = team_share_parts(l, legs[0], now)?;
    b.floor = b.floor.checked_add(dust as u128).ok_or(FloorError::Overflow)?;
    add(&mut l.holder_owed, legs[1])?;
    add(&mut l.platform_owed, legs[2])?;
    add(&mut l.cut_owed, legs[3])?;
    Ok((legs[1], creator_ref))
}







#[inline(never)]
pub fn add_holder_reward<'info>(launch: &AccountInfo<'info>, holder_book: &AccountInfo<'info>, hook: &AccountInfo<'info>, amount: u64, s_circ: u64, seeds: &[&[u8]], ea: &AccountInfo<'info>) -> Result<()> {
    if let Some(e) = step_holder_index(launch, holder_book, hook, amount, s_circ, seeds)? {
        self_cpi(ea, &e)?;
    }
    Ok(())
}



#[inline(never)]
pub fn step_holder_index<'info>(launch: &AccountInfo<'info>, holder_book: &AccountInfo<'info>, hook: &AccountInfo<'info>, amount: u64, s_circ: u64, seeds: &[&[u8]]) -> Result<Option<HolderIndexRolled>> {
    if amount == 0 {
        return Ok(None);
    }
    require_keys_eq!(*hook.key, floor_hook::ID, FloorError::HookAccountsMissing);
    let ix = floor_hook::ix::add_reward(launch.key, amount, s_circ);
    require_keys_eq!(ix.accounts[1].pubkey, *holder_book.key, FloorError::BadAccount);
    anchor_lang::solana_program::program::invoke_signed(&ix, &[launch.clone(), holder_book.clone(), hook.clone()], &[seeds])?;
    Ok(Some(holder_index_rolled(launch.key, holder_book)?))
}


pub(crate) fn holder_index_rolled(launch: &Pubkey, holder_book: &AccountInfo) -> Result<HolderIndexRolled> {
    use floor_hook::state::{B_CARRY, B_INDEX, B_W};
    let d = holder_book.try_borrow_data()?;
    let at = |o: usize, n: usize| d.get(o..o + n).ok_or(FloorError::BadAccount);
    Ok(HolderIndexRolled {
        launch: *launch,
        index: u128::from_le_bytes(at(B_INDEX, 16)?.try_into().unwrap()),
        w_matured: u64::from_le_bytes(at(B_W, 8)?.try_into().unwrap()),
        w_pending: 0,
        carry: u64::from_le_bytes(at(B_CARRY, 8)?.try_into().unwrap()),
    })
}





#[inline(never)]
pub fn holder_fee_w0(launch: &AccountLoader<LaunchV2>, holder_book: &AccountInfo, fee: u64) -> Result<u64> {
    if fee == 0 {
        return Ok(0);
    }
    if holder_w(&launch.key(), holder_book)? != 0 {
        return Ok(0);
    }
    let mut l = launch.load_mut()?;
    move_holder_fee_to_f(&mut l, fee)?;
    Ok(fee)
}



pub(crate) fn holder_w(launch: &Pubkey, holder_book: &AccountInfo) -> Result<u64> {
    require_keys_eq!(*holder_book.owner, floor_hook::ID, FloorError::BadAccount);
    require_keys_eq!(floor_hook::ix::add_reward(launch, 0, 0).accounts[1].pubkey, *holder_book.key, FloorError::BadAccount);
    let d = holder_book.try_borrow_data()?;
    let at = floor_hook::state::B_W;
    Ok(u64::from_le_bytes(d.get(at..at + 8).ok_or(FloorError::BadAccount)?.try_into().unwrap()))
}



pub(crate) fn ev_to_f(ev: &mut TradeV2, to_f: u64) {
    ev.floor = ev.floor.saturating_add(to_f);
    ev.bid_money = ev.bid_money.saturating_add(to_f);
}


pub(crate) fn move_holder_fee_to_f(l: &mut LaunchV2, fee: u64) -> Result<()> {
    l.holder_owed = l.holder_owed.checked_sub(fee).ok_or(FloorError::Overflow)?;
    add(&mut l.floor, fee)
}















pub fn book_fees(l: &mut LaunchV2, fees: &[u64; 5], refs: &TraderCtx, now: u64) -> Result<RefsBooked> {
    let (dust, creator) = team_share_parts(l, fees[1], now)?;
    add(&mut l.floor, dust)?;
    let t_og = trader_og(refs, now);
    let (to_trader, rest) = m(floor_math::v2::team::platform_legs_og(fees[2] as u128, refs.tiers, t_og))?;
    add(&mut l.platform_owed, to64(rest)?)?;
    add(&mut l.cut_owed, fees[3])?;
    add(&mut l.holder_owed, fees[4])?;
    let c_og = creator_og(l, now);
    let og = (0..3).fold(0u8, |a, i| a | ((t_og[i] && refs.tiers[i]) as u8) << i | ((c_og[i] && l.creator_ref[i] != Pubkey::default()) as u8) << (i + 3));
    let trader = [to64(to_trader[0])?, to64(to_trader[1])?, to64(to_trader[2])?];
    let wallet = if trader != [0; 3] { refs.wallet } else { Pubkey::default() };
    Ok(RefsBooked { trader, creator, og, wallet })
}





#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefsBooked {
    pub trader: [u64; 3],
    pub creator: [u64; 3],
    pub og: u8,
    pub wallet: Pubkey,
}

impl RefsBooked {

    pub fn creator_sum(&self) -> u64 {
        self.creator.iter().sum()
    }
}


fn trader_og(refs: &TraderCtx, now: u64) -> [bool; 3] {
    refs.og_until.map(|u| floor_math::v2::team::og_live(u, now))
}


fn creator_og(l: &LaunchV2, now: u64) -> [bool; 3] {
    l.creator_ref_og_until.map(|u| floor_math::v2::team::og_live(u as u64, now))
}





fn team_share_parts(l: &mut LaunchV2, amount: u64, now: u64) -> Result<(u64, [u64; 3])> {
    let present = l.creator_ref.map(|k| k != Pubkey::default());
    let (refs, rest) = m(floor_math::v2::team::creator_legs_og(amount as u128, present, creator_og(l, now)))?;
    let mut to_refs = [0u64; 3];
    for i in 0..3 {
        to_refs[i] = to64(refs[i])?;
        add(&mut l.creator_ref_owed[i], to_refs[i])?;
    }
    Ok((slot_parts(l, to64(rest)?)?, to_refs))
}


fn slot_parts(l: &mut LaunchV2, amount: u64) -> Result<u64> {
    if amount == 0 {
        return Ok(0);
    }
    if l.slot_weight_ppb.iter().all(|&w| w == 0) {
        add(&mut l.creator_owed, amount)?;
        return Ok(0);
    }
    let (parts, dust) = m(floor_math::v2::team::split_members(amount as u128, &l.slot_weight_ppb))?;
    for (i, p) in parts.iter().enumerate() {
        let v = to64(*p)?;
        add(&mut l.slot_owed[i], v)?;
        add(&mut l.slot_owed_total, v)?;
    }
    to64(dust)
}


pub(crate) fn snapshot(l: &LaunchV2, b: &Book) -> (u64, u64) {

    let cushion = u64::try_from(b.ck_money()).unwrap_or(u64::MAX);

    let s_circ = floor_math::v2::supply::s_circ(b, floor_math::v2::supply::Supply { live: l.supply, dead: l.dead_tokens }).unwrap_or(0);
    (cushion, s_circ)
}


pub(crate) fn bid_money64(b: &Book) -> u64 {
    u64::try_from(b.bid_money()).unwrap_or(u64::MAX)
}


pub struct Done {

    pub split: Option<SplitDone>,
    pub ev: TradeV2,
    pub to_ref: [u64; 3],

    pub ref_ev: Option<RefSlices>,
    pub refund: u64,
    pub out: u64,
    pub bump: u8,
    pub graduated: Option<Graduated>,
}



#[inline(never)]
pub(crate) fn buy_books(l: &mut LaunchV2, b: &mut Book, gross: u64, min_out: u64, walk_steps: u8, now: u64) -> Result<(Option<SplitDone>, floor_math::v2::trade::BookBuy)> {
    let mut undo = Box::new(Undo::EMPTY);
    let r = m(floor_math::v2::trade::buy_steps_with(b, &split_row(l), supply_of(l), gross as u128, min_out, walk_steps, &mut undo))?;

    drop(undo);
    cu!("v2 buy: walk, split, re-lay");

    let mut legs = [0u64; 4];
    for (x, &y) in legs.iter_mut().zip(r.split.booked.iter()) {
        *x = u64::try_from(y).map_err(|_| error!(FloorError::Overflow))?;
    }
    Ok((split_books(l, b, &legs, now)?, r))
}


#[inline(never)]
pub(crate) fn sell_books(l: &LaunchV2, b: &mut Book, tokens: u64, min_out: u64) -> Result<floor_math::v2::trade::BookSell> {
    let mut undo = Box::new(Undo::EMPTY);
    m(floor_math::v2::trade::sell_with(b, &split_row(l), supply_of(l), tokens, min_out as u128, &mut undo))
}



#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn market_buy(launch: &AccountLoader<LaunchV2>, mint_supply: u64, trader: Pubkey, gross: u64, min_out: u64, clock: &Clock, refs: &TraderCtx, kind: u8, walk_steps: u8) -> Result<Box<Done>> {
    cu!("v2 buy: start");
    let mut l = launch.load_mut()?;

    sync_supply(&mut l, mint_supply)?;
    let mut b = load_book(&l);
    cu!("v2 buy: book loaded");
    let now = now_of(clock);
    let (split, r) = buy_books(&mut l, &mut b, gross, min_out, walk_steps, now)?;
    store_book(&mut l, &b)?;
    if r.graduated_now {


        l.window_raised = to64(r.bonding_money)?;
    }
    cu!("v2 buy: book stored");
    let fees = fees64(&r.fees)?;
    let (net, refund) = (to64(r.net)?, to64(r.refund)?);
    let booked = book_fees(&mut l, &fees, refs, now)?;
    let (to_ref, creator_ref) = (booked.trader, booked.creator_sum());
    l.last_ts = clock.unix_timestamp;
    l.volume_buy = l.volume_buy.saturating_add(gross - refund);
    l.trades = l.trades.saturating_add(1);
    let graduated = if r.graduated_now {
        l.graduated_slot = clock.slot;
        Some(Graduated {
            launch: launch.key(),
            window_price_x64: floor_math::v2::sqrt::price_x64(l.sqrt_f),
            window_raised: l.window_raised,
            window_tokens: l.rng_tokens[0],
            slot: clock.slot,
            ts: clock.unix_timestamp,
            price_x64: floor_math::v2::sqrt::price_x64(l.sqrt_p),
        })
    } else {
        None
    };
    let (cushion, s_circ) = snapshot(&l, &b);
    cu!("v2 buy: snapshot");
    let ev = TradeV2 {
        launch: launch.key(),
        trader: trader,
        is_buy: true,
        quote_gross: gross,
        quote_net: net,
        refund,
        tokens: r.tokens,
        fees,
        trader_ref: to_ref.iter().sum(),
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
        kind,
        creator_ref,

        recipient: trader,
        bid_money: bid_money64(&b),
        ms_paid: split.as_ref().map_or([0; 4], |s| s.paid),
    };
    cu!("v2 buy: event built");
    let ref_ev = ref_slices(launch.key(), trader, &booked, split.as_ref().map_or([0; 3], |s| s.creator_ref));
    Ok(Box::new(Done { split, ev, to_ref, ref_ev, refund, out: r.tokens, bump: l.bump, graduated }))
}


#[inline(never)]
fn market_sell(a: &TradeV2Accounts, tokens: u64, min_out: u64, clock: &Clock, refs: &TraderCtx) -> Result<Box<Done>> {
    let mut l = a.launch.load_mut()?;
    sync_supply(&mut l, a.base_mint.supply)?;
    let mut b = load_book(&l);
    let r = sell_books(&l, &mut b, tokens, min_out)?;
    store_book(&mut l, &b)?;
    let fees = fees64(&r.fees)?;
    let (gross, out) = (to64(r.gross)?, to64(r.out)?);
    let booked = book_fees(&mut l, &fees, refs, now_of(clock))?;
    let (to_ref, creator_ref) = (booked.trader, booked.creator_sum());
    l.last_ts = clock.unix_timestamp;
    l.volume_sell = l.volume_sell.saturating_add(gross);
    l.trades = l.trades.saturating_add(1);
    let (cushion, s_circ) = snapshot(&l, &b);
    let ev = TradeV2 {
        launch: a.launch.key(),
        trader: a.trader.key(),
        is_buy: false,
        quote_gross: gross,
        quote_net: out,
        refund: 0,
        tokens: r.tokens_in - r.unfilled,
        fees,
        trader_ref: to_ref.iter().sum(),
        from_resale: 0,
        from_first: 0,
        unfilled: r.unfilled,
        sqrt_before: r.sqrt_before,
        sqrt_after: r.sqrt_after,
        sqrt_f: l.sqrt_f,
        floor: l.floor,
        cushion,
        s_circ,
        steps: r.steps,
        budget_hit: r.unfilled > 0,
        slot: clock.slot,
        ts: clock.unix_timestamp,
        kind: TRADE_KIND_ORDINARY,
        creator_ref,
        recipient: a.trader_quote.owner,
        bid_money: bid_money64(&b),
        ms_paid: [0; 4],
    };
    let ref_ev = ref_slices(a.launch.key(), a.trader.key(), &booked, [0; 3]);
    Ok(Box::new(Done { split: None, ev, to_ref, ref_ev, refund: 0, out, bump: l.bump, graduated: None }))
}


pub(crate) fn now_of(clock: &Clock) -> u64 {
    clock.unix_timestamp.max(0) as u64
}



pub(crate) fn ref_slices(launch: Pubkey, trader: Pubkey, b: &RefsBooked, ms_creator: [u64; 3]) -> Option<RefSlices> {
    let creator_parts = [0, 1, 2].map(|i| b.creator[i].saturating_add(ms_creator[i]));
    let ref_wallet = if b.trader != [0; 3] { b.wallet } else { Pubkey::default() };
    (b.trader != [0; 3] || creator_parts != [0; 3]).then_some(RefSlices { launch, trader, trader_parts: b.trader, creator_parts, og: b.og, ref_wallet })
}


#[inline(never)]
pub(crate) fn emit_trade_events(ea: &AccountInfo, d: &Done) -> Result<()> {
    emit_trade_events_as(ea, d, false)
}



#[inline(never)]
pub(crate) fn emit_trade_events_as(ea: &AccountInfo, d: &Done, genesis: bool) -> Result<()> {
    if genesis {
        self_cpi(ea, &crate::v2::events::GenesisRaiseBought { trade: d.ev })?;
    } else {
        self_cpi(ea, &d.ev)?;
    }
    if let Some(r) = &d.ref_ev {
        self_cpi(ea, r)?;
    }
    if let Some(g) = &d.graduated {
        self_cpi(ea, g)?;
    }
    Ok(())
}


fn pay_refs<'info>(a: &TradeV2Accounts<'info>, rem: &[AccountInfo<'info>], to_ref: [u64; 3], seeds: &[&[u8]]) -> Result<()> {
    let refs: u64 = to_ref.iter().sum();
    if refs == 0 {
        return Ok(());
    }
    let rv = a.escrow.as_ref().ok_or(FloorError::BadAccount)?.to_account_info();
    let before = token_amount(&rv)?;

    let x = ref_extras(rem).ok_or(FloorError::HookAccountsMissing)?;
    quote_transfer_x(a, (!x.is_empty()).then_some(x), &a.quote_vault.to_account_info(), &rv, &a.launch.to_account_info(), refs, Some(&[seeds]))?;
    credit_ref(a, trim_slices(to_ref, token_amount(&rv)?.saturating_sub(before)))
}

pub fn buy_v2<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, amount: u64, min_out: u64) -> Result<()> {
    require!(amount > 0, FloorError::NothingToDo);
    run_buy(ctx, amount, min_out)
}


pub fn buy_from_balance_v2<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, keep: u64, min_out: u64) -> Result<()> {
    let amount = above_keep(ctx.accounts.trader_quote.amount, keep)?;
    run_buy(ctx, amount, min_out)
}

pub fn sell_v2<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, tokens: u64, min_out: u64) -> Result<()> {
    run_sell(ctx, tokens, min_out)
}


pub fn sell_from_balance_v2<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, keep: u64, min_out: u64) -> Result<()> {
    let tokens = above_keep(ctx.accounts.trader_base.amount, keep)?;
    run_sell(ctx, tokens, min_out)
}

fn run_buy<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, amount: u64, min_out: u64) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let extras = hook_extras(rem)?;
    let who = traders(a, rem, true);
    if let Some(e) = open_from_link(a, rem, &who)? {
        emit_event!(ctx, e);
    }
    let (tctx, _) = referral(a, rem, &who);
    let clock = Clock::get()?;
    let fee = transfer_fee(&a.quote_mint.to_account_info().try_borrow_data()?, clock.epoch, amount);
    require!(fee < amount, FloorError::QuoteTransferShort);
    cu!("v2 buy: accounts");
    let mut d = market_buy(&a.launch, a.base_mint.supply, a.trader.key(), amount - fee, min_out, &clock, &tctx, TRADE_KIND_ORDINARY, floor_math::v2::book::SOL_BUY_WALK_STEPS)?;
    d.ev.recipient = a.trader_base.owner;

    let tier1 = if tctx.tiers[0] { a.trader_ref.as_ref().and_then(|t| tier1_of(&t.to_account_info())) } else { None };
    crate::v2::instructions::deal_escrow_v3::count_ref_volume(rem, &a.launch.key(), tier1, d.ev.quote_gross, d.refund);
    cu!("v2 buy: ref volume");
    let base_mint = a.base_mint.key();
    let bump = [d.bump];
    let seeds: &[&[u8]] = &[LAUNCH_SEED, base_mint.as_ref(), &bump];
    let qv = a.quote_vault.to_account_info();
    let tq = a.trader_quote.to_account_info();
    let la = a.launch.to_account_info();
    quote_transfer(a, rem, &tq, &qv, &a.trader.to_account_info(), amount, None)?;
    pay_refs(a, rem, d.to_ref, seeds)?;
    quote_transfer(a, rem, &qv, &tq, &la, d.refund, Some(&[seeds]))?;
    cu!("v2 buy: quote transfers");


    let to_f = holder_fee_w0(&a.launch, &extras[2], d.ev.fees[4])?;
    let rolled = step_holder_index(&la, &extras[2], &extras[5], holder_reward(&d) - to_f, d.ev.s_circ, seeds)?;
    ev_to_f(&mut d.ev, to_f);
    cu!("v2 buy: holder reward");
    floor_hook::cpi::transfer_checked(&a.base_token_program.to_account_info(), &a.token_vault.to_account_info(), &a.base_mint.to_account_info(), &a.trader_base.to_account_info(), &la, extras, d.out, a.base_mint.decimals, &[seeds])?;
    cu!("v2 buy: base transfer (hook)");
    emit_trade_events(&ctx.accounts.event_authority, &d)?;
    if let Some(r) = rolled {
        self_cpi(&ctx.accounts.event_authority, &r)?;
    }
    cu!("v2 buy: events");
    Ok(())
}


pub(crate) fn holder_reward(d: &Done) -> u64 {
    d.ev.fees[4].saturating_add(d.split.as_ref().map_or(0, |s| s.holder))
}

fn run_sell<'info>(ctx: Context<'info, TradeV2Accounts<'info>>, tokens: u64, min_out: u64) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let extras = hook_extras(rem)?;
    let who = traders(a, rem, false);
    if let Some(e) = open_from_link(a, rem, &who)? {
        emit_event!(ctx, e);
    }

    require!(tokens <= a.trader_base.amount, FloorError::SellTooLarge);
    let (tctx, _) = referral(a, rem, &who);
    let clock = Clock::get()?;
    let mut d = market_sell(a, tokens, min_out, &clock, &tctx)?;
    let base_mint = a.base_mint.key();
    let bump = [d.bump];
    let seeds: &[&[u8]] = &[LAUNCH_SEED, base_mint.as_ref(), &bump];
    let la = a.launch.to_account_info();

    floor_hook::cpi::transfer_checked(&a.base_token_program.to_account_info(), &a.trader_base.to_account_info(), &a.base_mint.to_account_info(), &a.token_vault.to_account_info(), &a.trader.to_account_info(), extras, d.ev.tokens, a.base_mint.decimals, &[])?;
    quote_transfer(a, rem, &a.quote_vault.to_account_info(), &a.trader_quote.to_account_info(), &la, d.out, Some(&[seeds]))?;
    pay_refs(a, rem, d.to_ref, seeds)?;
    let to_f = holder_fee_w0(&a.launch, &extras[2], d.ev.fees[4])?;
    add_holder_reward(&la, &extras[2], &extras[5], d.ev.fees[4] - to_f, d.ev.s_circ, seeds, &ctx.accounts.event_authority)?;
    ev_to_f(&mut d.ev, to_f);

    let closed = crate::v2::instructions::holder::close_emptied(&a.launch, &extras[2], &extras[3], &a.trader.to_account_info(), &a.trader_base.to_account_info(), &a.quote_vault.to_account_info(), &a.trader_quote.to_account_info(), &a.quote_mint.to_account_info(), &a.quote_token_program.to_account_info(), &extras[5], &base_mint, quote_extras(rem))?;
    emit_trade_events(&ctx.accounts.event_authority, &d)?;
    if let Some(e) = closed {
        emit_event!(ctx, e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed_launch() -> Box<LaunchV2> {
        unsafe { Box::<LaunchV2>::new_zeroed().assume_init() }
    }

    fn tiers(t: [bool; 3]) -> TraderCtx {
        TraderCtx { tiers: t, ..TraderCtx::default() }
    }



    #[test]
    fn the_fee_legs_go_to_their_buckets() {
        let mut l = zeroed_launch();
        l.creator_ref = [Pubkey::new_unique(), Pubkey::new_unique(), Pubkey::default()];
        l.slot_weight_ppb[0] = 600_000_000;
        l.slot_weight_ppb[1] = 400_000_000;
        let b = book_fees(&mut l, &[7, 10_000, 10_000, 333, 444], &tiers([true, true, false]), 1).unwrap();
        assert_eq!(l.creator_ref_owed, [800, 140, 0]);

        assert_eq!((b.creator, b.creator_sum()), ([800, 140, 0], 940));
        assert_eq!(l.slot_owed[0] + l.slot_owed[1] + l.floor, 10_000 - 940);
        assert_eq!(l.slot_owed_total, l.slot_owed[0] + l.slot_owed[1]);
        assert_eq!(b.trader, [2_400, 420, 0]);
        assert_eq!(l.platform_owed, 10_000 - 2_820);
        assert_eq!((l.cut_owed, l.holder_owed, l.creator_owed), (333, 444, 0));
        assert_eq!(b.og, 0);

        let mut l = zeroed_launch();
        assert_eq!(book_fees(&mut l, &[0, 100, 0, 0, 0], &tiers([false; 3]), 1).unwrap().creator_sum(), 0);
        assert_eq!((l.creator_owed, l.slot_owed_total, l.platform_owed), (100, 0, 0));
    }



    #[test]
    fn each_tier_is_paid_by_its_own_og_window() {
        let mut l = zeroed_launch();
        l.creator_ref = [Pubkey::new_unique(), Pubkey::new_unique(), Pubkey::new_unique()];
        l.creator_ref_og_until = [0, 500, 0];
        let refs = TraderCtx { tiers: [true; 3], og_until: [500, 0, 500], ..TraderCtx::default() };
        let b = book_fees(&mut l, &[0, 10_000, 10_000, 0, 0], &refs, 499).unwrap();
        assert_eq!(b.trader, [4_000, 420, 300]);
        assert_eq!(b.creator, [800, 420, 60]);
        assert_eq!(b.og, 0b010_101);
        assert_eq!(l.platform_owed, 10_000 - 4_720);

        let mut l2 = zeroed_launch();
        l2.creator_ref = l.creator_ref;
        l2.creator_ref_og_until = l.creator_ref_og_until;
        let b = book_fees(&mut l2, &[0, 10_000, 10_000, 0, 0], &refs, 500).unwrap();
        assert_eq!((b.trader, b.creator, b.og), ([2_400, 420, 180], [800, 140, 60], 0));

        let mut l3 = zeroed_launch();
        let b = book_fees(&mut l3, &[0, 0, 10_000, 0, 0], &TraderCtx { tiers: [false; 3], og_until: [500; 3], ..TraderCtx::default() }, 1).unwrap();
        assert_eq!((b.trader, b.og, l3.platform_owed), ([0; 3], 0, 10_000));
        assert!(ref_slices(Pubkey::default(), Pubkey::default(), &b, [0; 3]).is_none());
    }



    #[test]
    fn ref_slices_name_the_wallet_whose_trader_referrers_were_paid() {
        let (launch, signer, wallet) = (Pubkey::new_unique(), Pubkey::new_unique(), Pubkey::new_unique());
        let refs = TraderCtx { tiers: [true, true, false], wallet, ..TraderCtx::default() };

        let mut l = zeroed_launch();
        let b = book_fees(&mut l, &[0, 0, 10_000, 0, 0], &refs, 1).unwrap();
        assert_eq!((b.trader, b.wallet), ([2_400, 420, 0], wallet));
        let e = ref_slices(launch, signer, &b, [0; 3]).expect("trader parts emit");
        assert_eq!((e.trader, e.trader_parts, e.creator_parts, e.ref_wallet), (signer, [2_400, 420, 0], [0; 3], wallet));

        let mut l = zeroed_launch();
        l.creator_ref = [Pubkey::new_unique(), Pubkey::default(), Pubkey::default()];
        let b = book_fees(&mut l, &[0, 10_000, 0, 0, 0], &refs, 1).unwrap();
        assert_eq!((b.trader, b.creator, b.wallet), ([0; 3], [800, 0, 0], Pubkey::default()));
        let e = ref_slices(launch, signer, &b, [0; 3]).expect("creator parts emit");
        assert_eq!((e.trader_parts, e.creator_parts, e.ref_wallet), ([0; 3], [800, 0, 0], Pubkey::default()));
        let e = ref_slices(launch, signer, &RefsBooked::default(), [5, 0, 0]).expect("a Team Milestone's creator part emits");
        assert_eq!((e.creator_parts, e.ref_wallet), ([5, 0, 0], Pubkey::default()));


        let mut l = zeroed_launch();
        l.creator_ref = [Pubkey::new_unique(), Pubkey::default(), Pubkey::default()];
        let cleared = TraderCtx { tiers: [false; 3], ..refs };
        let b = book_fees(&mut l, &[0, 10_000, 10_000, 0, 0], &cleared, 1).unwrap();
        assert_eq!(ref_slices(launch, signer, &b, [0; 3]).map(|e| (e.trader_parts, e.ref_wallet)), Some(([0; 3], Pubkey::default())));
    }


    #[test]
    fn a_holder_fee_at_w0_joins_f() {
        let mut l = zeroed_launch();
        book_fees(&mut l, &[0, 0, 0, 0, 444], &tiers([false; 3]), 1).unwrap();
        l.holder_owed += 10;
        move_holder_fee_to_f(&mut l, 444).unwrap();
        assert_eq!((l.holder_owed, l.floor), (10, 444));
        assert!(move_holder_fee_to_f(&mut l, 11).is_err());
    }


    #[test]
    fn the_trade_cushion_is_ck_money_and_bid_money_f_c_k() {
        let mut l = zeroed_launch();
        l.n_bands = 3;
        l.band_money[..3].copy_from_slice(&[10, 20, 30]);
        l.band_f[..3].copy_from_slice(&[1, 2, 3]);
        (l.floor, l.ck_at_f) = (1_000, 7);
        let b = crate::v2::book_io::load_book(&l);
        assert_eq!(snapshot(&l, &b).0, 60 - 6 + 7);
        assert_eq!(bid_money64(&b), 1_060);
    }

    #[test]
    fn math_errors_keep_v1s_codes() {
        let e = |x| m::<()>(Err(x)).unwrap_err();
        assert_eq!(e(floor_math::MathError::SlippageExceeded), FloorError::SlippageExceeded.into());
        assert_eq!(e(floor_math::MathError::NothingToDo), FloorError::NothingToDo.into());
        assert_eq!(e(floor_math::MathError::BookEmpty), FloorError::MathFailed.into());
    }
}
