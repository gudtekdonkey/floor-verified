





















use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token::{self, CloseAccount, InitializeAccount3};
use anchor_spl::token_interface::{Mint, TokenInterface};

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, Claimed, CreatorBuyUnlocked, DealFeePaid};
use crate::instructions::util::{ata, token_amount, transfer};
use crate::state::*;
use crate::v2::state::LaunchV2;

#[event_cpi]
#[derive(Accounts)]
pub struct Claim<'info> {
    #[account(mut)]
    pub sender: Signer<'info>,
    /// CHECK:
    pub wallet: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    pub quote_token_program: Interface<'info, TokenInterface>,
    /// CHECK:
    #[account(mut, address = ata(&wallet.key(), &quote_mint.key(), &quote_token_program.key()) @ FloorError::BadAccount)]
    pub destination: UncheckedAccount<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    /// CHECK:

    #[account(mut)]
    pub ref_owed: Option<UncheckedAccount<'info>>,
    /// CHECK:
    #[account(mut)]
    pub ref_owed_vault: Option<UncheckedAccount<'info>>,
    pub system_program: Program<'info, System>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

#[derive(Default, Clone, Copy)]
struct Taken {
    creator: u64,
    creator_ref: u64,
    team_slot: u64,
    extra: u64,

    holder: u64,


    deal: Option<(u8, u64, u64, u64)>,

    agency: u64,
}

impl Taken {
    fn total(&self) -> Option<u64> {
        let t = self.creator.checked_add(self.creator_ref)?.checked_add(self.team_slot)?.checked_add(self.extra)?;
        let t = t.checked_add(self.holder)?;
        Some(t)
    }
}



#[allow(clippy::too_many_arguments)]
fn take<'info>(li: &'info AccountInfo<'info>, vi: &AccountInfo<'info>, si: &AccountInfo<'info>, wallet: &Pubkey, types: u8, quote_mint: &Pubkey, qprog: &Pubkey) -> Result<(Taken, u64, [u8; 32], u8)> {
    let loader = AccountLoader::<LaunchV2>::try_from(li)?;
    require!(li.is_writable && vi.is_writable, FloorError::BadAccount);
    let key = wallet.to_bytes();
    let mut t = Taken::default();
    let mut l = loader.load_mut()?;
    require_keys_eq!(l.quote_mint, *quote_mint, FloorError::BadAccount);

    require_keys_eq!(*qprog, l.quote_token_program, FloorError::BadAccount);
    require_keys_eq!(vi.key(), l.quote_vault, FloorError::BadAccount);
    let at = Pubkey::create_program_address(&[LAUNCH_SEED, l.base_mint.as_ref(), &[l.bump]], &crate::ID).map_err(|_| error!(FloorError::BadAccount))?;
    require_keys_eq!(at, li.key(), FloorError::BadAccount);
    if types & CLAIM_CREATOR != 0 && l.creator == *wallet {
        t.creator = core::mem::take(&mut l.creator_owed);
    }
    if types & CLAIM_CREATOR_REF != 0 {
        for i in 0..3 {
            if l.creator_ref[i] == *wallet {
                t.creator_ref = t.creator_ref.checked_add(core::mem::take(&mut l.creator_ref_owed[i])).ok_or(FloorError::Overflow)?;
            }
        }
    }

    if types & CLAIM_TEAM_SLOT != 0 && si.key() != li.key() {
        require!(*si.owner == crate::ID && si.is_writable, FloorError::BadAccount);
        let mut d = si.try_borrow_mut_data()?;
        require!(d.len() >= 8 + TEAM_SLOT_SIZE && d[..8] == *TeamSlot::DISCRIMINATOR, FloorError::BadAccount);
        let s: &mut TeamSlot = bytemuck::from_bytes_mut(&mut d[8..8 + TEAM_SLOT_SIZE]);
        require_keys_eq!(s.launch, li.key(), FloorError::BadAccount);

        if let Some(i) = s.members.iter().position(|m| m.state == MEMBER_IN && m.kind == KIND_WALLET && m.key == key) {
            let v = core::mem::take(&mut l.slot_owed[i]);
            l.slot_owed_total = l.slot_owed_total.checked_sub(v).ok_or(FloorError::ClaimsShort)?;

            let bps = s.members[i].deal_fee_bps;
            let abps = s.members[i].agency_bps;
            let (fee, agency, rest) = if abps == 0 {
                let (fee, rest) = floor_math::v2::team::deal_fee(v as u128, bps).map_err(|_| error!(FloorError::MathFailed))?;
                (fee as u64, 0u64, rest as u64)
            } else {


                let r = floor_math::v2::escrow_v3::split_release(v as u128, bps, abps, [false; 3]).map_err(|_| error!(FloorError::MathFailed))?;
                (r.fee as u64, r.agency as u64, r.kol as u64)
            };
            if fee > 0 {
                l.platform_owed = l.platform_owed.checked_add(fee).ok_or(FloorError::Overflow)?;
            }
            if (bps > 0 || abps > 0) && v > 0 {
                t.deal = Some((i as u8, v, fee, agency));
            }
            t.agency = agency;
            let m = &mut s.members[i];
            m.earned = m.earned.checked_add(rest).ok_or(FloorError::Overflow)?;
            m.withdrawn = m.withdrawn.checked_add(rest).ok_or(FloorError::Overflow)?;
            t.team_slot = rest;
        }
    }
    let booked = l.quote_booked().ok_or(FloorError::Overflow)?;
    Ok((t, booked, l.base_mint.to_bytes(), l.bump))
}



