use anchor_lang::prelude::*;

use crate::constants::{AUTHORITY_SEED, EXEC_SEQ_SEED, TIMELOCK_SEED, VERIFIED_SEED};
use crate::errors::TimelockError;
use crate::events::BufferVerified;
use crate::state::{check_buffer, CodePin, ExecSeq, Operation, Timelock, Verification};



#[derive(Accounts)]
pub struct VerifyBuffer<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [TIMELOCK_SEED], bump = timelock.bump)]
    pub timelock: Account<'info, Timelock>,
    pub operation: Account<'info, Operation>,
    #[account(init_if_needed, payer = payer, space = ExecSeq::LEN, seeds = [EXEC_SEQ_SEED], bump)]
    pub exec_seq: Account<'info, ExecSeq>,
    #[account(
        init_if_needed,
        payer = payer,
        space = Verification::LEN,
        seeds = [VERIFIED_SEED, operation.key().as_ref()],
        bump
    )]
    pub verification: Account<'info, Verification>,
    /// CHECK:
    pub buffer: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<VerifyBuffer>) -> Result<()> {
    let CodePin::Buffer { buffer, code_hash } = ctx.accounts.operation.pin else {
        return err!(TimelockError::NotBufferPin);
    };
    require_keys_eq!(ctx.accounts.buffer.key(), buffer, TimelockError::PinAccountMissing);
    let authority = Pubkey::create_program_address(&[AUTHORITY_SEED, &[ctx.accounts.timelock.authority_bump]], &crate::ID)
        .map_err(|_| TimelockError::BadAction)?;
    let data_len = {
        let info = ctx.accounts.buffer.to_account_info();
        let data = info.try_borrow_data()?;
        check_buffer(info.owner, &data, &authority, &code_hash)?;
        data.len() as u64
    };
    let es = &mut ctx.accounts.exec_seq;
    es.bump = ctx.bumps.exec_seq;
    let seq = es.seq;
    let operation = ctx.accounts.operation.key();
    let v = &mut ctx.accounts.verification;
    v.bump = ctx.bumps.verification;
    v.operation = operation;
    v.buffer = buffer;
    v.code_hash = code_hash;
    v.data_len = data_len;
    v.seq = seq;
    emit!(BufferVerified { operation, buffer, code_hash, seq });
    Ok(())
}
