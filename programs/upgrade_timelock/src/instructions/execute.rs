use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::invoke_signed;

use crate::constants::{AUTHORITY_SEED, EXEC_SEQ_SEED, OPERATION_SEED, TIMELOCK_SEED, VERIFIED_SEED};
use crate::errors::TimelockError;
use crate::events::{DelayChanged, GuardianChanged, OperationExecuted, ProposerChanged};
use crate::state::{
    check_buffer, check_delay, check_program, check_verified, Action, CodePin, ExecSeq, Operation, Timelock, Verification,
};

#[derive(Accounts)]
pub struct Execute<'info> {

    #[account(mut, constraint = proposer.key() == timelock.proposer @ TimelockError::Unauthorized)]
    pub proposer: Signer<'info>,
    #[account(mut, seeds = [TIMELOCK_SEED], bump = timelock.bump)]
    pub timelock: Account<'info, Timelock>,
    #[account(mut, close = payer, seeds = [OPERATION_SEED, operation.id.as_ref()], bump = operation.bump, has_one = payer @ TimelockError::AccountMismatch)]
    pub operation: Account<'info, Operation>,
    /// CHECK:
    #[account(mut)]
    pub payer: UncheckedAccount<'info>,

    #[account(init_if_needed, payer = proposer, space = ExecSeq::LEN, seeds = [EXEC_SEQ_SEED], bump)]
    pub exec_seq: Account<'info, ExecSeq>,
    pub system_program: Program<'info, System>,
}

pub fn handler<'info>(ctx: Context<'info, Execute<'info>>) -> Result<()> {
    require!(Clock::get()?.unix_timestamp >= ctx.accounts.operation.ready_at, TimelockError::NotReady);
    let action = ctx.accounts.operation.action.clone();
    let pin = ctx.accounts.operation.pin;
    let op_key = ctx.accounts.operation.key();
    let seq = ctx.accounts.exec_seq.seq;
    let mut verified: Option<&AccountInfo<'info>> = None;
    let t = &mut ctx.accounts.timelock;
    match action {
        Action::UpdateDelay { delay } => {

            check_delay(t.delay, delay)?;
            emit!(DelayChanged { previous: t.delay, delay });
            t.delay = delay;
        }
        Action::SetProposer { proposer } => {
            t.pending_proposer = proposer;
            emit!(ProposerChanged { previous: t.proposer, proposer, accepted: false });
        }
        Action::SetGuardian { guardian } => {
            emit!(GuardianChanged { previous: t.guardian, guardian });
            t.guardian = guardian;
        }
        Action::Invoke { program_id, accounts, data } => {
            let rem = ctx.remaining_accounts;

            let extra = usize::from(matches!(pin, CodePin::Program { .. }));
            let n = accounts.len() + 1 + extra;

            let with_record = matches!(pin, CodePin::Buffer { .. }) && rem.len() == n + 1;
            require!(rem.len() == n || with_record, TimelockError::AccountMismatch);
            for (m, info) in accounts.iter().zip(rem.iter()) {
                require_keys_eq!(m.pubkey, *info.key, TimelockError::AccountMismatch);
            }
            require_keys_eq!(*rem[accounts.len()].key, program_id, TimelockError::AccountMismatch);

            match pin {
                CodePin::None => {}
                CodePin::Buffer { buffer, code_hash } => {
                    let info = rem[..accounts.len()]
                        .iter()
                        .find(|a| *a.key == buffer)
                        .ok_or(TimelockError::PinAccountMissing)?;
                    let authority = Pubkey::create_program_address(&[AUTHORITY_SEED, &[t.authority_bump]], &crate::ID)
                        .map_err(|_| TimelockError::BadAction)?;
                    if with_record {
                        let rec_info = &rem[n];
                        let rec = Account::<Verification>::try_from(rec_info)?;
                        let want = Pubkey::create_program_address(
                            &[VERIFIED_SEED, op_key.as_ref(), &[rec.bump]],
                            &crate::ID,
                        )
                        .map_err(|_| TimelockError::AccountMismatch)?;
                        require_keys_eq!(*rec_info.key, want, TimelockError::AccountMismatch);
                        check_verified(&rec, &op_key, &buffer, &code_hash, seq, info.owner, &info.try_borrow_data()?, &authority)?;
                        verified = Some(rec_info);
                    } else {
                        check_buffer(info.owner, &info.try_borrow_data()?, &authority, &code_hash)?;
                    }
                }
                CodePin::Program { program_data, deploy_slot, code_hash } => {
                    let info = &rem[accounts.len() + 1];
                    require_keys_eq!(*info.key, program_data, TimelockError::PinAccountMissing);

                    check_program(info.owner, &info.try_borrow_data()?, deploy_slot, &code_hash)?;
                }
            }
            let ix = Instruction {
                program_id,
                accounts: accounts
                    .iter()
                    .map(|m| AccountMeta { pubkey: m.pubkey, is_signer: m.is_signer, is_writable: m.is_writable })
                    .collect(),
                data,
            };
            let bump = [t.authority_bump];
            invoke_signed(&ix, rem, &[&[AUTHORITY_SEED, &bump]])?;
        }
    }

    if let Some(rec_info) = verified {
        let payer = ctx.accounts.payer.to_account_info();
        let lamports = rec_info.lamports();
        **payer.try_borrow_mut_lamports()? = payer.lamports().checked_add(lamports).ok_or(TimelockError::BadAction)?;
        **rec_info.try_borrow_mut_lamports()? = 0;
        rec_info.assign(&anchor_lang::system_program::ID);
        rec_info.resize(0)?;
    }
    let es = &mut ctx.accounts.exec_seq;
    es.bump = ctx.bumps.exec_seq;
    es.seq = seq.checked_add(1).ok_or(TimelockError::BadAction)?;
    emit!(OperationExecuted { operation: op_key, id: ctx.accounts.operation.id });
    Ok(())
}
