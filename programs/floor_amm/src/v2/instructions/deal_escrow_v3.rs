














use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token_interface::{Mint, TokenInterface};
use floor_math::v2::escrow::{DEAL_ESCROW_FEE_BPS, DEAL_ESCROW_STEPS_MAX};
use floor_math::v2::escrow_v3::{self as v3, DealError, STEP_MCAP, STEP_VOLUME};

use crate::constants::{CONFIG_SEED, LAUNCH_SEED, REF_OWED_SEED, TRADER_LINK_SEED};
use crate::errors::FloorError;
use crate::events::{emit_event, DealEscrowArmed, DealEscrowOpened, DealEscrowProofObjected, DealEscrowProofSubmitted, DealEscrowReleased, DealEscrowSplit, DealEscrowTermsV3, RefVolumeOpened};
use crate::instructions::genesis::create_owned;
use crate::instructions::referrals::read_link;
use crate::instructions::util::{ata, token_amount};
use crate::state::{Config, RefOwed, REF_OWED_SIZE};
use crate::v2::instructions::deal_escrow::{asset_check, create_ata, escrow_mut, extras_at, market_cap_now, seeds_of, ESCROW_KIND_QUOTE};
use crate::v2::state::{DealEscrow, LaunchV2, RefVolume, RefVolumeBook, DEAL_ESCROW_SEED, DEAL_ESCROW_SIZE, DEAL_ESCROW_V3_VERSION, REF_VOLUME_BOOK_CAP, REF_VOLUME_BOOK_SEED, REF_VOLUME_BOOK_SIZE, REF_VOLUME_SEED, REF_VOLUME_SIZE, VOL_SRC_BOOK, VOL_SRC_REF_VOLUME};


pub(crate) fn map3(e: DealError) -> Error {
    match e {
        DealError::Steps => error!(FloorError::DealEscrowSteps),
        DealError::Expiry => error!(FloorError::DealEscrowExpiry),
        DealError::Target => error!(FloorError::DealEscrowTarget),
        DealError::NotArmed => error!(FloorError::DealEscrowNotArmed),
        DealError::TooSoon => error!(FloorError::DealEscrowTooSoon),
        DealError::Done => error!(FloorError::DealEscrowDone),
        DealError::Expired => error!(FloorError::DealEscrowExpired),
        DealError::NotExpired => error!(FloorError::DealEscrowNotExpired),
        DealError::Overflow => error!(FloorError::Overflow),
        DealError::Agency => error!(FloorError::DealEscrowAgency),
        DealError::ProofNotRequired => error!(FloorError::DealEscrowProofNotRequired),
        DealError::ProofState => error!(FloorError::DealEscrowProofState),
        DealError::WindowClosed => error!(FloorError::DealEscrowWindowClosed),
        DealError::NoObjectionLeft => error!(FloorError::DealEscrowNoObjectionLeft),
        DealError::NotProven => error!(FloorError::DealEscrowNotProven),
    }
}





pub(crate) fn ref_volume_read(acc: &AccountInfo, launch: &Pubkey, referrer: &Pubkey) -> Result<u128> {
    require!(*acc.owner == crate::ID, FloorError::BadAccount);
    let d = acc.try_borrow_data()?;
    require!(d.len() == 8 + REF_VOLUME_SIZE && d[..8] == *RefVolume::DISCRIMINATOR, FloorError::BadAccount);
    let r: &RefVolume = bytemuck::from_bytes(&d[8..8 + REF_VOLUME_SIZE]);
    require!(r.launch == *launch && r.referrer == *referrer, FloorError::BadAccount);
    let key = Pubkey::create_program_address(&[REF_VOLUME_SEED, launch.as_ref(), referrer.as_ref(), &[r.bump]], &crate::ID).map_err(|_| error!(FloorError::BadAccount))?;
    require_keys_eq!(*acc.key, key, FloorError::BadAccount);
    Ok(r.volume)
}


fn ref_volume_open<'info>(acc: &AccountInfo<'info>, payer: &AccountInfo<'info>, system: &AccountInfo<'info>, launch: &Pubkey, referrer: &Pubkey) -> Result<bool> {
    let (key, bump) = Pubkey::find_program_address(&[REF_VOLUME_SEED, launch.as_ref(), referrer.as_ref()], &crate::ID);
    require_keys_eq!(*acc.key, key, FloorError::BadAccount);
    if *acc.owner == crate::ID {
        return Ok(false);
    }
    create_owned(payer, acc, system, 8 + REF_VOLUME_SIZE, &crate::ID, &[REF_VOLUME_SEED, launch.as_ref(), referrer.as_ref(), &[bump]])?;
    let mut d = acc.try_borrow_mut_data()?;
    d[..8].copy_from_slice(RefVolume::DISCRIMINATOR);
    let r: &mut RefVolume = bytemuck::from_bytes_mut(&mut d[8..8 + REF_VOLUME_SIZE]);
    r.launch = *launch;
    r.referrer = *referrer;
    r.bump = bump;
    Ok(true)
}