fn seat_has_agency(li: &AccountInfo, si: &AccountInfo, wallet: &Pubkey) -> bool {
    if si.key() == li.key() || *si.owner != crate::ID {
        return false;
    }
    let Ok(d) = si.try_borrow_data() else { return false };
    if d.len() < 8 + TEAM_SLOT_SIZE || d[..8] != *TeamSlot::DISCRIMINATOR {
        return false;
    }
    let s: &TeamSlot = bytemuck::from_bytes(&d[8..8 + TEAM_SLOT_SIZE]);
    let key = wallet.to_bytes();
    s.launch == li.key() && s.members.iter().any(|m| m.state == MEMBER_IN && m.kind == KIND_WALLET && m.key == key && m.agency_bps > 0)
}



#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn pay_agency<'info>(a: &Claim<'info>, li: &AccountInfo<'info>, vi: &AccountInfo<'info>, b: &[AccountInfo<'info>], place: u8, part: u64, x: Option<&[AccountInfo<'info>]>, src_pos: Option<&AccountInfo<'info>>, seeds: &[&[u8]]) -> Result<()> {
    let (sa, ag, aa) = (&b[0], &b[1], &b[2]);
    let agency = {
        let d = sa.try_borrow_data()?;
        require!(*sa.owner == crate::ID && d.len() >= 8 + SEAT_AGENCY_SIZE && d[..8] == *SeatAgency::DISCRIMINATOR, FloorError::BadAccount);
        let r: &SeatAgency = bytemuck::from_bytes(&d[8..8 + SEAT_AGENCY_SIZE]);
        require!(r.launch == li.key() && r.index == place, FloorError::BadAccount);
        let at = Pubkey::create_program_address(&[SEAT_AGENCY_SEED, li.key.as_ref(), &[place], &[r.bump]], &crate::ID).map_err(|_| error!(FloorError::BadAccount))?;
        require_keys_eq!(at, sa.key(), FloorError::BadAccount);
        r.agency
    };
    require_keys_eq!(ag.key(), agency, FloorError::BadAccount);
    let qm = a.quote_mint.to_account_info();
    let qp = a.quote_token_program.to_account_info();
    require!(aa.is_writable, FloorError::BadAccount);
    require_keys_eq!(aa.key(), ata(&agency, &qm.key(), &qp.key()), FloorError::BadAccount);
    if part == 0 {
        return Ok(());
    }
    if aa.data_is_empty() {
        associated_token::create_idempotent(CpiContext::new(
            a.associated_token_program.key(),
            associated_token::Create {
                payer: a.sender.to_account_info(),
                associated_token: aa.clone(),
                authority: ag.clone(),
                mint: qm.clone(),
                system_program: a.system_program.to_account_info(),
                token_program: qp.clone(),
            },
        ))?;
    }

    let six = match (x, src_pos) {
        (Some(x), Some(src)) => Some(crate::v2::books::quote_six(x, &x[4], src, b.get(3).ok_or(FloorError::HookAccountsMissing)?)),
        _ => None,
    };
    crate::v2::books::quote_out(&qp, vi, &qm, aa, li, x.is_some(), six.as_ref().map(|x| &x[..]), part, a.quote_mint.decimals, &[seeds])
}


