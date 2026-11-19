















use anchor_lang::prelude::*;
use anchor_lang::system_program::{self, Allocate, Assign, CreateAccount, Transfer};
use anchor_lang::Discriminator;
use anchor_spl::token::Token;
use anchor_spl::token_interface::Mint;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, GenesisAccepted};
use crate::genesis::*;
use crate::whitelist;
use crate::instructions::util::{ata, token_amount, transfer};
use crate::state::*;



pub(crate) fn create_owned<'info>(payer: &AccountInfo<'info>, target: &AccountInfo<'info>, system: &AccountInfo<'info>, space: usize, owner: &Pubkey, seeds: &[&[u8]]) -> Result<()> {
    let need = Rent::get()?.minimum_balance(space);
    let signer: &[&[&[u8]]] = if seeds.is_empty() { &[] } else { &[seeds] };
    if target.lamports() == 0 {
        return system_program::create_account(CpiContext::new_with_signer(system.key(), CreateAccount { from: payer.clone(), to: target.clone() }, signer), need, space as u64, owner);
    }
    require!(target.data_is_empty() && *target.owner == system_program::ID, FloorError::BadAccount);
    let top = need.saturating_sub(target.lamports());
    if top > 0 {
        system_program::transfer(CpiContext::new(system.key(), Transfer { from: payer.clone(), to: target.clone() }), top)?;
    }
    system_program::allocate(CpiContext::new_with_signer(system.key(), Allocate { account_to_allocate: target.clone() }, signer), space as u64)?;
    system_program::assign(CpiContext::new_with_signer(system.key(), Assign { account_to_assign: target.clone() }, signer), owner)
}



fn vault_pay<'info>(vault: &AccountInfo<'info>, to: &AccountInfo<'info>, system: &AccountInfo<'info>, vault_bump: u8, amount: u64) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    system_program::transfer(CpiContext::new_with_signer(system.key(), Transfer { from: vault.clone(), to: to.clone() }, &[&[GENESIS_VAULT_SEED, &[vault_bump]]]), amount)
}



fn lands(to: &AccountInfo, amount: u64) -> Result<bool> {
    let min = Rent::get()?.minimum_balance(to.data_len());
    Ok(to.lamports().checked_add(amount).is_some_and(|after| after >= min))
}


fn alloc_mut<'a>(d: &'a mut [u8]) -> Result<&'a mut GenesisAllocation> {
    require!(d.len() >= 8 + GENESIS_ALLOCATION_SIZE && d[..8] == *GenesisAllocation::DISCRIMINATOR, FloorError::BadAccount);
    Ok(bytemuck::from_bytes_mut(&mut d[8..8 + GENESIS_ALLOCATION_SIZE]))
}


fn open_alloc<'info>(payer: &AccountInfo<'info>, ai: &AccountInfo<'info>, system: &AccountInfo<'info>, wallet: &Pubkey) -> Result<()> {
    let (pda, bump) = Pubkey::find_program_address(&[GENESIS_ALLOC_SEED, wallet.as_ref()], &crate::ID);
    require_keys_eq!(ai.key(), pda, FloorError::BadAccount);
    create_owned(payer, ai, system, 8 + GENESIS_ALLOCATION_SIZE, &crate::ID, &[GENESIS_ALLOC_SEED, wallet.as_ref(), &[bump]])?;
    let mut d = ai.try_borrow_mut_data()?;
    d[..8].copy_from_slice(GenesisAllocation::DISCRIMINATOR);
    let a: &mut GenesisAllocation = bytemuck::from_bytes_mut(&mut d[8..8 + GENESIS_ALLOCATION_SIZE]);
    a.wallet = *wallet;
    a.bump = bump;
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
pub struct AcceptGenesisMigration<'info> {
    #[account(mut, constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(init, payer = authority, space = 8 + GENESIS_RAISE_SIZE, seeds = [GENESIS_RAISE_SEED], bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, seeds = [GENESIS_VAULT_SEED], bump)]
    pub migration_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(owner = OLD_FLOOR_LAUNCH_PROGRAM @ FloorError::BadAccount)]
    pub old_sale: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}





