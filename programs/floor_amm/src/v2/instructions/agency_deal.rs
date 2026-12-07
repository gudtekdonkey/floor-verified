






























use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token_interface::{Mint, TokenInterface};
use floor_math::v2::escrow::{DEAL_ESCROW_FEE_BPS, DEAL_ESCROW_STEPS_MAX};
use floor_math::v2::escrow_agency::{self as ag, AgencyError, AGENCY_KOLS_MAX};
use floor_math::v2::escrow_v3::{self as v3, STEP_MCAP, STEP_UPFRONT, STEP_VOLUME};

use crate::constants::{CONFIG_SEED, LAUNCH_SEED};
use crate::errors::FloorError;
use crate::events::{emit_event, AgencyDealArmed, AgencyDealCancel, AgencyDealEnded, AgencyDealLeft, AgencyDealOpened, AgencyDealPaid, AgencyDealProof, AgencyDealReleased, AgencyDealRoster, AgencyDealTerms};
use crate::instructions::genesis::create_owned;
use crate::instructions::util::{mint_tlv, token_amount, EXT_TRANSFER_FEE};
use crate::state::Config;
use crate::v2::instructions::deal_escrow::{asset_check, create_ata, extras_at, market_cap_now, ESCROW_KIND_QUOTE};
use crate::v2::instructions::deal_escrow_v3::{book_ok, book_read, book_register, credit_ref_owed_with, kol_tiers, map3, ref_volume_book_key, ref_volume_read, RefPay};
use crate::v2::state::{AgencyDeal, LaunchV2, RefVolumeBook, AGENCY_DEAL_SEED, AGENCY_DEAL_SIZE, AGENCY_DEAL_VERSION, REF_VOLUME_BOOK_CAP, REF_VOLUME_BOOK_SIZE};


pub(crate) fn map_ag(e: AgencyError) -> Error {
    use floor_math::v2::escrow_v3::DealError as D;
    let d = match e {
        AgencyError::Roster => return error!(FloorError::AgencyDealRoster),
        AgencyError::State => return error!(FloorError::AgencyDealState),
        AgencyError::Required => return error!(FloorError::AgencyDealRequired),
        AgencyError::Steps => D::Steps,
        AgencyError::Expiry => D::Expiry,
        AgencyError::Target => D::Target,
        AgencyError::NotArmed => D::NotArmed,
        AgencyError::TooSoon => D::TooSoon,
        AgencyError::Done => D::Done,
        AgencyError::Expired => D::Expired,
        AgencyError::NotExpired => D::NotExpired,
        AgencyError::Overflow => D::Overflow,
        AgencyError::Agency => D::Agency,
        AgencyError::ProofNotRequired => D::ProofNotRequired,
        AgencyError::ProofState => D::ProofState,
        AgencyError::WindowClosed => D::WindowClosed,
        AgencyError::NoObjectionLeft => D::NoObjectionLeft,
        AgencyError::NotProven => D::NotProven,
    };
    map3(d)
}


pub(crate) fn deal_mut<'a>(acc: &'a AccountInfo) -> Result<std::cell::RefMut<'a, AgencyDeal>> {
    require!(*acc.owner == crate::ID, FloorError::BadAccount);
    let d = acc.try_borrow_mut_data()?;
    require!(d.len() == 8 + AGENCY_DEAL_SIZE && d[..8] == *AgencyDeal::DISCRIMINATOR, FloorError::BadAccount);
    Ok(std::cell::RefMut::map(d, |d| bytemuck::from_bytes_mut::<AgencyDeal>(&mut d[8..8 + AGENCY_DEAL_SIZE])))
}


fn seeds_of(d: &AgencyDeal) -> (Pubkey, Pubkey, [u8; 32], u8) {
    (d.launch, d.agency, d.ref32, d.bump)
}

fn wide(d: &AgencyDeal) -> [u128; 8] {
    d.amounts.map(|x| x as u128)
}

fn released_bit(d: &AgencyDeal, i: usize) -> bool {
    d.released & (1u8 << i) != 0 || d.end != ag::END_LIVE
}


fn asset_keys(d: &AgencyDeal, mint: &Pubkey, vault: &Pubkey, tp: &Pubkey) -> Result<()> {
    require_keys_eq!(d.asset_mint, *mint, FloorError::BadAccount);
    require_keys_eq!(d.vault, *vault, FloorError::BadAccount);
    require_keys_eq!(d.asset_token_program, *tp, FloorError::BadAccount);
    Ok(())
}



fn roster_volume_now(launch: &Pubkey, kols: &[Pubkey], vol_src_mask: u16, book: Option<&AccountInfo>, rvs: &[AccountInfo]) -> Result<(u128, usize)> {
    let mut vols = [0u128; AGENCY_KOLS_MAX];
    let mut j = 0;
    for (k, kol) in kols.iter().enumerate() {
        vols[k] = if vol_src_mask & (1 << k) != 0 {
            let acc = rvs.get(j).ok_or(FloorError::BadAccount)?;
            j += 1;
            ref_volume_read(acc, launch, kol)?
        } else {
            book_read(book.ok_or(FloorError::BadAccount)?, launch, kol)?
        };
    }
    Ok((ag::roster_volume(&vols[..kols.len()]), j))
}


