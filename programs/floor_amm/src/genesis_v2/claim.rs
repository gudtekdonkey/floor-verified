




use anchor_lang::prelude::*;
use anchor_lang::system_program::{self, Transfer};
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token::Token;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::Mint;

use super::ix::{hooked, position_of};
use crate::constants::*;
use crate::errors::FloorError;
use crate::events::emit_event;
use crate::genesis::{GenesisClaimed, GenesisRefundOwed, GenesisWagmiClaimed, GenesisWagmiDustSwept, GENESIS_VAULT, USDC_MINT};
use crate::instructions::genesis_wagmi::wagmi_claim;
use crate::instructions::util::{ata, token_amount, transfer};
use crate::state::*;
use crate::v2::book_io::load_book;
use crate::v2::events::TradeV2;
use crate::v2::instructions::create::FLOOR_HOOK_ID;
use crate::v2::instructions::trade::{snapshot, TRADE_KIND_GENESIS_OVERFLOW_SHARE, TRADE_KIND_GENESIS_SHARE};
use crate::v2::state::{LaunchV2, LAUNCH_V2_SIZE};


fn frozen(ai: &AccountInfo) -> bool {
    ai.try_borrow_data().map(|d| d.len() > 108 && d[108] == 2).unwrap_or(false)
}


fn lands(to: &AccountInfo, amount: u64) -> Result<bool> {
    let min = Rent::get()?.minimum_balance(to.data_len());
    Ok(to.lamports().checked_add(amount).is_some_and(|after| after >= min))
}


fn open_ata<'info>(payer: &AccountInfo<'info>, dest: &AccountInfo<'info>, authority: &AccountInfo<'info>, mint: &AccountInfo<'info>, system: &AccountInfo<'info>, program: &AccountInfo<'info>, ata_program: &AccountInfo<'info>) -> Result<()> {
    if !dest.data_is_empty() {
        return Ok(());
    }
    associated_token::create_idempotent(CpiContext::new(
        ata_program.key(),
        associated_token::Create { payer: payer.clone(), associated_token: dest.clone(), authority: authority.clone(), mint: mint.clone(), system_program: system.clone(), token_program: program.clone() },
    ))
}



fn part(c: u64, raised: u64, total: u64) -> Result<u64> {
    Ok(wagmi_claim(c, raised, total, 0)?.0)
}






#[inline(never)]
fn share_trade(launch: &AccountInfo, wallet: Pubkey, gross: u64, fees: [u64; 5], tokens: u64, sqrt: Option<u128>, kind: u8) -> Result<Box<TradeV2>> {
    let d = launch.try_borrow_data()?;
    require!(d.len() >= 8 + LAUNCH_V2_SIZE && d[..8] == *LaunchV2::DISCRIMINATOR, FloorError::BadAccount);
    let l: &LaunchV2 = bytemuck::from_bytes(&d[8..8 + LAUNCH_V2_SIZE]);
    let b = load_book(l);
    let (cushion, s_circ) = snapshot(l, &b);
    let clock = Clock::get()?;
    let sqrt = sqrt.unwrap_or(l.sqrt_p0);
    Ok(Box::new(TradeV2 {
        launch: launch.key(),
        trader: wallet,
        is_buy: true,
        quote_gross: gross,
        quote_net: gross.saturating_sub(fees.iter().fold(0u64, |s, &x| s.saturating_add(x))),
        refund: 0,
        tokens,
        fees,
        trader_ref: 0,
        from_resale: 0,
        from_first: tokens,
        unfilled: 0,
        sqrt_before: sqrt,
        sqrt_after: sqrt,
        sqrt_f: l.sqrt_f,
        floor: l.floor,
        cushion,
        s_circ,
        steps: 0,
        budget_hit: false,
        slot: clock.slot,
        ts: clock.unix_timestamp,
        kind,
        creator_ref: 0,
        recipient: wallet,
        bid_money: u64::try_from(b.bid_money()).map_err(|_| error!(FloorError::Overflow))?,
        ms_paid: [0; 4],
    }))
}







