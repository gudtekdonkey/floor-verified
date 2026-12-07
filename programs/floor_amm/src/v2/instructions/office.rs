


















use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenInterface};
use floor_math::v2::book::Undo;
use floor_math::v2::office::{self as of, OfficeError, OFFICE_MEMBERS_MAX};

use crate::constants::QUOTE_SEED;
use crate::errors::FloorError;
use crate::events::emit_event;
use crate::instructions::genesis::create_owned;
use crate::instructions::util::{mint_supply, token_amount};
use crate::state::{QuoteEntry, QUOTE_ENTRY_SIZE};
use crate::v2::book_io::{load_book, split_row};
use crate::v2::instructions::deal_escrow::create_ata;
use crate::v2::instructions::office_state::{office_space, Office, OfficeMember, OfficeMut, OFFICE_HEAD, OFFICE_MEMBER_SIZE, OFFICE_OPEN_SLOTS, OFFICE_SEED};
use crate::v2::state::LaunchV2;




#[event]
pub struct OfficeOpened {
    pub office_id: [u8; 32],
    pub controller: Pubkey,
    pub quote: Pubkey,
}

#[event]
pub struct OfficeMemberAdded {
    pub office_id: [u8; 32],
    pub member: Pubkey,
}



#[event]
pub struct OfficeMemberLeft {
    pub office_id: [u8; 32],
    pub member: Pubkey,
    pub by_controller: bool,
    pub units: u128,
    pub cash_out: u64,
    pub launches: Vec<Pubkey>,
    pub tokens_out: Vec<u64>,
}


#[event]
pub struct OfficeDeposit {
    pub office_id: [u8; 32],
    pub member: Pubkey,
    pub amount: u64,
    pub units: u128,
    pub value_before: u128,
    pub units_total: u128,
}

#[event]
pub struct OfficeShareSet {
    pub office_id: [u8; 32],
    pub member: Pubkey,
    pub share_bps: u16,
    pub share_sum: u16,
}


#[event]
pub struct OfficeBuy {
    pub office_id: [u8; 32],
    pub buyer: Pubkey,
    pub launch: Pubkey,
    pub gross: u64,
    pub tokens: u64,
    pub refund: u64,
}


#[event]
pub struct OfficeSell {
    pub office_id: [u8; 32],
    pub seller: Pubkey,
    pub buyer: Pubkey,
    pub launch: Pubkey,
    pub tokens: u64,
    pub out: u64,
    pub unfilled: u64,
}

#[event]
pub struct OfficeControllerProposed {
    pub office_id: [u8; 32],
    pub member: Pubkey,
}

#[event]
pub struct OfficeControllerSet {
    pub office_id: [u8; 32],
    pub controller: Pubkey,
}

#[event]
pub struct OfficeMergeProposed {
    pub office_id: [u8; 32],
    pub other: [u8; 32],
    pub new_controller: Pubkey,
}

#[event]
pub struct OfficeMergeCancelled {
    pub office_id: [u8; 32],
}



#[event]
pub struct OfficeMerged {
    pub office_id: [u8; 32],
    pub other: [u8; 32],
    pub new_controller: Pubkey,
    pub units_from: u128,
    pub units_to: u128,
    pub value_from: u128,
    pub value_to: u128,
}



#[event]
pub struct OfficeMergeStarted {
    pub office_id: [u8; 32],
    pub other: [u8; 32],
    pub new_controller: Pubkey,
    pub units_from: u128,
    pub value_from: u128,
    pub value_to: u128,
    pub members: u16,
}


#[event]
pub struct OfficeMergeStep {
    pub office_id: [u8; 32],
    pub other: [u8; 32],
    pub moved: u16,
    pub left: u16,
    pub units_to: u128,
}




