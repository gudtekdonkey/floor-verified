




use anchor_lang::solana_program::{
    account_info::AccountInfo,
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction},
    program::invoke_signed,
    pubkey::Pubkey,
};

pub const EXTRAS: usize = 6;

#[allow(clippy::too_many_arguments)]
pub fn transfer_checked<'a>(
    token_program: &AccountInfo<'a>,
    source: &AccountInfo<'a>,
    mint: &AccountInfo<'a>,
    destination: &AccountInfo<'a>,
    authority: &AccountInfo<'a>,
    extras: &[AccountInfo<'a>],
    amount: u64,
    decimals: u8,
    signer_seeds: &[&[&[u8]]],
) -> ProgramResult {
    let mut data = Vec::with_capacity(10);
    data.push(12u8);
    data.extend_from_slice(&amount.to_le_bytes());
    data.push(decimals);
    let meta = |a: &AccountInfo, signer: bool| AccountMeta { pubkey: *a.key, is_signer: signer, is_writable: a.is_writable };
    let mut accounts = vec![meta(source, false), meta(mint, false), meta(destination, false), meta(authority, true)];
    let mut infos = vec![source.clone(), mint.clone(), destination.clone(), authority.clone()];
    for e in extras {
        accounts.push(meta(e, false));
        infos.push(e.clone());
    }
    infos.push(token_program.clone());
    let ix = Instruction { program_id: *token_program.key, accounts, data };
    invoke_signed(&ix, &infos, signer_seeds)
}



pub fn extra_addresses(mint: &Pubkey, src_owner: &Pubkey, dst_owner: &Pubkey) -> [Pubkey; EXTRAS] {
    use crate::state::*;
    let launch = launch_address(mint).0;
    [
        metas_address(mint).0,
        launch,
        book_address(&launch).0,
        position_address(&launch, src_owner).0,
        position_address(&launch, dst_owner).0,
        crate::ID,
    ]
}


pub fn extra_metas(mint: &Pubkey, src_owner: &Pubkey, dst_owner: &Pubkey) -> Vec<AccountMeta> {
    extra_addresses(mint, src_owner, dst_owner)
        .iter()
        .enumerate()
        .map(|(i, k)| if (2..=4).contains(&i) { AccountMeta::new(*k, false) } else { AccountMeta::new_readonly(*k, false) })
        .collect()
}
