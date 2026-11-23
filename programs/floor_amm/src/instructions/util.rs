

use anchor_lang::prelude::*;
use anchor_spl::associated_token::get_associated_token_address_with_program_id;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::invoke_signed;

use crate::errors::FloorError;






#[allow(clippy::too_many_arguments)]
pub fn transfer<'info>(
    token_program: &AccountInfo<'info>,
    from: &AccountInfo<'info>,
    mint: &AccountInfo<'info>,
    to: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    amount: u64,
    decimals: u8,
    seeds: Option<&[&[&[u8]]]>,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let ix = transfer_ix(token_program.key, from.key, mint.key, to.key, authority.key, amount, decimals)?;
    invoke_signed(&ix, &[from.clone(), mint.clone(), to.clone(), authority.clone()], seeds.unwrap_or(&[]))?;
    Ok(())
}


pub fn transfer_ix(token_program: &Pubkey, from: &Pubkey, mint: &Pubkey, to: &Pubkey, authority: &Pubkey, amount: u64, decimals: u8) -> Result<Instruction> {
    if *token_program != anchor_spl::token::ID && *token_program != anchor_spl::token_2022::ID {
        return Err(ProgramError::IncorrectProgramId.into());
    }
    let mut data = Vec::with_capacity(10);
    data.push(12);
    data.extend_from_slice(&amount.to_le_bytes());
    data.push(decimals);
    Ok(Instruction { program_id: *token_program, accounts: vec![AccountMeta::new(*from, false), AccountMeta::new_readonly(*mint, false), AccountMeta::new(*to, false), AccountMeta::new_readonly(*authority, true)], data })
}

