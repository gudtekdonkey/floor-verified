






use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::AccountMeta;

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::events::emit_event;
use crate::instructions::util::{require_ata, token_amount};
use crate::v2::events::{HolderPositionClosed, HolderPositionOpened};
use crate::v2::instructions::claim_holder::*;
use crate::v2::state::LaunchV2;

#[event_cpi]
#[derive(Accounts)]
pub struct OpenHolderPosition<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    #[account(mut)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub position: UncheckedAccount<'info>,
    /// CHECK:
    pub owner_base: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
    /// CHECK:
    pub hook_program: UncheckedAccount<'info>,
}

#[event_cpi]
#[derive(Accounts)]
pub struct CloseHolderPosition<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(mut)]
    pub launch: AccountLoader<'info, LaunchV2>,
    /// CHECK:
    #[account(mut)]
    pub holder_book: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub position: UncheckedAccount<'info>,
    /// CHECK:
    pub owner_base: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub quote_vault: UncheckedAccount<'info>,
    /// CHECK:
    #[account(mut)]
    pub owner_quote: UncheckedAccount<'info>,
    /// CHECK:
    pub quote_mint: UncheckedAccount<'info>,
    /// CHECK:
    pub quote_token_program: UncheckedAccount<'info>,
    /// CHECK:
    pub hook_program: UncheckedAccount<'info>,
}


fn launch_mint(launch: &AccountLoader<LaunchV2>) -> Result<Pubkey> {
    let l = launch.load()?;
    let want = Pubkey::create_program_address(&[LAUNCH_SEED, l.base_mint.as_ref(), &[l.bump]], &crate::ID).map_err(|_| FloorError::BadAccount)?;
    require_keys_eq!(launch.key(), want, FloorError::BadAccount);
    Ok(l.base_mint)
}


fn owner_balance(tok: &AccountInfo, owner: &Pubkey, mint: &Pubkey) -> Result<u64> {
    require_ata(tok.key, owner, mint, &anchor_spl::token_2022::ID)?;
    require_keys_eq!(*tok.owner, anchor_spl::token_2022::ID, FloorError::BadAccount);
    token_amount(tok)
}

pub fn open_holder_position<'info>(ctx: Context<'info, OpenHolderPosition<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    check_hook_program(&a.hook_program)?;
    let mint = launch_mint(&a.launch)?;
    let (launch, owner) = (a.launch.key(), a.owner.key());
    check_book(&a.holder_book, &launch)?;
    check_position_address(&a.position, &launch, &owner)?;
    require!(*a.position.owner != FLOOR_HOOK_ID, FloorError::HolderPositionExists);
    let amount = owner_balance(&a.owner_base, &owner, &mint)?;
    hook_invoke(
        &a.hook_program,
        HOOK_IX_OPEN,
        vec![
            AccountMeta::new(owner, true),
            AccountMeta::new_readonly(launch, false),
            AccountMeta::new(a.holder_book.key(), false),
            AccountMeta::new(a.position.key(), false),
            AccountMeta::new_readonly(a.owner_base.key(), false),
            AccountMeta::new_readonly(a.system_program.key(), false),
        ],
        &[
            a.owner.to_account_info(),
            a.launch.to_account_info(),
            a.holder_book.to_account_info(),
            a.position.to_account_info(),
            a.owner_base.to_account_info(),
            a.system_program.to_account_info(),
        ],
        &[],
    )?;
    emit_event!(ctx, HolderPositionOpened { launch, owner, amount });
    Ok(())
}