pub fn accept_genesis_migration<'info>(ctx: Context<'info, AcceptGenesisMigration<'info>>, count: u16, expected_total: u64) -> Result<()> {
    let a = &ctx.accounts;
    let clock = Clock::get()?;
    require_keys_eq!(a.old_sale.key(), OLD_GENESIS_SALE, FloorError::GenesisBadRecord);
    let old = OldSale::parse(&a.old_sale.try_borrow_data()?)?;
    require!(old.migrated == 1 && old.graduated == 0, FloorError::GenesisNotMigrated);
    let owed = old.raised.checked_sub(old.refunded).ok_or(FloorError::GenesisMismatch)?;
    require!(count as u64 == old.contributor_count && count <= GENESIS_MAX_MIGRATED, FloorError::GenesisMismatch);
    require!(expected_total == owed, FloorError::GenesisMismatch);
    let rem = ctx.remaining_accounts;
    require!(rem.len() == 2 * count as usize, FloorError::GenesisMismatch);
    let (payer, system) = (a.authority.to_account_info(), a.system_program.to_account_info());
    let mut seen: Vec<Pubkey> = Vec::with_capacity(count as usize);
    let mut sum = 0u64;
    for pair in rem.chunks(2) {
        let (rec, al) = (&pair[0], &pair[1]);
        require_keys_eq!(*rec.owner, OLD_FLOOR_LAUNCH_PROGRAM, FloorError::GenesisBadRecord);
        let r = OldContribution::parse(&rec.try_borrow_data()?)?;
        let pda = Pubkey::create_program_address(&[OLD_GENESIS_CONTRIBUTION_SEED, r.wallet.as_ref(), &[r.bump]], &OLD_FLOOR_LAUNCH_PROGRAM).map_err(|_| error!(FloorError::GenesisBadRecord))?;
        require_keys_eq!(pda, rec.key(), FloorError::GenesisBadRecord);
        require!(r.claimed == 0, FloorError::GenesisBadRecord);
        require!(!seen.contains(&r.wallet), FloorError::GenesisMismatch);
        seen.push(r.wallet);
        open_alloc(&payer, al, &system, &r.wallet)?;
        let mut d = al.try_borrow_mut_data()?;
        let row = alloc_mut(&mut d)?;
        row.contributed = r.credit();
        row.migrated = r.credit();
        row.flags = GENESIS_ALLOC_MIGRATED;

        row.listed_old = r.listed_used();
        sum = sum.checked_add(r.credit()).ok_or(FloorError::Overflow)?;
    }
    require!(sum == expected_total, FloorError::GenesisMismatch);


    let vault = a.migration_vault.to_account_info();
    require!(vault.data_is_empty() && *vault.owner == system_program::ID, FloorError::BadAccount);
    let reserve = Rent::get()?.minimum_balance(0);
    let short = (reserve + sum).saturating_sub(vault.lamports());
    require!(short <= reserve, FloorError::GenesisVaultShort);
    if short > 0 {
        system_program::transfer(CpiContext::new(system.key(), Transfer { from: payer.clone(), to: vault.clone() }), short)?;
    }
    let donation = vault.lamports() - reserve - sum;
    {
        let mut g = a.genesis_raise.load_init()?;
        g.version = VERSION;
        g.bump = ctx.bumps.genesis_raise;
        g.accepted = 1;
        g.vault_bump = ctx.bumps.migration_vault;
        g.count = count;
        g.old_sale = a.old_sale.key();
        g.total_migrated = sum;
        g.donation = donation;
        g.accepted_at = clock.unix_timestamp;
        g.accepted_slot = clock.slot;
        g.cap = GENESIS_CAP_LAMPORTS;

        g.ends_at = GENESIS_NO_END;
        g.public_open = 0;
        g.deployer = old.authority;

        if GENESIS_LIST_FROM_OLD_SALE {
            g.list_root = old.ff_root;
            g.listed_reserve = GENESIS_LISTED_PHASE_CAP_LAMPORTS.saturating_sub(old.raised_ff);
        }
    }
    emit_event!(ctx, GenesisAccepted { old_sale: a.old_sale.key(), count, total_migrated: sum, donation });
    Ok(())
}







#[event_cpi]
#[derive(Accounts)]
pub struct SetGenesisCreator<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
}





pub fn set_genesis_creator(ctx: Context<SetGenesisCreator>, creator: Pubkey) -> Result<()> {
    let mut g = ctx.accounts.genesis_raise.load_mut()?;
    require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
    g.creator = creator;
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
pub struct StartGenesisPublic<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
}



pub fn start_genesis_public(ctx: Context<StartGenesisPublic>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    {
        let mut g = ctx.accounts.genesis_raise.load_mut()?;
        require!(g.accepted == 1 && g.opened == 0 && g.public_open == 0, FloorError::GenesisWrongState);
        require!(!g.ended(now), FloorError::GenesisRaiseEnded);
        g.public_open = 1;
    }
    emit_event!(ctx, GenesisPublicStarted { signer: ctx.accounts.authority.key(), at: now });
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
pub struct SetGenesisEnd<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
}