fn book_has_room(book: &AccountInfo, launch: &Pubkey, kol: &Pubkey) -> Result<bool> {
    if *book.owner != crate::ID {
        return Ok(true);
    }
    let d = book.try_borrow_data()?;
    require!(book_ok(book, &d, launch), FloorError::BadAccount);
    let b: &RefVolumeBook = bytemuck::from_bytes(&d[8..8 + REF_VOLUME_BOOK_SIZE]);
    let n = (b.len as usize).min(REF_VOLUME_BOOK_CAP);
    Ok(n < REF_VOLUME_BOOK_CAP || b.entries[..n].iter().any(|e| e.referrer == *kol))
}


#[allow(clippy::too_many_arguments)]
fn vault_out<'info>(tp: &AccountInfo<'info>, vault: &AccountInfo<'info>, mint: &AccountInfo<'info>, to: &AccountInfo<'info>, deal: &AccountInfo<'info>, extras: Option<&[AccountInfo<'info>]>, amount: u64, decimals: u8, seeds: (Pubkey, Pubkey, [u8; 32], u8)) -> Result<()> {
    let (l, a, r, bump) = seeds;
    let signer: &[&[u8]] = &[AGENCY_DEAL_SEED, l.as_ref(), a.as_ref(), &r, &[bump]];
    let hooked = crate::v2::books::quote_hooked(mint);
    crate::v2::books::quote_out(tp, vault, mint, to, deal, hooked, extras, amount, decimals, &[signer])
}


#[allow(clippy::too_many_arguments)]
fn back_to_launcher<'info>(payer: &AccountInfo<'info>, launcher: &AccountInfo<'info>, launcher_asset: &AccountInfo<'info>, mint: &AccountInfo<'info>, vault: &AccountInfo<'info>, deal: &AccountInfo<'info>, tp: &AccountInfo<'info>, atp: &AccountInfo<'info>, sys: &AccountInfo<'info>, rem: &[AccountInfo<'info>], amount: u64, decimals: u8, seeds: (Pubkey, Pubkey, [u8; 32], u8)) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    create_ata(atp, payer, launcher_asset, launcher, mint, sys, tp)?;
    let hooked = crate::v2::books::quote_hooked(mint);
    vault_out(tp, vault, mint, launcher_asset, deal, extras_at(rem, 0, hooked), amount, decimals, seeds)
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealOpen<'info> {

    #[account(mut)]
    pub launcher: Signer<'info>,
    #[account(seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump, constraint = launch.load()?.creator == launcher.key() @ FloorError::NotAuthority)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,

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

#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn agency_deal_open<'info>(
    ctx: Context<'info, AgencyDealOpen<'info>>,
    agency: Pubkey,
    ref32: [u8; 32],
    kind: u8,
    kinds: [u8; 8],
    targets: [u128; 8],
    amounts: [u64; 8],
    n: u8,
    proof_mask: u8,
    agency_bps: u16,
    required_hash: [u8; 32],
    n_required: u8,
    expiry: i64,
) -> Result<()> {
    let a = &ctx.accounts;
    let n = n as usize;
    require!((1..=DEAL_ESCROW_STEPS_MAX).contains(&n), FloorError::DealEscrowSteps);
    require!(
        targets[n..].iter().all(|t| *t == 0) && amounts[n..].iter().all(|x| *x == 0) && kinds[n..].iter().all(|k| *k == 0) && (proof_mask as u16) >> n == 0,
        FloorError::DealEscrowSteps
    );
    let now = Clock::get()?.unix_timestamp;
    let wide: [u128; 8] = amounts.map(|x| x as u128);
    let launcher = a.launcher.key();
    let total = ag::check_open_agency(&kinds[..n], &targets[..n], &wide[..n], agency_bps, &agency.to_bytes(), &launcher.to_bytes(), n_required, &required_hash, now, expiry).map_err(map_ag)?;
    let total = u64::try_from(total).map_err(|_| error!(FloorError::DealEscrowSteps))?;
    asset_check(&*a.launch.load()?, kind, &a.asset_mint.key(), &a.asset_token_program.key())?;
    let launch_key = a.launch.key();
    let (want, bump) = Pubkey::find_program_address(&[AGENCY_DEAL_SEED, launch_key.as_ref(), agency.as_ref(), &ref32], &crate::ID);
    require_keys_eq!(a.deal.key(), want, FloorError::BadAccount);
    require!(*a.deal.owner != crate::ID, FloorError::DealEscrowDone);
    let payer = a.launcher.to_account_info();
    let sys = a.system_program.to_account_info();
    let di = a.deal.to_account_info();
    let space = 8 + AGENCY_DEAL_SIZE;
    create_owned(&payer, &di, &sys, space, &crate::ID, &[AGENCY_DEAL_SEED, launch_key.as_ref(), agency.as_ref(), &ref32, &[bump]])?;
    let mi = a.asset_mint.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let vi = a.vault.to_account_info();
    create_ata(&a.associated_token_program.to_account_info(), &payer, &vi, &di, &mi, &sys, &tp)?;
    let before = token_amount(&vi)?;
    let hooked = crate::v2::books::quote_hooked(&mi);
    crate::v2::books::quote_out(&tp, &a.launcher_asset.to_account_info(), &mi, &vi, &payer, hooked, extras_at(ctx.remaining_accounts, 0, hooked), total, a.asset_mint.decimals, &[])?;
    let got = token_amount(&vi)?.checked_sub(before).ok_or(FloorError::Overflow)?;
    require!(got == total, FloorError::DealEscrowFunding);
    {
        let mut d = di.try_borrow_mut_data()?;
        d[..8].copy_from_slice(AgencyDeal::DISCRIMINATOR);
        let e: &mut AgencyDeal = bytemuck::from_bytes_mut(&mut d[8..space]);
        e.version = AGENCY_DEAL_VERSION;
        e.bump = bump;
        e.n = n as u8;
        e.kind = kind;
        e.decimals = a.asset_mint.decimals;
        e.status = ag::STATUS_OFFERED;
        e.fee_bps = DEAL_ESCROW_FEE_BPS;
        e.agency_bps = agency_bps;
        e.n_required = n_required;
        e.expiry = expiry;
        e.opened_at = now;
        e.launch = launch_key;
        e.launcher = launcher;
        e.agency = agency;
        e.asset_mint = mi.key();
        e.asset_token_program = tp.key();
        e.vault = vi.key();
        e.ref32 = ref32;
        e.required_hash = required_hash;
        e.targets = targets;
        e.amounts = amounts;
        e.kinds = kinds;
        for i in 0..n {
            e.proof[i] = v3::proof_initial(proof_mask & (1 << i) != 0);
        }
    }
    emit_event!(ctx, AgencyDealOpened { launch: launch_key, deal: want, launcher, agency, ref32, asset_mint: mi.key(), kind, n: n as u8, targets, amounts, total, expiry });
    emit_event!(ctx, AgencyDealTerms { launch: launch_key, deal: want, kinds, proof_mask, agency_bps, fee_bps: DEAL_ESCROW_FEE_BPS, required_hash, n_required });
    Ok(())
}




