










use anchor_lang::solana_program::{
    account_info::AccountInfo,
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction},
    program::{invoke, invoke_signed},
    program_error::ProgramError,
    pubkey::Pubkey,
    rent::Rent,
    system_instruction, system_program,
};
use anchor_lang::prelude::SolanaSysvar as Sysvar;

pub mod cpi;
pub mod state;

use floor_math::v2::holders::{HolderBook, Payout, Position as HPos};
use floor_math::v2::V2Error;
use state::*;

pub const ID: Pubkey = Pubkey::from_str_const("HVo1eRwj5SHtjkmHa4cVSV5KeL2BenN2d5qM2bqFLooR");
pub const FLOOR_AMM: Pubkey = Pubkey::from_str_const("GUhcaRccPyjdXtXmRWWopvsERfTEweqSS1Sa1FsFLooR");
pub const TOKEN_2022: Pubkey = Pubkey::from_str_const("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");
pub const ATA_PROGRAM: Pubkey = Pubkey::from_str_const("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");


pub const IX_EXECUTE: [u8; 8] = [105, 37, 101, 197, 75, 251, 102, 26];
pub const IX_INIT: [u8; 8] = *b"flr_init";
pub const IX_OPEN: [u8; 8] = *b"open_pos";
pub const IX_CLOSE: [u8; 8] = *b"close_po";
pub const IX_TAKE: [u8; 8] = *b"take_owe";
pub const IX_ADD_REWARD: [u8; 8] = *b"add_rewd";
pub const IX_RESYNC: [u8; 8] = *b"resync__";


pub const METAS_COUNT: usize = 4;
pub const METAS_LEN: usize = 8 + 4 + 4 + METAS_COUNT * 35;

#[repr(u32)]
pub enum HookError {
    NotTransferring = 0,
    WrongMint = 1,
    WrongProgram = 2,
    WrongAccount = 3,
    PositionNotWritable = 4,
    AlreadyOpen = 5,
    NotEmpty = 6,
    MetasExist = 7,
    NotLaunchSigner = 8,
    HookAuthoritySet = 9,

    Math = 10,

    OwnerNotImmutable = 11,

    NotTheOwnersAta = 12,

    OffCurveOwner = 13,
}
impl From<HookError> for ProgramError {
    fn from(e: HookError) -> Self {
        ProgramError::Custom(e as u32)
    }
}

#[cfg(not(feature = "no-entrypoint"))]
anchor_lang::solana_program::entrypoint!(process);