pub(crate) fn office_err(e: OfficeError) -> Error {
    match e {
        OfficeError::NotMember => error!(FloorError::OfficeNotMember),
        OfficeError::NotController => error!(FloorError::OfficeNotController),
        OfficeError::Full => error!(FloorError::OfficeFull),
        OfficeError::AlreadyMember => error!(FloorError::OfficeAlreadyMember),
        OfficeError::ShareSum => error!(FloorError::OfficeShareSum),
        OfficeError::OverShare => error!(FloorError::OfficeOverShare),
        OfficeError::NoCash => error!(FloorError::OfficeNoCash),
        OfficeError::Positions => error!(FloorError::OfficePositions),
        OfficeError::ZeroAmount => error!(FloorError::OfficeZeroAmount),
        OfficeError::ZeroUnits => error!(FloorError::OfficeZeroUnits),
        OfficeError::ZeroValue => error!(FloorError::OfficeZeroValue),
        OfficeError::NotHeld => error!(FloorError::OfficeNotHeld),
        OfficeError::MergeSize => error!(FloorError::OfficeMergeSize),
        OfficeError::NotMergeable => error!(FloorError::OfficeNotMergeable),
        OfficeError::MergeMismatch => error!(FloorError::OfficeMergeMismatch),
        OfficeError::NotSeller => error!(FloorError::OfficeNotSeller),
        OfficeError::WrongQuote => error!(FloorError::OfficeWrongQuote),
        OfficeError::ControllerLeaves => error!(FloorError::OfficeControllerLeaves),
        OfficeError::Slippage => error!(FloorError::OfficeSlippage),
        OfficeError::Overflow => error!(FloorError::OfficeOverflow),
        OfficeError::OfficeExists => error!(FloorError::OfficeExists),
        OfficeError::MergeLocked => error!(FloorError::OfficeMergeLocked),
        OfficeError::NoMerge => error!(FloorError::OfficeNoMerge),
    }
}

pub(crate) fn om<T>(r: core::result::Result<T, OfficeError>) -> Result<T> {
    r.map_err(office_err)
}

pub(crate) fn ofc64(v: u128) -> Result<u64> {
    u64::try_from(v).map_err(|_| error!(FloorError::OfficeOverflow))
}


pub fn office_address(office_id: &[u8; 32]) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[OFFICE_SEED, office_id], &crate::ID)
}


pub(crate) fn member_of(o: &OfficeMut, w: &Pubkey) -> Result<usize> {
    o.member_at(w).ok_or_else(|| office_err(OfficeError::NotMember))
}


pub(crate) fn controller_of(o: &Office, w: &Pubkey) -> Result<()> {
    require!(o.controller == *w && *w != Pubkey::default() && o.n_members > 0, FloorError::OfficeNotController);
    Ok(())
}


pub(crate) fn mint_decimals(acc: &AccountInfo) -> Result<u8> {
    let d = acc.try_borrow_data()?;
    d.get(44).copied().ok_or_else(|| error!(FloorError::BadAccount))
}




#[inline(never)]
pub(crate) fn position_value(launch: &AccountInfo, base_mint: &AccountInfo, want_mint: &Pubkey, quote: &Pubkey, tokens: u64) -> Result<u128> {
    require_keys_eq!(*base_mint.key, *want_mint, FloorError::BadAccount);
    let l = launch_ref(launch)?;
    require_keys_eq!(l.base_mint, *want_mint, FloorError::BadAccount);
    require_keys_eq!(l.quote_mint, *quote, FloorError::OfficeWrongQuote);
    let mut sup = crate::v2::book_io::supply_of(&l);
    sup.live = sup.live.min(mint_supply(base_mint)?);
    let mut b = load_book(&l);
    let mut u = Box::new(Undo::EMPTY);
    let v = of::position_value_mut(&mut b, &split_row(&l), sup, tokens, &mut u);

    drop(u);
    drop(b);
    Ok(v)
}


#[inline(never)]
pub(crate) fn pool_value(o: &Office, rem: &[AccountInfo], at: usize) -> Result<u128> {
    let n = o.n_positions as usize;
    let blk = rem.get(at..at + 2 * n).ok_or_else(|| error!(FloorError::BadAccount))?;
    let mut vals = [0u128; of::OFFICE_POSITIONS_MAX];
    for i in 0..n {
        let p = &o.positions[i];
        vals[i] = position_value(&blk[2 * i], &blk[2 * i + 1], &p.base_mint, &o.quote_mint, p.tokens)?;
    }
    om(of::pool_value(o.cash, &vals[..n]))
}