#[event_cpi]
#[derive(Accounts)]
#[instruction(wallet: Pubkey)]
pub struct ClaimGenesisV2<'info> {
    #[account(mut)]
    pub sender: Signer<'info>,
    /// CHECK:
    #[account(mut, address = wallet @ FloorError::BadAccount)]
    pub wallet_account: UncheckedAccount<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    #[account(mut, seeds = [GENESIS_ALLOC_SEED, wallet.as_ref()], bump = allocation.load()?.bump)]
    pub allocation: AccountLoader<'info, GenesisAllocation>,
    #[account(address = genesis_raise.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, address = ata(&genesis_raise.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub raise_token_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&wallet, &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub destination: UncheckedAccount<'info>,
    pub base_token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    #[account(address = USDC_MINT @ FloorError::QuoteNotListed)]
    pub usdc_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub vault_usdc: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&wallet, &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub usdc_destination: UncheckedAccount<'info>,
    pub quote_token_program: Program<'info, Token>,

    /// CHECK:
    #[account(address = floor_hook::state::metas_address(&base_mint.key()).0 @ FloorError::BadAccount)]
    pub extra_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = genesis_raise.load()?.launch @ FloorError::BadAccount)]
    pub launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = floor_hook::state::book_address(&launch.key()).0 @ FloorError::BadAccount)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &genesis_raise.key()) @ FloorError::BadAccount)]
    pub pos_raise: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&base_mint.key(), &wallet) @ FloorError::BadAccount)]
    pub pos_wallet: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = FLOOR_HOOK_ID @ FloorError::BadAccount, executable)]
    pub hook_program: UncheckedAccount<'info>,
}

fn vault_pay<'info>(vault: &AccountInfo<'info>, to: &AccountInfo<'info>, system: &AccountInfo<'info>, vault_bump: u8, amount: u64) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    system_program::transfer(CpiContext::new_with_signer(system.key(), Transfer { from: vault.clone(), to: to.clone() }, &[&[GENESIS_VAULT_SEED, &[vault_bump]]]), amount)
}