fn place_in(si: &AccountInfo, wallet: &Pubkey) -> Result<u8> {
    let d = si.try_borrow_data()?;
    let s: &TeamSlot = bytemuck::from_bytes(&d[8..8 + TEAM_SLOT_SIZE]);
    let key = wallet.to_bytes();
    s.members.iter().position(|m| m.state == MEMBER_IN && m.kind == KIND_WALLET && m.key == key).map(|i| i as u8).ok_or_else(|| error!(FloorError::BadAccount))
}




#[inline(never)]
fn take_holder_bit<'info>(li: &'info AccountInfo<'info>, hx: &'info [AccountInfo<'info>], hook: &'info AccountInfo<'info>, wallet: &Pubkey, seeds: &[&[u8]]) -> Result<u64> {
    use crate::v2::instructions::claim_holder::*;
    let (book, pos, wallet_base) = (&hx[0], &hx[1], &hx[2]);
    check_hook_program(hook)?;
    check_book(book, li.key)?;
    check_position_address(pos, li.key, wallet)?;
    let base_mint = AccountLoader::<LaunchV2>::try_from(li)?.load()?.base_mint;
    require_keys_eq!(wallet_base.key(), ata(wallet, &base_mint, &anchor_spl::token_2022::ID), FloorError::BadAccount);
    if *pos.owner != FLOOR_HOOK_ID || pos.data_len() < POSITION_LEN {
        return Ok(0);
    }
    hook_invoke(
        hook,
        HOOK_IX_TAKE,

        vec![
            anchor_lang::solana_program::instruction::AccountMeta::new_readonly(li.key(), true),
            anchor_lang::solana_program::instruction::AccountMeta::new(*book.key, false),
            anchor_lang::solana_program::instruction::AccountMeta::new(*pos.key, false),
            anchor_lang::solana_program::instruction::AccountMeta::new_readonly(*wallet_base.key, false),
        ],
        &[li.clone(), book.clone(), pos.clone(), wallet_base.clone()],
        &[seeds],
    )?;
    let (from, data) = anchor_lang::solana_program::program::get_return_data().ok_or(FloorError::BadAccount)?;
    require_keys_eq!(from, FLOOR_HOOK_ID, FloorError::BadAccount);
    require!(data.len() == 8, FloorError::BadAccount);
    let owed = u64::from_le_bytes(data[..8].try_into().unwrap());
    let loader = AccountLoader::<LaunchV2>::try_from(li)?;
    let mut l = loader.load_mut()?;
    l.holder_owed = l.holder_owed.checked_sub(owed).ok_or(FloorError::ClaimsShort)?;
    Ok(owed)
}



fn take_ref_owed(ro: &AccountInfo, wallet: &Pubkey, quote_mint: &Pubkey) -> Result<(u64, u8)> {
    if ro.data_is_empty() && *ro.owner == anchor_lang::system_program::ID {
        return Ok((0, 0));
    }
    require!(*ro.owner == crate::ID && ro.is_writable, FloorError::BadAccount);
    let mut d = ro.try_borrow_mut_data()?;
    require!(d.len() >= 8 + REF_OWED_SIZE && d[..8] == *RefOwed::DISCRIMINATOR, FloorError::BadAccount);
    let r: &mut RefOwed = bytemuck::from_bytes_mut(&mut d[8..8 + REF_OWED_SIZE]);
    require!(r.referrer == *wallet && r.quote_mint == *quote_mint, FloorError::BadAccount);
    let at = Pubkey::create_program_address(&[REF_OWED_SEED, wallet.as_ref(), quote_mint.as_ref(), &[r.bump]], &crate::ID).map_err(|_| FloorError::BadAccount)?;
    require_keys_eq!(at, ro.key(), FloorError::BadAccount);
    let v = core::mem::take(&mut r.owed);
    r.paid = r.paid.checked_add(v).ok_or(FloorError::Overflow)?;
    Ok((v, r.bump))
}