pub fn close_holder_position<'info>(ctx: Context<'info, CloseHolderPosition<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    check_hook_program(&a.hook_program)?;
    let mint = launch_mint(&a.launch)?;
    let (launch, owner) = (a.launch.key(), a.owner.key());
    check_book(&a.holder_book, &launch)?;
    check_position_address(&a.position, &launch, &owner)?;
    require_ata(a.owner_base.key, &owner, &mint, &anchor_spl::token_2022::ID)?;
    require!(base_balance(&a.owner_base)? == 0, FloorError::HolderPositionNotEmpty);
    let (amount, _) = read_position(&a.position)?;
    let paid = take_holder(
        &a.launch,
        &a.holder_book,
        &a.position,
        &owner,
        &a.owner_base,
        &a.quote_vault,
        &a.owner_quote,
        &a.quote_mint,
        &a.quote_token_program,
        &a.hook_program,

        ctx.remaining_accounts.get(..floor_hook::cpi::EXTRAS),
    )?;
    hook_invoke(
        &a.hook_program,
        HOOK_IX_CLOSE,
        vec![
            AccountMeta::new(owner, true),
            AccountMeta::new_readonly(launch, false),
            AccountMeta::new(a.holder_book.key(), false),
            AccountMeta::new(a.position.key(), false),
            AccountMeta::new_readonly(a.owner_base.key(), false),
        ],
        &[
            a.owner.to_account_info(),
            a.launch.to_account_info(),
            a.holder_book.to_account_info(),
            a.position.to_account_info(),
            a.owner_base.to_account_info(),
        ],
        &[],
    )?;
    emit_event!(ctx, HolderPositionClosed { launch, owner, amount, paid });
    Ok(())
}



pub(crate) fn quote_extras_for(x: &[AccountInfo], mint: &Pubkey, a: &Pubkey, b: &Pubkey) -> bool {
    if x.len() != floor_hook::cpi::EXTRAS {
        return false;
    }
    let want = floor_hook::cpi::extra_addresses(mint, a, b);
    let keys = |i: usize| *x[i].key;
    let pos_ok = (keys(3) == want[3] && keys(4) == want[4]) || (keys(3) == want[4] && keys(4) == want[3]);
    pos_ok && [0, 1, 2, 5].iter().all(|&i| keys(i) == want[i]) && x[2].is_writable && x[3].is_writable && x[4].is_writable
}






#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub(crate) fn close_emptied<'info>(
    launch: &AccountLoader<'info, LaunchV2>,
    holder_book: &AccountInfo<'info>,
    position: &AccountInfo<'info>,
    trader: &AccountInfo<'info>,
    trader_base: &AccountInfo<'info>,
    quote_vault: &AccountInfo<'info>,
    trader_quote: &AccountInfo<'info>,
    quote_mint: &AccountInfo<'info>,
    quote_token_program: &AccountInfo<'info>,
    hook_program: &AccountInfo<'info>,
    base_mint: &Pubkey,
    quote_extras: Option<&[AccountInfo<'info>]>,
) -> Result<Option<HolderPositionClosed>> {
    use crate::instructions::util::ata;
    let (launch_key, owner) = (launch.key(), trader.key());
    let ours = *position.owner == FLOOR_HOOK_ID && position.data_len() >= POSITION_LEN && *hook_program.key == FLOOR_HOOK_ID;
    if !ours
        || *trader_base.key != ata(&owner, base_mint, &anchor_spl::token_2022::ID)
        || *trader_quote.key != ata(&owner, quote_mint.key, quote_token_program.key)
        || *position.key != Pubkey::find_program_address(&[HOLDER_SEED, launch_key.as_ref(), owner.as_ref()], &FLOOR_HOOK_ID).0
        || token_amount(trader_base)? != 0
    {
        return Ok(None);
    }


    let hooked = crate::v2::books::quote_hooked(quote_mint);
    if hooked && !quote_extras.is_some_and(|x| quote_extras_for(x, quote_mint.key, &launch_key, &owner)) {
        return Ok(None);
    }
    let (amount, _) = read_position(position)?;
    let paid = take_holder(launch, holder_book, position, &owner, trader_base, quote_vault, trader_quote, quote_mint, quote_token_program, hook_program, quote_extras)?;
    hook_invoke(
        hook_program,
        HOOK_IX_CLOSE,
        vec![
            AccountMeta::new(owner, true),
            AccountMeta::new_readonly(launch_key, false),
            AccountMeta::new(*holder_book.key, false),
            AccountMeta::new(*position.key, false),
            AccountMeta::new_readonly(*trader_base.key, false),
        ],
        &[trader.clone(), launch.to_account_info(), holder_book.clone(), position.clone(), trader_base.clone()],
        &[],
    )?;
    Ok(Some(HolderPositionClosed { launch: launch_key, owner, amount, paid }))
}
