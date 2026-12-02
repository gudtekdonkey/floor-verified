





use anchor_lang::prelude::*;
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, CreatorBuyUnlocked, CutWithdrawn, HolderWithdrawn, NativeFeesWithdrawn, PlatformWithdrawn};
use crate::instructions::util::{ata, token_amount};
use crate::state::Config;
use crate::v2::state::LaunchV2 as Launch;

#[event_cpi]
#[derive(Accounts)]
pub struct WithdrawPlatform<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut)]
    pub launch: AccountLoader<'info, Launch>,
    #[account(address = launch.load()?.quote_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,


    #[account(mut, token::mint = quote_mint, token::token_program = quote_token_program, constraint = destination.key() != quote_vault.key() @ FloorError::BadAccount)]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(address = launch.load()?.quote_token_program @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,
}




fn withdraw_one<'info>(
    launch: &AccountLoader<'info, Launch>,
    quote_vault: &AccountInfo<'info>,
    quote_mint: &InterfaceAccount<'info, Mint>,
    destination: &AccountInfo<'info>,
    token_program: &AccountInfo<'info>,
    hook: Option<&[AccountInfo<'info>]>,
    amount: u64,
    skip_empty: bool,
) -> Result<(Option<PlatformWithdrawn>, Option<CutWithdrawn>)> {
    let (amount, after, cut, cut_after, mint, bump) = {
        let mut l = launch.load_mut()?;
        let expect = Pubkey::create_program_address(&[LAUNCH_SEED, l.base_mint.as_ref(), &[l.bump]], &crate::ID).map_err(|_| error!(FloorError::BadAccount))?;
        require_keys_eq!(expect, launch.key(), FloorError::BadAccount);


        let (amount, cut) = {
            if skip_empty && l.platform_owed == 0 && l.cut_owed == 0 {
                return Ok((None, None));
            }
            let amount = if amount == 0 { l.platform_owed } else { amount };
            require!(amount <= l.platform_owed, FloorError::OverOwed);
            let cut = core::mem::take(&mut l.cut_owed);
            require!(amount > 0 || cut > 0, FloorError::NothingToDo);
            l.platform_owed -= amount;
            (amount, cut)
        };
        (amount, l.platform_owed, cut, l.cut_owed, l.base_mint.to_bytes(), l.bump)
    };
    let seeds: &[&[u8]] = &[LAUNCH_SEED, &mint, &[bump]];

    let out = amount.checked_add(cut).ok_or(FloorError::Overflow)?;

    let qm = quote_mint.to_account_info();
    crate::v2::books::quote_out(token_program, quote_vault, &qm, destination, &launch.to_account_info(), crate::v2::books::quote_hooked(&qm), hook, out, quote_mint.decimals, &[seeds])?;
    require!(token_amount(quote_vault)? >= launch.load()?.quote_booked().ok_or(FloorError::Overflow)?, FloorError::ClaimsShort);
    let w = (amount > 0).then(|| PlatformWithdrawn { launch: launch.key(), quote_mint: quote_mint.key(), destination: destination.key(), amount, owed_after: after });
    Ok((w, (cut > 0).then(|| CutWithdrawn { launch: launch.key(), amount: cut, cut_owed_after: cut_after })))
}




fn to_treasury(config: &AccountLoader<Config>, destination: &Pubkey, mint: &Pubkey, program: &Pubkey) -> Result<()> {
    let t = config.load()?.treasury;
    require!(t != Pubkey::default(), FloorError::TreasuryNotSet);
    require_keys_eq!(*destination, ata(&t, mint, program), FloorError::BadAccount);
    Ok(())
}



pub fn withdraw_platform<'info>(ctx: Context<'info, WithdrawPlatform<'info>>, amount: u64) -> Result<()> {
    let a = &ctx.accounts;
    to_treasury(&a.config, &a.destination.key(), &a.quote_mint.key(), &a.quote_token_program.key())?;
    let hook = ctx.remaining_accounts.get(..floor_hook::cpi::EXTRAS);
    let (w, cut) = withdraw_one(&a.launch, &a.quote_vault.to_account_info(), &a.quote_mint, &a.destination.to_account_info(), &a.quote_token_program.to_account_info(), hook, amount, false)?;
    if let Some(w) = w {
        emit_event!(ctx, w);
    }
    if let Some(c) = cut {
        emit_event!(ctx, c);
    }
    Ok(())
}









#[event_cpi]
#[derive(Accounts)]
pub struct WithdrawPlatformMany<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,


    #[account(mut, token::mint = quote_mint, token::token_program = quote_token_program)]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,
    pub quote_token_program: Interface<'info, TokenInterface>,
}

