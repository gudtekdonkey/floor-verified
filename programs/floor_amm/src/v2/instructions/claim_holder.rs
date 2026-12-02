








use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::{get_return_data, invoke, invoke_signed};

use crate::constants::LAUNCH_SEED;
use crate::errors::FloorError;
use crate::instructions::util::{require_ata, token_amount};
use crate::v2::state::LaunchV2;


pub const FLOOR_HOOK_ID: Pubkey = floor_hook::ID;

pub const HOLDER_BOOK_SEED: &[u8] = b"holder_book";
pub const HOLDER_SEED: &[u8] = b"holder";

pub const HOOK_IX_OPEN: [u8; 8] = *b"open_pos";
pub const HOOK_IX_CLOSE: [u8; 8] = *b"close_po";
pub const HOOK_IX_TAKE: [u8; 8] = *b"take_owe";


pub const HOOK_IX_RESYNC: [u8; 8] = *b"resync__";

pub const POSITION_LEN: usize = floor_hook::state::POSITION_SIZE;
pub const POS_AMOUNT: usize = floor_hook::state::P_AMOUNT;
pub const POS_OWED: usize = floor_hook::state::P_OWED;


pub fn check_book(book: &AccountInfo, launch: &Pubkey) -> Result<()> {
    let want = Pubkey::find_program_address(&[HOLDER_BOOK_SEED, launch.as_ref()], &FLOOR_HOOK_ID).0;
    require_keys_eq!(*book.key, want, FloorError::HolderBookMismatch);
    require_keys_eq!(*book.owner, FLOOR_HOOK_ID, FloorError::HolderBookMismatch);
    Ok(())
}


pub fn check_position_address(pos: &AccountInfo, launch: &Pubkey, owner: &Pubkey) -> Result<()> {
    let want = Pubkey::find_program_address(&[HOLDER_SEED, launch.as_ref(), owner.as_ref()], &FLOOR_HOOK_ID).0;
    require_keys_eq!(*pos.key, want, FloorError::BadAccount);
    Ok(())
}


pub fn read_position(pos: &AccountInfo) -> Result<(u64, u64)> {
    require_keys_eq!(*pos.owner, FLOOR_HOOK_ID, FloorError::BadAccount);
    let d = pos.try_borrow_data()?;
    require!(d.len() >= POSITION_LEN, FloorError::BadAccount);
    let rd = |o: usize| u64::from_le_bytes(d[o..o + 8].try_into().unwrap());
    Ok((rd(POS_AMOUNT), rd(POS_OWED)))
}


pub fn check_hook_program(hook: &AccountInfo) -> Result<()> {
    require_keys_eq!(*hook.key, FLOOR_HOOK_ID, FloorError::BadAccount);
    Ok(())
}


pub fn hook_invoke<'info>(hook: &AccountInfo<'info>, disc: [u8; 8], metas: Vec<AccountMeta>, infos: &[AccountInfo<'info>], seeds: &[&[&[u8]]]) -> Result<()> {
    let ix = Instruction { program_id: FLOOR_HOOK_ID, accounts: metas, data: disc.to_vec() };
    let mut all = infos.to_vec();
    all.push(hook.clone());
    if seeds.is_empty() {
        invoke(&ix, &all)?;
    } else {
        invoke_signed(&ix, &all, seeds)?;
    }
    Ok(())
}



pub fn base_balance(tok: &AccountInfo) -> Result<u64> {
    if *tok.owner == anchor_lang::system_program::ID && tok.data_is_empty() {
        return Ok(0);
    }
    require_keys_eq!(*tok.owner, anchor_spl::token_2022::ID, FloorError::BadAccount);
    token_amount(tok)
}





pub fn clamp_position<'info>(holder_book: &AccountInfo<'info>, position: &AccountInfo<'info>, owner_base: &AccountInfo<'info>, hook_program: &AccountInfo<'info>) -> Result<bool> {
    check_hook_program(hook_program)?;
    if *position.owner != FLOOR_HOOK_ID || position.data_len() < POSITION_LEN {
        return Ok(false);
    }
    let (amount, _) = read_position(position)?;
    if amount <= base_balance(owner_base)? {
        return Ok(false);
    }
    hook_invoke(
        hook_program,
        HOOK_IX_RESYNC,
        vec![AccountMeta::new(*holder_book.key, false), AccountMeta::new(*position.key, false), AccountMeta::new_readonly(*owner_base.key, false)],
        &[holder_book.clone(), position.clone(), owner_base.clone()],
        &[],
    )?;
    Ok(true)
}









#[allow(clippy::too_many_arguments)]
pub fn take_holder<'info>(
    launch: &AccountLoader<'info, LaunchV2>,
    holder_book: &AccountInfo<'info>,
    position: &AccountInfo<'info>,
    wallet: &Pubkey,
    wallet_base: &AccountInfo<'info>,
    quote_vault: &AccountInfo<'info>,
    wallet_quote: &AccountInfo<'info>,
    quote_mint: &AccountInfo<'info>,
    quote_token_program: &AccountInfo<'info>,
    hook_program: &AccountInfo<'info>,
    quote_extras: Option<&[AccountInfo<'info>]>,
) -> Result<u64> {
    check_hook_program(hook_program)?;
    let li = launch.to_account_info();
    let (base_mint, bump, qdec) = {
        let l = launch.load()?;
        require_keys_eq!(*quote_vault.key, l.quote_vault, FloorError::BadAccount);
        require_keys_eq!(*quote_mint.key, l.quote_mint, FloorError::BadAccount);
        require_keys_eq!(*quote_token_program.key, l.quote_token_program, FloorError::BadAccount);
        (l.base_mint, l.bump, l.quote_decimals)
    };
    check_book(holder_book, &li.key())?;
    check_position_address(position, &li.key(), wallet)?;
    read_position(position)?;
    require_ata(wallet_quote.key, wallet, quote_mint.key, quote_token_program.key)?;
    let seeds: &[&[u8]] = &[LAUNCH_SEED, base_mint.as_ref(), &[bump]];
    hook_invoke(
        hook_program,
        HOOK_IX_TAKE,

        vec![
            AccountMeta::new_readonly(li.key(), true),
            AccountMeta::new(*holder_book.key, false),
            AccountMeta::new(*position.key, false),
            AccountMeta::new_readonly(*wallet_base.key, false),
        ],
        &[li.clone(), holder_book.clone(), position.clone(), wallet_base.clone()],
        &[seeds],
    )?;
    let (from, data) = get_return_data().ok_or(FloorError::BadAccount)?;
    require_keys_eq!(from, FLOOR_HOOK_ID, FloorError::BadAccount);
    require!(data.len() == 8, FloorError::BadAccount);
    let owed = u64::from_le_bytes(data[..8].try_into().unwrap());
    {
        let mut l = launch.load_mut()?;
        l.holder_owed = l.holder_owed.checked_sub(owed).ok_or(FloorError::Overflow)?;
    }
    crate::v2::books::quote_out(quote_token_program, quote_vault, quote_mint, wallet_quote, &li, crate::v2::books::quote_hooked(quote_mint), quote_extras, owed, qdec, &[seeds])?;
    Ok(owed)
}