pub fn ata(owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Pubkey {
    get_associated_token_address_with_program_id(owner, mint, token_program)
}

pub fn require_ata(account: &Pubkey, owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Result<()> {
    require_keys_eq!(*account, ata(owner, mint, token_program), FloorError::BadAccount);
    Ok(())
}


pub fn token_amount(ai: &AccountInfo) -> Result<u64> {
    let d = ai.try_borrow_data()?;
    require!(d.len() >= 72, FloorError::BadAccount);
    Ok(u64::from_le_bytes(d[64..72].try_into().unwrap()))
}


pub fn mint_supply(ai: &AccountInfo) -> Result<u64> {
    let d = ai.try_borrow_data()?;
    require!(d.len() >= 82, FloorError::BadAccount);
    Ok(u64::from_le_bytes(d[36..44].try_into().unwrap()))
}


pub const EXT_TRANSFER_FEE: u16 = 1;
pub const EXT_DEFAULT_ACCOUNT_STATE: u16 = 6;
pub const EXT_NON_TRANSFERABLE: u16 = 9;
pub const EXT_PERMANENT_DELEGATE: u16 = 12;
pub const EXT_TRANSFER_HOOK: u16 = 14;
pub const EXT_PAUSABLE: u16 = 26;


pub const HARMLESS_EXTENSIONS: [u16; 13] = [3, 4, 10, 16, 18, 19, 20, 21, 22, 23, 24, 25, 7];



pub fn mint_tlv(data: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = vec![];
    if data.len() <= 166 {
        return out;
    }
    let mut o = 166;
    while o + 4 <= data.len() {
        let t = u16::from_le_bytes([data[o], data[o + 1]]);
        let l = u16::from_le_bytes([data[o + 2], data[o + 3]]) as usize;
        if t == 0 || o + 4 + l > data.len() {
            break;
        }
        out.push((t, &data[o + 4..o + 4 + l]));
        o += 4 + l;
    }
    out
}




pub fn transfer_fee(data: &[u8], epoch: u64, amount: u64) -> u64 {
    let Some((_, v)) = mint_tlv(data).into_iter().find(|(t, _)| *t == 1) else { return 0 };
    let fee = |o: usize| -> Option<(u64, u64, u16)> {
        let r = v.get(o..o + 18)?;
        Some((u64::from_le_bytes(r[..8].try_into().ok()?), u64::from_le_bytes(r[8..16].try_into().ok()?), u16::from_le_bytes([r[16], r[17]])))
    };
    let (Some(old), Some(new)) = (fee(72), fee(90)) else { return 0 };
    let (_, max, bps) = if epoch >= new.0 { new } else { old };
    if bps == 0 {
        return 0;
    }
    u64::try_from((amount as u128 * bps as u128).div_ceil(10_000)).unwrap_or(u64::MAX).min(max)
}


pub fn mint_extensions(data: &[u8]) -> Vec<u16> {
    mint_tlv(data).into_iter().map(|(t, _)| t).collect()
}










pub fn judge_quote(data: &[u8], admitted: u32) -> core::result::Result<(), u16> {
    let ok_by_governance = |t: u16| t < 32 && admitted & (1u32 << t) != 0;
    for (t, v) in mint_tlv(data) {
        let fine = match t {
            EXT_NON_TRANSFERABLE => false,
            EXT_TRANSFER_FEE => v.len() >= 108 && v[88..90] == [0, 0] && v[106..108] == [0, 0],
            EXT_TRANSFER_HOOK => v.len() >= 64 && v[32..64].iter().all(|&b| b == 0),
            t if HARMLESS_EXTENSIONS.contains(&t) => true,
            _ => false,
        };
        if !fine && (t == EXT_NON_TRANSFERABLE || !ok_by_governance(t)) {
            return Err(t);
        }
    }
    Ok(())
}


pub const INSTRUCTIONS_SYSVAR_ID: Pubkey = pubkey!("Sysvar1nstructions1111111111111111111111111");

pub fn fixed<const N: usize>(s: &str) -> [u8; N] {
    let mut b = [0u8; N];
    let n = s.len().min(N);
    b[..n].copy_from_slice(&s.as_bytes()[..n]);
    b
}


pub(crate) fn above_keep(balance: u64, keep: u64) -> Result<u64> {
    let amount = balance.saturating_sub(keep);
    require!(amount > 0, FloorError::NothingToDo);
    Ok(amount)
}




pub(crate) fn trim_slices(mut slices: [u64; 3], received: u64) -> [u64; 3] {
    let mut over = slices.iter().sum::<u64>().saturating_sub(received);
    for i in (0..3).rev() {
        let cut = over.min(slices[i]);
        slices[i] -= cut;
        over -= cut;
    }
    slices
}

#[cfg(test)]
mod from_balance_tests {
    use super::{above_keep, trim_slices};
    use crate::errors::FloorError;



    #[test]
    fn a_from_balance_trade_takes_exactly_the_balance_over_keep() {
        assert_eq!(above_keep(1_234_567, 34_567).unwrap(), 1_200_000);
        assert_eq!(above_keep(1, 0).unwrap(), 1);
        assert_eq!(above_keep(u64::MAX, 0).unwrap(), u64::MAX);
        assert_eq!(above_keep(u64::MAX, u64::MAX - 1).unwrap(), 1);
        for (b, k) in [(0, 0), (5, 5), (5, 6), (0, u64::MAX), (7, u64::MAX)] {
            assert_eq!(above_keep(b, k).unwrap_err(), FloorError::NothingToDo.into(), "balance {b} keep {k}");
        }
    }

    #[test]
    fn rev2_04_the_referrers_are_booked_what_the_escrow_received() {
        assert_eq!(trim_slices([300, 50, 20], 370), [300, 50, 20], "no fee: unchanged");
        assert_eq!(trim_slices([300, 50, 20], 360), [300, 50, 10], "the deepest tier first");
        assert_eq!(trim_slices([300, 50, 20], 290), [290, 0, 0]);
        assert_eq!(trim_slices([300, 50, 20], 0), [0, 0, 0]);
        assert_eq!(trim_slices([300, 50, 20], 999), [300, 50, 20], "never more than booked");
        for r in 0..400u64 {
            assert_eq!(trim_slices([300, 50, 20], r).iter().sum::<u64>(), r.min(370), "booked == received");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_ix_is_spl_token_2022s() {
        let k = |b: u8| Pubkey::new_from_array([b; 32]);
        for p in [anchor_spl::token::ID, anchor_spl::token_2022::ID] {
            for (amount, decimals) in [(1u64, 0u8), (u64::MAX, 6), (123_456_789, 9)] {
                let spl = anchor_spl::token_2022::spl_token_2022::instruction::transfer_checked(&p, &k(1), &k(2), &k(3), &k(4), &[], amount, decimals).unwrap();
                assert_eq!(transfer_ix(&p, &k(1), &k(2), &k(3), &k(4), amount, decimals).unwrap(), spl);
            }
        }
        assert!(anchor_spl::token_2022::spl_token_2022::instruction::transfer_checked(&k(9), &k(1), &k(2), &k(3), &k(4), &[], 1, 6).is_err());
        assert!(transfer_ix(&k(9), &k(1), &k(2), &k(3), &k(4), 1, 6).is_err(), "another program refused, as spl-token-2022 does");
    }

    #[test]
    fn the_transfer_fee_is_the_one_in_force() {
        let mut v = vec![0u8; 108];
        v[90..98].copy_from_slice(&10u64.to_le_bytes());
        v[98..106].copy_from_slice(&700u64.to_le_bytes());
        v[106..108].copy_from_slice(&50u16.to_le_bytes());
        let mut d = vec![0u8; 166];
        d[165] = 1;
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&108u16.to_le_bytes());
        d.extend_from_slice(&v);
        assert_eq!(transfer_fee(&d, 9, 1_000_000), 0, "the older fee before the newer one's epoch");
        assert_eq!(transfer_fee(&d, 10, 1_000), 5);
        assert_eq!(transfer_fee(&d, 10, 1_001), 6, "rounded up");
        assert_eq!(transfer_fee(&d, 11, 1_000_000), 700, "capped at its maximum");
        assert_eq!(transfer_fee(&[0u8; 82], 11, 1_000_000), 0, "SPL Token");
    }

    #[test]
    fn extensions_are_read_from_the_tlv() {
        assert!(mint_extensions(&[0u8; 82]).is_empty());
        let mut d = vec![0u8; 166];
        d[165] = 1;
        d.extend_from_slice(&18u16.to_le_bytes());
        d.extend_from_slice(&64u16.to_le_bytes());
        d.extend_from_slice(&[0u8; 64]);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&108u16.to_le_bytes());
        d.extend_from_slice(&[0u8; 108]);
        assert_eq!(mint_extensions(&d), vec![18, 1]);
    }

    fn mint_with(exts: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut d = vec![0u8; 166];
        d[165] = 1;
        for (t, v) in exts {
            d.extend_from_slice(&t.to_le_bytes());
            d.extend_from_slice(&(v.len() as u16).to_le_bytes());
            d.extend_from_slice(v);
        }
        d
    }

    #[test]
    fn fr3_a_quote_is_judged_by_its_extensions_state() {
        let fee = |older: u16, newer: u16| {
            let mut v = vec![0u8; 108];
            v[88..90].copy_from_slice(&older.to_le_bytes());
            v[106..108].copy_from_slice(&newer.to_le_bytes());
            (EXT_TRANSFER_FEE, v)
        };
        let hook = |program: u8| {
            let mut v = vec![0u8; 64];
            v[32..64].fill(program);
            (EXT_TRANSFER_HOOK, v)
        };

        assert_eq!(judge_quote(&mint_with(&[fee(0, 0), hook(0), (18, vec![0; 64]), (19, vec![0; 90])]), 0), Ok(()));
        assert_eq!(judge_quote(&mint_with(&[fee(0, 5)]), 0), Err(1), "a non-zero fee");
        assert_eq!(judge_quote(&mint_with(&[hook(7)]), 0), Err(14), "a live hook");
        assert_eq!(judge_quote(&mint_with(&[(EXT_PERMANENT_DELEGATE, vec![0; 32])]), 0), Err(12));
        assert_eq!(judge_quote(&mint_with(&[(EXT_PERMANENT_DELEGATE, vec![0; 32])]), 1 << 12), Ok(()), "admitted by governance");
        assert_eq!(judge_quote(&mint_with(&[(EXT_PAUSABLE, vec![0; 33])]), 0), Err(26));
        assert_eq!(judge_quote(&mint_with(&[(EXT_NON_TRANSFERABLE, vec![])]), u32::MAX), Err(9), "never");
        assert_eq!(judge_quote(&[0u8; 82], 0), Ok(()), "SPL Token / no extensions");
    }
}