pub fn set_genesis_end(ctx: Context<SetGenesisEnd>, ends_at: i64) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let ends_at = ends_at.max(now);
    let old_ends_at = {
        let mut g = ctx.accounts.genesis_raise.load_mut()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(!g.ended(now), FloorError::GenesisRaiseEnded);
        let old = g.ends_at;
        g.ends_at = ends_at;
        old
    };
    emit_event!(ctx, GenesisEndSet { signer: ctx.accounts.authority.key(), old_ends_at, new_ends_at: ends_at });
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
pub struct SetGenesisListRoot<'info> {

    #[account(constraint = authority.key() == genesis_raise.load()?.opener(config.load()?.authority) @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
}






pub fn set_genesis_list_root(ctx: Context<SetGenesisListRoot>, list_root: [u8; 32]) -> Result<()> {
    require!(list_root != [0u8; 32], FloorError::BadArgument);
    let now = Clock::get()?.unix_timestamp;
    let old_root = {
        let mut g = ctx.accounts.genesis_raise.load_mut()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(now < g.ends_at, FloorError::GenesisRaiseEnded);
        let old = g.list_root;
        g.list_root = list_root;
        old
    };
    emit_event!(ctx, GenesisListRootSet { signer: ctx.accounts.authority.key(), old_root, new_root: list_root });
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
pub struct ContributeGenesis<'info> {
    #[account(mut)]
    pub contributor: Signer<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub allocation: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}



pub fn contribute_genesis(ctx: Context<ContributeGenesis>, amount: u64) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let take = {
        let g = a.genesis_raise.load()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(now < g.ends_at, FloorError::GenesisRaiseEnded);

        require!(g.public_open == 1, FloorError::GenesisWrongState);

        amount
    };
    require!(take > 0, FloorError::NothingToDo);
    let al = a.allocation.to_account_info();
    let me = a.contributor.key();
    if al.data_is_empty() {
        open_alloc(&a.contributor.to_account_info(), &al, &a.system_program.to_account_info(), &me)?;
    }
    require_keys_eq!(*al.owner, crate::ID, FloorError::BadAccount);
    system_program::transfer(CpiContext::new(a.system_program.key(), Transfer { from: a.contributor.to_account_info(), to: a.migration_vault.to_account_info() }), take)?;
    let wallet_total = {
        let mut d = al.try_borrow_mut_data()?;
        let row = alloc_mut(&mut d)?;
        require_keys_eq!(row.wallet, me, FloorError::BadAccount);
        row.contributed = row.contributed.checked_add(take).ok_or(FloorError::Overflow)?;
        row.contributed
    };
    let live = {
        let mut g = a.genesis_raise.load_mut()?;
        g.phase3_total = g.phase3_total.checked_add(take).ok_or(FloorError::Overflow)?;
        g.live_total().ok_or(FloorError::Overflow)?
    };
    emit_event!(ctx, GenesisContributed { wallet: me, amount: take, wallet_total, live_total: live });
    Ok(())
}






#[event_cpi]
#[derive(Accounts)]
pub struct ContributeGenesisListed<'info> {
    #[account(mut)]
    pub contributor: Signer<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub allocation: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}




pub fn contribute_genesis_listed(ctx: Context<ContributeGenesisListed>, amount: u64, proof: Vec<[u8; 32]>) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let me = a.contributor.key();
    {
        let g = a.genesis_raise.load()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(now < g.ends_at, FloorError::GenesisRaiseEnded);
        require!(whitelist::verify(&g.list_root, &me.to_bytes(), &proof), FloorError::GenesisNotListed);
    }
    let al = a.allocation.to_account_info();
    if al.data_is_empty() {
        open_alloc(&a.contributor.to_account_info(), &al, &a.system_program.to_account_info(), &me)?;
    }
    require_keys_eq!(*al.owner, crate::ID, FloorError::BadAccount);
    let (take, wallet_listed, left) = {
        let mut d = al.try_borrow_mut_data()?;
        let row = alloc_mut(&mut d)?;
        require_keys_eq!(row.wallet, me, FloorError::BadAccount);
        let allowance = listed_allowance(row.listed_old, row.listed);
        require!(allowance > 0, FloorError::GenesisListedAllowanceUsed);
        let take = amount.min(allowance);
        require!(take > 0, FloorError::NothingToDo);
        row.contributed = row.contributed.checked_add(take).ok_or(FloorError::Overflow)?;
        row.listed = row.listed.checked_add(take).ok_or(FloorError::Overflow)?;
        (take, row.listed, listed_allowance(row.listed_old, row.listed))
    };
    system_program::transfer(CpiContext::new(a.system_program.key(), Transfer { from: a.contributor.to_account_info(), to: a.migration_vault.to_account_info() }), take)?;
    let live = {
        let mut g = a.genesis_raise.load_mut()?;
        g.listed_total = g.listed_total.checked_add(take).ok_or(FloorError::Overflow)?;
        g.live_total().ok_or(FloorError::Overflow)?
    };
    emit_event!(ctx, GenesisListedContributed { wallet: me, amount: take, wallet_listed, allowance_left: left, live_total: live });
    Ok(())
}






