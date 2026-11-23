



use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, QuoteWritten};
use crate::instructions::util::judge_quote;
use crate::state::{Config, QuoteEntry, QUOTE_ENTRY_SIZE, VERSION};

#[event_cpi]
#[derive(Accounts)]
pub struct AddQuote<'info> {
    #[account(mut, constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(init, payer = authority, space = 8 + QUOTE_ENTRY_SIZE, seeds = [QUOTE_SEED, mint.key().as_ref()], bump)]
    pub quote: AccountLoader<'info, QuoteEntry>,
    pub system_program: Program<'info, System>,
}

#[event_cpi]
#[derive(Accounts)]
pub struct EditQuote<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [QUOTE_SEED, quote.load()?.mint.as_ref()], bump = quote.load()?.bump)]
    pub quote: AccountLoader<'info, QuoteEntry>,
}

fn quote_event(q: &QuoteEntry) -> QuoteWritten {
    QuoteWritten { mint: q.mint, enabled: q.enabled != 0, create_fee: q.create_fee, usd_cents_x64: q.usd_cents_x64(), admitted_caps: q.admitted_caps }
}

pub fn add_quote(ctx: Context<AddQuote>, create_fee: u64, usd_cents_x64: u128, admitted_caps: u32) -> Result<()> {
    require!(usd_cents_x64 > 0, FloorError::BadArgument);

    require!(ctx.accounts.mint.decimals <= MAX_QUOTE_DECIMALS, FloorError::BadDecimals);
    let mint_ai = ctx.accounts.mint.to_account_info();
    let owner = *mint_ai.owner;


    if owner == anchor_spl::token_2022::ID {
        if let Err(t) = judge_quote(&mint_ai.try_borrow_data()?, admitted_caps) {
            msg!("quote extension {} outside admitted_caps (warning only, Q5)", t);
        }
    }
    let e = {
        let mut q = ctx.accounts.quote.load_init()?;
        q.version = VERSION;
        q.bump = ctx.bumps.quote;
        q.enabled = 1;
        q.decimals = ctx.accounts.mint.decimals;
        q.mint = ctx.accounts.mint.key();
        q.token_program = owner;
        q.create_fee = create_fee;
        q.usd_cents_x64 = [usd_cents_x64 as u64, (usd_cents_x64 >> 64) as u64];
        q.admitted_caps = admitted_caps;
        q.updated_at = Clock::get()?.unix_timestamp;
        quote_event(&q)
    };
    emit_event!(ctx, e);
    Ok(())
}



pub fn set_quote_caps(ctx: Context<EditQuote>, admitted_caps: u32) -> Result<()> {
    let e = {
        let mut q = ctx.accounts.quote.load_mut()?;
        q.admitted_caps = admitted_caps;
        q.updated_at = Clock::get()?.unix_timestamp;
        quote_event(&q)
    };
    emit_event!(ctx, e);
    Ok(())
}

pub fn update_quote(ctx: Context<EditQuote>, enabled: bool, create_fee: u64, usd_cents_x64: u128) -> Result<()> {
    require!(usd_cents_x64 > 0, FloorError::BadArgument);
    let e = {
        let mut q = ctx.accounts.quote.load_mut()?;
        q.enabled = enabled as u8;
        q.create_fee = create_fee;
        q.usd_cents_x64 = [usd_cents_x64 as u64, (usd_cents_x64 >> 64) as u64];
        q.updated_at = Clock::get()?.unix_timestamp;
        quote_event(&q)
    };
    emit_event!(ctx, e);
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct SetQuotePrice<'info> {
    #[account(constraint = price_updater.key() == config.load()?.price_updater && config.load()?.price_updater != Pubkey::default() @ FloorError::NotPriceUpdater)]
    pub price_updater: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    /// CHECK:
    pub quote_mint: UncheckedAccount<'info>,
    /// CHECK:

    #[account(mut, constraint = quote_slot_is_pda(&quote, &quote_mint.key()) @ anchor_lang::error::ErrorCode::ConstraintSeeds)]
    pub quote: UncheckedAccount<'info>,
}




pub(crate) fn quote_slot_is_pda(quote: &AccountInfo, mint: &Pubkey) -> bool {
    if *quote.owner == crate::ID {
        if let Ok(d) = quote.try_borrow_data() {
            if d.len() >= 8 + QUOTE_ENTRY_SIZE && d[..8] == *QuoteEntry::DISCRIMINATOR {
                let q: &QuoteEntry = bytemuck::from_bytes(&d[8..8 + QUOTE_ENTRY_SIZE]);
                if Pubkey::create_program_address(&[QUOTE_SEED, mint.as_ref(), &[q.bump]], &crate::ID).is_ok_and(|k| k == *quote.key) {
                    return true;
                }
            }
        }
    }
    Pubkey::find_program_address(&[QUOTE_SEED, mint.as_ref()], &crate::ID).0 == *quote.key
}





pub fn set_quote_price<'info>(ctx: Context<'info, SetQuotePrice<'info>>, usd_cents_x64: u128) -> Result<()> {
    require!(usd_cents_x64 > 0, FloorError::BadArgument);
    let qi: &AccountInfo<'info> = ctx.accounts.quote.as_ref();
    require!(*qi.owner == crate::ID && !qi.data_is_empty(), FloorError::QuoteNotListed);
    let loader = AccountLoader::<QuoteEntry>::try_from(qi)?;
    let e = {
        let mut q = loader.load_mut()?;
        q.usd_cents_x64 = [usd_cents_x64 as u64, (usd_cents_x64 >> 64) as u64];
        q.updated_at = Clock::get()?.unix_timestamp;
        quote_event(&q)
    };
    emit_event!(ctx, e);
    Ok(())
}

#[cfg(test)]
mod tests {



    #[test]
    fn the_price_updater_writes_only_the_price() {
        let src = include_str!("quotes.rs");
        let body = &src[src.find("pub fn set_quote_price").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let writes: Vec<&str> = body.lines().filter_map(|l| l.trim().strip_prefix("q.")).map(|l| l.split(' ').next().unwrap()).collect();
        assert_eq!(writes, ["usd_cents_x64", "updated_at"], "set_quote_price writes more than the price");
        let accts = &src[src.find("pub struct SetQuotePrice").unwrap()..];
        let accts = &accts[..accts.find('}').unwrap()];
        assert!(accts.contains("price_updater.key() == config.load()?.price_updater && config.load()?.price_updater != Pubkey::default() @ FloorError::NotPriceUpdater"));
        assert!(!accts.contains("init"), "set_quote_price never adds a row");
        for (name, src) in [("market.rs", include_str!("../market.rs")), ("v2 trade.rs", include_str!("../v2/instructions/trade.rs"))] {
            assert!(!src.contains("price_updater") && !src.contains("QuoteEntry"), "{name} reads the registry");
        }
    }
}