#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealBack<'info> {

    #[account(mut)]
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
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


#[derive(Clone, Copy)]
enum Back {
    Withdraw,
    Refund,
    Cancel,
}

fn back_run<'info>(ctx: Context<'info, AgencyDealBack<'info>>, which: Back) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let di = a.deal.to_account_info();
    let pk = a.signer.key();
    let (back, end, cancel, decimals, seeds) = {
        let mut d = deal_mut(&di)?;
        asset_keys(&d, &a.asset_mint.key(), &a.vault.key(), &a.asset_token_program.key())?;
        require_keys_eq!(d.launcher, a.launcher.key(), FloorError::BadAccount);
        let n = d.n as usize;
        let w = wide(&d);
        let (back, end, cancel) = match which {
            Back::Withdraw => {
                require_keys_eq!(pk, d.launcher, FloorError::DealEscrowNotParty);
                (ag::check_withdraw(d.status, d.end, &w[..n]).map_err(map_ag)?, ag::END_WITHDRAWN, None)
            }
            Back::Refund => (ag::check_refund_agency(d.status, d.end, d.released, &w[..n], now, d.expiry).map_err(map_ag)?, ag::END_REFUNDED, None),
            Back::Cancel => {

                let by = if pk == d.launcher {
                    ag::CANCEL_BY_LAUNCHER
                } else if pk == d.agency {
                    ag::CANCEL_BY_AGENCY
                } else {
                    return err!(FloorError::DealEscrowNotParty);
                };
                let (agreed, back) = ag::check_cancel_agency(d.status, d.end, d.cancel, by, d.released, &w[..n]).map_err(map_ag)?;
                d.cancel = agreed;
                let both = agreed & (ag::CANCEL_BY_LAUNCHER | ag::CANCEL_BY_AGENCY) == ag::CANCEL_BY_LAUNCHER | ag::CANCEL_BY_AGENCY;
                (back, if both { ag::END_CANCELLED } else { ag::END_LIVE }, Some((by, agreed)))
            }
        };
        if end != ag::END_LIVE {
            d.end = end;
        }

        (back as u64, end, cancel, d.decimals, seeds_of(&d))
    };
    let launch = seeds.0;
    let deal = di.key();
    if let Some((by, agreed)) = cancel {
        emit_event!(ctx, AgencyDealCancel { launch, deal, by, agreed });
    }
    if end == ag::END_LIVE {
        return Ok(());
    }
    back_to_launcher(
        &a.signer.to_account_info(),
        &a.launcher.to_account_info(),
        &a.launcher_asset.to_account_info(),
        &a.asset_mint.to_account_info(),
        &a.vault.to_account_info(),
        &di,
        &a.asset_token_program.to_account_info(),
        &a.associated_token_program.to_account_info(),
        &a.system_program.to_account_info(),
        ctx.remaining_accounts,
        back,
        decimals,
        seeds,
    )?;
    emit_event!(ctx, AgencyDealEnded { launch, deal, end, back });
    Ok(())
}


pub fn agency_deal_withdraw<'info>(ctx: Context<'info, AgencyDealBack<'info>>) -> Result<()> {
    back_run(ctx, Back::Withdraw)
}


pub fn agency_deal_refund<'info>(ctx: Context<'info, AgencyDealBack<'info>>) -> Result<()> {
    back_run(ctx, Back::Refund)
}


pub fn agency_deal_cancel<'info>(ctx: Context<'info, AgencyDealBack<'info>>) -> Result<()> {
    back_run(ctx, Back::Cancel)
}




