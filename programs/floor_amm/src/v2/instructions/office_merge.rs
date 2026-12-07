


















use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenInterface};
use floor_math::v2::office as of;

use crate::errors::FloorError;
use crate::events::emit_event;
use crate::instructions::util::{ata, token_amount};
use crate::v2::instructions::deal_escrow::create_ata;
use crate::v2::instructions::office::{absent, controller_of, init_head, office_address, OfficeMemberAdded, OfficeOpened, mint_decimals, office_mut, office_mut_merging, om, pool_value, OfficeAdmin, OfficeMergeCancelled, OfficeMergeProposed, OfficeMergeStarted, OfficeMergeStep, OfficeMerged};
use crate::v2::instructions::office_state::{office_space, OfficeMember, OfficeMut, OfficePosition, MERGE_AWAY, MERGE_KEPT, MERGE_KEPT_ALONE, MERGE_KEPT_NEW, OFFICE_OPEN_SLOTS, OFFICE_SEED};
use crate::instructions::genesis::create_owned;
use crate::v2::instructions::trade::hook_extras_at;

pub fn office_propose_merge<'info>(ctx: Context<'info, OfficeAdmin<'info>>, other_office_id: [u8; 32], new_controller: Pubkey) -> Result<()> {
    let id = {
        let mut o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;

        require!(other_office_id != [0u8; 32] && other_office_id != o.office_id && new_controller != Pubkey::default(), FloorError::OfficeMergeMismatch);
        o.merge_with = other_office_id;
        o.merge_controller = new_controller;
        o.merge_into = 0;
        o.office_id
    };
    emit_event!(ctx, OfficeMergeProposed { office_id: id, other: other_office_id, new_controller });
    Ok(())
}



pub fn office_propose_merge_into<'info>(ctx: Context<'info, OfficeAdmin<'info>>, other_office_id: [u8; 32], new_controller: Pubkey) -> Result<()> {
    let id = {
        let mut o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;
        require!(other_office_id != [0u8; 32] && other_office_id != o.office_id && new_controller != Pubkey::default(), FloorError::OfficeMergeMismatch);
        o.merge_with = other_office_id;
        o.merge_controller = new_controller;
        o.merge_into = 1;
        o.office_id
    };
    emit_event!(ctx, OfficeMergeProposed { office_id: id, other: other_office_id, new_controller });
    Ok(())
}

pub fn office_cancel_merge<'info>(ctx: Context<'info, OfficeAdmin<'info>>) -> Result<()> {
    let id = {
        let mut o = office_mut(&ctx.accounts.office)?;
        controller_of(&o, &ctx.accounts.signer.key())?;
        o.merge_with = [0; 32];
        o.merge_controller = Pubkey::default();
        o.merge_into = 0;
        o.office_id
    };
    emit_event!(ctx, OfficeMergeCancelled { office_id: id });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct OfficeAcceptMerge<'info> {

    #[account(mut)]
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office_a: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub office_b: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    /// CHECK:
    #[account(mut)]
    pub quote_a: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub quote_b: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub base_token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


pub const MERGE_GROUP: usize = 3 + floor_hook::cpi::EXTRAS;


struct Plan {

    n_b: u16,
    a_id: [u8; 32],
    b_id: [u8; 32],
    b_bump: u8,
    b_cash: u128,
    b_units: u128,
    v_a: u128,
    v_b: u128,
    nb: usize,
    b_pos: [OfficePosition; of::OFFICE_POSITIONS_MAX],
}