pub(crate) fn sol_quote(sol_px: u128, sol_dec: u8, usdc_px: u128, usdc_dec: u8) -> impl Fn(u64) -> Result<u64> {
    move |lamports| {
        let q = floor_math::v2::genesis::genesis_convert_quote(lamports as u128, sol_px, sol_dec, usdc_px, usdc_dec, GENESIS_CONVERT_DISCOUNT_BPS).map_err(|e| match e {
            floor_math::MathError::Zero => error!(FloorError::QuoteNotListed),
            _ => error!(FloorError::Overflow),
        })?;
        u64::try_from(q).map_err(|_| error!(FloorError::Overflow))
    }
}





#[event_cpi]
#[derive(Accounts)]
pub struct RefundGenesisMigrated<'info> {

    #[account(mut)]
    pub wallet: Signer<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    #[account(mut, seeds = [GENESIS_ALLOC_SEED, wallet.key().as_ref()], bump = allocation.load()?.bump)]
    pub allocation: AccountLoader<'info, GenesisAllocation>,
    pub system_program: Program<'info, System>,
}

pub fn refund_genesis_migrated(ctx: Context<RefundGenesisMigrated>) -> Result<()> {
    require!(GENESIS_REFUND_OPT_OUT, FloorError::GenesisWrongState);
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let amount = {
        let mut r = a.allocation.load_mut()?;
        let amount = r.migrated_live();
        require!(amount > 0, FloorError::GenesisNotMigratedWallet);
        r.flags |= GENESIS_ALLOC_REFUNDED;
        r.refunded = amount;
        r.contributed -= amount;
        amount
    };
    let (live, vault_bump) = {
        let mut g = a.genesis_raise.load_mut()?;
        require!(g.accepted == 1 && g.opened == 0, FloorError::GenesisWrongState);
        require!(!g.ended(now), FloorError::GenesisRaiseEnded);
        g.migrated_refunded = g.migrated_refunded.checked_add(amount).ok_or(FloorError::Overflow)?;
        (g.live_total().ok_or(FloorError::Overflow)?, g.vault_bump)
    };
    let vault = a.migration_vault.to_account_info();
    vault_pay(&vault, &a.wallet.to_account_info(), &a.system_program.to_account_info(), vault_bump, amount)?;
    require!(vault.lamports() >= Rent::get()?.minimum_balance(0) + live, FloorError::GenesisVaultShort);
    emit_event!(ctx, GenesisMigratedRefunded { wallet: a.wallet.key(), amount, live_total: live });
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
#[instruction(wallet: Pubkey)]
pub struct ClaimGenesisRefund<'info> {

    pub claimer: Signer<'info>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
    #[account(mut, seeds = [GENESIS_ALLOC_SEED, wallet.as_ref()], bump = allocation.load()?.bump)]
    pub allocation: AccountLoader<'info, GenesisAllocation>,
    /// CHECK:
    #[account(mut)]
    pub to: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,

    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub vault_usdc: UncheckedAccount<'info>,
    #[account(address = USDC_MINT @ FloorError::QuoteNotListed)]
    pub usdc_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:

    #[account(mut)]
    pub usdc_to: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}


fn token_owner(ai: &AccountInfo) -> Result<Pubkey> {
    let d = ai.try_borrow_data()?;
    require!(d.len() >= 72 && *ai.owner == anchor_spl::token::ID, FloorError::BadAccount);
    Ok(Pubkey::new_from_array(d[32..64].try_into().expect("32")))
}





