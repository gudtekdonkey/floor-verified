



















use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token_interface::{Mint, TokenInterface};
use floor_math::v2::escrow::{self as esc, EscrowError, DEAL_ESCROW_FEE_BPS, DEAL_ESCROW_STEPS_MAX};

use crate::constants::{CONFIG_SEED, LAUNCH_SEED};
use crate::errors::FloorError;
use crate::events::{emit_event, DealEscrowArmed, DealEscrowCancelAgreed, DealEscrowCancelled, DealEscrowOpened, DealEscrowRefunded, DealEscrowReleased};
use crate::instructions::genesis::create_owned;
use crate::instructions::util::{ata, mint_supply, token_amount};
use crate::state::Config;
use crate::v2::state::{DealEscrow, LaunchV2, DEAL_ESCROW_SEED, DEAL_ESCROW_SIZE, DEAL_ESCROW_V3_VERSION, V2_VERSION};


pub const ESCROW_KIND_QUOTE: u8 = 0;

pub const ESCROW_KIND_TOKEN: u8 = 1;

fn map(e: EscrowError) -> Error {
    match e {
        EscrowError::Steps => error!(FloorError::DealEscrowSteps),
        EscrowError::Expiry => error!(FloorError::DealEscrowExpiry),
        EscrowError::Target => error!(FloorError::DealEscrowTarget),
        EscrowError::NotArmed => error!(FloorError::DealEscrowNotArmed),
        EscrowError::TooSoon => error!(FloorError::DealEscrowTooSoon),
        EscrowError::Done => error!(FloorError::DealEscrowDone),
        EscrowError::Expired => error!(FloorError::DealEscrowExpired),
        EscrowError::NotExpired => error!(FloorError::DealEscrowNotExpired),
        EscrowError::Overflow => error!(FloorError::Overflow),
    }
}


pub(crate) fn market_cap_now(launch: &AccountLoader<LaunchV2>, base_mint: &AccountInfo) -> Result<u128> {
    let sqrt_p = launch.load()?.sqrt_p;
    esc::market_cap(sqrt_p, mint_supply(base_mint)?).ok_or_else(|| error!(FloorError::Overflow))
}

pub(crate) fn escrow_mut<'a>(ai: &'a AccountInfo) -> Result<std::cell::RefMut<'a, DealEscrow>> {
    require!(*ai.owner == crate::ID, FloorError::BadAccount);
    let d = ai.try_borrow_mut_data()?;
    require!(d.len() == 8 + DEAL_ESCROW_SIZE && d[..8] == *DealEscrow::DISCRIMINATOR, FloorError::BadAccount);
    Ok(std::cell::RefMut::map(d, |d| bytemuck::from_bytes_mut::<DealEscrow>(&mut d[8..8 + DEAL_ESCROW_SIZE])))
}


pub(crate) fn seeds_of(e: &DealEscrow) -> (Pubkey, Pubkey, [u8; 32], u8) {
    (e.launch, e.kol, e.ref32, e.bump)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_ata<'info>(atp: &AccountInfo<'info>, payer: &AccountInfo<'info>, account: &AccountInfo<'info>, owner: &AccountInfo<'info>, mint: &AccountInfo<'info>, system: &AccountInfo<'info>, tp: &AccountInfo<'info>) -> Result<()> {
    require_keys_eq!(*account.key, ata(owner.key, mint.key, tp.key), FloorError::BadAccount);
    if account.data_is_empty() {
        associated_token::create_idempotent(CpiContext::new(
            atp.key(),
            associated_token::Create {
                payer: payer.clone(),
                associated_token: account.clone(),
                authority: owner.clone(),
                mint: mint.clone(),
                system_program: system.clone(),
                token_program: tp.clone(),
            },
        ))?;
    }
    Ok(())
}


