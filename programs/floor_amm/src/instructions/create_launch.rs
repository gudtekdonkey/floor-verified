


use anchor_lang::prelude::*;
use anchor_lang::system_program::{self, CreateAccount};

use crate::errors::FloorError;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Default)]
pub struct CreateArgs {
    pub name: String,
    pub symbol: String,


    pub creator_buy: u64,
    pub creator_buy_min_tokens: u64,


    pub quote_usd_cents_x64: u128,


    pub team_slot_rate_bps: u16,

    pub mint_nonce: u64,
}



pub(crate) fn create_pda_mint<'info>(mint: &AccountInfo<'info>, payer: &AccountInfo<'info>, system: &AccountInfo<'info>, space: usize, seeds: &[&[u8]]) -> Result<()> {
    let signer = &[seeds];
    let rent = Rent::get()?.minimum_balance(space);
    let have = mint.lamports();
    if have == 0 {
        return system_program::create_account(
            CpiContext::new_with_signer(system.key(), CreateAccount { from: payer.clone(), to: mint.clone() }, signer),
            rent,
            space as u64,
            &anchor_spl::token_2022::ID,
        );
    }
    require!(mint.data_is_empty() && *mint.owner == system_program::ID, FloorError::BadAccount);
    if have < rent {
        system_program::transfer(CpiContext::new(system.key(), system_program::Transfer { from: payer.clone(), to: mint.clone() }), rent - have)?;
    }
    system_program::allocate(CpiContext::new_with_signer(system.key(), system_program::Allocate { account_to_allocate: mint.clone() }, signer), space as u64)?;
    system_program::assign(CpiContext::new_with_signer(system.key(), system_program::Assign { account_to_assign: mint.clone() }, signer), &anchor_spl::token_2022::ID)
}
