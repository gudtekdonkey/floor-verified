


use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, HandleBound, TeamSlotAgency, TeamSlotDealFee, TeamSlotMember, TeamSlotOpened};
use floor_math::v2::team as fees;
use crate::state::*;
use crate::v2::state::LaunchV2 as Launch;



fn open_free_slot(_launch: &AccountLoader<Launch>, _rate_bps: u16) -> Result<u64> {
    err!(FloorError::TeamSlotExists)
}

#[event_cpi]
#[derive(Accounts)]
pub struct InitTeamSlot<'info> {
    #[account(mut)]
    pub creator: Signer<'info>,
    #[account(mut, constraint = launch.load()?.creator == creator.key() @ FloorError::NotAuthority)]
    pub launch: AccountLoader<'info, Launch>,
    /// CHECK:

    #[account(seeds = [QUOTE_SEED, launch.load()?.quote_mint.as_ref()], bump)]
    pub quote: UncheckedAccount<'info>,
    #[account(init, payer = creator, space = 8 + TEAM_SLOT_SIZE, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    pub system_program: Program<'info, System>,
}




pub fn init_team_slot(ctx: Context<InitTeamSlot>, rate_bps: u16) -> Result<()> {
    let launch = ctx.accounts.launch.key();

    require!(ctx.accounts.launch.load()?.listed != 0, FloorError::QuoteNotListed);


    let price = open_free_slot(&ctx.accounts.launch, rate_bps)?;
    {
        let mut s = ctx.accounts.team_slot.load_init()?;
        s.version = VERSION;
        s.bump = ctx.bumps.team_slot;
        s.rate_bps = rate_bps;
        s.flags |= SLOT_FREE;
        s.price = price;
        s.opened_at = Clock::get()?.unix_timestamp;
        s.launch = launch;
        s.creator = ctx.accounts.creator.key();
        s.member_count = 1;
        s.members[0].key = ctx.accounts.creator.key().to_bytes();
        s.members[0].kind = KIND_WALLET;
        s.members[0].state = MEMBER_IN;
    }
    emit_event!(ctx, TeamSlotOpened { launch, rate_bps, price });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct TeamSlotPayment<'info> {

    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(mut)]
    pub launch: AccountLoader<'info, Launch>,
    #[account(mut, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump = team_slot.load()?.bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    #[account(address = launch.load()?.quote_mint @ FloorError::BadAccount)]
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut, token::mint = quote_mint, token::authority = payer)]
    pub payer_quote: Box<InterfaceAccount<'info, TokenAccount>>,
    /// CHECK:
    #[account(mut, address = launch.load()?.quote_vault @ FloorError::BadAccount)]
    pub quote_vault: UncheckedAccount<'info>,
    #[account(address = launch.load()?.quote_token_program @ FloorError::BadAccount)]
    pub quote_token_program: Interface<'info, TokenInterface>,

    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
}



fn reweigh(slot: &AccountLoader<TeamSlot>, launch: &AccountLoader<Launch>) -> Result<()> {
    let s = slot.load()?;
    let mut l = launch.load_mut()?;

    l.slot_weight_ppb = fees::slot_weights(&s.paid().map(|v| v as u128)).map_err(|_| error!(FloorError::MathFailed))?;
    Ok(())
}

fn member_event(launch: Pubkey, s: &TeamSlot, i: usize) -> TeamSlotMember {
    let m = &s.members[i];
    TeamSlotMember { launch, index: i as u8, key: m.key, kind: m.kind, state: m.state, paid: m.paid, requested: m.requested, bought: s.bought, bought_ppm: s.bought_ppm() }
}






fn add_member(slot: &AccountLoader<TeamSlot>, payer: &Pubkey, key: Pubkey, kind: u8, amount: u64, deal: Option<u16>, agency: Option<u16>) -> Result<(usize, bool)> {
    require!(kind == KIND_WALLET || kind == KIND_PENDING, FloorError::BadArgument);

    require!(key != Pubkey::default(), FloorError::BadMember);
    require!(amount > 0, FloorError::NothingToDo);
    let mut s = slot.load_mut()?;
    require_keys_eq!(s.creator, *payer, FloorError::NotAuthority);
    let k = key.to_bytes();
    let (i, fresh) = match s.members.iter().position(|m| m.state != MEMBER_EMPTY && m.key == k) {
        Some(i) => {

            require!(s.members[i].state == MEMBER_IN, FloorError::TeamSlotExists);
            if let Some(bps) = deal {
                require!(s.members[i].deal_fee_bps == bps, FloorError::DealFeeFixed);
            }
            if let Some(bps) = agency {
                require!(s.members[i].agency_bps == bps, FloorError::DealFeeFixed);
            }
            (i, false)
        }
        None => {
            let i = s.members.iter().position(|m| m.state == MEMBER_EMPTY).ok_or(FloorError::TeamSlotFull)?;
            s.members[i].key = k;
            s.members[i].kind = kind;
            s.members[i].deal_fee_bps = deal.unwrap_or(0);
            s.members[i].agency_bps = agency.unwrap_or(0);
            s.member_count = s.member_count.saturating_add(1);
            (i, true)
        }
    };
    let m = &mut s.members[i];
    m.state = MEMBER_IN;
    m.paid = m.paid.checked_add(amount).ok_or(FloorError::Overflow)?;
    s.bought = s.bought.checked_add(amount).ok_or(FloorError::Overflow)?;
    Ok((i, fresh))
}