struct Rel<'a, 'info> {
    payer: &'a AccountInfo<'info>,
    launch: &'a AccountLoader<'info, LaunchV2>,
    deal: &'a AccountInfo<'info>,
    mint: &'a AccountInfo<'info>,
    vault: &'a AccountInfo<'info>,
    fee_dest: &'a AccountInfo<'info>,
    treasury: &'a AccountInfo<'info>,
    treasury_key: Pubkey,
    agency_link: &'a AccountInfo<'info>,
    tp: &'a AccountInfo<'info>,
    atp: &'a AccountInfo<'info>,
    sys: &'a AccountInfo<'info>,
}



#[inline(never)]
fn release_core<'info>(r: &Rel<'_, 'info>, i: usize, now: i64, value: u128, rem: &[AccountInfo<'info>]) -> Result<AgencyDealReleased> {
    let (s, tiers, kind, amount, decimals, asset_kind, seeds) = {
        let mut d = deal_mut(r.deal)?;
        require_keys_eq!(d.launch, r.launch.key(), FloorError::BadAccount);
        asset_keys(&d, r.mint.key, r.vault.key, r.tp.key)?;
        ag::check_locked(d.status, d.end).map_err(map_ag)?;
        require!(i < d.n as usize, FloorError::DealEscrowSteps);
        let kind = d.kinds[i];

        let tiers = kol_tiers(r.agency_link, &d.agency)?;
        let present = v3::ref_present(tiers.map(|t| t != Pubkey::default()));
        let amount = d.amounts[i];

        v3::check_release_v3(kind, released_bit(&d, i), d.armed_at[i], d.proof[i], d.proof_ends[i], now, d.expiry, value, d.targets[i], amount as u128, d.fee_bps, 0, present).map_err(map3)?;
        let nk = d.n_kols as usize;
        let s = ag::split_agency_release(amount as u128, d.fee_bps, d.agency_bps, present, &d.kol_bps[..nk]).map_err(map_ag)?;
        d.released |= 1u8 << i;

        for k in 0..nk {
            d.kol_owed[k] = d.kol_owed[k].checked_add(s.parts[k] as u64).ok_or(FloorError::Overflow)?;
        }
        d.agency_owed = d.agency_owed.checked_add(s.agency_total() as u64).ok_or(FloorError::Overflow)?;
        let tiers = [0, 1, 2].map(|t| if present[t] { tiers[t] } else { Pubkey::default() });
        (s, tiers, kind, amount, d.decimals, d.kind, seeds_of(&d))
    };
    let (l, ak, rf, bump) = seeds;
    let signer: &[&[u8]] = &[AGENCY_DEAL_SEED, l.as_ref(), ak.as_ref(), &rf, &[bump]];
    let hooked = crate::v2::books::quote_hooked(r.mint);
    let x = floor_hook::cpi::EXTRAS;
    let refs = s.refs.map(|v| v as u64);

    let p = RefPay { payer: r.payer.clone(), system: r.sys.clone(), atp: r.atp.clone(), mint: r.mint.clone(), token_program: r.tp.clone(), vault: r.vault.clone(), authority: r.deal.clone() };
    let (start, gs) = if hooked { (x, 2 + x) } else { (0, 2) };
    let mut g = 0;
    for t in 0..3 {
        if tiers[t] == Pubkey::default() {
            continue;
        }
        let at = start + gs * g;
        let group = rem.get(at..at + gs).ok_or(FloorError::BadAccount)?;
        credit_ref_owed_with(&p, group, hooked, &tiers[t], refs[t], decimals, signer)?;
        g += 1;
    }

    let fee_rest = s.fee_rest as u64;
    let fd = r.fee_dest;
    if asset_kind == ESCROW_KIND_QUOTE {
        require_keys_eq!(*fd.key, r.launch.load()?.quote_vault, FloorError::BadAccount);
        if fee_rest > 0 {
            let before = token_amount(fd)?;
            crate::v2::books::quote_out(r.tp, r.vault, r.mint, fd, r.deal, hooked, extras_at(rem, 0, hooked), fee_rest, decimals, &[signer])?;
            let got = token_amount(fd)?.checked_sub(before).ok_or(FloorError::Overflow)?;
            let mut lm = r.launch.load_mut()?;
            lm.platform_owed = lm.platform_owed.checked_add(got).ok_or(FloorError::Overflow)?;
        }
    } else {
        require!(r.treasury_key != Pubkey::default(), FloorError::TreasuryNotSet);
        require_keys_eq!(*r.treasury.key, r.treasury_key, FloorError::BadAccount);
        create_ata(r.atp, r.payer, fd, r.treasury, r.mint, r.sys, r.tp)?;
        if fee_rest > 0 {
            crate::v2::books::quote_out(r.tp, r.vault, r.mint, fd, r.deal, hooked, extras_at(rem, 0, hooked), fee_rest, decimals, &[signer])?;
        }
    }
    let mut parts = [0u64; AGENCY_KOLS_MAX];
    for (o, v) in parts.iter_mut().zip(s.parts.iter()) {
        *o = *v as u64;
    }
    Ok(AgencyDealReleased {
        launch: l,
        deal: *r.deal.key,
        step: i as u8,
        kind,
        amount,
        fee: s.fee as u64,
        tiers,
        refs,
        fee_rest,
        agency_total: s.agency_total() as u64,
        parts,
        dust: s.dust as u64,
        value,
    })
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealSetRoster<'info> {


    #[account(mut)]
    pub agency: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
    /// CHECK:

    #[account(mut)]
    pub ref_volume_book: Option<UncheckedAccount<'info>>,

    /// CHECK:
    pub config: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub asset_mint: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub vault: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub fee_dest: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub treasury: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub agency_link: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub asset_token_program: Option<UncheckedAccount<'info>>,
    pub associated_token_program: Option<Program<'info, AssociatedToken>>,
}