pub(crate) fn launch_of(launch: &AccountInfo, base_mint: &Pubkey) -> Result<()> {
    require_keys_eq!(launch_ref(launch)?.base_mint, *base_mint, FloorError::BadAccount);
    Ok(())
}


pub(crate) fn launch_ref<'a>(acc: &'a AccountInfo) -> Result<std::cell::Ref<'a, LaunchV2>> {
    require!(*acc.owner == crate::ID, FloorError::BadAccount);
    let n = core::mem::size_of::<LaunchV2>();
    let d = acc.try_borrow_data()?;
    require!(d.len() >= 8 + n && d[..8] == *LaunchV2::DISCRIMINATOR, FloorError::BadAccount);
    Ok(std::cell::Ref::map(d, |d| bytemuck::from_bytes::<LaunchV2>(&d[8..8 + n])))
}




pub(crate) fn office_mut<'a>(acc: &'a AccountInfo) -> Result<OfficeMut<'a>> {
    let o = office_mut_merging(acc)?;
    om(of::check_unlocked(o.is_merging()))?;
    Ok(o)
}



pub(crate) fn absent(acc: &AccountInfo) -> bool {
    *acc.owner != crate::ID && acc.data_is_empty()
}



pub(crate) fn office_mut_merging<'a>(acc: &'a AccountInfo) -> Result<OfficeMut<'a>> {
    require!(!absent(acc), FloorError::OfficeNotMember);
    require!(*acc.owner == crate::ID, FloorError::BadAccount);
    let d = acc.try_borrow_mut_data()?;
    require!(d.len() >= 8 + OFFICE_HEAD && (d.len() - 8 - OFFICE_HEAD) % OFFICE_MEMBER_SIZE == 0 && d[..8] == *Office::DISCRIMINATOR, FloorError::BadAccount);
    let (head, members) = std::cell::RefMut::map_split(d, |d| {
        let (h, m) = d[8..].split_at_mut(OFFICE_HEAD);
        (bytemuck::from_bytes_mut::<Office>(h), bytemuck::cast_slice_mut::<u8, OfficeMember>(m))
    });
    let want = Pubkey::create_program_address(&[OFFICE_SEED, &head.office_id, &[head.bump]], &crate::ID).map_err(|_| error!(FloorError::BadAccount))?;
    require_keys_eq!(want, *acc.key, FloorError::BadAccount);
    require!(head.n_members as usize <= members.len(), FloorError::BadAccount);
    Ok(OfficeMut { head, members })
}



#[event_cpi]
#[derive(Accounts)]
#[instruction(office_id: [u8; 32])]
pub struct OfficeOpen<'info> {

    #[account(mut)]
    pub controller: Signer<'info>,
    /// CHECK:
    #[account(mut, seeds = [OFFICE_SEED, office_id.as_ref()], bump)]
    pub office: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(seeds = [QUOTE_SEED, quote_mint.key().as_ref()], bump)]
    pub quote_entry: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub pool_quote: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn office_open<'info>(ctx: Context<'info, OfficeOpen<'info>>, office_id: [u8; 32]) -> Result<()> {
    let a = &ctx.accounts;
    require!(office_id != [0u8; 32], FloorError::OfficeExists);
    require!(*a.office.owner != crate::ID, FloorError::OfficeExists);
    {
        let q = a.quote_entry.to_account_info();
        require!(*q.owner == crate::ID, FloorError::BadAccount);
        let d = q.try_borrow_data()?;
        require!(d.len() >= 8 + QUOTE_ENTRY_SIZE && d[..8] == *QuoteEntry::DISCRIMINATOR, FloorError::BadAccount);
        let e: &QuoteEntry = bytemuck::from_bytes(&d[8..8 + QUOTE_ENTRY_SIZE]);
        require!(e.enabled != 0 && e.mint == a.quote_mint.key(), FloorError::BadAccount);
        require_keys_eq!(e.token_program, a.quote_token_program.key(), FloorError::BadAccount);
    }
    let bump = ctx.bumps.office;
    let oi = a.office.to_account_info();
    let space = office_space(OFFICE_OPEN_SLOTS);
    create_owned(&a.controller.to_account_info(), &oi, &a.system_program.to_account_info(), space, &crate::ID, &[OFFICE_SEED, &office_id, &[bump]])?;
    create_ata(&a.associated_token_program.to_account_info(), &a.controller.to_account_info(), &a.pool_quote.to_account_info(), &oi, &a.quote_mint.to_account_info(), &a.system_program.to_account_info(), &a.quote_token_program.to_account_info())?;
    init_head(&oi, &office_id, bump, &a.quote_mint.key(), OFFICE_MEMBERS_MAX, Some(&a.controller.key()))?;
    emit_event!(ctx, OfficeOpened { office_id, controller: a.controller.key(), quote: a.quote_mint.key() });
    Ok(())
}




