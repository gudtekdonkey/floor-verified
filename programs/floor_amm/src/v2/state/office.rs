








use anchor_lang::prelude::*;
use floor_math::v2::office::{OFFICE_MEMBERS_CEIL, OFFICE_MEMBERS_MAX, OFFICE_POSITIONS_MAX};

pub const OFFICE_SEED: &[u8] = b"office";

pub const OFFICE_OPEN_SLOTS: usize = OFFICE_MEMBERS_MAX as usize;

pub const OFFICE_MAX_SLOTS: usize = OFFICE_MEMBERS_CEIL as usize;

pub const OFFICE_POSITION_SLOTS: usize = OFFICE_POSITIONS_MAX;

#[zero_copy]
#[derive(Debug, Default)]
pub struct OfficeMember {
    pub wallet: Pubkey,

    pub units: u128,

    pub share_bps: u16,

    pub pad_end: [u8; 14],
}
pub const OFFICE_MEMBER_SIZE: usize = 64;
const _: () = assert!(core::mem::size_of::<OfficeMember>() == OFFICE_MEMBER_SIZE);
const _: () = assert!(core::mem::offset_of!(OfficeMember, wallet) == 0);
const _: () = assert!(core::mem::offset_of!(OfficeMember, units) == 32);
const _: () = assert!(core::mem::offset_of!(OfficeMember, share_bps) == 48);
const _: () = assert!(core::mem::offset_of!(OfficeMember, pad_end) == 50);

#[zero_copy]
#[derive(Debug, Default)]
pub struct OfficePosition {

    pub base_mint: Pubkey,

    pub buyer: Pubkey,

    pub tokens: u64,

    pub pad_cost: [u8; 8],

    pub cost: u128,
}
pub const OFFICE_POSITION_SIZE: usize = 96;
const _: () = assert!(core::mem::size_of::<OfficePosition>() == OFFICE_POSITION_SIZE);
const _: () = assert!(core::mem::offset_of!(OfficePosition, base_mint) == 0);
const _: () = assert!(core::mem::offset_of!(OfficePosition, buyer) == 32);
const _: () = assert!(core::mem::offset_of!(OfficePosition, tokens) == 64);
const _: () = assert!(core::mem::offset_of!(OfficePosition, pad_cost) == 72);
const _: () = assert!(core::mem::offset_of!(OfficePosition, cost) == 80);




#[account(zero_copy)]
#[derive(Debug)]
pub struct Office {
    pub office_id: [u8; 32],
    pub controller: Pubkey,

    pub pending_controller: Pubkey,

    pub quote_mint: Pubkey,

    pub cash: u128,
    pub units_total: u128,
    pub share_sum: u16,
    pub n_members: u16,

    pub cap: u16,
    pub n_positions: u8,

    pub mergeable: u8,

    pub merged: u8,
    pub bump: u8,


    pub merge_role: u8,


    pub merge_into: u8,

    pub merge_left: u16,

    pub pad_left: [u8; 2],

    pub merge_with: [u8; 32],

    pub merge_controller: Pubkey,

    pub merged_from: [u8; 32],

    pub merging: [u8; 32],

    pub merge_units_from: u128,
    pub merge_value_from: u128,
    pub merge_units_to: u128,
    pub merge_value_to: u128,

    pub merge_units_moved: u128,
    pub positions: [OfficePosition; OFFICE_POSITION_SLOTS],
}

pub const MERGE_KEPT: u8 = 1;

pub const MERGE_AWAY: u8 = 2;

pub const MERGE_KEPT_ALONE: u8 = 3;

