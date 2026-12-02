













use anchor_lang::prelude::*;
use anchor_lang::system_program::{self, Allocate, Assign, CreateAccount, Transfer};
use anchor_lang::Discriminator;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, ClaimsLutSet, RoleRegistered};
use crate::state::*;

pub const CLAIMS_SEED: &[u8] = b"claims";
pub const CLAIMS_PAGE_ENTRIES: usize = 100;
pub const CLAIM_ENTRY_SIZE: usize = 40;

pub const REGISTRY_ROLES: u8 = CLAIM_CREATOR | CLAIM_CREATOR_REF | CLAIM_TEAM_SLOT | CLAIM_EXTRA;


#[account(zero_copy)]
#[derive(Debug)]
pub struct ClaimsPage {
    pub wallet: Pubkey,
    pub page: u16,
    pub count: u16,
    pub bump: u8,

    pub pad0: [u8; 3],

    pub lookup_table: Pubkey,
    pub reserved: [u8; 8],
}
pub const CLAIMS_PAGE_SIZE: usize = 80;
const _: () = assert!(core::mem::size_of::<ClaimsPage>() == CLAIMS_PAGE_SIZE);
const _: () = assert!(core::mem::offset_of!(ClaimsPage, count) == 34);
const _: () = assert!(core::mem::offset_of!(ClaimsPage, lookup_table) == 40);

#[zero_copy]
#[derive(Debug)]
pub struct ClaimEntry {
    pub launch: Pubkey,
    pub roles: u8,

    pub pad: [u8; 7],
}
const _: () = assert!(core::mem::size_of::<ClaimEntry>() == CLAIM_ENTRY_SIZE);

const HEAD: usize = 8 + CLAIMS_PAGE_SIZE;

fn page_seeds(wallet: &Pubkey, page: u16) -> ([u8; 32], [u8; 2]) {
    (wallet.to_bytes(), page.to_le_bytes())
}


pub struct Written {
    pub wallet: Pubkey,
    pub page: u16,
    pub launch: Pubkey,
    pub roles: u8,
}


fn header(info: &AccountInfo) -> Result<Option<ClaimsPage>> {
    if info.data_is_empty() && *info.owner == system_program::ID {
        return Ok(None);
    }
    require!(*info.owner == crate::ID, FloorError::BadAccount);
    let d = info.try_borrow_data()?;
    require!(d.len() >= HEAD && d[..8] == *ClaimsPage::DISCRIMINATOR, FloorError::BadAccount);
    let h: ClaimsPage = *bytemuck::from_bytes(&d[8..HEAD]);
    require!(d.len() >= HEAD + h.count as usize * CLAIM_ENTRY_SIZE, FloorError::BadAccount);
    let (w, p) = page_seeds(&h.wallet, h.page);
    let at = Pubkey::create_program_address(&[CLAIMS_SEED, &w, &p, &[h.bump]], &crate::ID).map_err(|_| FloorError::BadAccount)?;
    require_keys_eq!(at, info.key(), FloorError::BadAccount);
    Ok(Some(h))
}

fn pay_rent<'info>(payer: &AccountInfo<'info>, to: &AccountInfo<'info>, system: &AccountInfo<'info>, len: usize) -> Result<()> {
    let need = Rent::get()?.minimum_balance(len).saturating_sub(to.lamports());
    if need > 0 {
        system_program::transfer(CpiContext::new(system.key(), Transfer { from: payer.clone(), to: to.clone() }), need)?;
    }
    Ok(())
}


fn open<'info>(info: &AccountInfo<'info>, payer: &AccountInfo<'info>, system: &AccountInfo<'info>, wallet: &Pubkey, page: u16, bump: u8) -> Result<()> {
    let (w, p) = page_seeds(wallet, page);
    let seeds: &[&[u8]] = &[CLAIMS_SEED, &w, &p, &[bump]];
    let space = HEAD as u64;
    if info.lamports() == 0 {
        let lamports = Rent::get()?.minimum_balance(HEAD);
        system_program::create_account(CpiContext::new_with_signer(system.key(), CreateAccount { from: payer.clone(), to: info.clone() }, &[seeds]), lamports, space, &crate::ID)?;
    } else {

        pay_rent(payer, info, system, HEAD)?;
        system_program::allocate(CpiContext::new_with_signer(system.key(), Allocate { account_to_allocate: info.clone() }, &[seeds]), space)?;
        system_program::assign(CpiContext::new_with_signer(system.key(), Assign { account_to_assign: info.clone() }, &[seeds]), &crate::ID)?;
    }
    let mut d = info.try_borrow_mut_data()?;
    d[..8].copy_from_slice(ClaimsPage::DISCRIMINATOR);
    let h: &mut ClaimsPage = bytemuck::from_bytes_mut(&mut d[8..HEAD]);
    h.wallet = *wallet;
    h.page = page;
    h.bump = bump;
    Ok(())
}

