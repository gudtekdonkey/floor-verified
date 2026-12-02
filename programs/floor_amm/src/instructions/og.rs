








use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use floor_math::v2::team::{og_until, OG_MAX};

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, OgSynced, OgUserRevoked, OgUserSet};
use crate::instructions::genesis::create_owned;
use crate::instructions::referrals::pod_mut;
use crate::state::{Config, OgCount, OgUser, TraderLink, TraderRef, OG_COUNT_SIZE, OG_USER_SIZE, TRADER_LINK_SIZE, TRADER_REF_SIZE};
use crate::v2::state::{LaunchV2, LAUNCH_V2_SIZE};

#[event_cpi]
#[derive(Accounts)]
#[instruction(referrer: Pubkey)]
pub struct SetOgUser<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(constraint = referral_authority.key() == config.load()?.referral_authority @ FloorError::NotAuthority)]
    pub referral_authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,

    #[account(init, payer = payer, space = 8 + OG_USER_SIZE, seeds = [OG_USER_SEED, referrer.as_ref()], bump)]
    pub og_user: AccountLoader<'info, OgUser>,
    /// CHECK:
    #[account(mut, seeds = [OG_COUNT_SEED], bump)]
    pub og_count: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

pub fn set_og_user(ctx: Context<SetOgUser>, referrer: Pubkey) -> Result<()> {
    require!(referrer != Pubkey::default(), FloorError::BadArgument);
    let now = Clock::get()?.unix_timestamp;
    require!(now > 0, FloorError::BadArgument);
    let a = &ctx.accounts;
    let oc = a.og_count.to_account_info();
    if *oc.owner != crate::ID {
        create_owned(&a.payer.to_account_info(), &oc, &a.system_program.to_account_info(), 8 + OG_COUNT_SIZE, &crate::ID, &[OG_COUNT_SEED, &[ctx.bumps.og_count]])?;
        let mut d = oc.try_borrow_mut_data()?;
        d[..8].copy_from_slice(OgCount::DISCRIMINATOR);
        bytemuck::from_bytes_mut::<OgCount>(&mut d[8..8 + OG_COUNT_SIZE]).bump = ctx.bumps.og_count;
    }
    let count = {
        let mut c = pod_mut::<OgCount>(&oc, OG_COUNT_SIZE)?;
        require!(c.count < OG_MAX, FloorError::OgFull);
        c.count += 1;
        c.total = c.total.saturating_add(1);
        c.count
    };
    let until = og_until(now as u64) as i64;
    {
        let mut o = a.og_user.load_init()?;
        o.referrer = referrer;
        o.from = now;
        o.until = until;
        o.bump = ctx.bumps.og_user;
    }
    emit_event!(ctx, OgUserSet { referrer, from: now, until, count });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(referrer: Pubkey)]
pub struct RevokeOgUser<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [OG_USER_SEED, referrer.as_ref()], bump = og_user.load()?.bump)]
    pub og_user: AccountLoader<'info, OgUser>,
    #[account(mut, seeds = [OG_COUNT_SEED], bump = og_count.load()?.bump)]
    pub og_count: AccountLoader<'info, OgCount>,
}



pub fn revoke_og_user(ctx: Context<RevokeOgUser>, referrer: Pubkey) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let until = {
        let mut o = ctx.accounts.og_user.load_mut()?;
        require!(o.revoked == 0, FloorError::NothingToDo);
        o.revoked = 1;
        o.until = o.until.min(now);
        o.until
    };
    let count = {
        let mut c = ctx.accounts.og_count.load_mut()?;
        c.count = c.count.saturating_sub(1);
        c.count
    };
    emit_event!(ctx, OgUserRevoked { referrer, until, count });
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(referrer: Pubkey)]
pub struct SyncOg<'info> {
    #[account(seeds = [OG_USER_SEED, referrer.as_ref()], bump = og_user.load()?.bump)]
    pub og_user: AccountLoader<'info, OgUser>,
}



fn launch_until(from: i64, until: i64, created_at: i64) -> u32 {
    if from > 0 && from <= created_at && created_at < until {
        u32::try_from(until).unwrap_or(u32::MAX)
    } else {
        0
    }
}



pub fn sync_og<'info>(ctx: Context<'info, SyncOg<'info>>, referrer: Pubkey) -> Result<()> {
    let (from, until) = {
        let o = ctx.accounts.og_user.load()?;
        (o.from, o.until)
    };
    let u = until.max(0) as u64;
    let mut records = 0u16;
    for ai in ctx.remaining_accounts {
        require!(*ai.owner == crate::ID && ai.is_writable, FloorError::BadAccount);
        let disc: [u8; 8] = ai.try_borrow_data()?.get(..8).ok_or(FloorError::BadAccount)?.try_into().unwrap();
        let mut changed = false;
        if disc == *TraderRef::DISCRIMINATOR {
            let mut r = pod_mut::<TraderRef>(ai, TRADER_REF_SIZE)?;
            for i in 0..3 {
                if r.tiers[i] == referrer && r.og_until[i] != u {
                    r.og_until[i] = u;
                    changed = true;
                }
            }
        } else if disc == *TraderLink::DISCRIMINATOR {
            let mut l = pod_mut::<TraderLink>(ai, TRADER_LINK_SIZE)?;
            for i in 0..3 {
                if l.tiers[i] == referrer && l.og()[i] != u {
                    l.set_og(i, u);
                    changed = true;
                }
            }
        } else if disc == *LaunchV2::DISCRIMINATOR {
            let mut l = pod_mut::<LaunchV2>(ai, LAUNCH_V2_SIZE)?;
            let v = launch_until(from, until, l.created_at);
            for i in 0..3 {
                if l.creator_ref[i] == referrer && l.creator_ref_og_until[i] != v {
                    l.creator_ref_og_until[i] = v;
                    changed = true;
                }
            }
        } else {
            return err!(FloorError::BadAccount);
        }
        if changed {
            records = records.checked_add(1).ok_or(FloorError::Overflow)?;
        }
    }
    emit_event!(ctx, OgSynced { referrer, records });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn a_launch_takes_the_window_only_when_created_inside_it() {
        let (from, until) = (1_000, 1_000 + floor_math::v2::team::OG_WINDOW_SECS as i64);
        assert_eq!(launch_until(from, until, 999), 0);
        assert_eq!(launch_until(from, until, 1_000), until as u32);
        assert_eq!(launch_until(from, until, until - 1), until as u32);
        assert_eq!(launch_until(from, until, until), 0);

        assert_eq!(launch_until(from, 5_000, 5_000), 0);
        assert_eq!(launch_until(from, 5_000, 4_999), 5_000);

        assert_eq!(launch_until(0, 0, 0), 0);
    }
}
