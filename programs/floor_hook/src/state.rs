


use anchor_lang::solana_program::pubkey::Pubkey;
use floor_math::v2::holders::{HolderBook, Position as HPos};

pub const POSITION_SEED: &[u8] = b"holder";
pub const BOOK_SEED: &[u8] = b"holder_book";
pub const METAS_SEED: &[u8] = b"extra-account-metas";

pub const LAUNCH_SEED: &[u8] = b"launch";


pub const POSITION_DISC: [u8; 8] = [48, 115, 169, 131, 27, 29, 223, 126];

pub const BOOK_DISC: [u8; 8] = [29, 93, 208, 114, 74, 238, 6, 246];

pub const POSITION_SIZE: usize = 8 + 112;

pub const BOOK_SIZE: usize = 8 + 128;

pub const VERSION: u8 = 2;



pub const P_VERSION: usize = 8;
pub const P_BUMP: usize = 9;


pub const P_ATA_BUMP: usize = 10;
pub const P_LAUNCH: usize = 16;
pub const P_OWNER: usize = 48;
pub const P_AMOUNT: usize = 80;
pub const P_INDEX_SNAP: usize = 88;
pub const P_OWED: usize = 104;
const _: () = assert!(P_OWED + 8 + 8 == POSITION_SIZE && (P_INDEX_SNAP - 8) % 16 == 0);



pub const B_VERSION: usize = 8;
pub const B_BUMP: usize = 9;
pub const B_LAUNCH: usize = 16;


pub const B_MINT: usize = 48;

pub const B_W: usize = 80;
pub const B_INDEX: usize = 88;
pub const B_CARRY: usize = 104;
pub const B_BOOKED: usize = 112;
pub const B_PAID: usize = 120;
const _: () = assert!(B_PAID + 8 + 8 == BOOK_SIZE && (B_INDEX - 8) % 16 == 0);


const EXT_TRANSFER_HOOK: u16 = 14;
const EXT_TRANSFER_HOOK_ACCOUNT: u16 = 15;
const EXT_IMMUTABLE_OWNER: u16 = 7;
const BASE_ACCOUNT: usize = 165;

pub fn launch_address(mint: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[LAUNCH_SEED, mint.as_ref()], &crate::FLOOR_AMM)
}

pub fn book_address(launch: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[BOOK_SEED, launch.as_ref()], &crate::ID)
}

pub fn position_address(launch: &Pubkey, owner: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[POSITION_SEED, launch.as_ref(), owner.as_ref()], &crate::ID)
}

pub fn metas_address(mint: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[METAS_SEED, mint.as_ref()], &crate::ID)
}

fn key_at(d: &[u8], o: usize) -> Option<Pubkey> {
    Some(Pubkey::new_from_array(d.get(o..o + 32)?.try_into().ok()?))
}
fn u64_at(d: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(o..o + 8)?.try_into().ok()?))
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub bump: u8,

    pub ata_bump: u8,
    pub launch: Pubkey,
    pub owner: Pubkey,
    pub amount: u64,
    pub owed: u64,
    pub index_snap: u128,
}

impl Position {
    pub fn unpack(d: &[u8]) -> Option<Self> {
        if d.len() < POSITION_SIZE || d[..8] != POSITION_DISC {
            return None;
        }
        Some(Self {
            bump: d[P_BUMP],
            ata_bump: d[P_ATA_BUMP],
            launch: key_at(d, P_LAUNCH)?,
            owner: key_at(d, P_OWNER)?,
            amount: u64_at(d, P_AMOUNT)?,
            owed: u64_at(d, P_OWED)?,
            index_snap: u128::from_le_bytes(d[P_INDEX_SNAP..P_INDEX_SNAP + 16].try_into().ok()?),
        })
    }
}

fn u128_at(d: &[u8], o: usize) -> u128 {
    u128::from_le_bytes(d[o..o + 16].try_into().unwrap())
}
fn put64(d: &mut [u8], o: usize, v: u64) {
    d[o..o + 8].copy_from_slice(&v.to_le_bytes());
}


pub fn book_load(d: &[u8]) -> HolderBook {
    HolderBook {
        index: u128_at(d, B_INDEX),
        w: u64_at(d, B_W).unwrap(),
        carry: u64_at(d, B_CARRY).unwrap(),
        booked_total: u64_at(d, B_BOOKED).unwrap(),
        paid_total: u64_at(d, B_PAID).unwrap(),
    }
}