#[inline(never)]
fn plan(a: &OfficeAcceptMerge, rem: &[AccountInfo], other_office_id: &[u8; 32], new_controller: &Pubkey) -> Result<Plan> {
    require!(a.office_a.key() != a.office_b.key(), FloorError::OfficeMergeMismatch);

    let ob = office_mut(&a.office_b)?;
    controller_of(&ob, &a.signer.key())?;
    require!(!absent(&a.office_a), FloorError::OfficeMergeMismatch);
    let oa = office_mut(&a.office_a)?;
    require!(oa.office_id == *other_office_id, FloorError::OfficeMergeMismatch);
    require!(oa.merge_with == ob.office_id && oa.merge_controller == *new_controller && oa.merge_into == 0, FloorError::OfficeMergeMismatch);
    om(of::check_merge(oa.n_members, oa.cap, ob.n_members, ob.cap, oa.n_positions as usize, ob.n_positions as usize))?;
    require!(oa.quote_mint == ob.quote_mint && oa.quote_mint == a.quote_mint.key(), FloorError::OfficeWrongQuote);
    require!(oa.member_at(new_controller).is_some() || ob.member_at(new_controller).is_some(), FloorError::OfficeNotMember);
    let tp = a.quote_token_program.key();
    require_keys_eq!(a.quote_a.key(), ata(&a.office_a.key(), &oa.quote_mint, &tp), FloorError::BadAccount);
    require_keys_eq!(a.quote_b.key(), ata(&a.office_b.key(), &oa.quote_mint, &tp), FloorError::BadAccount);
    let v_a = pool_value(&oa, rem, 0)?;
    let v_b = pool_value(&ob, rem, 2 * oa.n_positions as usize)?;

    om(of::check_merge_value(ob.units_total, v_b, oa.units_total, v_a))?;
    let nb = ob.n_positions as usize;
    let mut b_pos = [OfficePosition::default(); of::OFFICE_POSITIONS_MAX];
    b_pos[..nb].copy_from_slice(&ob.positions[..nb]);
    Ok(Plan { n_b: ob.n_members, a_id: oa.office_id, b_id: ob.office_id, b_bump: ob.bump, b_cash: ob.cash, b_units: ob.units_total, v_a, v_b, nb, b_pos })
}

pub fn office_accept_merge<'info>(ctx: Context<'info, OfficeAcceptMerge<'info>>, other_office_id: [u8; 32], new_controller: Pubkey) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let p = plan(a, rem, &other_office_id, &new_controller)?;
    let na = { office_mut(&a.office_a)?.n_positions as usize };
    let cash_in = move_in(a, rem, &p, 2 * (na + p.nb))?;
    {
        let mut oa = office_mut(&a.office_a)?;
        let mut ob = office_mut(&a.office_b)?;
        book_in(&mut oa, &mut ob, &p, cash_in, true)?;
        oa.merge_units_from = p.b_units;
        oa.merge_value_from = p.v_b;
        oa.merge_units_to = oa.units_total;
        oa.merge_value_to = p.v_a;
        oa.merge_role = MERGE_KEPT;
    }
    emit_event!(ctx, OfficeMergeStarted { office_id: p.a_id, other: p.b_id, new_controller, units_from: p.b_units, value_from: p.v_b, value_to: p.v_a, members: p.n_b });
    Ok(())
}




#[inline(never)]
fn move_in<'info>(a: &OfficeAcceptMerge<'info>, rem: &[AccountInfo<'info>], p: &Plan, after_values: usize) -> Result<u64> {
    let qm = a.quote_mint.to_account_info();
    let hooked = crate::v2::books::quote_hooked(&qm);
    let (qx, groups_at) = if hooked { (Some(hook_extras_at(rem, after_values)?), after_values + floor_hook::cpi::EXTRAS) } else { (None, after_values) };
    let bb = [p.b_bump];
    let bseeds: &[&[u8]] = &[OFFICE_SEED, &p.b_id, &bb];
    let (acc, bi) = (a.office_a.to_account_info(), a.office_b.to_account_info());
    let (atp, sys, t22) = (a.associated_token_program.to_account_info(), a.system_program.to_account_info(), a.base_token_program.to_account_info());
    let qa = a.quote_a.to_account_info();
    let before = token_amount(&qa)?;
    crate::v2::books::quote_out(&a.quote_token_program.to_account_info(), &a.quote_b.to_account_info(), &qm, &qa, &bi, hooked, qx, ofc(p.b_cash)?, a.quote_mint.decimals, &[bseeds])?;
    let cash_in = token_amount(&qa)?.checked_sub(before).ok_or(FloorError::OfficeOverflow)?;
    for k in 0..p.nb {
        let pos = &p.b_pos[k];
        let g = rem.get(groups_at + k * MERGE_GROUP..groups_at + (k + 1) * MERGE_GROUP).ok_or(FloorError::HookAccountsMissing)?;
        let (mint, from, to) = (&g[0], &g[1], &g[2]);
        require_keys_eq!(*mint.key, pos.base_mint, FloorError::BadAccount);
        require_keys_eq!(*from.key, ata(bi.key, mint.key, &anchor_spl::token_2022::ID), FloorError::BadAccount);
        create_ata(&atp, &a.signer.to_account_info(), to, &acc, mint, &sys, &t22)?;
        let x = hook_extras_at(g, 3)?;
        floor_hook::cpi::transfer_checked(&t22, from, mint, to, &bi, x, pos.tokens, mint_decimals(mint)?, &[bseeds])?;
    }
    Ok(cash_in)
}