fn treasury_of(acc: &AccountInfo) -> Result<Pubkey> {
    let (key, _) = Pubkey::find_program_address(&[CONFIG_SEED], &crate::ID);
    require_keys_eq!(*acc.key, key, FloorError::BadAccount);
    require!(*acc.owner == crate::ID, FloorError::BadAccount);
    let d = acc.try_borrow_data()?;
    let size = core::mem::size_of::<Config>();
    require!(d.len() >= 8 + size && d[..8] == *Config::DISCRIMINATOR, FloorError::BadAccount);
    Ok(bytemuck::pod_read_unaligned::<Config>(&d[8..8 + size]).treasury)
}

#[inline(never)]
pub fn agency_deal_set_roster<'info>(ctx: Context<'info, AgencyDealSetRoster<'info>>, kols: Vec<Pubkey>, kol_bps: Vec<u16>, required_mask: u16) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let di = a.deal.to_account_info();
    let launch_key = a.launch.key();
    let rem = ctx.remaining_accounts;
    let nk = kols.len();

    let (has_volume, upfront) = {
        let d = deal_mut(&di)?;
        require_keys_eq!(d.launch, launch_key, FloorError::BadAccount);
        require_keys_eq!(d.agency, a.agency.key(), FloorError::DealEscrowNotParty);
        let keys: Vec<[u8; 32]> = kols.iter().map(|k| k.to_bytes()).collect();
        ag::check_roster(d.status, d.end, now, d.expiry, &d.agency.to_bytes(), &d.launcher.to_bytes(), &keys, &kol_bps, required_mask, d.n_required, &d.required_hash).map_err(map_ag)?;
        let n = d.n as usize;
        (d.kinds[..n].contains(&STEP_VOLUME), d.kinds[..n].iter().position(|k| *k == STEP_UPFRONT))
    };


    let mut vol_src_mask = 0u16;
    let mut vol_at_lock = 0u128;
    let mut used = 0;
    if has_volume {
        let book = a.ref_volume_book.as_ref().ok_or(FloorError::BadAccount)?.to_account_info();
        require_keys_eq!(*book.key, ref_volume_book_key(&launch_key).0, FloorError::BadAccount);
        let payer = a.agency.to_account_info();
        let sys = a.system_program.to_account_info();
        let mut vols = [0u128; AGENCY_KOLS_MAX];
        for (k, kol) in kols.iter().enumerate() {
            vols[k] = if book_has_room(&book, &launch_key, kol)? {
                book_register(&book, &payer, &sys, &launch_key, kol)?
            } else {
                vol_src_mask |= 1 << k;
                let acc = rem.get(used).ok_or(FloorError::BadAccount)?;
                used += 1;
                ref_volume_read(acc, &launch_key, kol)?
            };
        }
        vol_at_lock = ag::roster_volume(&vols[..nk]);
    }
    let mut kol_arr = [Pubkey::default(); AGENCY_KOLS_MAX];
    let mut bps_arr = [0u16; AGENCY_KOLS_MAX];
    kol_arr[..nk].copy_from_slice(&kols);
    bps_arr[..nk].copy_from_slice(&kol_bps);
    {
        let mut d = deal_mut(&di)?;
        d.kols = kol_arr;
        d.kol_bps = bps_arr;
        d.n_kols = nk as u8;
        d.required_mask = required_mask;
        d.vol_src_mask = vol_src_mask;
        d.status = ag::STATUS_LOCKED;
        d.locked_at = now;
        d.vol_at_lock = vol_at_lock;
    }
    emit_event!(ctx, AgencyDealRoster { launch: launch_key, deal: di.key(), n_kols: nk as u8, kols: kol_arr, kol_bps: bps_arr, required_mask, vol_src_mask, locked_at: now, vol_at_lock });

    if let (Some(i), Some(fd)) = (upfront, a.fee_dest.as_ref()) {
        let need = |o: Option<&UncheckedAccount<'info>>| o.map(|x| x.to_account_info()).ok_or_else(|| error!(FloorError::BadAccount));
        let config = need(a.config.as_ref())?;
        let mint = need(a.asset_mint.as_ref())?;
        let vault = need(a.vault.as_ref())?;
        let treasury = need(a.treasury.as_ref())?;
        let link = need(a.agency_link.as_ref())?;
        let tp = need(a.asset_token_program.as_ref())?;
        let atp = a.associated_token_program.as_ref().ok_or(FloorError::BadAccount)?.to_account_info();
        let r = Rel {
            payer: &a.agency.to_account_info(),
            launch: &a.launch,
            deal: &di,
            mint: &mint,
            vault: &vault,
            fee_dest: &fd.to_account_info(),
            treasury: &treasury,
            treasury_key: treasury_of(&config)?,
            agency_link: &link,
            tp: &tp,
            atp: &atp,
            sys: &a.system_program.to_account_info(),
        };
        let ev = release_core(&r, i, now, 0, &rem[used..])?;
        emit_event!(ctx, ev);
    }
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealArm<'info> {
    #[account(seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
    /// CHECK:
    pub ref_volume_book: Option<UncheckedAccount<'info>>,
}