pub fn team_slot_add<'info>(ctx: Context<'info, TeamSlotPayment<'info>>, key: Pubkey, kind: u8, amount: u64, pay_now: bool) -> Result<()> {
    let launch = ctx.accounts.launch.key();
    let _ = pay_now;
    let (i, _) = add_member(&ctx.accounts.team_slot, &ctx.accounts.payer.key(), key, kind, amount, None, None)?;
    reweigh(&ctx.accounts.team_slot, &ctx.accounts.launch)?;
    let e = member_event(launch, &*ctx.accounts.team_slot.load()?, i);
    emit_event!(ctx, e);

    if kind == KIND_WALLET {
        for w in crate::instructions::registry::hook(ctx.remaining_accounts, &launch, &[(key, CLAIM_TEAM_SLOT)])? {
            emit_event!(ctx, crate::instructions::registry::role_event(w));
        }
    }
    Ok(())
}



#[event_cpi]
#[derive(Accounts)]
pub struct TeamSlotAddDeal<'info> {
    pub creator: Signer<'info>,
    #[account(mut, constraint = launch.load()?.creator == creator.key() @ FloorError::NotAuthority)]
    pub launch: AccountLoader<'info, Launch>,
    #[account(mut, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump = team_slot.load()?.bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
}




pub fn team_slot_add_deal<'info>(ctx: Context<'info, TeamSlotAddDeal<'info>>, key: Pubkey, kind: u8, amount: u64, deal_fee_bps: u16) -> Result<()> {
    let launch = ctx.accounts.launch.key();
    require!(deal_fee_bps <= ctx.accounts.config.load()?.deal_fee_cap_bps, FloorError::DealFeeOverCap);
    let (i, _) = add_member(&ctx.accounts.team_slot, &ctx.accounts.creator.key(), key, kind, amount, Some(deal_fee_bps), None)?;
    reweigh(&ctx.accounts.team_slot, &ctx.accounts.launch)?;
    let e = member_event(launch, &*ctx.accounts.team_slot.load()?, i);
    emit_event!(ctx, e);
    let k = ctx.accounts.team_slot.load()?.members[i].key;
    emit_event!(ctx, TeamSlotDealFee { launch, index: i as u8, key: k, deal_fee_bps });
    if kind == KIND_WALLET {
        for w in crate::instructions::registry::hook(ctx.remaining_accounts, &launch, &[(key, CLAIM_TEAM_SLOT)])? {
            emit_event!(ctx, crate::instructions::registry::role_event(w));
        }
    }
    Ok(())
}




#[event_cpi]
#[derive(Accounts)]
pub struct TeamSlotAddDealV3<'info> {
    #[account(mut)]
    pub creator: Signer<'info>,
    #[account(mut, constraint = launch.load()?.creator == creator.key() @ FloorError::NotAuthority)]
    pub launch: AccountLoader<'info, Launch>,
    #[account(mut, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump = team_slot.load()?.bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    /// CHECK:
    #[account(mut)]
    pub seat_agency: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}