fn book_in(oa: &mut OfficeMut, ob: &mut OfficeMut, p: &Plan, cash_in: u64, clear_b_proposal: bool) -> Result<()> {
    oa.cash = oa.cash.checked_add(cash_in as u128).ok_or(FloorError::OfficeOverflow)?;
    for k in 0..p.nb {
        let pos = p.b_pos[k];
        match oa.position_at(&pos.base_mint, &pos.buyer) {
            Some(i) => {
                let q = &mut oa.positions[i];
                q.tokens = q.tokens.checked_add(pos.tokens).ok_or(FloorError::OfficeOverflow)?;
                q.cost = q.cost.checked_add(pos.cost).ok_or(FloorError::OfficeOverflow)?;
            }
            None => {
                let i = oa.n_positions as usize;
                oa.positions[i] = pos;
                oa.n_positions += 1;
            }
        }
    }
    oa.merge_units_moved = 0;
    oa.merging = p.b_id;
    for q in ob.positions.iter_mut() {
        *q = OfficePosition::default();
    }
    ob.n_positions = 0;
    ob.cash = 0;
    if clear_b_proposal {
        ob.merge_with = [0; 32];
        ob.merge_controller = Pubkey::default();
    }
    ob.pending_controller = Pubkey::default();
    ob.merging = p.a_id;
    ob.merge_role = MERGE_AWAY;
    Ok(())
}







fn one_sided_auth(o: &OfficeMut, signer: &Pubkey, other: &[u8; 32], into: u8) -> Result<Pubkey> {
    controller_of(o, signer)?;
    require!(*other != [0u8; 32] && o.merge_with == *other && o.merge_into == into, FloorError::OfficeMergeMismatch);
    Ok(o.merge_controller)
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(other_office_id: [u8; 32])]
pub struct OfficeMergeAbsentB<'info> {

    #[account(mut)]
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office_a: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut, seeds = [OFFICE_SEED, other_office_id.as_ref()], bump)]
    pub office_b: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}





pub fn office_merge_absent_b<'info>(ctx: Context<'info, OfficeMergeAbsentB<'info>>, other_office_id: [u8; 32]) -> Result<()> {
    let a = &ctx.accounts;
    let (a_id, quote, cap, new_controller) = {
        let o = office_mut(&a.office_a)?;
        let nc = one_sided_auth(&o, &a.signer.key(), &other_office_id, 0)?;
        require!(absent(&a.office_b), FloorError::OfficeExists);

        om(of::check_merge(o.n_members, o.cap, o.cap, o.cap, o.n_positions as usize, 0))?;
        (o.office_id, o.quote_mint, o.cap, nc)
    };
    let bi = a.office_b.to_account_info();
    let bump = ctx.bumps.office_b;
    create_owned(&a.signer.to_account_info(), &bi, &a.system_program.to_account_info(), office_space(0), &crate::ID, &[OFFICE_SEED, &other_office_id, &[bump]])?;
    init_head(&bi, &other_office_id, bump, &quote, cap, None)?;
    {
        let mut ob = office_mut_merging(&bi)?;
        ob.merging = a_id;
        ob.merge_role = MERGE_AWAY;
        let mut oa = office_mut(&a.office_a)?;
        oa.merge_units_from = 0;
        oa.merge_value_from = 0;
        oa.merge_units_to = oa.units_total;
        oa.merge_value_to = 0;
        oa.merge_units_moved = 0;
        oa.merge_left = cap;

        oa.merging = other_office_id;
        oa.merge_role = MERGE_KEPT_ALONE;
    }
    emit_event!(ctx, OfficeMergeStarted { office_id: a_id, other: other_office_id, new_controller, units_from: 0, value_from: 0, value_to: 0, members: cap });
    Ok(())
}








