










use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::associated_token::{self, AssociatedToken};
use anchor_spl::token_interface::{Mint, TokenInterface};

use crate::constants::*;
use crate::errors::FloorError;
use crate::market::TraderCtx;
use crate::events::{emit_event, RefOwedOpened, RefsRolled, TraderLinkOpened, TraderRefCleared, TraderRefOpened};
use crate::instructions::genesis::create_owned;
use crate::instructions::util::{ata, token_amount};
use crate::state::{Config, RefOwed, TraderLink, TraderRef, REF_OWED_SIZE, TRADER_LINK_SIZE, TRADER_REF_SIZE};


const TOKEN_STATE_AT: usize = 108;
const TOKEN_ACCOUNT_LEN: usize = 165;
const STATE_INITIALIZED: u8 = 1;

const ESCROW_T22_CHECK_LEN: usize = 512;


pub(crate) fn recipient_unlinked(link: Option<&AccountInfo>, recipient: &Pubkey) -> bool {
    let Some(ai) = link else { return false };
    if ai.key() != Pubkey::find_program_address(&[TRADER_LINK_SEED, recipient.as_ref()], &crate::ID).0 {
        return false;
    }
    match read_link(ai) {
        Some(l) => l.wallet == *recipient && l.tiers[0] == Pubkey::default(),
        None => *ai.owner == anchor_lang::system_program::ID,
    }
}


fn accepted(wallet: &Pubkey, traders: &[Pubkey], unlinked: &dyn Fn() -> bool) -> bool {
    match traders.split_first() {
        Some((recipient, signers)) => wallet == recipient || (*wallet != Pubkey::default() && signers.contains(wallet) && unlinked()),
        None => false,
    }
}



#[allow(clippy::too_many_arguments)]
pub(crate) fn trade_ctx(trader_ref: Option<&AccountInfo>, escrow: Option<&AccountInfo>, recipient_link: Option<&AccountInfo>, traders: &[Pubkey], quote_mint: &Pubkey, quote_program: &Pubkey) -> (TraderCtx, bool) {
    let proof = core::cell::OnceCell::new();
    let unlinked = || *proof.get_or_init(|| traders.first().is_some_and(|r| recipient_unlinked(recipient_link, r)));
    let none = (TraderCtx::default(), false);
    let Some(ai) = trader_ref else { return none };
    if *ai.owner != crate::ID || !ai.is_writable {
        return none;
    }
    let Ok(d) = ai.try_borrow_data() else { return none };
    if d.len() < 8 + TRADER_REF_SIZE || d[..8] != *TraderRef::DISCRIMINATOR {
        return none;
    }
    let r: &TraderRef = bytemuck::from_bytes(&d[8..8 + TRADER_REF_SIZE]);
    if r.quote_mint != *quote_mint || !accepted(&r.trader, traders, &unlinked) {
        return none;
    }

    if r.revoked != 0 {
        return none;
    }

    let escrow_key = Pubkey::create_program_address(&[ai.key.as_ref(), quote_program.as_ref(), quote_mint.as_ref(), &[r.escrow_bump]], &anchor_spl::associated_token::ID).ok();
    let escrow_ok = escrow.is_some_and(|v| {
        v.is_writable
            && Some(v.key()) == escrow_key
            && *v.owner == *quote_program
            && v.try_borrow_data().is_ok_and(|e| e.len() >= TOKEN_ACCOUNT_LEN && e[TOKEN_STATE_AT] == STATE_INITIALIZED)
    });
    let tiers = [0, 1, 2].map(|i| escrow_ok && r.tiers[i] != Pubkey::default());
    (TraderCtx { tiers, og_until: r.og_until, wallet: r.trader }, escrow_ok)
}