fn step_value<'info>(kind: u8, launch: &AccountLoader<'info, LaunchV2>, base_mint: &AccountInfo<'info>, book: Option<&AccountInfo<'info>>, rvs: &[AccountInfo<'info>], kols: &[Pubkey], vol_src_mask: u16, vol_at_lock: u128) -> Result<(u128, usize)> {
    match kind {
        STEP_MCAP => Ok((market_cap_now(launch, base_mint)?, 0)),
        STEP_VOLUME => {
            let (now, used) = roster_volume_now(&launch.key(), kols, vol_src_mask, book, rvs)?;
            Ok((v3::volume_since(now, vol_at_lock), used))
        }
        _ => Ok((0, 0)),
    }
}


fn value_inputs(d: &AgencyDeal, i: usize) -> Result<(u8, [Pubkey; AGENCY_KOLS_MAX], usize, u16, u128)> {
    require!(i < d.n as usize, FloorError::DealEscrowSteps);
    Ok((d.kinds[i], d.kols, d.n_kols as usize, d.vol_src_mask, d.vol_at_lock))
}

pub fn agency_deal_arm<'info>(ctx: Context<'info, AgencyDealArm<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let clock = Clock::get()?;
    let di = a.deal.to_account_info();
    let i = step as usize;
    let (kind, kols, nk, mask, at_lock) = {
        let d = deal_mut(&di)?;
        require_keys_eq!(d.launch, a.launch.key(), FloorError::BadAccount);
        ag::check_locked(d.status, d.end).map_err(map_ag)?;
        value_inputs(&d, i)?
    };
    let book = a.ref_volume_book.as_ref().map(|b| b.to_account_info());
    let (value, _) = step_value(kind, &a.launch, &a.base_mint.to_account_info(), book.as_ref(), ctx.remaining_accounts, &kols[..nk], mask, at_lock)?;
    {
        let mut d = deal_mut(&di)?;
        v3::check_arm_v3(kind, released_bit(&d, i), d.armed_at[i], clock.unix_timestamp, d.expiry, value, d.targets[i]).map_err(map3)?;
        d.armed_at[i] = clock.unix_timestamp;
        d.armed_slot[i] = clock.slot;
    }
    emit_event!(ctx, AgencyDealArmed { launch: a.launch.key(), deal: di.key(), step, value, armed_at: clock.unix_timestamp });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealRelease<'info> {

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
    pub deal: UncheckedAccount<'info>,
    /// CHECK:
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:

    #[account(mut)]
    pub fee_dest: UncheckedAccount<'info>,
    /// CHECK:
    pub treasury: UncheckedAccount<'info>,
    /// CHECK:
    pub agency_link: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    /// CHECK:
    pub ref_volume_book: Option<UncheckedAccount<'info>>,
}

pub fn agency_deal_release<'info>(ctx: Context<'info, AgencyDealRelease<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let di = a.deal.to_account_info();
    let i = step as usize;
    let (kind, kols, nk, mask, at_lock) = {
        let d = deal_mut(&di)?;
        require_keys_eq!(d.launch, a.launch.key(), FloorError::BadAccount);
        value_inputs(&d, i)?
    };
    let book = a.ref_volume_book.as_ref().map(|b| b.to_account_info());
    let rem = ctx.remaining_accounts;
    let (value, used) = step_value(kind, &a.launch, &a.base_mint.to_account_info(), book.as_ref(), rem, &kols[..nk], mask, at_lock)?;
    let r = Rel {
        payer: &a.caller.to_account_info(),
        launch: &a.launch,
        deal: &di,
        mint: &a.asset_mint.to_account_info(),
        vault: &a.vault.to_account_info(),
        fee_dest: &a.fee_dest.to_account_info(),
        treasury: &a.treasury.to_account_info(),
        treasury_key: a.config.load()?.treasury,
        agency_link: &a.agency_link.to_account_info(),
        tp: &a.asset_token_program.to_account_info(),
        atp: &a.associated_token_program.to_account_info(),
        sys: &a.system_program.to_account_info(),
    };
    let ev = release_core(&r, i, now, value, &rem[used..])?;
    emit_event!(ctx, ev);
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealPay<'info> {

    #[account(mut)]
    pub caller: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
    /// CHECK:
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


fn take_owed(d: &mut AgencyDeal, k: usize) -> Result<(Pubkey, u64)> {
    if k == 10 {
        let v = d.agency_owed;
        d.agency_owed = 0;
        return Ok((d.agency, v));
    }
    require!(k < d.n_kols as usize, FloorError::AgencyDealRoster);
    let v = d.kol_owed[k];
    d.kol_owed[k] = 0;
    Ok((d.kols[k], v))
}

fn place_of(k: usize) -> u8 {
    if k == 10 {
        ag::PLACE_AGENCY
    } else {
        k as u8
    }
}