enum Put {

    Written(Written),

    Held,

    Full,
}


fn put<'info>(info: &AccountInfo<'info>, payer: &AccountInfo<'info>, system: &AccountInfo<'info>, launch: &Pubkey, roles: u8) -> Result<Put> {
    require!(info.is_writable, FloorError::BadAccount);
    let h = header(info)?.ok_or(FloorError::BadAccount)?;
    let n = h.count as usize;
    {
        let mut d = info.try_borrow_mut_data()?;
        for i in 0..n {
            let e: &mut ClaimEntry = bytemuck::from_bytes_mut(&mut d[HEAD + i * CLAIM_ENTRY_SIZE..HEAD + (i + 1) * CLAIM_ENTRY_SIZE]);
            if e.launch == *launch {
                if e.roles & roles == roles {
                    return Ok(Put::Held);
                }
                e.roles |= roles;
                return Ok(Put::Written(Written { wallet: h.wallet, page: h.page, launch: *launch, roles: e.roles }));
            }
        }
    }
    if n >= CLAIMS_PAGE_ENTRIES {
        return Ok(Put::Full);
    }
    let len = HEAD + (n + 1) * CLAIM_ENTRY_SIZE;
    pay_rent(payer, info, system, len)?;
    info.resize(len)?;
    let mut d = info.try_borrow_mut_data()?;
    let e: &mut ClaimEntry = bytemuck::from_bytes_mut(&mut d[HEAD + n * CLAIM_ENTRY_SIZE..len]);
    e.launch = *launch;
    e.roles = roles;
    let h: &mut ClaimsPage = bytemuck::from_bytes_mut(&mut d[8..HEAD]);
    h.count += 1;
    Ok(Put::Written(Written { wallet: h.wallet, page: h.page, launch: *launch, roles }))
}




pub fn hook<'info>(rem: &'info [AccountInfo<'info>], launch: &Pubkey, holders: &[(Pubkey, u8)]) -> Result<Vec<Written>> {
    let mut out = vec![];
    if rem.is_empty() {
        return Ok(out);
    }
    require!(rem.len() >= 3, FloorError::BadAccount);
    let (payer, system) = (&rem[0], &rem[1]);
    require!(payer.is_signer && payer.is_writable, FloorError::BadAccount);
    require_keys_eq!(system.key(), system_program::ID, FloorError::BadAccount);
    for info in &rem[2..] {
        let wallet = match header(info)? {
            Some(h) => h.wallet,
            None => {

                let found = holders.iter().find_map(|(w, _)| {
                    let (k, b) = Pubkey::find_program_address(&[CLAIMS_SEED, w.as_ref(), &0u16.to_le_bytes()], &crate::ID);
                    (k == info.key()).then_some((*w, b))
                });
                let (w, bump) = found.ok_or(FloorError::BadAccount)?;
                open(info, payer, system, &w, 0, bump)?;
                w
            }
        };
        let roles = holders.iter().filter(|(w, _)| *w == wallet).fold(0u8, |r, (_, b)| r | b);
        require!(roles != 0, FloorError::BadAccount);
        if let Put::Written(w) = put(info, payer, system, launch, roles)? {
            out.push(w);
        }
    }
    Ok(out)
}


pub fn create_holders(creator: &Pubkey, tiers: &[Pubkey; 3]) -> Vec<(Pubkey, u8)> {
    let mut h = vec![(*creator, CLAIM_CREATOR)];
    h.extend(tiers.iter().filter(|t| **t != Pubkey::default() && *t != creator).map(|t| (*t, CLAIM_CREATOR_REF)));
    h
}

pub fn role_event(w: Written) -> RoleRegistered {
    RoleRegistered { wallet: w.wallet, page: w.page, launch: w.launch, roles: w.roles }
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(wallet: Pubkey, page: u16)]
pub struct RegisterRole<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    /// CHECK:
    #[account(mut, seeds = [CLAIMS_SEED, wallet.as_ref(), &page.to_le_bytes()], bump)]
    pub claims_page: UncheckedAccount<'info>,
    /// CHECK:
    pub prev_page: Option<UncheckedAccount<'info>>,
    /// CHECK:
    pub subject: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}