pub fn office_merge_absent_a<'info>(ctx: Context<'info, OfficeAcceptMerge<'info>>, other_office_id: [u8; 32]) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    let (pa, a_bump) = office_address(&other_office_id);
    require_keys_eq!(a.office_a.key(), pa, FloorError::BadAccount);
    let (p, new_controller) = {
        let ob = office_mut(&a.office_b)?;
        let nc = one_sided_auth(&ob, &a.signer.key(), &other_office_id, 1)?;
        require!(absent(&a.office_a), FloorError::OfficeExists);

        om(of::check_merge(ob.cap, ob.cap, ob.n_members, ob.cap, 0, ob.n_positions as usize))?;
        require!(ob.quote_mint == a.quote_mint.key(), FloorError::OfficeWrongQuote);
        let tp = a.quote_token_program.key();
        require_keys_eq!(a.quote_a.key(), ata(&pa, &ob.quote_mint, &tp), FloorError::BadAccount);
        require_keys_eq!(a.quote_b.key(), ata(&a.office_b.key(), &ob.quote_mint, &tp), FloorError::BadAccount);
        let nb = ob.n_positions as usize;
        let mut b_pos = [OfficePosition::default(); of::OFFICE_POSITIONS_MAX];
        b_pos[..nb].copy_from_slice(&ob.positions[..nb]);
        (Plan { n_b: ob.n_members, a_id: other_office_id, b_id: ob.office_id, b_bump: ob.bump, b_cash: ob.cash, b_units: ob.units_total, v_a: 0, v_b: 0, nb, b_pos }, nc)
    };
    let (acc, cap) = (a.office_a.to_account_info(), { office_mut(&a.office_b)?.cap });
    let (payer, sys) = (a.signer.to_account_info(), a.system_program.to_account_info());
    create_owned(&payer, &acc, &sys, office_space(OFFICE_OPEN_SLOTS), &crate::ID, &[OFFICE_SEED, &other_office_id, &[a_bump]])?;
    create_ata(&a.associated_token_program.to_account_info(), &payer, &a.quote_a.to_account_info(), &acc, &a.quote_mint.to_account_info(), &sys, &a.quote_token_program.to_account_info())?;
    init_head(&acc, &other_office_id, a_bump, &a.quote_mint.key(), cap, Some(&new_controller))?;
    {
        let mut oa = office_mut(&acc)?;
        oa.merge_with = p.b_id;
        oa.merge_controller = new_controller;
    }
    emit_event!(ctx, OfficeOpened { office_id: other_office_id, controller: new_controller, quote: a.quote_mint.key() });
    let cash_in = move_in(a, rem, &p, 0)?;
    {
        let mut oa = office_mut(&acc)?;
        let mut ob = office_mut(&a.office_b)?;
        book_in(&mut oa, &mut ob, &p, cash_in, false)?;
        oa.merge_units_from = p.b_units;
        oa.merge_value_from = 0;
        oa.merge_units_to = 0;
        oa.merge_value_to = 0;
        oa.merge_role = MERGE_KEPT_NEW;
    }
    emit_event!(ctx, OfficeMergeStarted { office_id: p.a_id, other: p.b_id, new_controller, units_from: p.b_units, value_from: 0, value_to: 0, members: p.n_b });
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct OfficeMergeStepAccounts<'info> {

    #[account(mut)]
    pub signer: Signer<'info>,
    /// CHECK:
    #[account(mut)]
    pub office_a: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub office_b: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}



