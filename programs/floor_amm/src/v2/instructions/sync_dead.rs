





use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use anchor_spl::token_interface::Mint;
use floor_math::v2::circulating::is_solana_dead_owner;
use floor_math::v2::supply::{s_circ, Supply};

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::events::{emit_event, PotsSwept};
use crate::instructions::genesis::create_owned;
use crate::v2::book_io::load_book;
use crate::v2::events::DeadSynced;
use crate::v2::instructions::sync_burns::sweep_all_burned;
use crate::v2::state::*;


pub const SYNC_DEAD_PAIRS: usize = 8;

#[event_cpi]
#[derive(Accounts)]
pub struct SyncDead<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(mut, seeds = [LAUNCH_SEED, base_mint.key().as_ref()], bump = launch.load()?.bump)]
    pub launch: AccountLoader<'info, LaunchV2>,
    #[account(address = launch.load()?.base_mint @ FloorError::BadAccount)]
    pub base_mint: Box<InterfaceAccount<'info, Mint>>,
    pub system_program: Program<'info, System>,
}




fn dead_balance(ai: &AccountInfo, mint: &Pubkey) -> Result<u64> {
    use anchor_spl::token_2022::spl_token_2022::extension::StateWithExtensions;
    use anchor_spl::token_2022::spl_token_2022::state::Account as TokenAccount;
    require_keys_eq!(*ai.owner, anchor_spl::token_2022::ID, FloorError::DeadAccountNotDead);
    let d = ai.try_borrow_data()?;
    let t = StateWithExtensions::<TokenAccount>::unpack(&d).map_err(|_| FloorError::DeadAccountNotDead)?;
    require_keys_eq!(t.base.mint, *mint, FloorError::DeadAccountNotDead);
    require!(is_solana_dead_owner(&t.base.owner.to_bytes()), FloorError::DeadAccountNotDead);
    Ok(t.base.amount)
}

pub fn sync_dead<'info>(ctx: Context<'info, SyncDead<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    let rem = ctx.remaining_accounts;
    require!(!rem.is_empty() && rem.len() % 2 == 0 && rem.len() <= 2 * SYNC_DEAD_PAIRS, FloorError::BadAccount);
    let launch_key = a.launch.key();
    let mint = a.base_mint.key();
    let payer = a.payer.to_account_info();
    let system = a.system_program.to_account_info();
    let mut added: u64 = 0;
    for pair in rem.chunks(2) {
        let (tok, mark) = (&pair[0], &pair[1]);
        let balance = dead_balance(tok, &mint)?;
        let (want, bump) = Pubkey::find_program_address(&[DEAD_SEED, launch_key.as_ref(), tok.key.as_ref()], &crate::ID);
        require_keys_eq!(*mark.key, want, FloorError::BadAccount);
        let space = 8 + DEAD_MARK_SIZE;
        if *mark.owner != crate::ID {
            create_owned(&payer, mark, &system, space, &crate::ID, &[DEAD_SEED, launch_key.as_ref(), tok.key.as_ref(), &[bump]])?;
            let mut d = mark.try_borrow_mut_data()?;
            d[..8].copy_from_slice(DeadMark::DISCRIMINATOR);
            let m: &mut DeadMark = bytemuck::from_bytes_mut(&mut d[8..space]);
            m.version = V2_VERSION;
            m.bump = bump;
        }
        let mut d = mark.try_borrow_mut_data()?;
        require!(d.len() >= space && d[..8] == *DeadMark::DISCRIMINATOR, FloorError::BadAccount);
        let m: &mut DeadMark = bytemuck::from_bytes_mut(&mut d[8..space]);

        let diff = balance.checked_sub(m.counted).ok_or(FloorError::DeadAccountNotDead)?;
        m.counted = balance;
        added = added.checked_add(diff).ok_or(FloorError::Overflow)?;
    }
    let (e, swept) = {
        let mut l = a.launch.load_mut()?;
        l.dead_tokens = l.dead_tokens.checked_add(added).ok_or(FloorError::Overflow)?;

        let mut b = load_book(&l);
        let s = s_circ(&b, Supply { live: l.supply, dead: l.dead_tokens }).map_err(|_| FloorError::Overflow)?;
        let swept = sweep_all_burned(&mut l, &mut b)?;
        (DeadSynced { launch: launch_key, added, dead_tokens: l.dead_tokens, s_circ: s }, swept)
    };
    emit_event!(ctx, e);
    if swept > 0 {
        emit_event!(ctx, PotsSwept { launch: launch_key, amount: swept, reason: 2 });
    }
    Ok(())
}