pub(crate) fn init_head(oi: &AccountInfo, office_id: &[u8; 32], bump: u8, quote: &Pubkey, cap: u16, controller: Option<&Pubkey>) -> Result<()> {
    let mut d = oi.try_borrow_mut_data()?;
    d[..8].copy_from_slice(Office::DISCRIMINATOR);
    let (h, m) = d[8..].split_at_mut(OFFICE_HEAD);
    let o: &mut Office = bytemuck::from_bytes_mut(h);
    let members: &mut [OfficeMember] = bytemuck::cast_slice_mut(m);
    o.office_id = *office_id;
    o.quote_mint = *quote;
    o.cap = cap;
    o.bump = bump;
    if let Some(c) = controller {
        o.controller = *c;
        o.mergeable = 1;
        o.n_members = 1;
        members[0] = OfficeMember { wallet: *c, ..Default::default() };
    }
    Ok(())
}




#[event_cpi]
#[derive(Accounts)]
pub struct OfficeAdmin<'info> {
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office: UncheckedAccount<'info>,
}

pub fn office_add_member<'info>(ctx: Context<'info, OfficeAdmin<'info>>, member: Pubkey) -> Result<()> {
    let id = {
        let mut o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;
        require!(member != Pubkey::default(), FloorError::BadAccount);
        require!(o.member_at(&member).is_none(), FloorError::OfficeAlreadyMember);
        om(of::check_add_member(o.n_members, o.cap))?;
        let n = o.n_members as usize;

        require!(n < o.members.len(), FloorError::BadAccount);
        o.members[n] = OfficeMember { wallet: member, ..Default::default() };
        o.n_members += 1;
        o.office_id
    };
    emit_event!(ctx, OfficeMemberAdded { office_id: id, member });
    Ok(())
}

pub fn office_set_share<'info>(ctx: Context<'info, OfficeAdmin<'info>>, member: Pubkey, share_bps: u16) -> Result<()> {
    let (id, sum) = {
        let mut o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;
        let i = member_of(&o, &member)?;
        let sum = om(of::check_set_share(o.share_sum, o.members[i].share_bps, share_bps))?;
        o.share_sum = sum;
        o.members[i].share_bps = share_bps;
        (o.office_id, sum)
    };
    emit_event!(ctx, OfficeShareSet { office_id: id, member, share_bps, share_sum: sum });
    Ok(())
}


pub fn office_propose_controller<'info>(ctx: Context<'info, OfficeAdmin<'info>>, member: Pubkey) -> Result<()> {
    let id = {
        let mut o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;
        if member != Pubkey::default() {
            member_of(&o, &member)?;
        }
        o.pending_controller = member;
        o.office_id
    };
    emit_event!(ctx, OfficeControllerProposed { office_id: id, member });
    Ok(())
}

pub fn office_accept_controller<'info>(ctx: Context<'info, OfficeAdmin<'info>>) -> Result<()> {
    let s = ctx.accounts.signer.key();
    let id = {
        let mut o = office_mut(&ctx.accounts.office)?;
        require!(o.pending_controller == s && s != Pubkey::default(), FloorError::OfficeNotMember);
        member_of(&o, &s)?;
        o.controller = s;
        o.pending_controller = Pubkey::default();

        o.merge_with = [0; 32];
        o.merge_controller = Pubkey::default();
        o.merge_into = 0;
        o.office_id
    };
    emit_event!(ctx, OfficeControllerSet { office_id: id, controller: s });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct OfficeDepositAccounts<'info> {
    pub member: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub member_quote: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub pool_quote: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
}