#[allow(clippy::too_many_arguments)]
pub(crate) fn open_ref_from_link<'info>(
    trader_ref: &AccountInfo<'info>,
    escrow: &AccountInfo<'info>,
    link: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    system: &AccountInfo<'info>,
    ata_program: &AccountInfo<'info>,
    quote_mint: &AccountInfo<'info>,
    quote_program: &AccountInfo<'info>,
    recipient_link: Option<&AccountInfo<'info>>,
    traders: &[Pubkey],
) -> Result<Option<(Pubkey, [Pubkey; 3])>> {
    if *trader_ref.owner == crate::ID {
        return Ok(relink_revoked(trader_ref, link, quote_mint, recipient_link, traders));
    }
    if *trader_ref.owner != anchor_lang::system_program::ID || !trader_ref.data_is_empty() || !trader_ref.is_writable || !escrow.is_writable {
        return Ok(None);
    }
    if system.key() != anchor_lang::system_program::ID || ata_program.key() != anchor_spl::associated_token::ID {
        return Ok(None);
    }
    if !payer.is_signer || !payer.is_writable || *payer.owner != anchor_lang::system_program::ID || !payer.data_is_empty() {
        return Ok(None);
    }
    let Some(Link { wallet, tiers, og_until }) = read_link(link) else { return Ok(None) };

    if tiers[0] == Pubkey::default() {
        return Ok(None);
    }
    if !accepted(&wallet, traders, &|| traders.first().is_some_and(|r| recipient_unlinked(recipient_link, r))) {
        return Ok(None);
    }
    let quote = quote_mint.key();
    let (key, bump) = Pubkey::find_program_address(&[TRADER_REF_SEED, wallet.as_ref(), quote.as_ref()], &crate::ID);
    if trader_ref.key() != key {
        return Ok(None);
    }
    let (esc_key, escrow_bump) = Pubkey::find_program_address(&[key.as_ref(), quote_program.key.as_ref(), quote.as_ref()], &anchor_spl::associated_token::ID);
    if escrow.key() != esc_key {
        return Ok(None);
    }
    let rent = Rent::get()?;

    let escrow_len = if *quote_program.key == anchor_spl::token::ID { TOKEN_ACCOUNT_LEN } else { ESCROW_T22_CHECK_LEN };
    let need = rent.minimum_balance(8 + TRADER_REF_SIZE).saturating_sub(trader_ref.lamports()) + rent.minimum_balance(escrow_len) + rent.minimum_balance(0);
    if payer.lamports() < need {
        return Ok(None);
    }
    create_owned(payer, trader_ref, system, 8 + TRADER_REF_SIZE, &crate::ID, &[TRADER_REF_SEED, wallet.as_ref(), quote.as_ref(), &[bump]])?;
    {
        let mut d = trader_ref.try_borrow_mut_data()?;
        d[..8].copy_from_slice(TraderRef::DISCRIMINATOR);
        let r: &mut TraderRef = bytemuck::from_bytes_mut(&mut d[8..8 + TRADER_REF_SIZE]);
        r.trader = wallet;
        r.quote_mint = quote;
        r.tiers = tiers;
        r.bump = bump;
        r.escrow_bump = escrow_bump;
        r.og_until = og_until;
    }
    create_ata(payer, escrow, trader_ref, quote_mint, system, quote_program, &ata_program.key())?;
    Ok(Some((wallet, tiers)))
}



fn relink_revoked(trader_ref: &AccountInfo, link: &AccountInfo, quote_mint: &AccountInfo, recipient_link: Option<&AccountInfo>, traders: &[Pubkey]) -> Option<(Pubkey, [Pubkey; 3])> {
    let l = read_link(link)?;
    if !trader_ref.is_writable || l.tiers[0] == Pubkey::default() {
        return None;
    }
    if !accepted(&l.wallet, traders, &|| traders.first().is_some_and(|r| recipient_unlinked(recipient_link, r))) {
        return None;
    }
    let mut d = trader_ref.try_borrow_mut_data().ok()?;
    if d.len() < 8 + TRADER_REF_SIZE || d[..8] != *TraderRef::DISCRIMINATOR {
        return None;
    }
    let r: &mut TraderRef = bytemuck::from_bytes_mut(&mut d[8..8 + TRADER_REF_SIZE]);
    if r.revoked == 0 || r.trader != l.wallet || r.quote_mint != quote_mint.key() || r.owed != [0; 3] {
        return None;
    }
    r.tiers = l.tiers;
    r.og_until = l.og_until;
    r.revoked = 0;
    Some((l.wallet, l.tiers))
}


pub(crate) fn credit(trader_ref: &AccountInfo, slices: [u64; 3]) -> Result<()> {
    if slices == [0; 3] {
        return Ok(());
    }
    let mut d = trader_ref.try_borrow_mut_data()?;
    require!(d.len() >= 8 + TRADER_REF_SIZE && d[..8] == *TraderRef::DISCRIMINATOR, FloorError::BadAccount);
    let r: &mut TraderRef = bytemuck::from_bytes_mut(&mut d[8..8 + TRADER_REF_SIZE]);
    for i in 0..3 {
        r.owed[i] = r.owed[i].checked_add(slices[i]).ok_or(FloorError::Overflow)?;
    }
    Ok(())
}