pub fn book_store(b: &HolderBook, d: &mut [u8]) {
    d[B_INDEX..B_INDEX + 16].copy_from_slice(&b.index.to_le_bytes());
    put64(d, B_W, b.w);
    put64(d, B_CARRY, b.carry);
    put64(d, B_BOOKED, b.booked_total);
    put64(d, B_PAID, b.paid_total);
}


pub fn pos_load(d: &[u8]) -> HPos {
    HPos { amount: u64_at(d, P_AMOUNT).unwrap(), owed: u64_at(d, P_OWED).unwrap(), index_snap: u128_at(d, P_INDEX_SNAP), opted_out: false }
}


pub fn pos_store(p: &HPos, d: &mut [u8]) {
    put64(d, P_AMOUNT, p.amount);
    put64(d, P_OWED, p.owed);
    d[P_INDEX_SNAP..P_INDEX_SNAP + 16].copy_from_slice(&p.index_snap.to_le_bytes());
}


pub fn book_launch(d: &[u8]) -> Option<Pubkey> {
    if d.len() < BOOK_SIZE || d[..8] != BOOK_DISC {
        return None;
    }
    key_at(d, B_LAUNCH)
}


pub fn book_mint(d: &[u8]) -> Option<Pubkey> {
    key_at(d, B_MINT)
}


pub fn token_account(d: &[u8]) -> Option<(Pubkey, Pubkey, u64)> {
    if d.len() < BASE_ACCOUNT {
        return None;
    }
    Some((key_at(d, 0)?, key_at(d, 32)?, u64_at(d, 64)?))
}


fn tlv(d: &[u8], ty: u16) -> Option<&[u8]> {
    let mut i = BASE_ACCOUNT + 1;
    while i + 4 <= d.len() {
        let t = u16::from_le_bytes([d[i], d[i + 1]]);
        let l = u16::from_le_bytes([d[i + 2], d[i + 3]]) as usize;
        let v = d.get(i + 4..i + 4 + l)?;
        if t == ty {
            return Some(v);
        }
        i += 4 + l;
    }
    None
}


pub fn is_transferring(d: &[u8]) -> bool {
    matches!(tlv(d, EXT_TRANSFER_HOOK_ACCOUNT), Some(v) if v.first() == Some(&1))
}



pub fn is_immutable_owner(d: &[u8]) -> bool {
    tlv(d, EXT_IMMUTABLE_OWNER).is_some()
}


pub fn mint_hook(d: &[u8]) -> Option<(Pubkey, Pubkey)> {
    let v = tlv(d, EXT_TRANSFER_HOOK)?;
    Some((key_at(v, 0)?, key_at(v, 32)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_follow_the_interface_body() {

        assert_eq!((P_ATA_BUMP, P_LAUNCH, P_OWNER, P_AMOUNT, P_INDEX_SNAP, P_OWED), (8 + 2, 8 + 8, 8 + 40, 8 + 72, 8 + 80, 8 + 96));
        assert_eq!((B_LAUNCH, B_MINT, B_W, B_INDEX, B_CARRY, B_BOOKED, B_PAID), (8 + 8, 8 + 40, 8 + 72, 8 + 80, 8 + 96, 8 + 104, 8 + 112));
        assert_eq!((POSITION_SIZE, BOOK_SIZE), (8 + 112, 8 + 128));
    }

    #[test]
    fn book_and_position_round_trip() {
        let mut b = HolderBook::new();
        let (mut p, mut q) = (HPos::default(), HPos::default());
        b.add(&mut p, 1_000).unwrap();
        b.add(&mut q, 7).unwrap();
        b.add_reward(500, u64::MAX).unwrap();
        b.settle(&mut p);
        let mut d = vec![0u8; BOOK_SIZE];
        book_store(&b, &mut d);
        assert_eq!(book_load(&d), b);

        assert!(d[..B_W].iter().chain(&d[B_PAID + 8..]).all(|&x| x == 0));
        let mut e = vec![0u8; POSITION_SIZE];
        pos_store(&p, &mut e);
        assert_eq!(pos_load(&e), p);
        assert!(e[..P_AMOUNT].iter().chain(&e[P_OWED + 8..]).all(|&x| x == 0));
    }
}