pub(crate) fn ref_volume_book_key(launch: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[REF_VOLUME_BOOK_SEED, launch.as_ref()], &crate::ID)
}


pub(crate) fn book_ok(acc: &AccountInfo, d: &[u8], launch: &Pubkey) -> bool {
    if *acc.owner != crate::ID || d.len() != 8 + REF_VOLUME_BOOK_SIZE || d[..8] != *RefVolumeBook::DISCRIMINATOR {
        return false;
    }
    let b: &RefVolumeBook = bytemuck::from_bytes(&d[8..8 + REF_VOLUME_BOOK_SIZE]);
    b.launch == *launch && Pubkey::create_program_address(&[REF_VOLUME_BOOK_SEED, launch.as_ref(), &[b.bump]], &crate::ID).ok() == Some(*acc.key)
}



pub(crate) fn book_read(acc: &AccountInfo, launch: &Pubkey, referrer: &Pubkey) -> Result<u128> {
    let d = acc.try_borrow_data()?;
    require!(book_ok(acc, &d, launch), FloorError::BadAccount);
    let b: &RefVolumeBook = bytemuck::from_bytes(&d[8..8 + REF_VOLUME_BOOK_SIZE]);
    b.entries[..b.len as usize].iter().find(|e| e.referrer == *referrer).map(|e| e.volume).ok_or_else(|| error!(FloorError::BadAccount))
}



pub(crate) fn book_register<'info>(acc: &AccountInfo<'info>, payer: &AccountInfo<'info>, system: &AccountInfo<'info>, launch: &Pubkey, referrer: &Pubkey) -> Result<u128> {
    let (key, bump) = ref_volume_book_key(launch);
    require_keys_eq!(*acc.key, key, FloorError::BadAccount);
    if *acc.owner != crate::ID {
        create_owned(payer, acc, system, 8 + REF_VOLUME_BOOK_SIZE, &crate::ID, &[REF_VOLUME_BOOK_SEED, launch.as_ref(), &[bump]])?;
        let mut d = acc.try_borrow_mut_data()?;
        d[..8].copy_from_slice(RefVolumeBook::DISCRIMINATOR);
        let b: &mut RefVolumeBook = bytemuck::from_bytes_mut(&mut d[8..8 + REF_VOLUME_BOOK_SIZE]);
        b.launch = *launch;
        b.bump = bump;
    }
    let mut d = acc.try_borrow_mut_data()?;
    require!(book_ok(acc, &d, launch), FloorError::BadAccount);
    let b: &mut RefVolumeBook = bytemuck::from_bytes_mut(&mut d[8..8 + REF_VOLUME_BOOK_SIZE]);
    let n = b.len as usize;
    if let Some(e) = b.entries[..n].iter().find(|e| e.referrer == *referrer) {
        return Ok(e.volume);
    }
    require!(n < REF_VOLUME_BOOK_CAP, FloorError::RefVolumeBookFull);
    b.entries[n].referrer = *referrer;
    b.entries[n].volume = 0;
    b.len = (n + 1) as u8;
    Ok(0)
}



fn count_book(acc: &AccountInfo, launch: &Pubkey, tier1: &Pubkey, volume: u128) -> bool {
    if !acc.is_writable {
        return false;
    }
    let Ok(mut d) = acc.try_borrow_mut_data() else { return false };
    if !book_ok(acc, &d, launch) {
        return false;
    }
    let b: &mut RefVolumeBook = bytemuck::from_bytes_mut(&mut d[8..8 + REF_VOLUME_BOOK_SIZE]);
    let n = (b.len as usize).min(REF_VOLUME_BOOK_CAP);
    if let Some(e) = b.entries[..n].iter_mut().find(|e| e.referrer == *tier1) {
        e.volume = v3::ref_volume_add(e.volume, volume);
    }
    true
}


fn count_ref_volume_at(acc: &AccountInfo, launch: &Pubkey, tier1: &Pubkey, volume: u128) {
    if *acc.owner != crate::ID || !acc.is_writable {
        return;
    }
    let Ok(mut d) = acc.try_borrow_mut_data() else { return };
    if d.len() != 8 + REF_VOLUME_SIZE || d[..8] != *RefVolume::DISCRIMINATOR {
        return;
    }
    let r: &mut RefVolume = bytemuck::from_bytes_mut(&mut d[8..8 + REF_VOLUME_SIZE]);
    if r.launch != *launch || r.referrer != *tier1 {
        return;
    }
    if Pubkey::create_program_address(&[REF_VOLUME_SEED, launch.as_ref(), tier1.as_ref(), &[r.bump]], &crate::ID).ok() != Some(*acc.key) {
        return;
    }
    r.volume = v3::ref_volume_add(r.volume, volume);
}





