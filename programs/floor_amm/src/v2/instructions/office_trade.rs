













use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};
use floor_math::v2::office::{self as of, OfficeError};

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::events::{emit_event, self_cpi};
use crate::instructions::util::{ata, token_amount, transfer_fee};
use crate::v2::book_io::{load_book, store_book};
use crate::v2::events::TradeV2;
use crate::v2::instructions::deal_escrow::create_ata;
use crate::v2::instructions::office::{controller_of, member_of, ofc64, office_mut, om, pool_value, OfficeBuy, OfficeSell};
use crate::v2::instructions::office_state::{OfficePosition, OFFICE_SEED};
use crate::v2::instructions::sync_burns::sync_supply;
use crate::v2::instructions::trade::{add_holder_reward, step_holder_index, bid_money64, book_fees, emit_trade_events, ev_to_f, fees64, hook_extras_at, holder_fee_w0, holder_reward, market_buy, sell_books, snapshot, Done, TRADE_KIND_ORDINARY};
use crate::v2::state::LaunchV2;

#[event_cpi]
#[derive(Accounts)]
pub struct OfficeTrade<'info> {

    #[account(mut)]
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office: UncheckedAccount<'info>,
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
    /// CHECK:
    #[account(mut)]
    pub pool_base: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub pool_quote: UncheckedAccount<'info>,
    pub base_token_program: Program<'info, Token2022>,
    #[account(address = launch.load()?.quote_token_program @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


fn check_pool_atas(a: &OfficeTrade) -> Result<()> {
    let o = a.office.key();
    require_keys_eq!(a.pool_base.key(), ata(&o, &a.base_mint.key(), &anchor_spl::token_2022::ID), FloorError::BadAccount);
    require_keys_eq!(a.pool_quote.key(), ata(&o, &a.quote_mint.key(), &a.quote_token_program.key()), FloorError::BadAccount);
    Ok(())
}


#[allow(clippy::too_many_arguments)]
fn quote_move<'info>(a: &OfficeTrade<'info>, x: Option<&[AccountInfo<'info>]>, from: &AccountInfo<'info>, to: &AccountInfo<'info>, auth: &AccountInfo<'info>, amount: u64, seeds: &[&[&[u8]]]) -> Result<()> {
    crate::v2::books::quote_out(&a.quote_token_program.to_account_info(), from, &a.quote_mint.to_account_info(), to, auth, x.is_some(), x, amount, a.quote_mint.decimals, seeds)
}