pub fn office_merge_step<'info>(ctx: Context<'info, OfficeMergeStepAccounts<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    let (acc, bi) = (a.office_a.to_account_info(), a.office_b.to_account_info());
    require!(acc.key() != bi.key(), FloorError::OfficeNoMerge);

    require!(!absent(&acc) && !absent(&bi), FloorError::OfficeNoMerge);
    let (pg, role, cap_a, slots) = {
        let oa = office_mut_merging(&acc)?;
        let ob = office_mut_merging(&bi)?;
        let kept = matches!(oa.merge_role, MERGE_KEPT | MERGE_KEPT_ALONE | MERGE_KEPT_NEW);
        require!(kept && ob.merge_role == MERGE_AWAY && oa.merging == ob.office_id && ob.merging == oa.office_id, FloorError::OfficeNoMerge);

        let left = if oa.merge_role == MERGE_KEPT_ALONE { oa.merge_left } else { ob.n_members };
        (om(of::merge_step(ob.cap, left))?, oa.merge_role, oa.cap, oa.members.len())
    };


    let done_so_far = (pg.share_from + pg.moved) as usize;
    let want = if role == MERGE_KEPT_NEW { 2 * done_so_far } else { cap_a as usize + done_so_far };
    if want > slots {
        let len = office_space(want);
        let need = Rent::get()?.minimum_balance(len).saturating_sub(acc.lamports());
        if need > 0 {
            anchor_lang::system_program::transfer(CpiContext::new(a.system_program.key(), anchor_lang::system_program::Transfer { from: a.signer.to_account_info(), to: acc.clone() }), need)?;
        }
        acc.resize(len)?;
    }
    let (a_id, b_id, units_page, done, joined) = {
        let mut oa = office_mut_merging(&acc)?;
        let mut ob = office_mut_merging(&bi)?;
        if role == MERGE_KEPT_ALONE {

            for i in pg.share_from as usize..(pg.share_from + pg.moved) as usize {
                oa.members[i].share_bps = 0;
            }
            oa.merge_left = pg.left_after;
            let ids = (oa.office_id, ob.office_id);
            let mut joined = None;
            if pg.last {
                let nc = oa.merge_controller;
                if oa.member_at(&nc).is_none() {
                    let n = oa.n_members as usize;
                    require!(n < oa.members.len(), FloorError::OfficeFull);
                    oa.members[n] = OfficeMember { wallet: nc, ..Default::default() };
                    oa.n_members += 1;
                    joined = Some(nc);
                }
                finish(&mut oa, &mut ob)?;
            }
            (ids.0, ids.1, 0u128, pg.last, joined)
        } else {
        let (uf, vf, ut, vt) = (oa.merge_units_from, oa.merge_value_from, oa.merge_units_to, oa.merge_value_to);
        let mut sum = 0u128;

        let hi = ob.n_members as usize;
        let lo = hi - pg.moved as usize;
        let mut hit = [u16::MAX; of::OFFICE_MERGE_PAGE as usize];
        let n_a = oa.n_members as usize;
        page_hits(&oa.members[..n_a], &ob.members[lo..hi], &mut hit);
        for j in (lo..hi).rev() {
            let m = ob.members[j];
            ob.members[j] = OfficeMember::default();
            ob.n_members -= 1;
            let u = om(of::merge_units(m.units, uf, vf, ut, vt))?;
            sum = sum.checked_add(u).ok_or(FloorError::OfficeOverflow)?;
            match hit[j - lo] {
                u16::MAX => {
                    let n = oa.n_members as usize;
                    require!(n < oa.members.len(), FloorError::OfficeFull);
                    oa.members[n] = OfficeMember { wallet: m.wallet, units: u, ..Default::default() };
                    oa.n_members += 1;
                }
                i => {
                    let i = i as usize;
                    oa.members[i].units = oa.members[i].units.checked_add(u).ok_or(FloorError::OfficeOverflow)?;
                }
            }
        }

        if role == MERGE_KEPT {
            for i in pg.share_from as usize..(pg.share_from + pg.moved) as usize {
                oa.members[i].share_bps = 0;
            }
        }
        oa.merge_units_moved = oa.merge_units_moved.checked_add(sum).ok_or(FloorError::OfficeOverflow)?;
        let ids = (oa.office_id, ob.office_id);
        if pg.last {
            finish(&mut oa, &mut ob)?;
        }
        (ids.0, ids.1, sum, pg.last, None)
        }
    };
    emit_event!(ctx, OfficeMergeStep { office_id: a_id, other: b_id, moved: pg.moved, left: pg.left_after, units_to: units_page });
    if let Some(member) = joined {
        emit_event!(ctx, OfficeMemberAdded { office_id: a_id, member });
    }
    if done {
        let (nc, uf, ut, vf, vt) = {
            let oa = office_mut(&acc)?;
            (oa.controller, oa.merge_units_from, oa.merge_units_moved, oa.merge_value_from, oa.merge_value_to)
        };
        emit_event!(ctx, OfficeMerged { office_id: a_id, other: b_id, new_controller: nc, units_from: uf, units_to: ut, value_from: vf, value_to: vt });
        let mut oa = office_mut(&acc)?;
        oa.merge_units_from = 0;
        oa.merge_value_from = 0;
        oa.merge_units_to = 0;
        oa.merge_value_to = 0;
        oa.merge_units_moved = 0;
    }
    Ok(())
}