pub(crate) fn count_ref_volume(rem: &[AccountInfo], launch: &Pubkey, tier1: Option<Pubkey>, gross: u64, refund: u64) {
    let (Some(tier1), Some(last)) = (tier1, rem.last()) else { return };
    let volume = v3::buy_volume(gross as u128, refund as u128);
    let rv = if count_book(last, launch, &tier1, volume) { rem.len().checked_sub(2).map(|i| &rem[i]) } else { Some(last) };
    if let Some(acc) = rv {
        count_ref_volume_at(acc, launch, &tier1, volume);
    }
}

#[event_cpi]
#[derive(Accounts)]
pub struct OpenRefVolume<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub ref_volume: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}


pub fn open_ref_volume<'info>(ctx: Context<'info, OpenRefVolume<'info>>, referrer: Pubkey) -> Result<()> {
    let a = &ctx.accounts;
    let launch = a.launch.key();
    let opened = ref_volume_open(&a.ref_volume.to_account_info(), &a.payer.to_account_info(), &a.system_program.to_account_info(), &launch, &referrer)?;
    require!(opened, FloorError::NothingToDo);
    emit_event!(ctx, RefVolumeOpened { launch, referrer });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowOpenV3<'info> {

    #[account(mut)]
    pub launcher: Signer<'info>,

    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump, constraint = launch.load()?.creator == launcher.key() @ FloorError::NotAuthority)]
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
    /// CHECK:

    #[account(mut)]
    pub ref_volume: Option<UncheckedAccount<'info>>,


    /// CHECK:
    pub config: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub kol: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub kol_asset: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub fee_dest: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub treasury: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub agency: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub agency_asset: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub kol_link: Option<UncheckedAccount<'info>>,
}


pub(crate) struct RelAccs<'a, 'info> {
    payer: AccountInfo<'info>,
    launch: &'a AccountLoader<'info, LaunchV2>,
    base_mint: AccountInfo<'info>,
    escrow: AccountInfo<'info>,
    asset_mint: AccountInfo<'info>,
    vault: AccountInfo<'info>,
    kol: AccountInfo<'info>,
    kol_asset: AccountInfo<'info>,
    fee_dest: AccountInfo<'info>,
    treasury: AccountInfo<'info>,
    config_treasury: Pubkey,
    asset_token_program: AccountInfo<'info>,
    associated_token_program: AccountInfo<'info>,
    system_program: AccountInfo<'info>,
    agency: Option<AccountInfo<'info>>,
    agency_asset: Option<AccountInfo<'info>>,
    ref_volume: Option<AccountInfo<'info>>,
    kol_link: AccountInfo<'info>,
}

fn need<'info>(x: &Option<UncheckedAccount<'info>>) -> Result<AccountInfo<'info>> {
    Ok(x.as_ref().ok_or(FloorError::BadAccount)?.to_account_info())
}