fn create_ata<'info>(payer: &AccountInfo<'info>, account: &AccountInfo<'info>, owner: &AccountInfo<'info>, mint: &AccountInfo<'info>, system: &AccountInfo<'info>, token_program: &AccountInfo<'info>, ata_program: &Pubkey) -> Result<()> {
    associated_token::create_idempotent(CpiContext::new(
        *ata_program,
        associated_token::Create {
            payer: payer.clone(),
            associated_token: account.clone(),
            authority: owner.clone(),
            mint: mint.clone(),
            system_program: system.clone(),
            token_program: token_program.clone(),
        },
    ))
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(trader: Pubkey)]
pub struct OpenTraderRef<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(constraint = referral_authority.key() == config.load()?.referral_authority @ FloorError::NotAuthority)]
    pub referral_authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(init, payer = payer, space = 8 + TRADER_REF_SIZE, seeds = [TRADER_REF_SEED, trader.as_ref(), quote_mint.key().as_ref()], bump)]
    pub trader_ref: AccountLoader<'info, TraderRef>,
    /// CHECK:
    #[account(mut, address = ata(&trader_ref.key(), &quote_mint.key(), &quote_token_program.key()) @ FloorError::BadAccount)]
    pub escrow: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,

    pub trader_signer: Signer<'info>,
}


pub(crate) fn tiers_have_no_gap(tiers: &[Pubkey; 3]) -> bool {
    !(tiers[0] == Pubkey::default() && tiers[1] != Pubkey::default()) && !(tiers[1] == Pubkey::default() && tiers[2] != Pubkey::default())
}


#[event_cpi]
#[derive(Accounts)]
#[instruction(trader: Pubkey)]
pub struct OpenTraderLink<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(constraint = referral_authority.key() == config.load()?.referral_authority @ FloorError::NotAuthority)]
    pub referral_authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    /// CHECK:

    #[account(mut, seeds = [TRADER_LINK_SEED, trader.as_ref()], bump)]
    pub trader_link: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
    pub trader_signer: Signer<'info>,
}

fn check_tiers(trader: &Pubkey, tiers: &[Pubkey; 3], signer: &Pubkey) -> Result<()> {
    require!(tiers.iter().all(|t| t != trader), FloorError::BadArgument);
    require!(tiers_have_no_gap(tiers), FloorError::BadArgument);
    require_keys_eq!(*signer, *trader, FloorError::NotAuthority);
    Ok(())
}

pub fn open_trader_link(ctx: Context<OpenTraderLink>, trader: Pubkey, tiers: [Pubkey; 3]) -> Result<()> {
    check_tiers(&trader, &tiers, &ctx.accounts.trader_signer.key())?;
    let a = &ctx.accounts;
    write_link(&a.trader_link.to_account_info(), &a.payer.to_account_info(), &a.system_program.to_account_info(), &trader, &tiers, ctx.bumps.trader_link)?;
    emit_event!(ctx, TraderLinkOpened { trader, tiers });
    Ok(())
}


fn write_link<'info>(link: &AccountInfo<'info>, payer: &AccountInfo<'info>, system: &AccountInfo<'info>, trader: &Pubkey, tiers: &[Pubkey; 3], bump: u8) -> Result<()> {
    match read_link(link) {
        Some(l) => require!(l.tiers[0] == Pubkey::default(), FloorError::TraderRefMismatch),
        None => {
            require!(*link.owner == anchor_lang::system_program::ID && link.data_is_empty(), FloorError::BadAccount);
            create_owned(payer, link, system, 8 + TRADER_LINK_SIZE, &crate::ID, &[TRADER_LINK_SEED, trader.as_ref(), &[bump]])?;
            link.try_borrow_mut_data()?[..8].copy_from_slice(TraderLink::DISCRIMINATOR);
        }
    }
    let mut d = link.try_borrow_mut_data()?;
    let l: &mut TraderLink = bytemuck::from_bytes_mut(&mut d[8..8 + TRADER_LINK_SIZE]);
    l.wallet = *trader;
    l.tiers = *tiers;
    l.bump = bump;

    l.og_until = [0; 24];
    Ok(())
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub wallet: Pubkey,
    pub tiers: [Pubkey; 3],
    pub og_until: [u64; 3],
}


pub(crate) fn read_link(ai: &AccountInfo) -> Option<Link> {
    if *ai.owner != crate::ID {
        return None;
    }
    let d = ai.try_borrow_data().ok()?;
    if d.len() < 8 + TRADER_LINK_SIZE || d[..8] != *TraderLink::DISCRIMINATOR {
        return None;
    }
    let l: &TraderLink = bytemuck::from_bytes(&d[8..8 + TRADER_LINK_SIZE]);
    Some(Link { wallet: l.wallet, tiers: l.tiers, og_until: l.og() })
}