#[inline(never)]
#[allow(clippy::type_complexity)]
fn take_team_buy<'info>(li: &'info AccountInfo<'info>, si: &AccountInfo<'info>, wallet: &Pubkey, now: u64, types: u16) -> Result<(Option<([u64; crate::constants::MAX_MEMBERS], u64)>, u64, u64, Pubkey)> {
    let loader = AccountLoader::<LaunchV2>::try_from(li)?;
    let mut place = [false; crate::constants::MAX_MEMBERS];
    if si.key() != li.key() {
        require!(*si.owner == crate::ID, FloorError::BadAccount);
        let d = si.try_borrow_data()?;
        require!(d.len() >= 8 + TEAM_SLOT_SIZE && d[..8] == *TeamSlot::DISCRIMINATOR, FloorError::BadAccount);
        let s: &TeamSlot = bytemuck::from_bytes(&d[8..8 + TEAM_SLOT_SIZE]);
        require_keys_eq!(s.launch, li.key(), FloorError::BadAccount);
        let key = wallet.to_bytes();
        if let Some(i) = s.members.iter().position(|m| m.state == MEMBER_IN && m.kind == KIND_WALLET && m.key == key) {
            place[i] = true;
        }
    }
    let mut l = loader.load_mut()?;
    if l.creator == *wallet {
        place[0] = true;
    }
    let split = if types & CLAIM_TEAM_BUY as u16 != 0 { l.split_team_buy(now, true)? } else { None };

    let due = l.team_buy_due(now);
    let mut paid = 0u64;
    let mut buy0 = 0u64;
    let mut bought = 0u64;
    for i in 0..crate::constants::MAX_MEMBERS {
        if place[i] {
            if types & CLAIM_TEAM_BUY as u16 != 0 && due {
                let b = l.take_team_buy(i)?;
                if i == 0 {
                    buy0 = b;
                }
                paid = paid.checked_add(b).ok_or(FloorError::Overflow)?;
            }

            if types & CLAIM_SHARE_BOUGHT != 0 {
                bought = bought.checked_add(l.take_share_bought(i)?).ok_or(FloorError::Overflow)?;
            }
        }
    }
    Ok((split.map(|m| (m, buy0)), paid, bought, l.creator))
}



#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn pay_tokens<'info>(li: &'info AccountInfo<'info>, bm: &AccountInfo<'info>, tv: &AccountInfo<'info>, bd: &AccountInfo<'info>, extras: &[AccountInfo<'info>], t22: &AccountInfo<'info>, a: &Claim<'info>, tokens: u64, seeds: &[&[u8]]) -> Result<()> {
    let (base_mint, booked) = {
        let l = AccountLoader::<LaunchV2>::try_from(li)?;
        let l = l.load()?;
        (l.base_mint, l.tokens_booked().ok_or(FloorError::Overflow)?)
    };
    require_keys_eq!(bm.key(), base_mint, FloorError::BadAccount);
    require!(tv.is_writable && bd.is_writable, FloorError::BadAccount);
    require_keys_eq!(tv.key(), ata(&li.key(), &base_mint, &anchor_spl::token_2022::ID), FloorError::BadAccount);
    require_keys_eq!(bd.key(), ata(&a.wallet.key(), &base_mint, &anchor_spl::token_2022::ID), FloorError::BadAccount);
    if bd.data_is_empty() {
        associated_token::create_idempotent(CpiContext::new(
            a.associated_token_program.key(),
            associated_token::Create {
                payer: a.sender.to_account_info(),
                associated_token: bd.clone(),
                authority: a.wallet.to_account_info(),
                mint: bm.clone(),
                system_program: a.system_program.to_account_info(),
                token_program: t22.clone(),
            },
        ))?;
    }
    let decimals = {
        let d = bm.try_borrow_data()?;
        *d.get(44).ok_or(FloorError::BadAccount)?
    };
    crate::v2::books::base_out(t22, tv, bm, bd, li, extras, tokens, decimals, &[seeds])?;
    require!(token_amount(tv)? >= booked, FloorError::ClaimsShort);
    Ok(())
}