pub fn process(program_id: &Pubkey, accounts: &[AccountInfo], data: &[u8]) -> ProgramResult {
    if program_id != &ID || data.len() < 8 {
        return Err(ProgramError::InvalidInstructionData);
    }
    let (disc, rest) = data.split_at(8);
    match disc {
        d if d == IX_EXECUTE => execute(accounts, rest),
        d if d == IX_INIT => init(accounts),
        d if d == IX_OPEN => open_position(accounts),
        d if d == IX_CLOSE => close_position(accounts),
        d if d == IX_TAKE => take(accounts),
        d if d == IX_ADD_REWARD => add_reward(accounts, rest),
        d if d == IX_RESYNC => resync(accounts),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}


fn check_hook_mint(mint: &AccountInfo) -> Result<Pubkey, ProgramError> {
    if mint.owner != &TOKEN_2022 {
        return Err(HookError::WrongProgram.into());
    }
    match mint_hook(&mint.try_borrow_data()?) {
        Some((auth, p)) if p == ID => Ok(auth),
        _ => Err(HookError::WrongMint.into()),
    }
}


fn read_token(acc: &AccountInfo) -> Result<(Pubkey, Pubkey, u64, bool, bool), ProgramError> {
    if acc.owner != &TOKEN_2022 {
        return Err(HookError::WrongProgram.into());
    }
    let d = acc.try_borrow_data()?;
    let (m, owner, amount) = token_account(&d).ok_or(ProgramError::InvalidAccountData)?;
    Ok((m, owner, amount, is_transferring(&d), is_immutable_owner(&d)))
}


fn check_book(book: &AccountInfo, launch: &Pubkey) -> ProgramResult {
    if book.owner != &ID || book_launch(&book.try_borrow_data()?) != Some(*launch) {
        return Err(HookError::WrongAccount.into());
    }
    Ok(())
}

fn math(_: V2Error) -> ProgramError {
    HookError::Math.into()
}



fn has_position(p: &AccountInfo, launch: &Pubkey, owner: &Pubkey) -> Result<bool, ProgramError> {
    if p.owner != &ID || p.data_is_empty() {
        return Ok(false);
    }
    let d = p.try_borrow_data()?;
    if d.len() < POSITION_SIZE || d[..8] != POSITION_DISC || &d[P_LAUNCH..P_LAUNCH + 32] != launch.as_ref() || &d[P_OWNER..P_OWNER + 32] != owner.as_ref() {
        return Err(HookError::WrongAccount.into());
    }
    if !p.is_writable {
        return Err(HookError::PositionNotWritable.into());
    }
    Ok(true)
}



fn execute(a: &[AccountInfo], rest: &[u8]) -> ProgramResult {
    let [src, mint, dst, _auth, metas, launch, book, pos_src, pos_dst, ..] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    let amount = u64::from_le_bytes(rest.get(..8).ok_or(ProgramError::InvalidInstructionData)?.try_into().unwrap());

    let (src_mint, src_owner, src_bal, src_t, src_i) = read_token(src)?;
    let (dst_mint, dst_owner, dst_bal, dst_t, dst_i) = read_token(dst)?;
    if !src_t || !dst_t {
        return Err(HookError::NotTransferring.into());
    }

    if !src_i || !dst_i {
        return Err(HookError::OwnerNotImmutable.into());
    }
    if &src_mint != mint.key || &dst_mint != mint.key {
        return Err(HookError::WrongMint.into());
    }
    check_hook_mint(mint)?;

    if metas.owner != &ID || metas.try_borrow_data()?.get(17..49) != Some(launch.key.as_ref()) {
        return Err(HookError::WrongAccount.into());
    }
    check_book(book, launch.key)?;
    if amount == 0 || src.key == dst.key {
        return Ok(());
    }

    let s = has_position(pos_src, launch.key, &src_owner)? && is_owner_ata(src.key, &src_owner, mint.key, pos_src)?;
    let d = has_position(pos_dst, launch.key, &dst_owner)? && is_owner_ata(dst.key, &dst_owner, mint.key, pos_dst)?;
    if !s && !d {
        return Ok(());
    }
    if !book.is_writable {
        return Err(HookError::WrongAccount.into());
    }
    let mut bd = book.try_borrow_mut_data()?;
    let mut b = book_load(&bd);
    if s {

        let mut pd = pos_src.try_borrow_mut_data()?;
        let mut p = pos_load(&pd);
        b.sync(&mut p, src_bal.checked_add(amount).ok_or(HookError::Math)?).map_err(math)?;
        b.sub(&mut p, amount).map_err(math)?;
        pos_store(&p, &mut pd);
    }
    if d {
        let mut pd = pos_dst.try_borrow_mut_data()?;
        let mut p = pos_load(&pd);
        b.sync(&mut p, dst_bal.checked_sub(amount).ok_or(HookError::Math)?).map_err(math)?;
        b.add(&mut p, amount).map_err(math)?;
        pos_store(&p, &mut pd);
    }
    book_store(&b, &mut bd);
    Ok(())
}


fn is_owner_ata(tok: &Pubkey, owner: &Pubkey, mint: &Pubkey, pos: &AccountInfo) -> Result<bool, ProgramError> {
    let bump = pos.try_borrow_data()?[P_ATA_BUMP];
    Ok(is_ata(tok, owner, mint, bump))
}

fn is_ata(tok: &Pubkey, owner: &Pubkey, mint: &Pubkey, bump: u8) -> bool {
    Pubkey::create_program_address(&[owner.as_ref(), TOKEN_2022.as_ref(), mint.as_ref(), &[bump]], &ATA_PROGRAM).as_ref() == Ok(tok)
}



fn ata_balance(tok: &AccountInfo, owner: &Pubkey, book: &[u8], ata_bump: u8) -> Result<u64, ProgramError> {
    let mint = book_mint(book).ok_or(ProgramError::InvalidAccountData)?;
    if !is_ata(tok.key, owner, &mint, ata_bump) {
        return Err(HookError::NotTheOwnersAta.into());
    }
    if tok.owner == &system_program::ID && tok.data_is_empty() {
        return Ok(0);
    }
    let (t_mint, t_owner, amount, _, _) = read_token(tok)?;
    if &t_mint != &mint || &t_owner != owner {
        return Err(HookError::WrongAccount.into());
    }
    Ok(amount)
}


fn put_meta(d: &mut [u8], i: usize, disc: u8, config: &[u8], writable: bool) {
    let o = 16 + i * 35;
    d[o] = disc;
    d[o + 1..o + 1 + config.len()].copy_from_slice(config);
    d[o + 33] = 0;
    d[o + 34] = writable as u8;
}



fn init(a: &[AccountInfo]) -> ProgramResult {
    let [metas, mint, launch, book, payer, sys] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    let hb = HolderBook::new();
    if check_hook_mint(mint)? != Pubkey::default() {
        return Err(HookError::HookAuthoritySet.into());
    }
    if launch.key != &launch_address(mint.key).0 || !launch.is_signer {
        return Err(HookError::NotLaunchSigner.into());
    }
    let (m_addr, m_bump) = metas_address(mint.key);
    let (b_addr, b_bump) = book_address(launch.key);
    if metas.key != &m_addr || book.key != &b_addr || sys.key != &system_program::ID || !payer.is_signer {
        return Err(HookError::WrongAccount.into());
    }
    if metas.owner == &ID || book.owner == &ID {
        return Err(HookError::MetasExist.into());
    }
    create_pda(payer, metas, METAS_LEN, &[METAS_SEED, mint.key.as_ref(), &[m_bump]])?;
    {
        let mut d = metas.try_borrow_mut_data()?;

        d[..8].copy_from_slice(&IX_EXECUTE);
        d[8..12].copy_from_slice(&(4 + METAS_COUNT as u32 * 35).to_le_bytes());
        d[12..16].copy_from_slice(&(METAS_COUNT as u32).to_le_bytes());

        put_meta(&mut d, 0, 0, launch.key.as_ref(), false);

        put_meta(&mut d, 1, 0, b_addr.as_ref(), true);

        for (i, acct) in [0u8, 2u8].iter().enumerate() {
            let mut c = [0u8; 14];
            c[..8].copy_from_slice(b"\x01\x06holder");
            c[8..10].copy_from_slice(&[3, 5]);
            c[10..].copy_from_slice(&[4, *acct, 32, 32]);
            put_meta(&mut d, 2 + i, 1, &c, true);
        }
    }
    create_pda(payer, book, BOOK_SIZE, &[BOOK_SEED, launch.key.as_ref(), &[b_bump]])?;
    let mut d = book.try_borrow_mut_data()?;
    d[..8].copy_from_slice(&BOOK_DISC);
    d[B_VERSION] = VERSION;
    d[B_BUMP] = b_bump;
    d[B_LAUNCH..B_LAUNCH + 32].copy_from_slice(launch.key.as_ref());
    d[B_MINT..B_MINT + 32].copy_from_slice(mint.key.as_ref());
    book_store(&hb, &mut d);
    Ok(())
}


fn owner_ata(tok: &AccountInfo, owner: &Pubkey, launch: &Pubkey) -> Result<(Pubkey, u64, u8), ProgramError> {
    let (mint, t_owner, amount, _, _) = read_token(tok)?;
    if &t_owner != owner || &launch_address(&mint).0 != launch {
        return Err(HookError::WrongAccount.into());
    }
    let (ata, bump) = Pubkey::find_program_address(&[owner.as_ref(), TOKEN_2022.as_ref(), mint.as_ref()], &ATA_PROGRAM);
    if tok.key != &ata {
        return Err(HookError::WrongAccount.into());
    }
    Ok((mint, amount, bump))
}



fn open_position(a: &[AccountInfo]) -> ProgramResult {
    let [owner, launch, book, pos, tok, sys] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !owner.is_signer || sys.key != &system_program::ID {
        return Err(HookError::WrongAccount.into());
    }

    if !owner.key.is_on_curve() {
        return Err(HookError::OffCurveOwner.into());
    }
    check_book(book, launch.key)?;
    let (_, balance, ata_bump) = owner_ata(tok, owner.key, launch.key)?;
    let (addr, bump) = position_address(launch.key, owner.key);
    if pos.key != &addr {
        return Err(HookError::WrongAccount.into());
    }
    if pos.owner == &ID {
        return Err(HookError::AlreadyOpen.into());
    }
    create_pda(owner, pos, POSITION_SIZE, &[POSITION_SEED, launch.key.as_ref(), owner.key.as_ref(), &[bump]])?;
    let mut d = pos.try_borrow_mut_data()?;
    d[..8].copy_from_slice(&POSITION_DISC);
    d[P_VERSION] = VERSION;
    d[P_BUMP] = bump;
    d[P_ATA_BUMP] = ata_bump;
    d[P_LAUNCH..P_LAUNCH + 32].copy_from_slice(launch.key.as_ref());
    d[P_OWNER..P_OWNER + 32].copy_from_slice(owner.key.as_ref());
    let mut bd = book.try_borrow_mut_data()?;
    let mut b = book_load(&bd);
    let mut p = HPos::default();
    b.add(&mut p, balance).map_err(math)?;
    pos_store(&p, &mut d);
    book_store(&b, &mut bd);
    Ok(())
}



fn close_position(a: &[AccountInfo]) -> ProgramResult {
    let [owner, launch, book, pos, tok] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !owner.is_signer || !owner.is_writable || pos.owner != &ID {
        return Err(HookError::WrongAccount.into());
    }
    check_book(book, launch.key)?;
    let ata_bump = {
        let d = pos.try_borrow_data()?;
        let p = Position::unpack(&d).ok_or(ProgramError::InvalidAccountData)?;
        if &p.owner != owner.key || &p.launch != launch.key {
            return Err(HookError::WrongAccount.into());
        }
        p.ata_bump
    };
    {

        let mut bd = book.try_borrow_mut_data()?;
        if ata_balance(tok, owner.key, &bd, ata_bump)? != 0 {
            return Err(HookError::NotEmpty.into());
        }
        let mut b = book_load(&bd);
        let mut p = pos_load(&pos.try_borrow_data()?);
        b.sync(&mut p, 0).map_err(math)?;
        if p.owed != 0 {
            return Err(HookError::NotEmpty.into());
        }
        book_store(&b, &mut bd);
    }
    let lamports = pos.lamports();
    **pos.try_borrow_mut_lamports()? = 0;
    **owner.try_borrow_mut_lamports()? = owner.lamports().checked_add(lamports).ok_or(ProgramError::ArithmeticOverflow)?;
    pos.try_borrow_mut_data()?.fill(0);
    pos.resize(0)?;
    pos.assign(&system_program::ID);
    Ok(())
}


fn check_launch_signer(launch: &AccountInfo, book: &AccountInfo) -> ProgramResult {
    if !launch.is_signer {
        return Err(HookError::NotLaunchSigner.into());
    }
    check_book(book, launch.key).map_err(|_| HookError::NotLaunchSigner.into())
}



fn take(a: &[AccountInfo]) -> ProgramResult {
    let [launch, book, pos, tok] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    check_launch_signer(launch, book)?;
    if pos.owner != &ID || !pos.is_writable || !book.is_writable {
        return Err(HookError::WrongAccount.into());
    }
    let mut d = pos.try_borrow_mut_data()?;
    let p0 = Position::unpack(&d).ok_or(ProgramError::InvalidAccountData)?;
    if &p0.launch != launch.key {
        return Err(HookError::NotLaunchSigner.into());
    }
    let mut bd = book.try_borrow_mut_data()?;
    let balance = ata_balance(tok, &p0.owner, &bd, p0.ata_bump)?;
    let mut b = book_load(&bd);
    let mut p = pos_load(&d);
    b.sync(&mut p, balance).map_err(math)?;
    let x = b.take(&mut p);
    pos_store(&p, &mut d);
    book_store(&b, &mut bd);
    anchor_lang::solana_program::program::set_return_data(&x.to_le_bytes());
    Ok(())
}



fn add_reward(a: &[AccountInfo], rest: &[u8]) -> ProgramResult {
    let [launch, book] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    check_launch_signer(launch, book)?;
    if !book.is_writable {
        return Err(HookError::WrongAccount.into());
    }
    let arg = |i: usize| -> Result<u64, ProgramError> {
        Ok(u64::from_le_bytes(rest.get(i..i + 8).ok_or(ProgramError::InvalidInstructionData)?.try_into().unwrap()))
    };
    let (amount, s_circ) = (arg(0)?, arg(8)?);
    let mut bd = book.try_borrow_mut_data()?;
    let mut b = book_load(&bd);
    let r = b.add_reward(amount, s_circ).map_err(math)?;
    book_store(&b, &mut bd);
    anchor_lang::solana_program::program::set_return_data(&[(r == Payout::Carried) as u8]);
    Ok(())
}




fn resync(a: &[AccountInfo]) -> ProgramResult {
    let [book, pos, tok] = a else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if pos.owner != &ID || pos.data_is_empty() {
        return Ok(());
    }
    if !pos.is_writable || !book.is_writable {
        return Err(HookError::WrongAccount.into());
    }
    let mut d = pos.try_borrow_mut_data()?;
    let p0 = Position::unpack(&d).ok_or(ProgramError::InvalidAccountData)?;

    check_book(book, &p0.launch)?;
    let mut bd = book.try_borrow_mut_data()?;
    let balance = ata_balance(tok, &p0.owner, &bd, p0.ata_bump)?;
    let mut p = pos_load(&d);
    if p.amount == balance {
        return Ok(());
    }
    let mut b = book_load(&bd);
    b.sync(&mut p, balance).map_err(math)?;
    pos_store(&p, &mut d);
    book_store(&b, &mut bd);
    Ok(())
}


fn create_pda<'a>(payer: &AccountInfo<'a>, acc: &AccountInfo<'a>, len: usize, seeds: &[&[u8]]) -> ProgramResult {
    let need = Rent::get()?.minimum_balance(len);
    let have = acc.lamports();
    if have < need {
        invoke(&system_instruction::transfer(payer.key, acc.key, need - have), &[payer.clone(), acc.clone()])?;
    }
    invoke_signed(&system_instruction::allocate(acc.key, len as u64), std::slice::from_ref(acc), &[seeds])?;
    invoke_signed(&system_instruction::assign(acc.key, &ID), std::slice::from_ref(acc), &[seeds])
}