pub fn claim_genesis(ctx: Context<ClaimGenesisV2>, wallet: Pubkey) -> Result<()> {
    let a = &ctx.accounts;
    let (migrated, phase3, listed) = {
        let r = a.allocation.load()?;
        if r.flags & GENESIS_ALLOC_CLAIMED != 0 {
            return Ok(());
        }
        (r.migrated_live(), r.phase3(), r.listed)
    };
    let (tokens, refund, usdc, quote, bump, vault_bump, refund_left) = {
        let mut g = a.genesis_raise.load_mut()?;
        require!(g.opened == 1, FloorError::GenesisWrongState);
        let c = migrated.checked_add(phase3).and_then(|x| x.checked_add(listed)).ok_or(FloorError::Overflow)?;
        let w = crate::genesis::weight(migrated, phase3, listed).ok_or(FloorError::Overflow)?;
        let (t, q) = floor_math::v2::genesis::genesis_claim(c as u128, w as u128, g.raised_final as u128, g.weight_total as u128, g.tokens_out as u128, g.refund_total as u128)
            .map_err(|_| error!(FloorError::Overflow))?;
        let (_, u) = floor_math::v2::genesis::fixed_raise_claim(c as u128, g.raised_final as u128, 0, g.usdc_refund_total as u128).map_err(|_| error!(FloorError::Overflow))?;
        let n = |v: u128| u64::try_from(v).map_err(|_| error!(FloorError::Overflow));
        let (tokens, refund, usdc) = (n(t)?, n(q)?, n(u)?);


        let spent = g.usdc_converted.checked_sub(g.usdc_refund_total).and_then(|v| v.checked_sub(g.wagmi_usdc)).ok_or(FloorError::Overflow)?;
        let quote = part(c, g.raised_final, spent)?;
        g.tokens_claimed = g.tokens_claimed.checked_add(tokens).ok_or(FloorError::Overflow)?;
        require!(g.tokens_claimed <= g.tokens_out, FloorError::ClaimsShort);
        g.refund_claimed = g.refund_claimed.checked_add(refund).ok_or(FloorError::Overflow)?;
        require!(g.refund_claimed <= g.refund_total, FloorError::ClaimsShort);
        g.usdc_refund_claimed = g.usdc_refund_claimed.checked_add(usdc).ok_or(FloorError::Overflow)?;
        require!(g.usdc_refund_claimed <= g.usdc_refund_total, FloorError::ClaimsShort);
        g.credit_claimed = g.credit_claimed.checked_add(c).ok_or(FloorError::Overflow)?;
        require!(g.credit_claimed <= g.raised_final, FloorError::ClaimsShort);
        (tokens, refund, usdc, quote, g.bump, g.vault_bump, g.refund_total - g.refund_claimed)
    };
    {
        let mut r = a.allocation.load_mut()?;
        r.flags |= GENESIS_ALLOC_CLAIMED;
        r.claimed_tokens = tokens;
        r.raise_refund = refund;
        r.usdc_refund = usdc;
    }
    let (sender, wallet_ai, system, atp) = (a.sender.to_account_info(), a.wallet_account.to_account_info(), a.system_program.to_account_info(), a.associated_token_program.to_account_info());
    if tokens > 0 {
        let (dest, mint, tp) = (a.destination.to_account_info(), a.base_mint.to_account_info(), a.base_token_program.to_account_info());
        open_ata(&sender, &dest, &wallet_ai, &mint, &system, &tp, &atp)?;
        let seeds: &[&[u8]] = &[GENESIS_RAISE_SEED, &[bump]];
        let (em, la, hb, ps, pd, hp) = (a.extra_metas.to_account_info(), a.launch.to_account_info(), a.holder_book.to_account_info(), a.pos_raise.to_account_info(), a.pos_wallet.to_account_info(), a.hook_program.to_account_info());
        hooked(&tp, &a.raise_token_vault.to_account_info(), &mint, &dest, &a.genesis_raise.to_account_info(), [&em, &la, &hb, &ps, &pd, &hp], tokens, &[seeds])?;
    }
    let vault = a.migration_vault.to_account_info();
    let (usdc_paid, usdc_owed) = if usdc == 0 {
        (0, 0)
    } else {
        let (dest, um, qtp) = (a.usdc_destination.to_account_info(), a.usdc_mint.to_account_info(), a.quote_token_program.to_account_info());
        open_ata(&sender, &dest, &wallet_ai, &um, &system, &qtp, &atp)?;


        if frozen(&dest) || frozen(&a.vault_usdc.to_account_info()) {
            (0, usdc)
        } else {
            let seeds: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
            transfer(&qtp, &a.vault_usdc.to_account_info(), &um, &dest, &vault, usdc, a.usdc_mint.decimals, Some(&[seeds]))?;
            (usdc, 0)
        }
    };
    let (paid, owed) = if refund > 0 && lands(&wallet_ai, refund)? { (refund, 0) } else { (0, refund) };
    if owed > 0 || usdc_owed > 0 {
        {
            let mut r = a.allocation.load_mut()?;
            r.refund_owed = owed;
            r.usdc_owed = usdc_owed;
        }
        let mut g = a.genesis_raise.load_mut()?;
        g.refund_owed = g.refund_owed.checked_add(owed).ok_or(FloorError::Overflow)?;
        g.usdc_refund_owed = g.usdc_refund_owed.checked_add(usdc_owed).ok_or(FloorError::Overflow)?;
    }
    if refund > 0 {
        vault_pay(&vault, &wallet_ai, &system, vault_bump, paid)?;
        let owed_all = a.genesis_raise.load()?.refund_owed;
        require!(vault.lamports() >= Rent::get()?.minimum_balance(vault.data_len()) + refund_left + owed_all, FloorError::GenesisVaultShort);
    }
    if usdc > 0 {
        let g = a.genesis_raise.load()?;
        require!(token_amount(&a.vault_usdc.to_account_info())? >= (g.usdc_refund_total - g.usdc_refund_claimed) + g.usdc_refund_owed, FloorError::GenesisVaultShort);
    }
    if owed > 0 || usdc_owed > 0 {
        emit_event!(ctx, GenesisRefundOwed { wallet, amount: owed, usdc: usdc_owed });
    }
    if tokens > 0 {
        let ev = share_trade(&a.launch.to_account_info(), wallet, quote, [0; 5], tokens, None, TRADE_KIND_GENESIS_SHARE)?;
        emit_event!(ctx, *ev);
    }
    if tokens > 0 || refund > 0 || usdc > 0 {
        emit_event!(ctx, GenesisClaimed { wallet, migrated_credit: migrated, phase3_credit: phase3, tokens, refund: paid, listed_credit: listed, usdc_refund: usdc_paid });
    }
    Ok(())
}