pub fn withdraw_platform_many<'info>(ctx: Context<'info, WithdrawPlatformMany<'info>>, launches: u8) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let n = launches as usize;
    let qm = a.quote_mint.to_account_info();
    let hb = if n > 0 && crate::v2::books::quote_hooked(&qm) { crate::v2::books::QUOTE_BLOCK + n } else { 0 };
    let native = rem.len() == 2 * n + hb + 1;
    require!((n > 0 || native) && (native || rem.len() == 2 * n + hb), FloorError::BadArgument);
    let qx = crate::v2::books::quote_block(rem, 2 * n, hb > 0, n)?;
    let (mint, program) = (a.quote_mint.key(), a.quote_token_program.key());
    to_treasury(&a.config, &a.destination.key(), &mint, &program)?;
    let dest = a.destination.to_account_info();
    let tp = a.quote_token_program.to_account_info();
    let mut paid = 0u32;
    for i in 0..n {
        let launch = AccountLoader::<Launch>::try_from(&rem[2 * i])?;
        let vault = &rem[2 * i + 1];
        require!(rem[2 * i].is_writable && vault.is_writable && vault.key() != dest.key(), FloorError::BadAccount);
        {
            let l = launch.load()?;
            require!(l.quote_mint == mint && l.quote_token_program == program, FloorError::BadAccount);

            require_keys_eq!(vault.key(), l.quote_vault, FloorError::BadAccount);

            if l.platform_owed == 0 && l.cut_owed == 0 {
                continue;
            }
        }
        let x = qx.map(|x| crate::v2::books::quote_six(x, &x[4], &x[crate::v2::books::QUOTE_BLOCK + i], &x[3]));
        let (w, cut) = withdraw_one(&launch, vault, &a.quote_mint, &dest, &tp, x.as_ref().map(|x| &x[..]), 0, true)?;
        if w.is_none() && cut.is_none() {
            continue;
        }
        if let Some(w) = w {
            emit_event!(ctx, w);
        }
        if let Some(c) = cut {
            emit_event!(ctx, c);
        }
        paid += 1;
    }
    if native {
        if let Some(e) = withdraw_native(&a.config, &rem[2 * n + hb])? {
            emit_event!(ctx, e);
            paid += 1;
        }
    }
    require!(paid > 0, FloorError::NothingToDo);
    Ok(())
}




fn to_holder_dest(config: &AccountLoader<Config>, destination: &Pubkey, mint: &Pubkey, program: &Pubkey) -> Result<()> {
    let d = config.load()?.holder_dest;
    require!(d != Pubkey::default(), FloorError::HolderDestNotSet);
    require_keys_eq!(*destination, ata(&d, mint, program), FloorError::BadAccount);
    Ok(())
}



fn withdraw_holder_one<'info>(
    _launch: &AccountLoader<'info, Launch>,
    _quote_vault: &AccountInfo<'info>,
    _quote_mint: &InterfaceAccount<'info, Mint>,
    _destination: &AccountInfo<'info>,
    _token_program: &AccountInfo<'info>,
    _amount: u64,
) -> Result<HolderWithdrawn> {

    err!(FloorError::NothingToDo)
}


pub fn withdraw_holder(ctx: Context<WithdrawPlatform>, amount: u64) -> Result<()> {
    let a = &ctx.accounts;
    to_holder_dest(&a.config, &a.destination.key(), &a.quote_mint.key(), &a.quote_token_program.key())?;
    let w = withdraw_holder_one(&a.launch, &a.quote_vault.to_account_info(), &a.quote_mint, &a.destination.to_account_info(), &a.quote_token_program.to_account_info(), amount)?;
    emit_event!(ctx, w);
    Ok(())
}



pub fn withdraw_holder_many<'info>(ctx: Context<'info, WithdrawPlatformMany<'info>>, launches: u8) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let n = launches as usize;
    require!(n > 0 && rem.len() == 2 * n, FloorError::BadArgument);
    let (mint, program) = (a.quote_mint.key(), a.quote_token_program.key());
    to_holder_dest(&a.config, &a.destination.key(), &mint, &program)?;
    let dest = a.destination.to_account_info();
    let tp = a.quote_token_program.to_account_info();
    let mut paid = 0u32;
    for i in 0..n {
        let launch = AccountLoader::<Launch>::try_from(&rem[2 * i])?;
        let vault = &rem[2 * i + 1];
        require!(rem[2 * i].is_writable && vault.is_writable && vault.key() != dest.key(), FloorError::BadAccount);
        {
            let l = launch.load()?;
            require!(l.quote_mint == mint && l.quote_token_program == program, FloorError::BadAccount);
            require_keys_eq!(vault.key(), l.quote_vault, FloorError::BadAccount);
            if l.holder_owed == 0 {
                continue;
            }
        }
        let w = withdraw_holder_one(&launch, vault, &a.quote_mint, &dest, &tp, 0)?;
        emit_event!(ctx, w);
        paid += 1;
    }
    require!(paid > 0, FloorError::NothingToDo);
    Ok(())
}