fn config_treasury(ai: &AccountInfo) -> Result<Pubkey> {
    require_keys_eq!(*ai.key, Pubkey::find_program_address(&[CONFIG_SEED], &crate::ID).0, FloorError::BadAccount);
    require_keys_eq!(*ai.owner, crate::ID, FloorError::BadAccount);
    let d = ai.try_borrow_data()?;
    let size = core::mem::size_of::<Config>();
    require!(d.len() >= 8 + size && d[..8] == *Config::DISCRIMINATOR, FloorError::BadAccount);
    let c: Config = bytemuck::pod_read_unaligned(&d[8..8 + size]);
    Ok(c.treasury)
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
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
    let a = &ctx.accounts;
    let n = n as usize;
    require!((1..=DEAL_ESCROW_STEPS_MAX).contains(&n), FloorError::DealEscrowSteps);
    require!(
        targets[n..].iter().all(|t| *t == 0) && amounts[n..].iter().all(|x| *x == 0) && step_kinds[n..].iter().all(|k| *k == 0) && (proof_mask as u16) >> n == 0,
        FloorError::DealEscrowSteps
    );
    let now = Clock::get()?.unix_timestamp;
    let wide: [u128; 8] = amounts.map(|x| x as u128);
    let has_agency = agency != Pubkey::default();

    let total = v3::check_open_v3(&step_kinds[..n], &targets[..n], &wide[..n], agency_bps, has_agency, now, expiry).map_err(map3)?;
    let total = u64::try_from(total).map_err(|_| error!(FloorError::DealEscrowSteps))?;
    asset_check(&*a.launch.load()?, kind, &a.asset_mint.key(), &a.asset_token_program.key())?;
    let launch_key = a.launch.key();
    let (want, bump) = Pubkey::find_program_address(&[DEAL_ESCROW_SEED, launch_key.as_ref(), kol.as_ref(), &ref32], &crate::ID);
    require_keys_eq!(a.escrow.key(), want, FloorError::BadAccount);
    require!(*a.escrow.owner != crate::ID, FloorError::DealEscrowDone);
    let payer = a.launcher.to_account_info();
    let sys = a.system_program.to_account_info();

    let needs_volume = step_kinds[..n].contains(&STEP_VOLUME);
    let mut ref_opened = false;
    let mut vol_src = VOL_SRC_REF_VOLUME;
    let vol_at_lock = match a.ref_volume.as_ref() {

        Some(rv) if rv.key() == ref_volume_book_key(&launch_key).0 => {
            vol_src = VOL_SRC_BOOK;
            book_register(&rv.to_account_info(), &payer, &sys, &launch_key, &kol)?
        }
        Some(rv) => {
            let ri = rv.to_account_info();
            ref_opened = ref_volume_open(&ri, &payer, &sys, &launch_key, &kol)?;
            ref_volume_read(&ri, &launch_key, &kol)?
        }
        None => {
            require!(!needs_volume, FloorError::BadAccount);
            0
        }
    };
    let ei = a.escrow.to_account_info();
    let space = 8 + DEAL_ESCROW_SIZE;
    create_owned(&payer, &ei, &sys, space, &crate::ID, &[DEAL_ESCROW_SEED, launch_key.as_ref(), kol.as_ref(), &ref32, &[bump]])?;
    let mi = a.asset_mint.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let vi = a.vault.to_account_info();
    create_ata(&a.associated_token_program.to_account_info(), &payer, &vi, &ei, &mi, &sys, &tp)?;
    let before = token_amount(&vi)?;
    let hooked = crate::v2::books::quote_hooked(&mi);
    crate::v2::books::quote_out(&tp, &a.launcher_asset.to_account_info(), &mi, &vi, &payer, hooked, extras_at(ctx.remaining_accounts, 0, hooked), total, a.asset_mint.decimals, &[])?;
    let got = token_amount(&vi)?.checked_sub(before).ok_or(FloorError::Overflow)?;
    require!(got == total, FloorError::DealEscrowFunding);
    {
        let mut d = ei.try_borrow_mut_data()?;
        d[..8].copy_from_slice(DealEscrow::DISCRIMINATOR);
        let e: &mut DealEscrow = bytemuck::from_bytes_mut(&mut d[8..space]);
        e.version = DEAL_ESCROW_V3_VERSION;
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
        e.agency = agency;
        e.agency_bps = agency_bps;
        e.vol_at_lock = vol_at_lock;
        e.vol_src = vol_src;
        e.kinds = step_kinds;
        for i in 0..n {
            e.proof[i] = v3::proof_initial(proof_mask & (1 << i) != 0);
        }
    }
    if ref_opened {
        emit_event!(ctx, RefVolumeOpened { launch: launch_key, referrer: kol });
    }
    emit_event!(ctx, DealEscrowOpened { launch: launch_key, escrow: want, launcher: a.launcher.key(), kol, ref32, asset_mint: mi.key(), kind, n: n as u8, targets, amounts, total, expiry });
    emit_event!(ctx, DealEscrowTermsV3 { launch: launch_key, escrow: want, ref32, kinds: step_kinds, proof_mask, agency, agency_bps, vol_at_lock });

    if (0..n).any(|i| v3::releases_at_lock(step_kinds[i], proof_mask & (1 << i) != 0)) {
        let rel = RelAccs {
            payer: payer.clone(),
            launch: &a.launch,
            base_mint: a.base_mint.to_account_info(),
            escrow: ei.clone(),
            asset_mint: mi.clone(),
            vault: vi.clone(),
            kol: need(&a.kol)?,
            kol_asset: need(&a.kol_asset)?,
            fee_dest: need(&a.fee_dest)?,
            treasury: need(&a.treasury)?,
            config_treasury: config_treasury(&need(&a.config)?)?,
            asset_token_program: tp.clone(),
            associated_token_program: a.associated_token_program.to_account_info(),
            system_program: sys.clone(),
            agency: a.agency.as_ref().map(|x| x.to_account_info()),
            agency_asset: a.agency_asset.as_ref().map(|x| x.to_account_info()),
            ref_volume: a.ref_volume.as_ref().map(|x| x.to_account_info()),
            kol_link: need(&a.kol_link)?,
        };

        let rem = if hooked { ctx.remaining_accounts.get(floor_hook::cpi::EXTRAS..).unwrap_or(&[]) } else { ctx.remaining_accounts };
        for i in 0..n {
            if v3::releases_at_lock(step_kinds[i], proof_mask & (1 << i) != 0) {
                let (released, split) = release_core(&rel, rem, i as u8, now)?;
                emit_event!(ctx, released);
                emit_event!(ctx, split);
            }
        }
    }
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowArmV3<'info> {
    #[account(seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
    /// CHECK:
    pub ref_volume: Option<UncheckedAccount<'info>>,
}