#[event_cpi]
#[derive(Accounts)]
#[instruction(wallet: Pubkey)]
pub struct ClaimGenesisWagmiV2<'info> {
    #[account(mut)]
    pub sender: Signer<'info>,
    /// CHECK:
    #[account(address = wallet @ FloorError::BadAccount)]
    pub wallet_account: UncheckedAccount<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    #[account(mut, seeds = [GENESIS_ALLOC_SEED, wallet.as_ref()], bump = allocation.load()?.bump)]
    pub allocation: AccountLoader<'info, GenesisAllocation>,
    #[account(address = genesis_raise.load()?.wagmi_mint @ FloorError::BadAccount)]
    pub wagmi_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, address = ata(&genesis_raise.key(), &wagmi_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub raise_wagmi_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&wallet, &wagmi_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub wagmi_destination: UncheckedAccount<'info>,
    #[account(address = genesis_raise.load()?.base_mint @ FloorError::BadAccount)]
    pub floor_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &floor_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub vault_floor: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&wallet, &floor_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub floor_destination: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,

    /// CHECK:
    #[account(address = floor_hook::state::metas_address(&wagmi_mint.key()).0 @ FloorError::BadAccount)]
    pub wagmi_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = genesis_raise.load()?.wagmi_launch @ FloorError::BadAccount)]
    pub wagmi_launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = floor_hook::state::book_address(&wagmi_launch.key()).0 @ FloorError::BadAccount)]
    pub wagmi_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&wagmi_mint.key(), &genesis_raise.key()) @ FloorError::BadAccount)]
    pub wagmi_pos_raise: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&wagmi_mint.key(), &wallet) @ FloorError::BadAccount)]
    pub wagmi_pos_wallet: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = floor_hook::state::metas_address(&floor_mint.key()).0 @ FloorError::BadAccount)]
    pub floor_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = genesis_raise.load()?.launch @ FloorError::BadAccount)]
    pub floor_launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = floor_hook::state::book_address(&floor_launch.key()).0 @ FloorError::BadAccount)]
    pub floor_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&floor_mint.key(), &GENESIS_VAULT) @ FloorError::BadAccount)]
    pub floor_pos_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&floor_mint.key(), &wallet) @ FloorError::BadAccount)]
    pub floor_pos_wallet: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = FLOOR_HOOK_ID @ FloorError::BadAccount, executable)]
    pub hook_program: UncheckedAccount<'info>,
}