fn withdraw_native<'info>(config: &AccountLoader<'info, Config>, to: &AccountInfo<'info>) -> Result<Option<NativeFeesWithdrawn>> {
    let cfg = config.to_account_info();
    require!(cfg.is_writable && to.is_writable && *to.owner == anchor_lang::system_program::ID, FloorError::BadAccount);
    let amount = {
        let mut c = config.load_mut()?;
        require_keys_eq!(to.key(), c.treasury, FloorError::BadAccount);
        core::mem::take(&mut c.native_fees_owed)
    };
    if amount == 0 {
        return Ok(None);
    }
    let floor = Rent::get()?.minimum_balance(cfg.data_len());
    require!(cfg.lamports().checked_sub(amount).is_some_and(|l| l >= floor), FloorError::ClaimsShort);
    **cfg.try_borrow_mut_lamports()? -= amount;
    **to.try_borrow_mut_lamports()? += amount;
    Ok(Some(NativeFeesWithdrawn { destination: to.key(), amount, owed_after: 0 }))
}

#[event_cpi]
#[derive(Accounts)]
pub struct UnlockCreatorBuy<'info> {
    #[account(mut)]
    pub sender: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, Launch>,
    /// CHECK:
    #[account(address = launch.load()?.creator @ FloorError::BadAccount)]
    pub creator: UncheckedAccount<'info>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut, address = launch.load()?.token_vault @ FloorError::BadAccount)]
    pub token_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = ata(&creator.key(), &base_mint.key(), &anchor_spl::token_2022::ID) @ FloorError::BadAccount)]
    pub destination: UncheckedAccount<'info>,
    pub base_token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn unlock_creator_buy<'info>(ctx: Context<'info, UnlockCreatorBuy<'info>>) -> Result<()> {
    let a = &ctx.accounts;



    let now = Clock::get()?.unix_timestamp.max(0) as u64;
    let (split, tokens, bump) = {
        let mut l = a.launch.load_mut()?;

        let split = l.split_team_buy(now, true)?;

        let due = l.team_buy_due(now);
        let buy = if due { l.take_team_buy(0)? } else { 0 };
        if buy == 0 && split.is_none() {
            require!(l.creator_locked == 0 && (due || l.team_buy_owed[0] == 0), FloorError::Locked);
            return err!(FloorError::NothingToDo);
        }
        (split, buy, l.bump)
    };
    if tokens > 0 {
        if a.destination.data_is_empty() {
            associated_token::create_idempotent(CpiContext::new(
                a.associated_token_program.key(),
                associated_token::Create {
                    payer: a.sender.to_account_info(),
                    associated_token: a.destination.to_account_info(),
                    authority: a.creator.to_account_info(),
                    mint: a.base_mint.to_account_info(),
                    system_program: a.system_program.to_account_info(),
                    token_program: a.base_token_program.to_account_info(),
                },
            ))?;
        }
        let mk = a.base_mint.key().to_bytes();
        let seeds: &[&[u8]] = &[LAUNCH_SEED, &mk, &[bump]];

        let extras = ctx.remaining_accounts.get(..crate::v2::books::BASE_EXTRAS).ok_or(FloorError::HookAccountsMissing)?;
        crate::v2::books::base_out(&a.base_token_program.to_account_info(), &a.token_vault.to_account_info(), &a.base_mint.to_account_info(), &a.destination.to_account_info(), &a.launch.to_account_info(), extras, tokens, a.base_mint.decimals, &[seeds])?;
    }
    require!(token_amount(&a.token_vault.to_account_info())? >= a.launch.load()?.tokens_booked().ok_or(FloorError::Overflow)?, FloorError::ClaimsShort);


    if split.is_some() || tokens > 0 {
        let members = split.unwrap_or_default();
        emit_event!(ctx, CreatorBuyUnlocked { launch: a.launch.key(), creator: a.creator.key(), tokens: members.iter().sum(), members, paid: tokens });
    }
    Ok(())
}

pub fn w_of(v: [u64; 2]) -> u128 {
    v[0] as u128 | (v[1] as u128) << 64
}