pub fn claim_genesis_refund(ctx: Context<ClaimGenesisRefund>, wallet: Pubkey) -> Result<()> {
    let a = &ctx.accounts;
    let to = a.to.to_account_info();
    let (owed, usdc_owed) = {
        let r = a.allocation.load()?;
        (r.refund_owed, r.usdc_owed)
    };
    if owed == 0 && usdc_owed == 0 {
        return Ok(());
    }
    let signed = a.claimer.key() == wallet;
    let usdc_to = a.usdc_to.to_account_info();
    if owed > 0 {
        require!(signed || to.key() == wallet, FloorError::BadAccount);
        require!(lands(&to, owed)?, FloorError::GenesisRefundUnderRent);
    }
    if usdc_owed > 0 {
        require!(signed || token_owner(&usdc_to)? == wallet, FloorError::BadAccount);
    }
    let vault_bump = {
        let mut g = a.genesis_raise.load_mut()?;
        g.refund_owed = g.refund_owed.checked_sub(owed).ok_or(FloorError::Overflow)?;
        g.usdc_refund_owed = g.usdc_refund_owed.checked_sub(usdc_owed).ok_or(FloorError::Overflow)?;
        g.vault_bump
    };
    {
        let mut r = a.allocation.load_mut()?;
        r.refund_owed = 0;
        r.usdc_owed = 0;
    }
    let vault = a.migration_vault.to_account_info();
    vault_pay(&vault, &to, &a.system_program.to_account_info(), vault_bump, owed)?;
    if usdc_owed > 0 {
        let seeds: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
        transfer(&a.token_program.to_account_info(), &a.vault_usdc.to_account_info(), &a.usdc_mint.to_account_info(), &usdc_to, &vault, usdc_owed, a.usdc_mint.decimals, Some(&[seeds]))?;
    }
    emit_event!(ctx, GenesisRefundPaid { wallet, to: to.key(), amount: owed, usdc: usdc_owed, usdc_to: usdc_to.key() });
    Ok(())
}





#[event_cpi]
#[derive(Accounts)]
pub struct SweepGenesisDust<'info> {
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,

    #[account(mut, address = genesis_raise.load()?.launch @ FloorError::BadAccount)]
    pub launch: AccountLoader<'info, crate::v2::state::LaunchV2>,
    /// CHECK:
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, address = GENESIS_VAULT @ FloorError::BadAccount)]
    pub migration_vault: UncheckedAccount<'info>,
    pub quote_token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,


    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    /// CHECK:
    #[account(mut, address = ata(&GENESIS_VAULT, &USDC_MINT, &anchor_spl::token::ID) @ FloorError::BadAccount)]
    pub vault_usdc: UncheckedAccount<'info>,
    #[account(address = USDC_MINT @ FloorError::QuoteNotListed)]
    pub usdc_mint: Box<InterfaceAccount<'info, Mint>>,
}





pub fn sweep_genesis_dust(ctx: Context<SweepGenesisDust>) -> Result<()> {
    let a = &ctx.accounts;
    let held_usdc = if a.vault_usdc.data_is_empty() { 0 } else { token_amount(&a.vault_usdc.to_account_info())? };
    let (dust, usdc_dust, vault_bump) = {
        let mut g = a.genesis_raise.load_mut()?;
        require!(g.opened == 1 && g.credit_claimed == g.raised_final, FloorError::GenesisDustNotYet);
        let dust = g.refund_total.checked_sub(g.refund_claimed).ok_or(FloorError::Overflow)?;
        g.refund_claimed = g.refund_total;
        g.refund_dust = g.refund_dust.checked_add(dust).ok_or(FloorError::Overflow)?;
        let usdc_dust = held_usdc.checked_sub(g.usdc_refund_owed).ok_or(FloorError::GenesisVaultShort)?;
        g.usdc_refund_claimed = g.usdc_refund_total;
        (dust, usdc_dust, g.vault_bump)
    };
    if dust == 0 && usdc_dust == 0 {
        return Ok(());
    }
    let vault = a.migration_vault.to_account_info();
    if dust > 0 {
        vault_pay(&vault, &a.config.to_account_info(), &a.system_program.to_account_info(), vault_bump, dust)?;
        let mut c = a.config.load_mut()?;
        c.native_fees_owed = c.native_fees_owed.checked_add(dust).ok_or(FloorError::Overflow)?;
    }
    if usdc_dust > 0 {
        let seeds: &[&[u8]] = &[GENESIS_VAULT_SEED, &[vault_bump]];
        transfer(&a.quote_token_program.to_account_info(), &a.vault_usdc.to_account_info(), &a.usdc_mint.to_account_info(), &a.quote_vault.to_account_info(), &vault, usdc_dust, a.usdc_mint.decimals, Some(&[seeds]))?;
        let mut l = a.launch.load_mut()?;
        l.platform_owed = l.platform_owed.checked_add(usdc_dust).ok_or(FloorError::Overflow)?;
    }
    emit_event!(ctx, GenesisDustSwept { launch: a.launch.key(), amount: dust, usdc: usdc_dust });
    Ok(())
}