fn quote_six<'a, 'info>(a: &OfficeTrade<'info>, rem: &'a [AccountInfo<'info>], at: usize) -> Result<Option<&'a [AccountInfo<'info>]>> {
    if crate::v2::books::quote_hooked(&a.quote_mint.to_account_info()) {
        Ok(Some(hook_extras_at(rem, at)?))
    } else {
        Ok(None)
    }
}



pub fn office_buy<'info>(ctx: Context<'info, OfficeTrade<'info>>, gross: u64, min_tokens: u64) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    check_pool_atas(a)?;
    let me = a.signer.key();
    let base_mint = a.base_mint.key();
    let (id, bump, n) = {
        let o = office_mut(&a.office)?;
        let i = member_of(&o, &me)?;
        require_keys_eq!(a.quote_mint.key(), o.quote_mint, FloorError::OfficeWrongQuote);
        let n = o.n_positions as usize;
        let at = o.position_at(&base_mint, &me);
        om(of::check_positions(n, at.is_none()))?;
        let open = o.open_cost(&me).ok_or(FloorError::OfficeOverflow)?;
        let v = pool_value(&o, rem, 0)?;
        om(of::check_buy(o.members[i].share_bps, open, gross as u128, o.cash, v))?;
        (o.office_id, o.bump, n)
    };
    let extras = hook_extras_at(rem, 2 * n)?;
    let qx = quote_six(a, rem, 2 * n + floor_hook::cpi::EXTRAS)?;
    let oi = a.office.to_account_info();
    let t22 = a.base_token_program.to_account_info();
    let mi = a.base_mint.to_account_info();
    create_ata(&a.associated_token_program.to_account_info(), &a.signer.to_account_info(), &a.pool_base.to_account_info(), &oi, &mi, &a.system_program.to_account_info(), &t22)?;
    let clock = Clock::get()?;
    let fee = transfer_fee(&a.quote_mint.to_account_info().try_borrow_data()?, clock.epoch, gross);
    require!(fee < gross, FloorError::QuoteTransferShort);
    let mut d = market_buy(&a.launch, a.base_mint.supply, oi.key(), gross - fee, min_tokens, &clock, &crate::market::TraderCtx::default(), TRADE_KIND_ORDINARY, floor_math::v2::book::SOL_BUY_WALK_STEPS)?;
    d.ev.recipient = oi.key();
    let lb = [d.bump];
    let lseeds: &[&[u8]] = &[LAUNCH_SEED, base_mint.as_ref(), &lb];
    let ob = [bump];
    let oseeds: &[&[u8]] = &[OFFICE_SEED, &id, &ob];
    let (qv, pq, la) = (a.quote_vault.to_account_info(), a.pool_quote.to_account_info(), a.launch.to_account_info());
    let cash_before = token_amount(&pq)?;
    quote_move(a, qx, &pq, &qv, &oi, gross, &[oseeds])?;
    if d.refund > 0 {
        quote_move(a, qx, &qv, &pq, &la, d.refund, &[lseeds])?;
    }
    let spent = cash_before.checked_sub(token_amount(&pq)?).ok_or(FloorError::OfficeOverflow)?;
    let to_f = holder_fee_w0(&a.launch, &extras[2], d.ev.fees[4])?;
    let rolled = step_holder_index(&la, &extras[2], &extras[5], holder_reward(&d) - to_f, d.ev.s_circ, lseeds)?;
    ev_to_f(&mut d.ev, to_f);
    floor_hook::cpi::transfer_checked(&t22, &a.token_vault.to_account_info(), &mi, &a.pool_base.to_account_info(), &la, extras, d.out, a.base_mint.decimals, &[lseeds])?;
    {
        let mut o = office_mut(&a.office)?;

        o.cash = o.cash.checked_sub(spent as u128).ok_or_else(|| crate::v2::instructions::office::office_err(OfficeError::NoCash))?;
        let k = match o.position_at(&base_mint, &me) {
            Some(k) => k,
            None => {
                let k = o.n_positions as usize;
                o.positions[k] = OfficePosition { base_mint, buyer: me, ..Default::default() };
                o.n_positions += 1;
                k
            }
        };
        let p = &mut o.positions[k];
        p.tokens = p.tokens.checked_add(d.out).ok_or(FloorError::OfficeOverflow)?;
        p.cost = p.cost.checked_add(spent as u128).ok_or(FloorError::OfficeOverflow)?;
    }
    emit_trade_events(&ctx.accounts.event_authority, &d)?;
    if let Some(r) = rolled {
        self_cpi(&ctx.accounts.event_authority, &r)?;
    }
    emit_event!(ctx, OfficeBuy { office_id: id, buyer: me, launch: la.key(), gross, tokens: d.out, refund: d.refund });
    Ok(())
}




#[inline(never)]
fn market_sell(a: &OfficeTrade, tokens: u64, min_out: u64, clock: &Clock) -> Result<Box<Done>> {
    let mut l = a.launch.load_mut()?;
    sync_supply(&mut l, a.base_mint.supply)?;
    let mut b = load_book(&l);
    let r = sell_books(&l, &mut b, tokens, min_out)?;
    store_book(&mut l, &b)?;
    let fees = fees64(&r.fees)?;
    let (gross, out) = (crate::v2::instructions::trade::to64(r.gross)?, crate::v2::instructions::trade::to64(r.out)?);

    let booked = book_fees(&mut l, &fees, &crate::market::TraderCtx::default(), crate::v2::instructions::trade::now_of(clock))?;
    let (to_ref, creator_ref) = (booked.trader, booked.creator_sum());
    l.last_ts = clock.unix_timestamp;
    l.volume_sell = l.volume_sell.saturating_add(gross);
    l.trades = l.trades.saturating_add(1);
    let (cushion, s_circ) = snapshot(&l, &b);
    let ev = TradeV2 {
        launch: a.launch.key(),
        trader: a.office.key(),
        is_buy: false,
        quote_gross: gross,
        quote_net: out,
        refund: 0,
        tokens: r.tokens_in - r.unfilled,
        fees,
        trader_ref: 0,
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
        recipient: a.office.key(),
        bid_money: bid_money64(&b),
        ms_paid: [0; 4],
    };
    let ref_ev = crate::v2::instructions::trade::ref_slices(a.launch.key(), a.office.key(), &booked, [0; 3]);
    Ok(Box::new(Done { split: None, ev, to_ref, ref_ev, refund: 0, out, bump: l.bump, graduated: None }))
}

pub fn office_sell<'info>(ctx: Context<'info, OfficeTrade<'info>>, buyer: Pubkey, tokens: u64, min_out: u64) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    check_pool_atas(a)?;
    let me = a.signer.key();
    let base_mint = a.base_mint.key();
    let (id, bump) = {
        let o = office_mut(&a.office)?;

        let seller_ok = (me == buyer && o.member_at(&me).is_some()) || controller_of(&o, &me).is_ok();
        require!(seller_ok, FloorError::OfficeNotSeller);
        let k = o.position_at(&base_mint, &buyer).ok_or(FloorError::OfficeNotHeld)?;
        om(if tokens == 0 { Err(OfficeError::ZeroAmount) } else if tokens > o.positions[k].tokens { Err(OfficeError::NotHeld) } else { Ok(()) })?;
        (o.office_id, o.bump)
    };
    let extras = hook_extras_at(rem, 0)?;
    let qx = quote_six(a, rem, floor_hook::cpi::EXTRAS)?;
    let clock = Clock::get()?;
    let mut d = market_sell(a, tokens, min_out, &clock)?;
    let lb = [d.bump];
    let lseeds: &[&[u8]] = &[LAUNCH_SEED, base_mint.as_ref(), &lb];
    let ob = [bump];
    let oseeds: &[&[u8]] = &[OFFICE_SEED, &id, &ob];
    let (oi, la, pq) = (a.office.to_account_info(), a.launch.to_account_info(), a.pool_quote.to_account_info());
    let sold = d.ev.tokens;
    floor_hook::cpi::transfer_checked(&a.base_token_program.to_account_info(), &a.pool_base.to_account_info(), &a.base_mint.to_account_info(), &a.token_vault.to_account_info(), &oi, extras, sold, a.base_mint.decimals, &[oseeds])?;
    let before = token_amount(&pq)?;
    quote_move(a, qx, &a.quote_vault.to_account_info(), &pq, &la, d.out, &[lseeds])?;
    let got = token_amount(&pq)?.checked_sub(before).ok_or(FloorError::OfficeOverflow)?;
    let to_f = holder_fee_w0(&a.launch, &extras[2], d.ev.fees[4])?;
    add_holder_reward(&la, &extras[2], &extras[5], d.ev.fees[4] - to_f, d.ev.s_circ, lseeds, &ctx.accounts.event_authority)?;
    ev_to_f(&mut d.ev, to_f);
    {
        let mut o = office_mut(&a.office)?;
        o.cash = o.cash.checked_add(got as u128).ok_or(FloorError::OfficeOverflow)?;
        let k = o.position_at(&base_mint, &buyer).ok_or(FloorError::OfficeNotHeld)?;
        let p = &mut o.positions[k];
        let shed = om(of::cost_release(p.cost, p.tokens, sold))?;
        p.cost -= shed;
        p.tokens -= sold;
        if p.tokens == 0 {
            o.remove_position(k);
        }
    }
    emit_trade_events(&ctx.accounts.event_authority, &d)?;
    emit_event!(ctx, OfficeSell { office_id: id, seller: me, buyer, launch: la.key(), tokens: sold, out: ofc64(got as u128)?, unfilled: d.ev.unfilled });
    Ok(())
}