fn step_value(kind: u8, launch: &AccountLoader<LaunchV2>, base_mint: &AccountInfo, ref_volume: Option<&AccountInfo>, kol: &Pubkey, vol_at_lock: u128, vol_src: u8) -> Result<u128> {
    match kind {
        STEP_MCAP => market_cap_now(launch, base_mint),
        STEP_VOLUME => {
            let rv = ref_volume.ok_or(FloorError::BadAccount)?;
            let now = if vol_src == VOL_SRC_BOOK { book_read(rv, &launch.key(), kol)? } else { ref_volume_read(rv, &launch.key(), kol)? };
            Ok(v3::volume_since(now, vol_at_lock))
        }
        _ => Ok(0),
    }
}

pub fn deal_escrow_arm_v3<'info>(ctx: Context<'info, DealEscrowArmV3<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let clock = Clock::get()?;
    let ei = a.escrow.to_account_info();
    let rv = a.ref_volume.as_ref().map(|r| r.to_account_info());
    let i = step as usize;
    let (ref32, value) = {
        let mut e = escrow_mut(&ei)?;
        require_keys_eq!(e.launch, a.launch.key(), FloorError::BadAccount);
        require!(i < e.n as usize, FloorError::DealEscrowSteps);
        let kind = e.kinds[i];
        let value = step_value(kind, &a.launch, &a.base_mint.to_account_info(), rv.as_ref(), &e.kol, e.vol_at_lock, e.vol_src)?;
        let released = e.released & (1u8 << i) != 0 || e.refunded != 0;
        v3::check_arm_v3(kind, released, e.armed_at[i], clock.unix_timestamp, e.expiry, value, e.targets[i]).map_err(map3)?;
        e.armed_at[i] = clock.unix_timestamp;
        e.armed_slot[i] = clock.slot;
        (e.ref32, value)
    };
    emit_event!(ctx, DealEscrowArmed { launch: a.launch.key(), escrow: ei.key(), ref32, step, market_cap: value, armed_at: clock.unix_timestamp, armed_slot: clock.slot });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowReleaseV3<'info> {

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
    /// CHECK:
    pub agency: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub agency_asset: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub ref_volume: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub kol_link: UncheckedAccount<'info>,
}


struct Moves {
    r: v3::Release,
    tiers: [Pubkey; 3],
    value: u128,
    amount: u64,
    kind: u8,
    asset_kind: u8,
    decimals: u8,
    ref32: [u8; 32],
    agency: Pubkey,
    seeds: (Pubkey, Pubkey, [u8; 32], u8),
}


pub(crate) fn kol_tiers(link: &AccountInfo, kol: &Pubkey) -> Result<[Pubkey; 3]> {
    let key = Pubkey::find_program_address(&[TRADER_LINK_SEED, kol.as_ref()], &crate::ID).0;
    require_keys_eq!(*link.key, key, FloorError::BadAccount);
    Ok(match read_link(link) {
        Some(l) if l.wallet == *kol => l.tiers,
        _ => [Pubkey::default(); 3],
    })
}

#[inline(never)]
fn decide(a: &RelAccs, i: usize, now: i64) -> Result<Moves> {
    let ei = a.escrow.clone();
    let mut e = escrow_mut(&ei)?;
    require_keys_eq!(e.launch, a.launch.key(), FloorError::BadAccount);
    require_keys_eq!(e.asset_mint, a.asset_mint.key(), FloorError::BadAccount);
    require_keys_eq!(e.vault, a.vault.key(), FloorError::BadAccount);
    require_keys_eq!(e.kol, a.kol.key(), FloorError::BadAccount);
    require_keys_eq!(e.asset_token_program, a.asset_token_program.key(), FloorError::BadAccount);
    require!(i < e.n as usize, FloorError::DealEscrowSteps);
    let kind = e.kinds[i];
    let value = step_value(kind, a.launch, &a.base_mint, a.ref_volume.as_ref(), &e.kol, e.vol_at_lock, e.vol_src)?;

    let tiers = kol_tiers(&a.kol_link, &e.kol)?;
    let present = v3::ref_present(tiers.map(|t| t != Pubkey::default()));
    let released = e.released & (1u8 << i) != 0 || e.refunded != 0;
    let r = v3::check_release_v3(kind, released, e.armed_at[i], e.proof[i], e.proof_ends[i], now, e.expiry, value, e.targets[i], e.amounts[i] as u128, e.fee_bps, e.agency_bps, present).map_err(map3)?;
    e.released |= 1u8 << i;
    let tiers = [0, 1, 2].map(|t| if present[t] { tiers[t] } else { Pubkey::default() });
    Ok(Moves { r, tiers, value, amount: e.amounts[i], kind, asset_kind: e.kind, decimals: e.decimals, ref32: e.ref32, agency: e.agency, seeds: seeds_of(&e) })
}