pub fn claim_genesis_wagmi(ctx: Context<ClaimGenesisWagmiV2>, wallet: Pubkey) -> Result<()> {
    let a = &ctx.accounts;
    let c = {
        let r = a.allocation.load()?;
        if r.flags & GENESIS_ALLOC_WAGMI_CLAIMED != 0 {
            return Ok(());
        }
        r.migrated_live().checked_add(r.phase3()).and_then(|x| x.checked_add(r.listed)).ok_or(FloorError::Overflow)?
    };
    let (tokens, floor_back, quote, buy_b, bump, vault_bump) = {
        let mut g = a.genesis_raise.load_mut()?;
        require!(g.wagmi_opened == 1, FloorError::GenesisWagmiWrongState);
        let (tokens, floor_back) = wagmi_claim(c, g.raised_final, g.wagmi_tokens_out, g.wagmi_floor_refund)?;

        let spent = g.wagmi_floor_in.checked_sub(g.wagmi_floor_refund).ok_or(FloorError::Overflow)?;
        let quote = part(c, g.raised_final, spent)?;

        let mut b_fees = [0u64; 5];
        for (f, &t) in b_fees.iter_mut().zip(g.wagmi_buy_fees.iter()) {
            *f = part(c, g.raised_final, t)?;
        }
        let buy_b = (part(c, g.raised_final, g.wagmi_usdc)?, b_fees, part(c, g.raised_final, g.wagmi_floor_in)?);
        g.wagmi_tokens_claimed = g.wagmi_tokens_claimed.checked_add(tokens).ok_or(FloorError::Overflow)?;
        require!(g.wagmi_tokens_claimed <= g.wagmi_tokens_out, FloorError::ClaimsShort);
        g.wagmi_floor_refund_claimed = g.wagmi_floor_refund_claimed.checked_add(floor_back).ok_or(FloorError::Overflow)?;
        require!(g.wagmi_floor_refund_claimed <= g.wagmi_floor_refund, FloorError::ClaimsShort);
        g.wagmi_credit_claimed = g.wagmi_credit_claimed.checked_add(c).ok_or(FloorError::Overflow)?;
        require!(g.wagmi_credit_claimed <= g.raised_final, FloorError::ClaimsShort);
        (tokens, floor_back, quote, buy_b, g.bump, g.vault_bump)
    };
    {
        let mut r = a.allocation.load_mut()?;
        r.flags |= GENESIS_ALLOC_WAGMI_CLAIMED;
        r.wagmi_claimed = tokens;
    }
    let (sender, wallet_ai, system, atp, tp, hp) = (a.sender.to_account_info(), a.wallet_account.to_account_info(), a.system_program.to_account_info(), a.associated_token_program.to_account_info(), a.token_program.to_account_info(), a.hook_program.to_account_info());
    if tokens > 0 {
        let (dest, mint) = (a.wagmi_destination.to_account_info(), a.wagmi_mint.to_account_info());
        open_ata(&sender, &dest, &wallet_ai, &mint, &system, &tp, &atp)?;
        let seeds: &[&[u8]] = &[GENESIS_RAISE_SEED, &[bump]];
        let (em, la, hb, ps, pd) = (a.wagmi_metas.to_account_info(), a.wagmi_launch.to_account_info(), a.wagmi_book.to_account_info(), a.wagmi_pos_raise.to_account_info(), a.wagmi_pos_wallet.to_account_info());
        hooked(&tp, &a.raise_wagmi_vault.to_account_info(), &mint, &dest, &a.genesis_raise.to_account_info(), [&em, &la, &hb, &ps, &pd, &hp], tokens, &[seeds])?;
    }
    if floor_back > 0 {
        let (dest, mint) = (a.floor_destination.to_account_info(), a.floor_mint.to_account_info());
        open_ata(&sender, &dest, &wallet_ai, &mint, &system, &tp, &atp)?;
        let vs: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
        let (em, la, hb, ps, pd) = (a.floor_metas.to_account_info(), a.floor_launch.to_account_info(), a.floor_book.to_account_info(), a.floor_pos_vault.to_account_info(), a.floor_pos_wallet.to_account_info());
        hooked(&tp, &a.vault_floor.to_account_info(), &mint, &dest, &a.vault.to_account_info(), [&em, &la, &hb, &ps, &pd, &hp], floor_back, &[vs])?;
    }
    if tokens > 0 {
        let ev = share_trade(&a.wagmi_launch.to_account_info(), wallet, quote, [0; 5], tokens, None, TRADE_KIND_GENESIS_SHARE)?;
        emit_event!(ctx, *ev);

        let (gross, fees, floor_tokens) = buy_b;
        if floor_tokens > 0 {
            let sqrt = floor_math::v2::sqrt::sqrt_of_ratio(gross as u128, floor_tokens as u128);
            let ev = share_trade(&a.floor_launch.to_account_info(), wallet, gross, fees, floor_tokens, sqrt, TRADE_KIND_GENESIS_OVERFLOW_SHARE)?;
            emit_event!(ctx, *ev);
        }
    }
    if tokens > 0 || floor_back > 0 {
        emit_event!(ctx, GenesisWagmiClaimed { wallet, tokens, floor_back });
    }
    Ok(())
}