pub fn agency_deal_pay<'info>(ctx: Context<'info, AgencyDealPay<'info>>, places: u16) -> Result<()> {
    let a = &ctx.accounts;
    require!(places >> 11 == 0, FloorError::AgencyDealRoster);
    let di = a.deal.to_account_info();
    let mi = a.asset_mint.to_account_info();
    let vi = a.vault.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let (decimals, seeds) = {
        let d = deal_mut(&di)?;
        asset_keys(&d, mi.key, vi.key, tp.key)?;
        (d.decimals, seeds_of(&d))
    };
    let hooked = crate::v2::books::quote_hooked(&mi);
    let rem = ctx.remaining_accounts;
    let (shared, gs) = if hooked { (5, 3) } else { (0, 2) };
    require!(rem.len() >= shared, FloorError::BadAccount);
    let mut g = 0;
    for k in 0..=10usize {
        if places & (1 << k) == 0 {
            continue;
        }
        let at = shared + gs * g;
        g += 1;
        let group = rem.get(at..at + gs).ok_or(FloorError::BadAccount)?;
        let (payee, amount) = {
            let mut d = deal_mut(&di)?;
            take_owed(&mut d, k)?
        };
        require_keys_eq!(*group[0].key, payee, FloorError::BadAccount);
        if amount == 0 {
            continue;
        }
        create_ata(&a.associated_token_program.to_account_info(), &a.caller.to_account_info(), &group[1], &group[0], &mi, &a.system_program.to_account_info(), &tp)?;
        let six;
        let extras = if hooked {
            six = crate::v2::books::quote_six(&rem[..3], &rem[4], &rem[3], &group[2]);
            Some(&six[..])
        } else {
            None
        };
        vault_out(&tp, &vi, &mi, &group[1], &di, extras, amount, decimals, seeds)?;
        emit_event!(ctx, AgencyDealPaid { launch: seeds.0, deal: di.key(), place: place_of(k), payee, amount, owed: false });
    }
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealClaim<'info> {

    pub payee: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
    /// CHECK:
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub dest: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
}


pub fn agency_deal_claim<'info>(ctx: Context<'info, AgencyDealClaim<'info>>, place: u8) -> Result<()> {
    let a = &ctx.accounts;
    let di = a.deal.to_account_info();
    let mi = a.asset_mint.to_account_info();
    let vi = a.vault.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let k = if place == ag::PLACE_AGENCY { 10 } else { place as usize };
    require!(k <= 10, FloorError::AgencyDealRoster);
    let (payee, amount, decimals, seeds) = {
        let mut d = deal_mut(&di)?;
        asset_keys(&d, mi.key, vi.key, tp.key)?;
        let (payee, amount) = take_owed(&mut d, k)?;
        (payee, amount, d.decimals, seeds_of(&d))
    };
    require_keys_eq!(a.payee.key(), payee, FloorError::DealEscrowNotParty);
    require!(amount > 0, FloorError::NothingToDo);
    let hooked = crate::v2::books::quote_hooked(&mi);
    vault_out(&tp, &vi, &mi, &a.dest.to_account_info(), &di, extras_at(ctx.remaining_accounts, 0, hooked), amount, decimals, seeds)?;
    emit_event!(ctx, AgencyDealPaid { launch: seeds.0, deal: di.key(), place, payee, amount, owed: false });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealParty<'info> {

    pub party: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
}


pub fn agency_deal_submit_proof<'info>(ctx: Context<'info, AgencyDealParty<'info>>, step: u8, proof_hash: [u8; 32]) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let di = a.deal.to_account_info();
    let i = step as usize;
    let (launch, state, ends) = {
        let mut d = deal_mut(&di)?;
        require_keys_eq!(d.agency, a.party.key(), FloorError::DealEscrowNotParty);
        ag::check_locked(d.status, d.end).map_err(map_ag)?;
        require!(i < d.n as usize, FloorError::DealEscrowSteps);
        let (state, ends) = v3::check_submit(d.proof[i], released_bit(&d, i), now, d.expiry).map_err(map3)?;
        d.proof[i] = state;
        d.proof_ends[i] = ends;
        d.proof_hash[i] = proof_hash;
        (d.launch, state, ends)
    };
    emit_event!(ctx, AgencyDealProof { launch, deal: di.key(), step, state, by: a.party.key(), proof_hash, ends });
    Ok(())
}


pub fn agency_deal_object<'info>(ctx: Context<'info, AgencyDealParty<'info>>, step: u8) -> Result<()> {
    let a = &ctx.accounts;
    let now = Clock::get()?.unix_timestamp;
    let di = a.deal.to_account_info();
    let i = step as usize;
    let (launch, state, hash, ends) = {
        let mut d = deal_mut(&di)?;
        require_keys_eq!(d.launcher, a.party.key(), FloorError::DealEscrowNotParty);
        ag::check_locked(d.status, d.end).map_err(map_ag)?;
        require!(i < d.n as usize, FloorError::DealEscrowSteps);
        let state = v3::check_object(d.proof[i], d.proof_ends[i], released_bit(&d, i), now).map_err(map3)?;
        d.proof[i] = state;
        (d.launch, state, d.proof_hash[i], d.proof_ends[i])
    };
    emit_event!(ctx, AgencyDealProof { launch, deal: di.key(), step, state, by: a.party.key(), proof_hash: hash, ends });
    Ok(())
}