#[allow(clippy::too_many_arguments)]
fn credit_ref_owed<'info>(a: &RelAccs<'_, 'info>, group: &[AccountInfo<'info>], hooked: bool, referrer: &Pubkey, amount: u64, decimals: u8, signer: &[&[u8]]) -> Result<()> {
    let p = RefPay {
        payer: a.payer.clone(),
        system: a.system_program.clone(),
        atp: a.associated_token_program.clone(),
        mint: a.asset_mint.clone(),
        token_program: a.asset_token_program.clone(),
        vault: a.vault.clone(),
        authority: a.escrow.clone(),
    };
    credit_ref_owed_with(&p, group, hooked, referrer, amount, decimals, signer)
}


pub(crate) struct RefPay<'info> {
    pub payer: AccountInfo<'info>,
    pub system: AccountInfo<'info>,
    pub atp: AccountInfo<'info>,
    pub mint: AccountInfo<'info>,
    pub token_program: AccountInfo<'info>,
    pub vault: AccountInfo<'info>,
    pub authority: AccountInfo<'info>,
}


pub(crate) fn credit_ref_owed_with<'info>(p: &RefPay<'info>, group: &[AccountInfo<'info>], hooked: bool, referrer: &Pubkey, amount: u64, decimals: u8, signer: &[&[u8]]) -> Result<()> {
    let (owed, vault, extras) = match group {
        [owed, vault] if !hooked => (owed, vault, None),
        [owed, vault, x @ ..] if hooked && x.len() == floor_hook::cpi::EXTRAS => (owed, vault, Some(x)),
        _ => return err!(FloorError::BadAccount),
    };
    let mint = *p.mint.key;
    let tp = *p.token_program.key;
    let (key, bump) = Pubkey::find_program_address(&[REF_OWED_SEED, referrer.as_ref(), mint.as_ref()], &crate::ID);
    require_keys_eq!(*owed.key, key, FloorError::BadAccount);
    require_keys_eq!(*vault.key, ata(&key, &mint, &tp), FloorError::BadAccount);
    if amount == 0 {
        return Ok(());
    }
    if *owed.owner != crate::ID {
        create_owned(&p.payer, owed, &p.system, 8 + REF_OWED_SIZE, &crate::ID, &[REF_OWED_SEED, referrer.as_ref(), mint.as_ref(), &[bump]])?;
        let mut d = owed.try_borrow_mut_data()?;
        d[..8].copy_from_slice(RefOwed::DISCRIMINATOR);
        let r: &mut RefOwed = bytemuck::from_bytes_mut(&mut d[8..8 + REF_OWED_SIZE]);
        r.referrer = *referrer;
        r.quote_mint = mint;
        r.bump = bump;
    }
    create_ata(&p.atp, &p.payer, vault, owed, &p.mint, &p.system, &p.token_program)?;

    let before = token_amount(vault)?;
    crate::v2::books::quote_out(&p.token_program, &p.vault, &p.mint, vault, &p.authority, hooked, extras, amount, decimals, &[signer])?;
    let got = token_amount(vault)?.checked_sub(before).ok_or(FloorError::Overflow)?;
    require!(*owed.owner == crate::ID && owed.is_writable, FloorError::BadAccount);
    let mut d = owed.try_borrow_mut_data()?;
    require!(d.len() >= 8 + REF_OWED_SIZE && d[..8] == *RefOwed::DISCRIMINATOR, FloorError::BadAccount);
    let r: &mut RefOwed = bytemuck::from_bytes_mut(&mut d[8..8 + REF_OWED_SIZE]);
    require!(r.referrer == *referrer && r.quote_mint == mint, FloorError::BadAccount);
    r.owed = r.owed.checked_add(got).ok_or(FloorError::Overflow)?;
    Ok(())
}