pub fn office_deposit<'info>(ctx: Context<'info, OfficeDepositAccounts<'info>>, amount: u64) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    om(if amount == 0 { Err(OfficeError::ZeroAmount) } else { Ok(()) })?;
    let me = a.member.key();
    let (id, value, n) = {
        let o = office_mut(&a.office)?;
        member_of(&o, &me)?;
        require_keys_eq!(o.quote_mint, a.quote_mint.key(), FloorError::OfficeWrongQuote);
        (o.office_id, pool_value(&o, rem, 0)?, o.n_positions as usize)
    };
    let pq = a.pool_quote.to_account_info();
    require_keys_eq!(*pq.key, crate::instructions::util::ata(a.office.key, &a.quote_mint.key(), &a.quote_token_program.key()), FloorError::BadAccount);
    let mi = a.quote_mint.to_account_info();
    let hooked = crate::v2::books::quote_hooked(&mi);
    let x = if hooked { Some(crate::v2::instructions::trade::hook_extras_at(rem, 2 * n)?) } else { None };
    let before = token_amount(&pq)?;
    crate::v2::books::quote_out(&a.quote_token_program.to_account_info(), &a.member_quote.to_account_info(), &mi, &pq, &a.member.to_account_info(), hooked, x, amount, a.quote_mint.decimals, &[])?;
    let got = token_amount(&pq)?.checked_sub(before).ok_or(FloorError::OfficeOverflow)?;
    let (units, total) = {
        let mut o = office_mut(&a.office)?;
        let units = om(of::mint_units(got as u128, o.units_total, value))?;
        let i = member_of(&o, &me)?;
        o.members[i].units = o.members[i].units.checked_add(units).ok_or(FloorError::OfficeOverflow)?;
        o.units_total = o.units_total.checked_add(units).ok_or(FloorError::OfficeOverflow)?;
        o.cash = o.cash.checked_add(got as u128).ok_or(FloorError::OfficeOverflow)?;
        (units, o.units_total)
    };
    emit_event!(ctx, OfficeDeposit { office_id: id, member: me, amount: got, units, value_before: value, units_total: total });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct OfficeLeaveAccounts<'info> {

    #[account(mut)]
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office: UncheckedAccount<'info>,
    /// CHECK:
    pub member: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub pool_quote: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub member_quote: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub base_token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


pub const LEAVE_GROUP: usize = 4 + floor_hook::cpi::EXTRAS;

pub fn office_leave<'info>(ctx: Context<'info, OfficeLeaveAccounts<'info>>) -> Result<()> {
    require_keys_eq!(ctx.accounts.member.key(), ctx.accounts.signer.key(), FloorError::OfficeNotMember);
    pay_out(ctx, false)
}

pub fn office_remove_member<'info>(ctx: Context<'info, OfficeLeaveAccounts<'info>>, member: Pubkey) -> Result<()> {
    require_keys_eq!(ctx.accounts.member.key(), member, FloorError::BadAccount);
    {
        let o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;

        require!(member != o.controller, FloorError::OfficeControllerLeaves);
    }
    pay_out(ctx, true)
}