pub fn agency_deal_leave<'info>(ctx: Context<'info, AgencyDealParty<'info>>, place: u8) -> Result<()> {
    let a = &ctx.accounts;
    let di = a.deal.to_account_info();
    let k = place as usize;
    let (launch, kol, bps) = {
        let mut d = deal_mut(&di)?;
        let nk = d.n_kols as usize;
        require!(k < nk && d.kols[k] == a.party.key(), FloorError::DealEscrowNotParty);
        ag::check_leave(d.status, d.end, d.released, d.n).map_err(map_ag)?;
        let bps = ag::leave_roster(&d.kol_bps[..nk], k).map_err(map_ag)?;
        d.kol_bps = bps;
        (d.launch, d.kols[k], bps)
    };
    emit_event!(ctx, AgencyDealLeft { launch, deal: di.key(), place, kol, kol_bps: bps });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct AgencyDealClose<'info> {

    #[account(mut)]
    pub caller: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub deal: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub asset_mint: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub launcher: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub launcher_asset: UncheckedAccount<'info>,
    pub asset_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


fn harvest<'info>(tp: &AccountInfo<'info>, mint: &AccountInfo<'info>, vault: &AccountInfo<'info>) -> Result<()> {
    if *tp.key != anchor_spl::token_2022::ID {
        return Ok(());
    }
    let fee = mint.try_borrow_data().is_ok_and(|d| mint_tlv(&d).iter().any(|(t, _)| *t == EXT_TRANSFER_FEE));
    if !fee {
        return Ok(());
    }
    use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};

    let ix = Instruction { program_id: *tp.key, accounts: vec![AccountMeta::new(*mint.key, false), AccountMeta::new(*vault.key, false)], data: vec![26, 4] };
    anchor_lang::solana_program::program::invoke(&ix, &[mint.clone(), vault.clone()])?;
    Ok(())
}



pub fn agency_deal_close<'info>(ctx: Context<'info, AgencyDealClose<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    let di = a.deal.to_account_info();
    let mi = a.asset_mint.to_account_info();
    let vi = a.vault.to_account_info();
    let tp = a.asset_token_program.to_account_info();
    let (decimals, seeds) = {
        let d = deal_mut(&di)?;
        asset_keys(&d, mi.key, vi.key, tp.key)?;
        require_keys_eq!(d.launcher, a.launcher.key(), FloorError::BadAccount);
        let owed_any = d.agency_owed > 0 || d.kol_owed.iter().any(|v| *v > 0);
        ag::check_close(d.end, d.released, d.n, owed_any).map_err(map_ag)?;
        (d.decimals, seeds_of(&d))
    };
    harvest(&tp, &mi, &vi)?;
    let stray = token_amount(&vi)?;
    back_to_launcher(
        &a.caller.to_account_info(),
        &a.launcher.to_account_info(),
        &a.launcher_asset.to_account_info(),
        &mi,
        &vi,
        &di,
        &tp,
        &a.associated_token_program.to_account_info(),
        &a.system_program.to_account_info(),
        ctx.remaining_accounts,
        stray,
        decimals,
        seeds,
    )?;
    let (l, ak, rf, bump) = seeds;
    let signer: &[&[u8]] = &[AGENCY_DEAL_SEED, l.as_ref(), ak.as_ref(), &rf, &[bump]];
    let li = a.launcher.to_account_info();
    anchor_spl::token_interface::close_account(CpiContext::new_with_signer(
        tp.key(),
        anchor_spl::token_interface::CloseAccount { account: vi.clone(), destination: li.clone(), authority: di.clone() },
        &[signer],
    ))?;

    let lamports = di.lamports();
    **li.try_borrow_mut_lamports()? = li.lamports().checked_add(lamports).ok_or(FloorError::Overflow)?;
    **di.try_borrow_mut_lamports()? = 0;
    di.assign(&anchor_lang::system_program::ID);
    di.resize(0)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_agency_error_maps_in_order() {
        use AgencyError::*;
        let code = |e: Error| match e {
            Error::AnchorError(a) => a.error_code_number,
            Error::ProgramError(_) => u32::MAX,
        };
        let all = [Steps, Expiry, Target, NotArmed, TooSoon, Done, Expired, NotExpired, Overflow, Agency, ProofNotRequired, ProofState, WindowClosed, NoObjectionLeft, NotProven];
        for e in all {
            assert_ne!(code(map_ag(e)), u32::MAX, "{e:?}");
        }
        let off = anchor_lang::error::ERROR_CODE_OFFSET;
        assert_eq!(code(map_ag(Roster)), off + FloorError::AgencyDealRoster as u32);
        assert_eq!(code(map_ag(State)), off + FloorError::AgencyDealState as u32);
        assert_eq!(code(map_ag(Required)), off + FloorError::AgencyDealRequired as u32);
        assert_eq!(FloorError::AgencyDealState as u32, FloorError::AgencyDealRoster as u32 + 1);
        assert_eq!(FloorError::AgencyDealRequired as u32, FloorError::AgencyDealRoster as u32 + 2);
        assert_eq!(FloorError::AgencyDealRoster as u32, FloorError::OfficeNoMerge as u32 + 1);

        assert_eq!(code(map_ag(Steps)), off + FloorError::DealEscrowSteps as u32);
        assert_eq!(code(map_ag(NotProven)), off + FloorError::DealEscrowNotProven as u32);
        assert_eq!(code(map_ag(Agency)), off + FloorError::DealEscrowAgency as u32);
        assert_eq!(code(map_ag(Overflow)), off + FloorError::Overflow as u32);
    }
}