pub fn deal_escrow_release_v3<'info>(ctx: Context<'info, DealEscrowReleaseV3<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let rel = RelAccs {
        payer: a.caller.to_account_info(),
        launch: &a.launch,
        base_mint: a.base_mint.to_account_info(),
        escrow: a.escrow.to_account_info(),
        asset_mint: a.asset_mint.to_account_info(),
        vault: a.vault.to_account_info(),
        kol: a.kol.to_account_info(),
        kol_asset: a.kol_asset.to_account_info(),
        fee_dest: a.fee_dest.to_account_info(),
        treasury: a.treasury.to_account_info(),
        config_treasury: a.config.load()?.treasury,
        asset_token_program: a.asset_token_program.to_account_info(),
        associated_token_program: a.associated_token_program.to_account_info(),
        system_program: a.system_program.to_account_info(),
        agency: a.agency.as_ref().map(|x| x.to_account_info()),
        agency_asset: a.agency_asset.as_ref().map(|x| x.to_account_info()),
        ref_volume: a.ref_volume.as_ref().map(|x| x.to_account_info()),
        kol_link: a.kol_link.to_account_info(),
    };
    let (released, split) = release_core(&rel, ctx.remaining_accounts, step, now)?;
    emit_event!(ctx, released);
    emit_event!(ctx, split);
    Ok(())
}



#[inline(never)]
fn release_core<'info>(a: &RelAccs<'_, 'info>, rem: &[AccountInfo<'info>], step: u8, now: i64) -> Result<(DealEscrowReleased, DealEscrowSplit)> {
    let m = decide(a, step as usize, now)?;

    let (kol_part, agency_part, fee_rest) = (m.r.kol as u64, m.r.agency as u64, m.r.fee_rest as u64);
    let refs = m.r.refs.map(|x| x as u64);
    let ei = a.escrow.clone();
    let mi = a.asset_mint.clone();
    let tp = a.asset_token_program.clone();
    let vi = a.vault.clone();
    let atp = a.associated_token_program.clone();
    let sys = a.system_program.clone();
    let payer = a.payer.clone();
    let hooked = crate::v2::books::quote_hooked(&mi);
    let (lk, kol, r, bump) = m.seeds;
    let signer: &[&[u8]] = &[DEAL_ESCROW_SEED, lk.as_ref(), kol.as_ref(), &r, &[bump]];
    let x = floor_hook::cpi::EXTRAS;

    create_ata(&atp, &payer, &a.kol_asset, &a.kol, &mi, &sys, &tp)?;
    if kol_part > 0 {
        crate::v2::books::quote_out(&tp, &vi, &mi, &a.kol_asset, &ei, hooked, extras_at(rem, 0, hooked), kol_part, m.decimals, &[signer])?;
    }

    if m.agency != Pubkey::default() {
        let ag = a.agency.as_ref().ok_or(FloorError::BadAccount)?;
        let aa = a.agency_asset.as_ref().ok_or(FloorError::BadAccount)?;
        require_keys_eq!(ag.key(), m.agency, FloorError::BadAccount);
        create_ata(&atp, &payer, aa, ag, &mi, &sys, &tp)?;
        if agency_part > 0 {
            crate::v2::books::quote_out(&tp, &vi, &mi, aa, &ei, hooked, extras_at(rem, 2 * x, hooked), agency_part, m.decimals, &[signer])?;
        }
    }


    let present = m.tiers.map(|t| t != Pubkey::default());
    let (start, gs) = if hooked { (if m.agency != Pubkey::default() { 3 * x } else { 2 * x }, 2 + x) } else { (0, 2) };
    let mut g = 0;
    for t in 0..3 {
        if !present[t] {
            continue;
        }
        let at = start + gs * g;
        let group = rem.get(at..at + gs).ok_or(FloorError::BadAccount)?;
        credit_ref_owed(a, group, hooked, &m.tiers[t], refs[t], m.decimals, signer)?;
        g += 1;
    }

    let fd = a.fee_dest.clone();
    if m.asset_kind == ESCROW_KIND_QUOTE {
        require_keys_eq!(fd.key(), a.launch.load()?.quote_vault, FloorError::BadAccount);
        if fee_rest > 0 {
            let before = token_amount(&fd)?;
            crate::v2::books::quote_out(&tp, &vi, &mi, &fd, &ei, hooked, extras_at(rem, x, hooked), fee_rest, m.decimals, &[signer])?;
            let got = token_amount(&fd)?.checked_sub(before).ok_or(FloorError::Overflow)?;
            let mut l = a.launch.load_mut()?;
            l.platform_owed = l.platform_owed.checked_add(got).ok_or(FloorError::Overflow)?;
        }
    } else {
        let treasury = a.config_treasury;
        require!(treasury != Pubkey::default(), FloorError::TreasuryNotSet);
        require_keys_eq!(a.treasury.key(), treasury, FloorError::BadAccount);
        create_ata(&atp, &payer, &fd, &a.treasury, &mi, &sys, &tp)?;
        if fee_rest > 0 {
            crate::v2::books::quote_out(&tp, &vi, &mi, &fd, &ei, hooked, extras_at(rem, x, hooked), fee_rest, m.decimals, &[signer])?;
        }
    }
    let fee = m.r.fee as u64;
    Ok((
        DealEscrowReleased { launch: lk, escrow: ei.key(), ref32: m.ref32, step, kol, amount: m.amount, fee, market_cap: m.value },
        DealEscrowSplit { launch: lk, escrow: ei.key(), ref32: m.ref32, step, kind: m.kind, kol, kol_part, agency: m.agency, agency_part, tiers: m.tiers, refs, fee_rest },
    ))
}