pub fn open_trader_ref<'info>(ctx: Context<'info, OpenTraderRef<'info>>, trader: Pubkey, tiers: [Pubkey; 3]) -> Result<()> {
    let link = ctx.remaining_accounts.first().ok_or(FloorError::BadAccount)?;
    let (key, bump) = Pubkey::find_program_address(&[TRADER_LINK_SEED, trader.as_ref()], &crate::ID);
    require_keys_eq!(link.key(), key, FloorError::BadAccount);
    match read_link(link) {

        Some(l) if l.tiers[0] != Pubkey::default() || tiers[0] == Pubkey::default() => require!(l.tiers == tiers, FloorError::BadArgument),
        _ => {
            check_tiers(&trader, &tiers, &ctx.accounts.trader_signer.key())?;
            require!(link.is_writable, FloorError::BadAccount);
            let a = &ctx.accounts;
            write_link(link, &a.payer.to_account_info(), &a.system_program.to_account_info(), &trader, &tiers, bump)?;
            emit_event!(ctx, TraderLinkOpened { trader, tiers });
        }
    }
    let a = &ctx.accounts;

    check_tiers(&trader, &tiers, &a.trader_signer.key())?;
    require_keys_eq!(*a.quote_mint.to_account_info().owner, a.quote_token_program.key(), FloorError::BadAccount);
    let quote_mint = a.quote_mint.key();

    let og_until = read_link(link).map_or([0; 3], |l| l.og_until);
    {
        let mut r = a.trader_ref.load_init()?;
        r.trader = trader;
        r.quote_mint = quote_mint;
        r.tiers = tiers;
        r.og_until = og_until;
        r.bump = ctx.bumps.trader_ref;

        r.escrow_bump = Pubkey::find_program_address(&[a.trader_ref.key().as_ref(), a.quote_token_program.key().as_ref(), quote_mint.as_ref()], &anchor_spl::associated_token::ID).1;
    }
    create_ata(&a.payer.to_account_info(), &a.escrow.to_account_info(), &a.trader_ref.to_account_info(), &a.quote_mint.to_account_info(), &a.system_program.to_account_info(), &a.quote_token_program.to_account_info(), &a.associated_token_program.key())?;
    emit_event!(ctx, TraderRefOpened { trader, quote_mint, tiers });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(referrer: Pubkey)]
pub struct OpenRefOwed<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(init, payer = payer, space = 8 + REF_OWED_SIZE, seeds = [REF_OWED_SEED, referrer.as_ref(), quote_mint.key().as_ref()], bump)]
    pub ref_owed: AccountLoader<'info, RefOwed>,
    /// CHECK:
    #[account(mut, address = ata(&ref_owed.key(), &quote_mint.key(), &quote_token_program.key()) @ FloorError::BadAccount)]
    pub vault: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}


pub fn open_ref_owed(ctx: Context<OpenRefOwed>, referrer: Pubkey) -> Result<()> {
    let a = &ctx.accounts;
    require_keys_eq!(*a.quote_mint.to_account_info().owner, a.quote_token_program.key(), FloorError::BadAccount);
    let quote_mint = a.quote_mint.key();
    {
        let mut r = a.ref_owed.load_init()?;
        r.referrer = referrer;
        r.quote_mint = quote_mint;
        r.bump = ctx.bumps.ref_owed;
    }
    create_ata(&a.payer.to_account_info(), &a.vault.to_account_info(), &a.ref_owed.to_account_info(), &a.quote_mint.to_account_info(), &a.system_program.to_account_info(), &a.quote_token_program.to_account_info(), &a.associated_token_program.key())?;
    emit_event!(ctx, RefOwedOpened { referrer, quote_mint });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct RollUpRefs<'info> {
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    pub quote_token_program: Interface<'info, TokenInterface>,
}


pub(crate) fn pod_mut<'a, T: bytemuck::Pod + Discriminator>(info: &'a AccountInfo, size: usize) -> Result<std::cell::RefMut<'a, T>> {
    require!(*info.owner == crate::ID && info.is_writable, FloorError::BadAccount);
    let d = info.try_borrow_mut_data()?;
    require!(d.len() >= 8 + size && d[..8] == *T::DISCRIMINATOR, FloorError::BadAccount);
    Ok(std::cell::RefMut::map(d, |d| bytemuck::from_bytes_mut(&mut d[8..8 + size])))
}