#[allow(clippy::too_many_arguments)]
pub fn team_slot_add_deal_v3<'info>(ctx: Context<'info, TeamSlotAddDealV3<'info>>, key: Pubkey, kind: u8, amount: u64, deal_fee_bps: u16, agency: Pubkey, agency_bps: u16) -> Result<()> {
    let launch = ctx.accounts.launch.key();
    require!(deal_fee_bps <= ctx.accounts.config.load()?.deal_fee_cap_bps, FloorError::DealFeeOverCap);
    let has = agency != Pubkey::default();
    require!(agency_bps <= floor_math::v2::escrow_v3::AGENCY_BPS_MAX && has == (agency_bps > 0), FloorError::DealEscrowAgency);
    let (i, fresh) = add_member(&ctx.accounts.team_slot, &ctx.accounts.creator.key(), key, kind, amount, Some(deal_fee_bps), Some(agency_bps))?;
    let sa = ctx.accounts.seat_agency.to_account_info();
    let (want, bump) = Pubkey::find_program_address(&[SEAT_AGENCY_SEED, launch.as_ref(), &[i as u8]], &crate::ID);
    require_keys_eq!(sa.key(), want, FloorError::BadAccount);
    if has {
        if fresh {
            let seeds: &[&[u8]] = &[SEAT_AGENCY_SEED, launch.as_ref(), &[i as u8], &[bump]];
            crate::instructions::genesis::create_owned(&ctx.accounts.creator.to_account_info(), &sa, &ctx.accounts.system_program.to_account_info(), 8 + SEAT_AGENCY_SIZE, &crate::ID, seeds)?;
            let mut d = sa.try_borrow_mut_data()?;
            d[..8].copy_from_slice(SeatAgency::DISCRIMINATOR);
            let r: &mut SeatAgency = bytemuck::from_bytes_mut(&mut d[8..8 + SEAT_AGENCY_SIZE]);
            r.launch = launch;
            r.agency = agency;
            r.agency_bps = agency_bps;
            r.index = i as u8;
            r.bump = bump;
        } else {

            let d = sa.try_borrow_data()?;
            require!(*sa.owner == crate::ID && d.len() >= 8 + SEAT_AGENCY_SIZE && d[..8] == *SeatAgency::DISCRIMINATOR, FloorError::BadAccount);
            let r: &SeatAgency = bytemuck::from_bytes(&d[8..8 + SEAT_AGENCY_SIZE]);
            require_keys_eq!(r.agency, agency, FloorError::DealFeeFixed);
        }
    }
    reweigh(&ctx.accounts.team_slot, &ctx.accounts.launch)?;
    let e = member_event(launch, &*ctx.accounts.team_slot.load()?, i);
    emit_event!(ctx, e);
    let k = ctx.accounts.team_slot.load()?.members[i].key;
    emit_event!(ctx, TeamSlotDealFee { launch, index: i as u8, key: k, deal_fee_bps });
    if has {
        emit_event!(ctx, TeamSlotAgency { launch, index: i as u8, key: k, agency, agency_bps });
    }
    if kind == KIND_WALLET {
        for w in crate::instructions::registry::hook(ctx.remaining_accounts, &launch, &[(key, CLAIM_TEAM_SLOT)])? {
            emit_event!(ctx, crate::instructions::registry::role_event(w));
        }
    }
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct BindHandle<'info> {
    #[account(constraint = referral_authority.key() == config.load()?.referral_authority @ FloorError::NotAuthority)]
    pub referral_authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    pub launch: AccountLoader<'info, Launch>,
    #[account(mut, seeds = [TEAM_SLOT_SEED, launch.key().as_ref()], bump = team_slot.load()?.bump)]
    pub team_slot: AccountLoader<'info, TeamSlot>,

    pub wallet_signer: Signer<'info>,
}









pub fn bind_handle<'info>(ctx: Context<'info, BindHandle<'info>>, index: u8, handle: [u8; 32], wallet: Pubkey) -> Result<()> {
    let i = index as usize;
    require!(i < crate::constants::MAX_MEMBERS, FloorError::BadArgument);
    require!(wallet != Pubkey::default(), FloorError::BadArgument);
    require_keys_eq!(ctx.accounts.wallet_signer.key(), wallet, FloorError::NotAuthority);
    let w = wallet.to_bytes();
    {
        let mut s = ctx.accounts.team_slot.load_mut()?;
        require_keys_eq!(s.launch, ctx.accounts.launch.key(), FloorError::BadAccount);
        let m = s.members[i];
        require!(m.state != MEMBER_EMPTY && m.kind == KIND_PENDING && m.key == handle, FloorError::NotPendingHandle);
        require!(!s.members.iter().any(|o| o.state != MEMBER_EMPTY && o.key == w), FloorError::TeamSlotExists);
        let m = &mut s.members[i];
        m.kind = KIND_WALLET;
        m.key = w;
    }
    let launch = ctx.accounts.launch.key();
    emit_event!(ctx, HandleBound { launch, index, handle, wallet });

    for w in crate::instructions::registry::hook(ctx.remaining_accounts, &launch, &[(wallet, CLAIM_TEAM_SLOT)])? {
        emit_event!(ctx, crate::instructions::registry::role_event(w));
    }
    Ok(())
}