#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowSubmitProof<'info> {

    pub kol: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
}


pub fn deal_escrow_submit_proof<'info>(ctx: Context<'info, DealEscrowSubmitProof<'info>>, step: u8, proof_hash: [u8; 32]) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let ei = a.escrow.to_account_info();
    let i = step as usize;
    let (launch, ref32, state, ends) = {
        let mut e = escrow_mut(&ei)?;
        require_keys_eq!(e.kol, a.kol.key(), FloorError::DealEscrowNotParty);
        require!(i < e.n as usize, FloorError::DealEscrowSteps);
        let released = e.released & (1u8 << i) != 0 || e.refunded != 0;
        let (state, ends) = v3::check_submit(e.proof[i], released, now, e.expiry).map_err(map3)?;
        e.proof[i] = state;
        e.proof_ends[i] = ends;
        e.proof_hash[i] = proof_hash;
        (e.launch, e.ref32, state, ends)
    };
    emit_event!(ctx, DealEscrowProofSubmitted { launch, escrow: ei.key(), ref32, step, proof_hash, state, window_ends: ends });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct DealEscrowObject<'info> {

    pub launcher: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub escrow: UncheckedAccount<'info>,
}


pub fn deal_escrow_object<'info>(ctx: Context<'info, DealEscrowObject<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let ei = a.escrow.to_account_info();
    let i = step as usize;
    let (launch, ref32) = {
        let mut e = escrow_mut(&ei)?;
        require_keys_eq!(e.launcher, a.launcher.key(), FloorError::DealEscrowNotParty);
        require!(i < e.n as usize, FloorError::DealEscrowSteps);
        let released = e.released & (1u8 << i) != 0 || e.refunded != 0;
        e.proof[i] = v3::check_object(e.proof[i], e.proof_ends[i], released, now).map_err(map3)?;
        (e.launch, e.ref32)
    };
    emit_event!(ctx, DealEscrowProofObjected { launch, escrow: ei.key(), ref32, step });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_deal_error_maps_to_its_floor_error_in_order() {
        use DealError::*;
        let all = [Steps, Expiry, Target, NotArmed, TooSoon, Done, Expired, NotExpired, Overflow, Agency, ProofNotRequired, ProofState, WindowClosed, NoObjectionLeft, NotProven];
        let want = [
            FloorError::DealEscrowSteps,
            FloorError::DealEscrowExpiry,
            FloorError::DealEscrowTarget,
            FloorError::DealEscrowNotArmed,
            FloorError::DealEscrowTooSoon,
            FloorError::DealEscrowDone,
            FloorError::DealEscrowExpired,
            FloorError::DealEscrowNotExpired,
            FloorError::Overflow,
            FloorError::DealEscrowAgency,
            FloorError::DealEscrowProofNotRequired,
            FloorError::DealEscrowProofState,
            FloorError::DealEscrowWindowClosed,
            FloorError::DealEscrowNoObjectionLeft,
            FloorError::DealEscrowNotProven,
        ];
        let code = |e: Error| match e {
            Error::AnchorError(a) => a.error_code_number,
            Error::ProgramError(_) => u32::MAX,
        };
        for (e, f) in all.into_iter().zip(want) {
            assert_eq!(code(map3(e)), anchor_lang::error::ERROR_CODE_OFFSET + f as u32, "{e:?}");
        }
    }

    #[test]
    fn the_six_new_errors_and_the_version_sit_after_not_party() {
        let base = FloorError::DealEscrowNotParty as u32;
        assert_eq!(FloorError::DealEscrowAgency as u32, base + 1);
        assert_eq!(FloorError::DealEscrowNotProven as u32, base + 6);
        assert_eq!(FloorError::DealEscrowVersion as u32, base + 7);

        assert_eq!(anchor_lang::error::ERROR_CODE_OFFSET + FloorError::DealEscrowAgency as u32, 6084);
        assert_eq!(anchor_lang::error::ERROR_CODE_OFFSET + FloorError::DealEscrowVersion as u32, 6090);
    }
}