pub(crate) fn extras_at<'a, 'info>(rem: &'a [AccountInfo<'info>], at: usize, hooked: bool) -> Option<&'a [AccountInfo<'info>]> {
    if hooked {
        rem.get(at..at + floor_hook::cpi::EXTRAS)
    } else {
        None
    }
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowOpen<'info> {

    #[account(mut)]
    pub launcher: Signer<'info>,
    #[account(seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump, constraint = launch.load()?.creator == launcher.key() @ FloorError::NotAuthority)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,

    pub asset_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub launcher_asset: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


pub(crate) fn asset_check(l: &LaunchV2, kind: u8, mint: &Pubkey, tp: &Pubkey) -> Result<()> {
    match kind {
        ESCROW_KIND_QUOTE => {
            require_keys_eq!(*mint, l.quote_mint, FloorError::BadAccount);
            require_keys_eq!(*tp, l.quote_token_program, FloorError::BadAccount);
        }
        ESCROW_KIND_TOKEN => {
            require_keys_eq!(*mint, l.base_mint, FloorError::BadAccount);
            require_keys_eq!(*tp, anchor_spl::token_2022::ID, FloorError::BadAccount);
        }
        _ => return err!(FloorError::BadAccount),
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn deal_escrow_open<'info>(ctx: Context<'info, DealEscrowOpen<'info>>, kol: Pubkey, ref32: [u8; 32], kind: u8, targets: [u128; 8], amounts: [u64; 8], n: u8, expiry: i64) -> Result<()> {
    let a = &ctx.accounts;
    let n = n as usize;
    require!((1..=DEAL_ESCROW_STEPS_MAX).contains(&n), FloorError::DealEscrowSteps);
    require!(targets[n..].iter().all(|t| *t == 0) && amounts[n..].iter().all(|x| *x == 0), FloorError::DealEscrowSteps);
    let now = Clock::get()?.unix_timestamp;
    let wide: [u128; 8] = amounts.map(|x| x as u128);

    let total = u64::try_from(esc::check_open(&targets[..n], &wide[..n], now, expiry).map_err(map)?).map_err(|_| error!(FloorError::DealEscrowSteps))?;
    asset_check(&*a.launch.load()?, kind, &a.asset_mint.key(), &a.asset_token_program.key())?;
    let launch_key = a.launch.key();
    let (want, bump) = Pubkey::find_program_address(&[DEAL_ESCROW_SEED, launch_key.as_ref(), kol.as_ref(), &ref32], &crate::ID);
    require_keys_eq!(a.escrow.key(), want, FloorError::BadAccount);
    require!(*a.escrow.owner != crate::ID, FloorError::DealEscrowDone);
    let ei = a.escrow.to_account_info();
    let space = 8 + DEAL_ESCROW_SIZE;
    create_owned(&a.launcher.to_account_info(), &ei, &a.system_program.to_account_info(), space, &crate::ID, &[DEAL_ESCROW_SEED, launch_key.as_ref(), kol.as_ref(), &ref32, &[bump]])?;
    let mi = a.asset_mint.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let vi = a.vault.to_account_info();
    create_ata(&a.associated_token_program.to_account_info(), &a.launcher.to_account_info(), &vi, &ei, &mi, &a.system_program.to_account_info(), &tp)?;
    let before = token_amount(&vi)?;
    let hooked = crate::v2::books::quote_hooked(&mi);
    crate::v2::books::quote_out(&tp, &a.launcher_asset.to_account_info(), &mi, &vi, &a.launcher.to_account_info(), hooked, extras_at(ctx.remaining_accounts, 0, hooked), total, a.asset_mint.decimals, &[])?;
    let got = token_amount(&vi)?.checked_sub(before).ok_or(FloorError::Overflow)?;
    require!(got == total, FloorError::DealEscrowFunding);
    {
        let mut d = ei.try_borrow_mut_data()?;
        d[..8].copy_from_slice(DealEscrow::DISCRIMINATOR);
        let e: &mut DealEscrow = bytemuck::from_bytes_mut(&mut d[8..space]);
        e.version = V2_VERSION;
        e.bump = bump;
        e.n = n as u8;
        e.kind = kind;
        e.decimals = a.asset_mint.decimals;
        e.fee_bps = DEAL_ESCROW_FEE_BPS;
        e.expiry = expiry;
        e.opened_at = now;
        e.launch = launch_key;
        e.launcher = a.launcher.key();
        e.kol = kol;
        e.asset_mint = mi.key();
        e.asset_token_program = tp.key();
        e.vault = vi.key();
        e.ref32 = ref32;
        e.targets = targets;
        e.amounts = amounts;
    }
    emit_event!(ctx, DealEscrowOpened { launch: launch_key, escrow: want, launcher: a.launcher.key(), kol, ref32, asset_mint: mi.key(), kind, n: n as u8, targets, amounts, total, expiry });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowArm<'info> {
    #[account(seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
}

pub fn deal_escrow_arm<'info>(ctx: Context<'info, DealEscrowArm<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let mcap = market_cap_now(&a.launch, &a.base_mint.to_account_info())?;
    let clock = Clock::get()?;
    let ei = a.escrow.to_account_info();
    let ref32 = {
        let mut e = escrow_mut(&ei)?;
        require!(e.version != DEAL_ESCROW_V3_VERSION, FloorError::DealEscrowVersion);
        require_keys_eq!(e.launch, a.launch.key(), FloorError::BadAccount);
        let i = step as usize;
        require!(i < e.n as usize, FloorError::DealEscrowSteps);
        let released = e.released & (1u8 << i) != 0 || e.refunded != 0;
        esc::check_arm(released, e.armed_at[i], clock.unix_timestamp, e.expiry, mcap, e.targets[i]).map_err(map)?;
        e.armed_at[i] = clock.unix_timestamp;
        e.armed_slot[i] = clock.slot;
        e.ref32
    };
    emit_event!(ctx, DealEscrowArmed { launch: a.launch.key(), escrow: ei.key(), ref32, step, market_cap: mcap, armed_at: clock.unix_timestamp, armed_slot: clock.slot });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowRelease<'info> {

    #[account(mut)]
    pub caller: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
    /// CHECK:
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    pub kol: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub kol_asset: UncheckedAccount<'info>,
    /// CHECK:

    #[account(mut)]
    pub fee_dest: UncheckedAccount<'info>,
    /// CHECK:
    pub treasury: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn deal_escrow_release<'info>(ctx: Context<'info, DealEscrowRelease<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let mcap = market_cap_now(&a.launch, &a.base_mint.to_account_info())?;
    let now = Clock::get()?.unix_timestamp;
    let ei = a.escrow.to_account_info();
    let i = step as usize;
    let (fee, kol_part, kind, decimals, ref32, (lk, kol, r, bump)) = {
        let mut e = escrow_mut(&ei)?;
        require!(e.version != DEAL_ESCROW_V3_VERSION, FloorError::DealEscrowVersion);
        require_keys_eq!(e.launch, a.launch.key(), FloorError::BadAccount);
        require_keys_eq!(e.asset_mint, a.asset_mint.key(), FloorError::BadAccount);
        require_keys_eq!(e.vault, a.vault.key(), FloorError::BadAccount);
        require_keys_eq!(e.kol, a.kol.key(), FloorError::BadAccount);
        require_keys_eq!(e.asset_token_program, a.asset_token_program.key(), FloorError::BadAccount);
        require!(i < e.n as usize, FloorError::DealEscrowSteps);
        let released = e.released & (1u8 << i) != 0 || e.refunded != 0;
        let (fee, kol_part) = esc::check_release(released, e.armed_at[i], now, e.expiry, mcap, e.targets[i], e.amounts[i] as u128).map_err(map)?;

        let (fee, kol_part) = (fee as u64, kol_part as u64);
        e.released |= 1u8 << i;
        (fee, kol_part, e.kind, e.decimals, e.ref32, seeds_of(&e))
    };
    let mi = a.asset_mint.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let vi = a.vault.to_account_info();
    let atp = a.associated_token_program.to_account_info();
    let sys = a.system_program.to_account_info();
    let payer = a.caller.to_account_info();
    create_ata(&atp, &payer, &a.kol_asset.to_account_info(), &a.kol.to_account_info(), &mi, &sys, &tp)?;
    let hooked = crate::v2::books::quote_hooked(&mi);
    let signer: &[&[u8]] = &[DEAL_ESCROW_SEED, lk.as_ref(), kol.as_ref(), &r, &[bump]];
    crate::v2::books::quote_out(&tp, &vi, &mi, &a.kol_asset.to_account_info(), &ei, hooked, extras_at(ctx.remaining_accounts, 0, hooked), kol_part, decimals, &[signer])?;
    let fd = a.fee_dest.to_account_info();
    if kind == ESCROW_KIND_QUOTE {
        require_keys_eq!(fd.key(), a.launch.load()?.quote_vault, FloorError::BadAccount);
        let before = token_amount(&fd)?;
        crate::v2::books::quote_out(&tp, &vi, &mi, &fd, &ei, hooked, extras_at(ctx.remaining_accounts, floor_hook::cpi::EXTRAS, hooked), fee, decimals, &[signer])?;
        let got = token_amount(&fd)?.checked_sub(before).ok_or(FloorError::Overflow)?;
        let mut l = a.launch.load_mut()?;
        l.platform_owed = l.platform_owed.checked_add(got).ok_or(FloorError::Overflow)?;
    } else {
        let treasury = a.config.load()?.treasury;
        require!(treasury != Pubkey::default(), FloorError::TreasuryNotSet);
        require_keys_eq!(a.treasury.key(), treasury, FloorError::BadAccount);
        create_ata(&atp, &payer, &fd, &a.treasury.to_account_info(), &mi, &sys, &tp)?;
        crate::v2::books::quote_out(&tp, &vi, &mi, &fd, &ei, hooked, extras_at(ctx.remaining_accounts, floor_hook::cpi::EXTRAS, hooked), fee, decimals, &[signer])?;
    }
    emit_event!(ctx, DealEscrowReleased { launch: lk, escrow: ei.key(), ref32, step, kol, amount: kol_part + fee, fee, market_cap: mcap });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowRefund<'info> {

    #[account(mut)]
    pub caller: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
    /// CHECK:
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    pub launcher: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub launcher_asset: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn deal_escrow_refund<'info>(ctx: Context<'info, DealEscrowRefund<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let ei = a.escrow.to_account_info();
    let (back, decimals, ref32, (lk, kol, r, bump)) = {
        let mut e = escrow_mut(&ei)?;
        require_keys_eq!(e.asset_mint, a.asset_mint.key(), FloorError::BadAccount);
        require_keys_eq!(e.vault, a.vault.key(), FloorError::BadAccount);
        require_keys_eq!(e.launcher, a.launcher.key(), FloorError::BadAccount);
        require_keys_eq!(e.asset_token_program, a.asset_token_program.key(), FloorError::BadAccount);
        let n = e.n as usize;
        let wide: [u128; 8] = e.amounts.map(|x| x as u128);

        let back = esc::check_refund(e.released, e.refunded != 0, &wide[..n], now, e.expiry).map_err(map)? as u64;
        e.refunded = 1;
        (back, e.decimals, e.ref32, seeds_of(&e))
    };
    let mi = a.asset_mint.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let la = a.launcher_asset.to_account_info();
    create_ata(&a.associated_token_program.to_account_info(), &a.caller.to_account_info(), &la, &a.launcher.to_account_info(), &mi, &a.system_program.to_account_info(), &tp)?;
    let hooked = crate::v2::books::quote_hooked(&mi);
    let signer: &[&[u8]] = &[DEAL_ESCROW_SEED, lk.as_ref(), kol.as_ref(), &r, &[bump]];
    crate::v2::books::quote_out(&tp, &a.vault.to_account_info(), &mi, &la, &ei, hooked, extras_at(ctx.remaining_accounts, 0, hooked), back, decimals, &[signer])?;
    emit_event!(ctx, DealEscrowRefunded { launch: lk, escrow: ei.key(), ref32, launcher: a.launcher.key(), amount: back });
    Ok(())
}






#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowCancel<'info> {

    #[account(mut)]
    pub party: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
    /// CHECK:
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    pub launcher: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub launcher_asset: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn deal_escrow_cancel<'info>(ctx: Context<'info, DealEscrowCancel<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    let ei = a.escrow.to_account_info();
    let pk = a.party.key();
    let (by, agreed, back, decimals, ref32, (lk, kol, r, bump)) = {
        let mut e = escrow_mut(&ei)?;
        require_keys_eq!(e.asset_mint, a.asset_mint.key(), FloorError::BadAccount);
        require_keys_eq!(e.vault, a.vault.key(), FloorError::BadAccount);
        require_keys_eq!(e.launcher, a.launcher.key(), FloorError::BadAccount);
        require_keys_eq!(e.asset_token_program, a.asset_token_program.key(), FloorError::BadAccount);

        let by = if pk == e.launcher && e.cancel & esc::CANCEL_BY_LAUNCHER == 0 {
            esc::CANCEL_BY_LAUNCHER
        } else if pk == e.kol {
            esc::CANCEL_BY_KOL
        } else if pk == e.launcher {
            esc::CANCEL_BY_LAUNCHER
        } else {
            return err!(FloorError::DealEscrowNotParty);
        };
        let n = e.n as usize;
        let wide: [u128; 8] = e.amounts.map(|x| x as u128);

        let (agreed, back) = esc::check_cancel(e.cancel, by, e.released, e.refunded != 0, &wide[..n]).map_err(map)?;
        e.cancel = agreed;
        if back > 0 {
            e.refunded = 1;
        }
        (by, agreed, back as u64, e.decimals, e.ref32, seeds_of(&e))
    };
    emit_event!(ctx, DealEscrowCancelAgreed { launch: lk, escrow: ei.key(), ref32, by: pk, party: by, agreed });
    if back == 0 {
        return Ok(());
    }
    let mi = a.asset_mint.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let la = a.launcher_asset.to_account_info();
    create_ata(&a.associated_token_program.to_account_info(), &a.party.to_account_info(), &la, &a.launcher.to_account_info(), &mi, &a.system_program.to_account_info(), &tp)?;
    let hooked = crate::v2::books::quote_hooked(&mi);
    let signer: &[&[u8]] = &[DEAL_ESCROW_SEED, lk.as_ref(), kol.as_ref(), &r, &[bump]];
    crate::v2::books::quote_out(&tp, &a.vault.to_account_info(), &mi, &la, &ei, hooked, extras_at(ctx.remaining_accounts, 0, hooked), back, decimals, &[signer])?;
    emit_event!(ctx, DealEscrowCancelled { launch: lk, escrow: ei.key(), ref32, launcher: a.launcher.key(), amount: back });
    Ok(())
}