pub const UNWRAP_SEED: &[u8] = b"unwrap";
const TOKEN_ACCOUNT_LEN: u64 = 165;


fn unwrap_target<'info>(rem: &'info [AccountInfo<'info>], at: usize, a: &Claim<'info>) -> Result<Option<(&'info AccountInfo<'info>, u8)>> {
    if a.quote_mint.key() != token::spl_token::native_mint::ID || a.quote_token_program.key() != token::ID || rem.len() <= at {
        return Ok(None);
    }
    let ui = &rem[at];
    let (k, bump) = Pubkey::find_program_address(&[UNWRAP_SEED, a.wallet.key().as_ref()], &crate::ID);
    require_keys_eq!(ui.key(), k, FloorError::BadAccount);

    require!(ui.is_writable && ui.data_is_empty() && *ui.owner == anchor_lang::system_program::ID, FloorError::BadAccount);
    let w = a.wallet.to_account_info();
    Ok((w.is_writable && *w.owner == anchor_lang::system_program::ID).then_some((ui, bump)))
}

pub fn claim<'info>(ctx: Context<'info, Claim<'info>>, wallet: Pubkey, types: u8, launches: u8) -> Result<()> {

    require!(types != 0, FloorError::NothingToDo);
    require!(types != 0 && types & !CLAIM_KNOWN == 0, FloorError::UnknownClaimType);
    claim_types(ctx, wallet, types as u16, launches)
}


pub fn claim_wide<'info>(ctx: Context<'info, Claim<'info>>, wallet: Pubkey, types: u16, launches: u8) -> Result<()> {

    require!(types != 0, FloorError::NothingToDo);
    let known = crate::v2::state::CLAIM_KNOWN_WIDE;
    require!(types != 0 && types & !known == 0, FloorError::UnknownClaimType);
    claim_types(ctx, wallet, types, launches)
}