fn pay_out<'info>(ctx: Context<'info, OfficeLeaveAccounts<'info>>, by_controller: bool) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let who = a.member.key();
    let mut outs = [0u64; of::OFFICE_POSITIONS_MAX];
    let mut mints = [Pubkey::default(); of::OFFICE_POSITIONS_MAX];
    let (id, bump, units, cash_out, n) = {
        let mut o = office_mut(&a.office)?;
        let i = member_of(&o, &who)?;
        require!(!(who == o.controller && o.n_members > 1), FloorError::OfficeControllerLeaves);
        require_keys_eq!(o.quote_mint, a.quote_mint.key(), FloorError::OfficeWrongQuote);
        let n = o.n_positions as usize;
        let u = o.members[i].units;
        let mut cash_out = 0u128;
        if u > 0 {
            let mut toks = [0u64; of::OFFICE_POSITIONS_MAX];
            for (t, p) in toks.iter_mut().zip(o.positions[..n].iter()) {
                *t = p.tokens;
            }
            cash_out = om(of::leave_slices(o.cash, &toks[..n], u, o.units_total, &mut outs[..n]))?;
            o.units_total -= u;
            o.cash -= cash_out;
            for k in 0..n {
                let p = &mut o.positions[k];
                mints[k] = p.base_mint;
                let shed = om(of::cost_release(p.cost, p.tokens, outs[k]))?;
                p.cost -= shed;
                p.tokens -= outs[k];
            }

            for k in (0..n).rev() {
                if o.positions[k].tokens == 0 {
                    o.remove_position(k);
                }
            }
        }
        o.share_sum = o.share_sum.checked_sub(o.members[i].share_bps).ok_or(FloorError::OfficeOverflow)?;
        o.remove_member(i);
        if o.n_members == 0 {

            o.controller = Pubkey::default();
            o.pending_controller = Pubkey::default();
            o.merge_with = [0; 32];
            o.merge_controller = Pubkey::default();
            o.merge_into = 0;
        } else if o.pending_controller == who {
            o.pending_controller = Pubkey::default();
        }
        (o.office_id, o.bump, u, ofc64(cash_out)?, n)
    };
    let seeds: &[&[u8]] = &[OFFICE_SEED, &id, &[bump]];
    let oi = a.office.to_account_info();
    let payer = a.signer.to_account_info();
    let (atp, sys, t22) = (a.associated_token_program.to_account_info(), a.system_program.to_account_info(), a.base_token_program.to_account_info());
    let mut launches = Vec::new();
    let mut tokens_out = Vec::new();
    for k in 0..n {
        if outs[k] == 0 {
            continue;
        }
        let g = rem.get(k * LEAVE_GROUP..(k + 1) * LEAVE_GROUP).ok_or(FloorError::HookAccountsMissing)?;
        let (launch, mint, pool_ata, member_ata) = (&g[0], &g[1], &g[2], &g[3]);
        require_keys_eq!(*mint.key, mints[k], FloorError::BadAccount);
        launch_of(launch, &mints[k])?;
        require_keys_eq!(*pool_ata.key, crate::instructions::util::ata(oi.key, mint.key, &anchor_spl::token_2022::ID), FloorError::BadAccount);
        let x = crate::v2::instructions::trade::hook_extras_at(g, 4)?;
        create_ata(&atp, &payer, member_ata, &a.member.to_account_info(), mint, &sys, &t22)?;
        floor_hook::cpi::transfer_checked(&t22, pool_ata, mint, member_ata, &oi, x, outs[k], mint_decimals(mint)?, &[seeds])?;
        launches.push(*launch.key);
        tokens_out.push(outs[k]);
    }
    if cash_out > 0 {
        let pq = a.pool_quote.to_account_info();
        let tp = a.quote_token_program.to_account_info();
        let mi = a.quote_mint.to_account_info();
        require_keys_eq!(*pq.key, crate::instructions::util::ata(oi.key, mi.key, tp.key), FloorError::BadAccount);
        create_ata(&atp, &payer, &a.member_quote.to_account_info(), &a.member.to_account_info(), &mi, &sys, &tp)?;
        let hooked = crate::v2::books::quote_hooked(&mi);
        let x = if hooked { Some(crate::v2::instructions::trade::hook_extras_at(rem, n * LEAVE_GROUP)?) } else { None };
        crate::v2::books::quote_out(&tp, &pq, &mi, &a.member_quote.to_account_info(), &oi, hooked, x, cash_out, a.quote_mint.decimals, &[seeds])?;
    }
    emit_event!(ctx, OfficeMemberLeft { office_id: id, member: who, by_controller, units, cash_out, launches, tokens_out });
    Ok(())
}