pub fn roll_up_refs<'info>(ctx: Context<'info, RollUpRefs<'info>>, trader_refs: u8) -> Result<()> {
    let a = &ctx.accounts;
    let n = trader_refs as usize;
    let qm = a.quote_mint.to_account_info();
    let hooked = crate::v2::books::quote_hooked(&qm);
    let (gs, shared) = if hooked { (3, 4) } else { (2, 0) };
    let all = ctx.remaining_accounts;
    require!(all.len() >= shared, FloorError::HookAccountsMissing);
    let (rem, hx) = all.split_at(all.len() - shared);
    if hooked {
        require_keys_eq!(*hx[3].key, floor_hook::ID, FloorError::HookAccountsMissing);
    }
    require!(rem.len() >= gs * n && (rem.len() - gs * n) % gs == 0, FloorError::BadAccount);
    let quote_mint = a.quote_mint.key();
    let qprog = a.quote_token_program.key();

    let owed_groups: Vec<(Pubkey, usize)> = rem[gs * n..]
        .chunks(gs)
        .enumerate()
        .map(|(k, g)| -> Result<(Pubkey, usize)> {
            let r = pod_mut::<RefOwed>(&g[0], REF_OWED_SIZE)?;
            require_keys_eq!(r.quote_mint, quote_mint, FloorError::BadAccount);
            require_keys_eq!(g[1].key(), ata(&g[0].key(), &quote_mint, &qprog), FloorError::BadAccount);
            Ok((r.referrer, gs * n + gs * k))
        })
        .collect::<Result<_>>()?;
    let (mut total, mut touched) = (0u64, 0u16);
    for i in 0..n {
        let (ti, ei) = (&rem[gs * i], &rem[gs * i + 1]);
        let (moves, trader, bump) = {
            let mut t = pod_mut::<TraderRef>(ti, TRADER_REF_SIZE)?;

            let escrow = Pubkey::create_program_address(&[ti.key.as_ref(), qprog.as_ref(), quote_mint.as_ref(), &[t.escrow_bump]], &anchor_spl::associated_token::ID).map_err(|_| error!(FloorError::BadAccount))?;
            require_keys_eq!(ei.key(), escrow, FloorError::BadAccount);
            require_keys_eq!(t.quote_mint, quote_mint, FloorError::BadAccount);
            let mut moves = vec![];
            for tier in 0..3 {
                if t.owed[tier] == 0 {
                    continue;
                }
                if let Some(&(_, at)) = owed_groups.iter().find(|(k, _)| *k == t.tiers[tier]) {
                    let v = core::mem::take(&mut t.owed[tier]);
                    t.rolled[tier] = t.rolled[tier].checked_add(v).ok_or(FloorError::Overflow)?;
                    moves.push((at, v));
                }
            }
            (moves, t.trader, t.bump)
        };
        if moves.is_empty() {
            continue;
        }
        touched += 1;
        let tb = trader.to_bytes();
        let qb = quote_mint.to_bytes();
        let seeds: &[&[u8]] = &[TRADER_REF_SEED, &tb, &qb, &[bump]];
        for (at, v) in moves {
            let x = hooked.then(|| crate::v2::books::quote_six(hx, &hx[3], &rem[gs * i + 2], &rem[at + 2]));
            crate::v2::books::quote_out(&a.quote_token_program.to_account_info(), ei, &qm, &rem[at + 1], ti, hooked, x.as_ref().map(|x| &x[..]), v, a.quote_mint.decimals, &[seeds])?;
            let mut r = pod_mut::<RefOwed>(&rem[at], REF_OWED_SIZE)?;
            r.owed = r.owed.checked_add(v).ok_or(FloorError::Overflow)?;
            total = total.checked_add(v).ok_or(FloorError::Overflow)?;
        }
    }

    for (_, at) in owed_groups.iter() {
        let owed = pod_mut::<RefOwed>(&rem[*at], REF_OWED_SIZE)?.owed;
        require!(token_amount(&rem[at + 1])? >= owed, FloorError::ClaimsShort);
    }
    if total > 0 {
        emit_event!(ctx, RefsRolled { quote_mint, trader_refs: touched, amount: total });
    }
    Ok(())
}







#[event_cpi]
#[derive(Accounts)]
pub struct ClearTraderRef<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut)]
    pub trader_link: AccountLoader<'info, TraderLink>,
}