#[inline(never)]
fn page_hits(a: &[OfficeMember], page: &[OfficeMember], hit: &mut [u16]) {

    #[inline(always)]
    fn key(m: &OfficeMember) -> [u64; 4] {
        let w: &[u64; 8] = bytemuck::cast_ref(m);
        [w[0], w[1], w[2], w[3]]
    }

    #[inline(always)]
    fn cmp(x: &[u64; 4], y: &[u64; 4]) -> i8 {
        for i in 0..4 {
            if x[i] != y[i] {
                return if x[i] < y[i] { -1 } else { 1 };
            }
        }
        0
    }
    #[inline(always)]
    fn tag(k: &[u64; 4]) -> usize {
        (k[3] >> 54) as usize
    }
    let n = page.len();
    let mut keys = [[0u64; 4]; of::OFFICE_MERGE_PAGE as usize];
    let mut idx = [0u8; of::OFFICE_MERGE_PAGE as usize];
    let mut filter = [0u64; 16];
    for (k, m) in page.iter().enumerate() {
        keys[k] = key(m);
        idx[k] = k as u8;
        let t = tag(&keys[k]);
        filter[t >> 6] |= 1 << (t & 63);
    }

    for i in 1..n {
        let mut j = i;
        while j > 0 && cmp(&keys[idx[j - 1] as usize], &keys[idx[j] as usize]) > 0 {
            idx.swap(j - 1, j);
            j -= 1;
        }
    }
    let sorted: [[u64; 4]; of::OFFICE_MERGE_PAGE as usize] = core::array::from_fn(|i| keys[idx[i] as usize]);
    for (i, x) in a.iter().enumerate() {
        let kx = key(x);
        let t = tag(&kx);
        if filter[t >> 6] & (1 << (t & 63)) == 0 {
            continue;
        }
        let (mut lo, mut hi) = (0usize, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match cmp(&sorted[mid], &kx) {
                -1 => lo = mid + 1,
                1 => hi = mid,
                _ => {
                    hit[idx[mid] as usize] = i as u16;
                    break;
                }
            }
        }
    }
}



fn finish(oa: &mut OfficeMut, ob: &mut OfficeMut) -> Result<()> {
    oa.units_total = oa.units_total.checked_add(oa.merge_units_moved).ok_or(FloorError::OfficeOverflow)?;
    oa.cap = oa.cap.checked_add(ob.cap).ok_or(FloorError::OfficeOverflow)?;
    oa.share_sum = 0;
    oa.mergeable = 1;
    oa.merged = 1;
    oa.merged_from = ob.office_id;
    oa.controller = oa.merge_controller;
    oa.pending_controller = Pubkey::default();
    oa.merge_with = [0; 32];
    oa.merge_controller = Pubkey::default();
    oa.merging = [0; 32];
    oa.merge_role = 0;
    oa.merge_left = 0;
    oa.merge_into = 0;
    let into = oa.office_id;
    tombstone(ob, &into);
    Ok(())
}


fn tombstone(o: &mut OfficeMut, into: &[u8; 32]) {
    for q in o.positions.iter_mut() {
        *q = OfficePosition::default();
    }
    o.n_members = 0;
    o.n_positions = 0;
    o.units_total = 0;
    o.cash = 0;
    o.share_sum = 0;
    o.cap = 0;
    o.mergeable = 0;
    o.merged = 1;
    o.controller = Pubkey::default();
    o.pending_controller = Pubkey::default();
    o.merge_with = [0; 32];
    o.merge_controller = Pubkey::default();
    o.merged_from = *into;
    o.merging = [0; 32];
    o.merge_role = 0;
    o.merge_left = 0;
    o.merge_into = 0;
    o.merge_units_from = 0;
    o.merge_value_from = 0;
    o.merge_units_to = 0;
    o.merge_value_to = 0;
    o.merge_units_moved = 0;
}

fn ofc(v: u128) -> Result<u64> {
    crate::v2::instructions::office::ofc64(v)
}