fn claim_types<'info>(ctx: Context<'info, Claim<'info>>, wallet: Pubkey, types: u16, launches: u8) -> Result<()> {
    let a = &ctx.accounts;
    require_keys_eq!(wallet, a.wallet.key(), FloorError::BadAccount);
    let rem = ctx.remaining_accounts;
    let n = launches as usize;

    let tok = types & (CLAIM_TEAM_BUY as u16 | CLAIM_SHARE_BOUGHT) != 0;



    let hb = if types & crate::v2::state::CLAIM_HOLDER != 0 { 3 } else { 0 };
    let gs = if tok { 6 + crate::v2::books::BASE_EXTRAS } else { 3 } + hb;
    let hk = (hb > 0) as usize;
    require!(rem.len() >= gs * n + tok as usize + hk, FloorError::BadAccount);
    let t22 = if tok {
        require_keys_eq!(rem[gs * n].key(), anchor_spl::token_2022::ID, FloorError::BadAccount);
        Some(&rem[gs * n])
    } else {
        None
    };
    let now = Clock::get()?.unix_timestamp.max(0) as u64;
    let quote_mint = a.quote_mint.key();
    let qprog = a.quote_token_program.key();
    let qp = a.quote_token_program.to_account_info();
    let qm = a.quote_mint.to_account_info();
    let dest = a.destination.to_account_info();
    let qd = a.quote_mint.decimals;
    let tail = gs * n + tok as usize + hk;

    let holder_bit = crate::v2::state::CLAIM_HOLDER;
    let quote_bits = types & ((CLAIM_CREATOR | CLAIM_CREATOR_REF | CLAIM_TEAM_SLOT | CLAIM_TRADER_REF | CLAIM_EXTRA) as u16 | holder_bit) != 0;
    let hooked = quote_bits && crate::v2::books::quote_hooked(&qm);


    let ab = 3 + hooked as usize;
    let agencies = if types & CLAIM_TEAM_SLOT as u16 != 0 { (0..n).filter(|&g| seat_has_agency(&rem[gs * g], &rem[gs * g + 2 + hb], &wallet)).count() } else { 0 };
    let end = rem.len().checked_sub(ab * agencies).filter(|&e| e >= tail).ok_or(FloorError::BadAccount)?;
    let (rem, ablock) = rem.split_at(end);
    let mut next_agency = 0usize;
    let unwrap = unwrap_target(rem, tail, a)?;
    let b8 = types & CLAIM_TRADER_REF as u16 != 0 && a.ref_owed.is_some();
    let qx = crate::v2::books::quote_block(rem, tail, hooked, n + b8 as usize)?;

    let qsix = |src: usize| qx.map(|x| crate::v2::books::quote_six(x, &x[4], &x[crate::v2::books::QUOTE_BLOCK + src], &x[3]));
    let wb = wallet.to_bytes();
    let unwrap_bump = [unwrap.map_or(0, |u| u.1)];
    let unwrap_seeds: &[&[u8]] = &[UNWRAP_SEED, &wb, &unwrap_bump];

    let to = unwrap.map_or(dest.clone(), |u| u.0.clone());
    let open_ata = || -> Result<()> {
        associated_token::create_idempotent(CpiContext::new(
            a.associated_token_program.key(),
            associated_token::Create {
                payer: a.sender.to_account_info(),
                associated_token: dest.clone(),
                authority: a.wallet.to_account_info(),
                mint: qm.clone(),
                system_program: a.system_program.to_account_info(),
                token_program: qp.clone(),
            },
        ))
    };

    let mut opened = unwrap.is_none() && !a.destination.data_is_empty();
    let mut open = || -> Result<()> {
        if !opened {
            match unwrap {
                Some(_) => {
                    let sys = a.system_program.key();
                    let need = Rent::get()?.minimum_balance(TOKEN_ACCOUNT_LEN as usize);
                    if to.lamports() == 0 {
                        anchor_lang::system_program::create_account(
                            CpiContext::new_with_signer(sys, anchor_lang::system_program::CreateAccount { from: a.sender.to_account_info(), to: to.clone() }, &[unwrap_seeds]),
                            need,
                            TOKEN_ACCOUNT_LEN,
                            &token::ID,
                        )?;
                    } else {
                        let top = need.saturating_sub(to.lamports());
                        if top > 0 {
                            anchor_lang::system_program::transfer(CpiContext::new(sys, anchor_lang::system_program::Transfer { from: a.sender.to_account_info(), to: to.clone() }), top)?;
                        }
                        anchor_lang::system_program::allocate(CpiContext::new_with_signer(sys, anchor_lang::system_program::Allocate { account_to_allocate: to.clone() }, &[unwrap_seeds]), TOKEN_ACCOUNT_LEN)?;
                        anchor_lang::system_program::assign(CpiContext::new_with_signer(sys, anchor_lang::system_program::Assign { account_to_assign: to.clone() }, &[unwrap_seeds]), &token::ID)?;
                    }
                    token::initialize_account3(CpiContext::new(token::ID, InitializeAccount3 { account: to.clone(), mint: qm.clone(), authority: to.clone() }))?;
                }
                None => open_ata()?,
            }
            opened = true;
        }
        Ok(())
    };


    for g in 0..n {
        let (li, vi, si) = (&rem[gs * g], &rem[gs * g + 1 + hb], &rem[gs * g + 2 + hb]);
        #[allow(unused_mut)]
        let (mut t, mut booked, mint, bump) = take(li, vi, si, &wallet, types as u8, &quote_mint, &qprog)?;
        let seeds: &[&[u8]] = &[LAUNCH_SEED, &mint, &[bump]];

        if hb > 0 {
            t.holder = take_holder_bit(li, &rem[gs * g + 1..gs * g + 1 + hb], &rem[gs * n + tok as usize], &wallet, seeds)?;
            booked = booked.checked_sub(t.holder).ok_or(FloorError::ClaimsShort)?;
        }
        let amount = t.total().ok_or(FloorError::Overflow)?;
        if amount > 0 {
            open()?;
            let x = qsix(g);
            crate::v2::books::quote_out(&qp, vi, &qm, &to, li, qx.is_some(), x.as_ref().map(|x| &x[..]), amount, qd, &[seeds])?;

            require!(token_amount(vi)? >= booked, FloorError::ClaimsShort);
        }

        if types & CLAIM_TEAM_SLOT as u16 != 0 && seat_has_agency(li, si, &wallet) {
            let b = ablock.get(ab * next_agency..ab * (next_agency + 1)).ok_or(FloorError::BadAccount)?;
            next_agency += 1;
            let place = t.deal.map_or_else(|| place_in(si, &wallet), |d| Ok(d.0))?;
            pay_agency(a, li, vi, b, place, t.agency, qx, qx.map(|x| &x[crate::v2::books::QUOTE_BLOCK + g]), seeds)?;
            if t.agency > 0 {
                require!(token_amount(vi)? >= booked, FloorError::ClaimsShort);
            }
        }

        let mut team_buy = 0;
        let mut share_bought = 0;
        if let Some(t22) = t22 {
            let (split, paid, bought, creator) = take_team_buy(li, si, &wallet, now, types)?;
            if let Some((members, buy0)) = split {
                emit_event!(ctx, CreatorBuyUnlocked { launch: li.key(), creator, tokens: members.iter().sum(), members, paid: buy0 });
            }
            let tokens = paid.checked_add(bought).ok_or(FloorError::Overflow)?;
            if tokens > 0 {
                let (bm, tv, bd) = (&rem[gs * g + 3 + hb], &rem[gs * g + 4 + hb], &rem[gs * g + 5 + hb]);
                pay_tokens(li, bm, tv, bd, &rem[gs * g + 6 + hb..gs * g + gs], t22, a, tokens, seeds)?;
                team_buy = paid;
                share_bought = bought;
            }
        }
        if amount == 0 && team_buy == 0 && share_bought == 0 {
            continue;
        }
        emit_event!(ctx, Claimed {
            wallet,
            sender: a.sender.key(),
            launch: li.key(),
            quote_mint,
            types: types as u8,
            creator: t.creator,
            creator_ref: t.creator_ref,
            team_slot: t.team_slot,
            trader_ref: 0,
            extra: t.extra,
            amount,
            team_buy,
            share_bought,
            types_hi: (types >> 8) as u8,
        });
        if let Some((place, owed, fee, agency_part)) = t.deal {
            emit_event!(ctx, DealFeePaid { launch: li.key(), place, member: wallet, owed, fee, agency_part });
        }
    }


    if types & CLAIM_TRADER_REF as u16 != 0 {
        if let (Some(ro), Some(rv)) = (a.ref_owed.as_ref(), a.ref_owed_vault.as_ref()) {
            let (amount, bump) = take_ref_owed(&ro.to_account_info(), &wallet, &quote_mint)?;
            if amount > 0 {
                require_keys_eq!(rv.key(), ata(&ro.key(), &quote_mint, &qprog), FloorError::BadAccount);
                open()?;
                let qb = quote_mint.to_bytes();
                let seeds: &[&[u8]] = &[REF_OWED_SEED, &wb, &qb, &[bump]];
                let x = qsix(n);
                crate::v2::books::quote_out(&qp, &rv.to_account_info(), &qm, &to, &ro.to_account_info(), qx.is_some(), x.as_ref().map(|x| &x[..]), amount, qd, &[seeds])?;
                emit_event!(ctx, Claimed {
                    wallet,
                    sender: a.sender.key(),
                    launch: Pubkey::default(),
                    quote_mint,
                    types: types as u8,
                    creator: 0,
                    creator_ref: 0,
                    team_slot: 0,
                    trader_ref: amount,
                    extra: 0,
                    amount,
                    team_buy: 0,
                    share_bought: 0,
                    types_hi: (types >> 8) as u8,
                });
            }
        }
    }

    if let (Some((ui, _)), true) = (unwrap, opened) {
        let paid = token_amount(ui)?;
        let w = a.wallet.to_account_info();

        let native = w.lamports().saturating_add(paid) >= Rent::get()?.minimum_balance(0);
        if !native {
            open_ata()?;
            transfer(&qp, ui, &qm, &dest, ui, paid, qd, Some(&[unwrap_seeds]))?;
        }
        let close = CloseAccount { account: ui.clone(), destination: a.sender.to_account_info(), authority: ui.clone() };
        token::close_account(CpiContext::new_with_signer(token::ID, close, &[unwrap_seeds]))?;
        if native {
            anchor_lang::system_program::transfer(CpiContext::new(a.system_program.key(), anchor_lang::system_program::Transfer { from: a.sender.to_account_info(), to: w }), paid)?;
        }
    }

    Ok(())
}