pub fn clear_trader_ref<'info>(ctx: Context<'info, ClearTraderRef<'info>>) -> Result<()> {
    let (trader, was_linked) = {
        let mut l = ctx.accounts.trader_link.load_mut()?;
        let was = l.tiers[0] != Pubkey::default();
        l.tiers = [Pubkey::default(); 3];
        l.og_until = [0; 24];
        (l.wallet, was)
    };
    let mut records = 0u16;
    for ai in ctx.remaining_accounts {
        let mut r = pod_mut::<TraderRef>(ai, TRADER_REF_SIZE)?;
        require_keys_eq!(r.trader, trader, FloorError::BadAccount);
        if r.revoked == 0 {
            r.revoked = 1;
            records = records.checked_add(1).ok_or(FloorError::Overflow)?;
        }
    }
    require!(was_linked || records > 0, FloorError::NothingToDo);
    emit_event!(ctx, TraderRefCleared { trader, records });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Acct {
        key: Pubkey,
        owner: Pubkey,
        lamports: u64,
        data: Vec<u8>,
        writable: bool,
    }

    impl Acct {
        fn info(&mut self) -> AccountInfo<'_> {
            AccountInfo::new(&self.key, false, self.writable, &mut self.lamports, &mut self.data, &self.owner, false)
        }
    }

    struct Case {
        trader: Pubkey,
        quote: Pubkey,
        qprog: Pubkey,
        tr: Acct,
        esc: Acct,
    }

    fn case() -> Case {
        let (trader, quote, qprog) = (Pubkey::new_unique(), Pubkey::new_unique(), anchor_spl::token::ID);
        let key = Pubkey::find_program_address(&[TRADER_REF_SEED, trader.as_ref(), quote.as_ref()], &crate::ID).0;
        let mut data = vec![0u8; 8 + TRADER_REF_SIZE];
        data[..8].copy_from_slice(TraderRef::DISCRIMINATOR);
        {
            let r: &mut TraderRef = bytemuck::from_bytes_mut(&mut data[8..]);
            r.trader = trader;
            r.quote_mint = quote;
            r.tiers = [Pubkey::new_unique(), Pubkey::new_unique(), Pubkey::default()];

            r.escrow_bump = Pubkey::find_program_address(&[key.as_ref(), qprog.as_ref(), quote.as_ref()], &anchor_spl::associated_token::ID).1;
        }
        let mut e = vec![0u8; TOKEN_ACCOUNT_LEN];
        e[TOKEN_STATE_AT] = STATE_INITIALIZED;
        Case {
            trader,
            quote,
            qprog,
            tr: Acct { key, owner: crate::ID, lamports: 1, data, writable: true },
            esc: Acct { key: ata(&key, &quote, &qprog), owner: qprog, lamports: 1, data: e, writable: true },
        }
    }

    fn run(c: &mut Case, pass_tr: bool, pass_esc: bool) -> (TraderCtx, bool) {
        let (trader, quote, qprog) = (c.trader, c.quote, c.qprog);
        let tr = c.tr.info();
        let esc = c.esc.info();
        trade_ctx(pass_tr.then_some(&tr), pass_esc.then_some(&esc), None, &[trader], &quote, &qprog)
    }

    #[test]
    fn referral_tiers_never_have_a_gap() {
        let (a, b, c, z) = (Pubkey::new_unique(), Pubkey::new_unique(), Pubkey::new_unique(), Pubkey::default());
        for ok in [[a, b, c], [a, b, z], [a, z, z], [z, z, z]] {
            assert!(tiers_have_no_gap(&ok), "{ok:?} has no gap");
        }
        for gap in [[z, b, c], [z, b, z], [z, z, c], [a, z, c]] {
            assert!(!tiers_have_no_gap(&gap), "{gap:?} has a gap");
        }
    }

    #[test]
    fn a_good_link_and_escrow_pay_the_named_tiers() {
        let (t, ok) = run(&mut case(), true, true);
        assert!(ok);
        assert_eq!(t.tiers, [true, true, false], "an empty tier is not payable");
    }


    #[test]
    fn a_wrong_escrow_bump_fails_soft() {
        for bump in [0u8, 1, 254, 255] {
            let mut c = case();
            let r: &mut TraderRef = bytemuck::from_bytes_mut(&mut c.tr.data[8..]);
            if r.escrow_bump == bump {
                continue;
            }
            r.escrow_bump = bump;
            let (t, ok) = run(&mut c, true, true);
            assert!(!ok && t.tiers == [false; 3], "bump {bump}: no payable tier");
        }
    }


    #[test]
    fn everything_wrong_fails_soft() {
        type Breaks = fn(&mut Case);
        let breaks: [(&str, Breaks); 12] = [
            ("frozen escrow", |c| c.esc.data[TOKEN_STATE_AT] = 2),
            ("uninitialized escrow", |c| c.esc.data[TOKEN_STATE_AT] = 0),
            ("short escrow", |c| c.esc.data.truncate(100)),
            ("escrow not writable", |c| c.esc.writable = false),
            ("escrow not the ATA", |c| c.esc.key = Pubkey::new_unique()),
            ("escrow of another program", |c| c.esc.owner = anchor_spl::token_2022::ID),
            ("trader_ref not writable", |c| c.tr.writable = false),
            ("trader_ref not ours", |c| c.tr.owner = Pubkey::new_unique()),
            ("trader_ref wrong discriminator", |c| c.tr.data[0] ^= 1),
            ("trader_ref short", |c| c.tr.data.truncate(100)),
            ("another trader's link", |c| c.trader = Pubkey::new_unique()),
            ("another quote's link", |c| c.quote = Pubkey::new_unique()),
        ];
        for (what, b) in breaks {
            let mut c = case();
            b(&mut c);
            let (t, ok) = run(&mut c, true, true);
            assert!(!ok && t.tiers == [false; 3], "{what}");
        }

        let (t, ok) = run(&mut case(), false, true);
        assert!(!ok && t.tiers == [false; 3], "no trader_ref");
        let (t, ok) = run(&mut case(), true, false);
        assert!(!ok && t.tiers == [false; 3], "no escrow");
    }


    fn link_at(wallet: Pubkey, written: Option<Pubkey>) -> Acct {
        match written {
            None => Acct { key: Pubkey::find_program_address(&[TRADER_LINK_SEED, wallet.as_ref()], &crate::ID).0, owner: anchor_lang::system_program::ID, lamports: 0, data: vec![], writable: false },
            Some(t0) => {
                let mut a = link_acct(wallet);
                let l: &mut TraderLink = bytemuck::from_bytes_mut(&mut a.data[8..]);
                l.tiers[0] = t0;
                a
            }
        }
    }


    #[test]
    fn the_recipient_or_a_signer_is_the_trader() {
        let mut c = case();
        let (quote, qprog, me) = (c.quote, c.qprog, c.trader);
        let (other, router) = (Pubkey::new_unique(), Pubkey::new_unique());
        let tr = c.tr.info();
        let esc = c.esc.info();
        let mut empty = link_at(router, None);
        let mut cleared = link_at(router, Some(Pubkey::default()));
        let mut linked = link_at(router, Some(Pubkey::new_unique()));
        let mut wrong_key = link_at(other, None);
        let none: Option<&AccountInfo> = None;
        let (e, cl, l, wk) = (empty.info(), cleared.info(), linked.info(), wrong_key.info());
        for (who, proof, pays, what) in [
            ([me, router, Pubkey::default()], none, true, "the recipient's own: no proof needed"),
            ([router, me, Pubkey::default()], Some(&e), true, "the trader signer's, the recipient never linked"),
            ([router, router, me], Some(&e), true, "the user signer's, the recipient never linked"),
            ([router, me, Pubkey::default()], Some(&cl), true, "a written link with no tier is no link"),
            ([router, me, Pubkey::default()], none, false, "a signer's with no proof"),
            ([router, me, Pubkey::default()], Some(&l), false, "a signer's while the recipient is linked (EVM pays the recipient's)"),
            ([router, me, Pubkey::default()], Some(&wk), false, "a proof at another wallet's PDA"),
            ([router, other, Pubkey::default()], Some(&e), false, "nobody's in this trade"),
        ] {
            let (t, ok) = trade_ctx(Some(&tr), Some(&esc), proof, &who, &quote, &qprog);
            assert_eq!(ok, pays, "{what}");
            assert_eq!(t.tiers != [false; 3], pays, "{what}");

            assert_eq!(t.wallet, if pays { me } else { Pubkey::default() }, "{what}: the accepted record's wallet");
        }
        let mut forged = link_at(router, None);
        forged.owner = Pubkey::new_unique();
        let (_, ok) = trade_ctx(Some(&tr), Some(&esc), Some(&forged.info()), &[router, me, Pubkey::default()], &quote, &qprog);
        assert!(!ok, "a PDA another program owns proves nothing");
    }


    #[test]
    fn a_link_is_read_only_from_our_account() {
        let (w, t1) = (Pubkey::new_unique(), Pubkey::new_unique());
        let mut data = vec![0u8; 8 + TRADER_LINK_SIZE];
        data[..8].copy_from_slice(TraderLink::DISCRIMINATOR);
        {
            let l: &mut TraderLink = bytemuck::from_bytes_mut(&mut data[8..]);
            l.wallet = w;
            l.tiers = [t1, Pubkey::default(), Pubkey::default()];
        }
        let mut a = Acct { key: Pubkey::new_unique(), owner: crate::ID, lamports: 1, data: data.clone(), writable: false };
        let l = read_link(&a.info()).expect("our link");
        assert!(l.wallet == w && l.tiers == [t1, Pubkey::default(), Pubkey::default()]);
        let mut b = Acct { key: Pubkey::new_unique(), owner: Pubkey::new_unique(), lamports: 1, data: data.clone(), writable: false };
        assert_eq!(read_link(&b.info()), None, "another program's");
        data[0] ^= 1;
        let mut c = Acct { key: Pubkey::new_unique(), owner: crate::ID, lamports: 1, data, writable: false };
        assert_eq!(read_link(&c.info()), None, "a wrong discriminator");
    }

    fn link_acct(wallet: Pubkey) -> Acct {
        let mut data = vec![0u8; 8 + TRADER_LINK_SIZE];
        data[..8].copy_from_slice(TraderLink::DISCRIMINATOR);
        {
            let l: &mut TraderLink = bytemuck::from_bytes_mut(&mut data[8..]);
            l.wallet = wallet;
        }
        Acct { key: Pubkey::find_program_address(&[TRADER_LINK_SEED, wallet.as_ref()], &crate::ID).0, owner: crate::ID, lamports: 1, data, writable: false }
    }


    #[test]
    fn a_link_is_no_input_of_the_trade_context() {
        let mut c = case();
        let (quote, qprog, me) = (c.quote, c.qprog, c.trader);
        let _link = link_acct(me);
        let (tr, esc) = (c.tr.info(), c.esc.info());
        let (t, ok) = trade_ctx(Some(&tr), Some(&esc), None, &[me], &quote, &qprog);
        assert!(ok && t.tiers == [true, true, false], "the record's tiers");
        let (t, ok) = trade_ctx(None, None, None, &[me], &quote, &qprog);
        assert!(!ok && t.tiers == [false; 3], "no record: no tier, a link or not");
    }


    #[test]
    fn a_revoked_record_pays_nobody_and_relinks_only_from_a_new_live_link_once_rolled_up() {
        let mut c = case();
        let (quote, qprog, me) = (c.quote, c.qprog, c.trader);
        {
            let r: &mut TraderRef = bytemuck::from_bytes_mut(&mut c.tr.data[8..]);
            r.revoked = 1;
            r.owed = [5, 0, 0];
        }
        {
            let (tr, esc) = (c.tr.info(), c.esc.info());
            let (t, ok) = trade_ctx(Some(&tr), Some(&esc), None, &[me], &quote, &qprog);
            assert!(!ok && t.tiers == [false; 3], "revoked: no tier");
        }
        let new = [Pubkey::new_unique(), Pubkey::default(), Pubkey::default()];
        let live = |w: Pubkey, t: [Pubkey; 3]| {
            let mut a = link_acct(w);
            bytemuck::from_bytes_mut::<TraderLink>(&mut a.data[8..]).tiers = t;
            a
        };
        let mut qm = Acct { key: quote, owner: qprog, lamports: 1, data: vec![], writable: false };
        let try_relink = |c: &mut Case, l: &mut Acct, qm: &mut Acct| relink_revoked(&c.tr.info(), &l.info(), &qm.info(), None, &[me]);
        assert_eq!(try_relink(&mut c, &mut live(me, new), &mut qm), None, "owed not rolled up yet");
        bytemuck::from_bytes_mut::<TraderRef>(&mut c.tr.data[8..]).owed = [0; 3];
        assert_eq!(try_relink(&mut c, &mut live(me, [Pubkey::default(); 3]), &mut qm), None, "a cleared link re-opens nothing");
        assert_eq!(try_relink(&mut c, &mut live(Pubkey::new_unique(), new), &mut qm), None, "another wallet's link");
        let mut other_q = Acct { key: Pubkey::new_unique(), owner: qprog, lamports: 1, data: vec![], writable: false };
        assert_eq!(try_relink(&mut c, &mut live(me, new), &mut other_q), None, "another quote");
        c.tr.writable = false;
        assert_eq!(try_relink(&mut c, &mut live(me, new), &mut qm), None, "a read-only slot");
        c.tr.writable = true;
        assert_eq!(try_relink(&mut c, &mut live(me, new), &mut qm), Some((me, new)));
        let r: &TraderRef = bytemuck::from_bytes(&c.tr.data[8..]);
        assert!(r.revoked == 0 && r.tiers == new, "re-opened with the new tiers");
        assert_eq!(try_relink(&mut c, &mut live(me, new), &mut qm), None, "a live record is never rewritten");
    }

    #[test]
    fn credit_books_on_the_link() {
        let mut c = case();
        let info = c.tr.info();
        credit(&info, [3, 2, 0]).unwrap();
        credit(&info, [1, 0, 0]).unwrap();
        drop(info);
        let r: &TraderRef = bytemuck::from_bytes(&c.tr.data[8..]);
        assert_eq!(r.owed, [4, 2, 0]);
    }
}