pub const MERGE_KEPT_NEW: u8 = 4;
pub const OFFICE_HEAD: usize = 384 + OFFICE_POSITION_SIZE * OFFICE_POSITION_SLOTS;
const _: () = assert!(OFFICE_HEAD == 960);
const _: () = assert!(core::mem::size_of::<Office>() == OFFICE_HEAD);
const _: () = assert!(core::mem::offset_of!(Office, office_id) == 0);
const _: () = assert!(core::mem::offset_of!(Office, controller) == 32);
const _: () = assert!(core::mem::offset_of!(Office, pending_controller) == 64);
const _: () = assert!(core::mem::offset_of!(Office, quote_mint) == 96);
const _: () = assert!(core::mem::offset_of!(Office, cash) == 128);
const _: () = assert!(core::mem::offset_of!(Office, units_total) == 144);
const _: () = assert!(core::mem::offset_of!(Office, share_sum) == 160);
const _: () = assert!(core::mem::offset_of!(Office, n_members) == 162);
const _: () = assert!(core::mem::offset_of!(Office, cap) == 164);
const _: () = assert!(core::mem::offset_of!(Office, n_positions) == 166);
const _: () = assert!(core::mem::offset_of!(Office, mergeable) == 167);
const _: () = assert!(core::mem::offset_of!(Office, merged) == 168);
const _: () = assert!(core::mem::offset_of!(Office, bump) == 169);
const _: () = assert!(core::mem::offset_of!(Office, merge_role) == 170);
const _: () = assert!(core::mem::offset_of!(Office, merge_into) == 171);
const _: () = assert!(core::mem::offset_of!(Office, merge_left) == 172);
const _: () = assert!(core::mem::offset_of!(Office, pad_left) == 174);
const _: () = assert!(core::mem::offset_of!(Office, merge_with) == 176);
const _: () = assert!(core::mem::offset_of!(Office, merge_controller) == 208);
const _: () = assert!(core::mem::offset_of!(Office, merged_from) == 240);
const _: () = assert!(core::mem::offset_of!(Office, merging) == 272);
const _: () = assert!(core::mem::offset_of!(Office, merge_units_from) == 304);
const _: () = assert!(core::mem::offset_of!(Office, merge_value_from) == 320);
const _: () = assert!(core::mem::offset_of!(Office, merge_units_to) == 336);
const _: () = assert!(core::mem::offset_of!(Office, merge_value_to) == 352);
const _: () = assert!(core::mem::offset_of!(Office, merge_units_moved) == 368);
const _: () = assert!(core::mem::offset_of!(Office, positions) == 384);


pub const fn office_space(slots: usize) -> usize {
    8 + OFFICE_HEAD + OFFICE_MEMBER_SIZE * slots
}
const _: () = assert!(office_space(OFFICE_OPEN_SLOTS) == 4_168);
const _: () = assert!(office_space(OFFICE_MAX_SLOTS) == 640_968);
const _: () = assert!(office_space(6_400) == 410_568);
const _: () = assert!(office_space(OFFICE_MAX_SLOTS) <= 10 * 1024 * 1024);

impl Office {

    pub fn position_at(&self, base_mint: &Pubkey, buyer: &Pubkey) -> Option<usize> {
        self.positions[..self.n_positions as usize].iter().position(|p| p.base_mint == *base_mint && p.buyer == *buyer)
    }

    pub fn open_cost(&self, buyer: &Pubkey) -> Option<u128> {
        self.positions[..self.n_positions as usize].iter().filter(|p| p.buyer == *buyer).try_fold(0u128, |a, p| a.checked_add(p.cost))
    }

    pub fn remove_position(&mut self, i: usize) {
        let n = self.n_positions as usize;
        for j in i..n - 1 {
            self.positions[j] = self.positions[j + 1];
        }
        self.positions[n - 1] = OfficePosition::default();
        self.n_positions -= 1;
    }

    pub fn is_merging(&self) -> bool {
        self.merging != [0u8; 32]
    }
}



pub struct OfficeMut<'a> {
    pub head: std::cell::RefMut<'a, Office>,
    pub members: std::cell::RefMut<'a, [OfficeMember]>,
}

impl core::ops::Deref for OfficeMut<'_> {
    type Target = Office;
    fn deref(&self) -> &Office {
        &self.head
    }
}
impl core::ops::DerefMut for OfficeMut<'_> {
    fn deref_mut(&mut self) -> &mut Office {
        &mut self.head
    }
}

impl OfficeMut<'_> {

    pub fn member_at(&self, w: &Pubkey) -> Option<usize> {
        self.members[..self.head.n_members as usize].iter().position(|m| m.wallet == *w)
    }

    pub fn remove_member(&mut self, i: usize) {
        let n = self.head.n_members as usize;
        self.members[i] = self.members[n - 1];
        self.members[n - 1] = OfficeMember::default();
        self.head.n_members -= 1;
    }
}