fn verify(subject: &AccountInfo, wallet: &Pubkey, role: u8) -> Result<Pubkey> {
    require!(*subject.owner == crate::ID, FloorError::BadAccount);
    let d = subject.try_borrow_data()?;
    if role == CLAIM_TEAM_SLOT {
        require!(d.len() >= 8 + TEAM_SLOT_SIZE && d[..8] == *TeamSlot::DISCRIMINATOR, FloorError::BadAccount);
        let s: &TeamSlot = bytemuck::from_bytes(&d[8..8 + TEAM_SLOT_SIZE]);
        let k = wallet.to_bytes();
        let held = s.members.iter().any(|m| (m.state == MEMBER_IN || m.state == MEMBER_REQUESTED) && m.kind == KIND_WALLET && m.key == k);
        require!(held, FloorError::RoleNotHeld);
        return Ok(s.launch);
    }

    let held = {
        use crate::v2::state::{LaunchV2, LAUNCH_V2_SIZE};
        require!(d.len() >= 8 + LAUNCH_V2_SIZE && d[..8] == *LaunchV2::DISCRIMINATOR, FloorError::BadAccount);
        let l: &LaunchV2 = bytemuck::from_bytes(&d[8..8 + LAUNCH_V2_SIZE]);
        match role {
            CLAIM_CREATOR => l.creator == *wallet,
            CLAIM_CREATOR_REF => l.creator_ref.iter().any(|t| t == wallet),
            CLAIM_EXTRA => false,
            _ => return err!(FloorError::BadArgument),
        }
    };
    require!(held, FloorError::RoleNotHeld);
    Ok(subject.key())
}


pub fn register_role(ctx: Context<RegisterRole>, wallet: Pubkey, page: u16, role: u8) -> Result<()> {
    require!(role.count_ones() == 1 && role & REGISTRY_ROLES != 0, FloorError::BadArgument);
    let a = &ctx.accounts;
    let launch = verify(&a.subject.to_account_info(), &wallet, role)?;
    let info = a.claims_page.to_account_info();
    let payer = a.payer.to_account_info();
    let system = a.system_program.to_account_info();
    if header(&info)?.is_none() {
        if page > 0 {
            let prev = a.prev_page.as_ref().ok_or(FloorError::BadAccount)?.to_account_info();
            let h = header(&prev)?.ok_or(FloorError::BadAccount)?;
            require!(h.wallet == wallet && h.page + 1 == page && h.count as usize == CLAIMS_PAGE_ENTRIES, FloorError::BadAccount);
        }
        open(&info, &payer, &system, &wallet, page, ctx.bumps.claims_page)?;
    }
    match put(&info, &payer, &system, &launch, role)? {
        Put::Written(w) => emit_event!(ctx, role_event(w)),
        Put::Held => {}
        Put::Full => return err!(FloorError::PageFull),
    }
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct SetClaimsLut<'info> {
    pub wallet: Signer<'info>,
    /// CHECK:
    #[account(mut, seeds = [CLAIMS_SEED, wallet.key().as_ref(), &0u16.to_le_bytes()], bump)]
    pub claims_page: UncheckedAccount<'info>,
}


pub fn set_claims_lut(ctx: Context<SetClaimsLut>, lookup_table: Pubkey) -> Result<()> {
    let info = ctx.accounts.claims_page.to_account_info();
    let h = header(&info)?.ok_or(FloorError::BadAccount)?;
    require_keys_eq!(h.wallet, ctx.accounts.wallet.key(), FloorError::NotAuthority);
    {
        let mut d = info.try_borrow_mut_data()?;
        bytemuck::from_bytes_mut::<ClaimsPage>(&mut d[8..HEAD]).lookup_table = lookup_table;
    }
    emit_event!(ctx, ClaimsLutSet { wallet: h.wallet, lookup_table });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_gives_the_creator_and_its_tiers() {
        let (c, a) = (Pubkey::new_unique(), Pubkey::new_unique());
        let h = create_holders(&c, &[a, c, Pubkey::default()]);
        assert_eq!(h, vec![(c, CLAIM_CREATOR), (a, CLAIM_CREATOR_REF)], "no empty tier, no creator tier");
        assert_eq!(REGISTRY_ROLES & CLAIM_TRADER_REF, 0, "bit 8 is per quote, not in the registry");
    }
}