#[event_cpi]
#[derive(Accounts)]
pub struct SweepGenesisWagmiDustV2<'info> {
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    #[account(mut, address = genesis_raise.load()?.wagmi_launch @ FloorError::BadAccount)]
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    #[account(address = genesis_raise.load()?.base_mint @ FloorError::BadAccount)]
    pub floor_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &floor_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub vault_floor: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token2022>,

    /// CHECK:
    #[account(address = floor_hook::state::metas_address(&floor_mint.key()).0 @ FloorError::BadAccount)]
    pub floor_metas: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = genesis_raise.load()?.launch @ FloorError::BadAccount)]
    pub floor_launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = floor_hook::state::book_address(&floor_launch.key()).0 @ FloorError::BadAccount)]
    pub floor_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&floor_mint.key(), &GENESIS_VAULT) @ FloorError::BadAccount)]
    pub floor_pos_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = position_of(&floor_mint.key(), &launch.key()) @ FloorError::BadAccount)]
    pub floor_pos_launch: UncheckedAccount<'info>,
    /// CHECK:
    #[account(address = FLOOR_HOOK_ID @ FloorError::BadAccount, executable)]
    pub hook_program: UncheckedAccount<'info>,
}



pub fn sweep_genesis_wagmi_dust(ctx: Context<SweepGenesisWagmiDustV2>) -> Result<()> {
    let a = &ctx.accounts;
    let held = token_amount(&a.vault_floor.to_account_info())?;
    let vault_bump = {
        let mut g = a.genesis_raise.load_mut()?;
        require!(g.wagmi_opened == 1 && g.wagmi_credit_claimed == g.raised_final, FloorError::GenesisDustNotYet);
        g.wagmi_floor_refund_claimed = g.wagmi_floor_refund;
        g.wagmi_floor_dust = g.wagmi_floor_dust.checked_add(held).ok_or(FloorError::Overflow)?;
        g.vault_bump
    };
    if held == 0 {
        return Ok(());
    }
    let vs: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
    let (em, la, hb, ps, pd, hp) = (a.floor_metas.to_account_info(), a.floor_launch.to_account_info(), a.floor_book.to_account_info(), a.floor_pos_vault.to_account_info(), a.floor_pos_launch.to_account_info(), a.hook_program.to_account_info());
    hooked(&a.token_program.to_account_info(), &a.vault_floor.to_account_info(), &a.floor_mint.to_account_info(), &a.quote_vault.to_account_info(), &a.vault.to_account_info(), [&em, &la, &hb, &ps, &pd, &hp], held, &[vs])?;
    {
        let mut l = a.launch.load_mut()?;
        l.platform_owed = l.platform_owed.checked_add(held).ok_or(FloorError::Overflow)?;
    }
    emit_event!(ctx, GenesisWagmiDustSwept { launch: a.launch.key(), floor: held });
    Ok(())
}