pub mod ix {
    use super::*;


    pub fn init(payer: &Pubkey, mint: &Pubkey) -> Instruction {
        let launch = launch_address(mint).0;
        let data = IX_INIT.to_vec();
        Instruction::new_with_bytes(
            ID,
            &data,
            vec![
                AccountMeta::new(metas_address(mint).0, false),
                AccountMeta::new_readonly(*mint, false),
                AccountMeta::new_readonly(launch, true),
                AccountMeta::new(book_address(&launch).0, false),
                AccountMeta::new(*payer, true),
                AccountMeta::new_readonly(system_program::ID, false),
            ],
        )
    }

    fn ata(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[owner.as_ref(), TOKEN_2022.as_ref(), mint.as_ref()], &ATA_PROGRAM).0
    }

    pub fn open_position(owner: &Pubkey, mint: &Pubkey) -> Instruction {
        let launch = launch_address(mint).0;
        Instruction::new_with_bytes(
            ID,
            &IX_OPEN,
            vec![
                AccountMeta::new(*owner, true),
                AccountMeta::new_readonly(launch, false),
                AccountMeta::new(book_address(&launch).0, false),
                AccountMeta::new(position_address(&launch, owner).0, false),
                AccountMeta::new_readonly(ata(owner, mint), false),
                AccountMeta::new_readonly(system_program::ID, false),
            ],
        )
    }


    pub fn take(launch: &Pubkey, owner: &Pubkey, mint: &Pubkey) -> Instruction {
        Instruction::new_with_bytes(
            ID,
            &IX_TAKE,
            vec![
                AccountMeta::new_readonly(*launch, true),
                AccountMeta::new(book_address(launch).0, false),
                AccountMeta::new(position_address(launch, owner).0, false),
                AccountMeta::new_readonly(ata(owner, mint), false),
            ],
        )
    }


    pub fn resync(owner: &Pubkey, mint: &Pubkey) -> Instruction {
        let launch = launch_address(mint).0;
        Instruction::new_with_bytes(
            ID,
            &IX_RESYNC,
            vec![
                AccountMeta::new(book_address(&launch).0, false),
                AccountMeta::new(position_address(&launch, owner).0, false),
                AccountMeta::new_readonly(ata(owner, mint), false),
            ],
        )
    }


    pub fn add_reward(launch: &Pubkey, amount: u64, s_circ: u64) -> Instruction {
        let mut data = IX_ADD_REWARD.to_vec();
        data.extend_from_slice(&amount.to_le_bytes());
        data.extend_from_slice(&s_circ.to_le_bytes());
        Instruction::new_with_bytes(
            ID,
            &data,
            vec![AccountMeta::new_readonly(*launch, true), AccountMeta::new(book_address(launch).0, false)],
        )
    }

    pub fn close_position(owner: &Pubkey, mint: &Pubkey) -> Instruction {
        let launch = launch_address(mint).0;
        Instruction::new_with_bytes(
            ID,
            &IX_CLOSE,
            vec![
                AccountMeta::new(*owner, true),
                AccountMeta::new_readonly(launch, false),
                AccountMeta::new(book_address(&launch).0, false),
                AccountMeta::new(position_address(&launch, owner).0, false),
                AccountMeta::new_readonly(ata(owner, mint), false),
            ],
        )
    }
}
