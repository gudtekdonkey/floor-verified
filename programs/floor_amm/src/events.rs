

use anchor_lang::prelude::*;

#[event]
pub struct LaunchCreated {
    pub launch: Pubkey,
    pub mint: Pubkey,
    pub quote_mint: Pubkey,
    pub creator: Pubkey,
    pub id: u64,
    pub preset_id: u8,
    pub preset_version: u32,
    pub preset_hash: [u8; 32],
    pub p0_x64: u128,
    pub raise: u64,
    pub window_tokens: u64,
    pub creator_buy_tokens: u64,
    pub create_fee: u64,
    pub name: [u8; 32],
    pub symbol: [u8; 10],
    pub slot: u64,
    pub ts: i64,


    pub listed: bool,
    pub quote_usd_cents_x64: u128,
    pub native_create_fee: u64,
}



#[event]
pub struct Graduated {
    pub launch: Pubkey,

    pub window_price_x64: u128,

    pub window_raised: u64,
    pub window_tokens: u64,
    pub slot: u64,
    pub ts: i64,

    pub price_x64: u128,
}




#[event]
pub struct PotsSwept {
    pub launch: Pubkey,
    pub amount: u64,
    pub reason: u8,
}

#[event]
pub struct Claimed {
    pub wallet: Pubkey,
    pub sender: Pubkey,

    pub launch: Pubkey,
    pub quote_mint: Pubkey,
    pub types: u8,
    pub creator: u64,
    pub creator_ref: u64,
    pub team_slot: u64,
    pub trader_ref: u64,
    pub extra: u64,

    pub amount: u64,

    pub team_buy: u64,


    pub share_bought: u64,

    pub types_hi: u8,
}



#[event]
pub struct TeamShareBought {
    pub launch: Pubkey,
    pub member: Pubkey,

    pub place: u8,

    pub spent: u64,
    pub refund: u64,

    pub tokens: u64,

    pub share_left: u64,
    pub bought_owed: u64,

    pub day: u64,
    pub first_today: bool,
    pub ts: i64,
}

#[event]
pub struct PlatformWithdrawn {
    pub launch: Pubkey,
    pub quote_mint: Pubkey,
    pub destination: Pubkey,
    pub amount: u64,
    pub owed_after: u64,
}

#[event]
pub struct PresetWritten {
    pub id: u8,
    pub row_version: u32,
    pub enabled: bool,
    pub deleted: bool,
}

#[event]
pub struct QuoteWritten {
    pub mint: Pubkey,
    pub enabled: bool,
    pub create_fee: u64,
    pub usd_cents_x64: u128,
    pub admitted_caps: u32,
}

#[event]
pub struct ConfigWritten {
    pub authority: Pubkey,
    pub pending_authority: Pubkey,
    pub timelock: Pubkey,
    pub referral_authority: Pubkey,
    pub create_paused: bool,
    pub holder_dest: Pubkey,
    pub native_create_fee: u64,

    pub treasury: Pubkey,

    pub price_updater: Pubkey,
}

#[event]
pub struct TeamSlotOpened {
    pub launch: Pubkey,
    pub rate_bps: u16,
    pub price: u64,
}

#[event]
pub struct TeamSlotMember {
    pub launch: Pubkey,
    pub index: u8,
    pub key: [u8; 32],
    pub kind: u8,
    pub state: u8,
    pub paid: u64,
    pub requested: u64,
    pub bought: u64,
    pub bought_ppm: u32,
}

#[event]
pub struct TraderRefOpened {
    pub trader: Pubkey,
    pub quote_mint: Pubkey,
    pub tiers: [Pubkey; 3],
}



#[event]
pub struct TraderLinkOpened {
    pub trader: Pubkey,
    pub tiers: [Pubkey; 3],
}

#[event]
pub struct CreatorBuyUnlocked {
    pub launch: Pubkey,
    pub creator: Pubkey,

    pub tokens: u64,


    pub members: [u64; crate::constants::MAX_MEMBERS],

    pub paid: u64,
}

#[event]
pub struct RefOwedOpened {
    pub referrer: Pubkey,
    pub quote_mint: Pubkey,
}


#[event]
pub struct RefsRolled {
    pub quote_mint: Pubkey,
    pub trader_refs: u16,
    pub amount: u64,
}


#[event]
pub struct GenesisAccepted {
    pub old_sale: Pubkey,
    pub count: u16,
    pub total_migrated: u64,
    pub donation: u64,
}


#[event]
pub struct HandleBound {
    pub launch: Pubkey,
    pub index: u8,
    pub handle: [u8; 32],
    pub wallet: Pubkey,
}


#[event]
pub struct QuoteShort {
    pub launch: Pubkey,
    pub quote_vault: u64,
    pub quote_booked: u64,
    pub short: u64,
    pub slot: u64,
}


#[event]
pub struct BackingCredited {
    pub launch: Pubkey,
    pub donor: Pubkey,
    pub amount: u64,
    pub f_after: u64,
    pub slot: u64,
}



#[event]
pub struct HolderWithdrawn {
    pub launch: Pubkey,
    pub quote_mint: Pubkey,
    pub destination: Pubkey,
    pub amount: u64,
    pub owed_after: u64,
}


#[event]
pub struct CutWithdrawn {
    pub launch: Pubkey,
    pub amount: u64,
    pub cut_owed_after: u64,
}


#[event]
pub struct RoleRegistered {
    pub wallet: Pubkey,
    pub page: u16,
    pub launch: Pubkey,

    pub roles: u8,
}


#[event]
pub struct ClaimsLutSet {
    pub wallet: Pubkey,
    pub lookup_table: Pubkey,
}


#[event]
pub struct NativeFeesWithdrawn {
    pub destination: Pubkey,
    pub amount: u64,
    pub owed_after: u64,
}





#[event]
pub struct BurnsSynced {
    pub launch: Pubkey,
    pub incinerated: u64,
    pub supply: u64,
    pub s_out: u64,
    pub floor_after_x64: u128,
    pub slot: u64,
}







#[event]
pub struct TokensBurned {
    pub launch: Pubkey,
    pub wallet: Pubkey,
    pub role: u8,
    pub place: u8,
    pub from_team_buy: u64,
    pub from_wallet: u64,
    pub balance_before: u64,
    pub owed_after: u64,
    pub split: [u64; crate::constants::MAX_MEMBERS],
    pub supply: u64,
    pub s_out: u64,
    pub floor_after_x64: u128,
    pub slot: u64,


    pub from_share_bought: u64,
}

#[event]
pub struct MetadataBaseSet {
    pub base: [u8; 72],
    pub len: u8,
}



pub fn event_ix_data<E: anchor_lang::Discriminator + AnchorSerialize>(e: &E) -> Result<Vec<u8>> {



    let mut buf = [0u8; EVENT_IX_CAP];
    let mut w: &mut [u8] = &mut buf[..];
    let fits = anchor_lang::event::EVENT_IX_TAG_LE.iter().chain(E::DISCRIMINATOR.iter()).all(|b| {
        if w.is_empty() {
            return false;
        }
        let (h, t) = core::mem::take(&mut w).split_first_mut().unwrap();
        *h = *b;
        w = t;
        true
    }) && e.serialize(&mut w).is_ok();
    if fits {
        let used = EVENT_IX_CAP - w.len();
        return Ok(buf[..used].to_vec());
    }
    let mut data = Vec::with_capacity(EVENT_IX_CAP);
    data.extend_from_slice(anchor_lang::event::EVENT_IX_TAG_LE);
    data.extend_from_slice(E::DISCRIMINATOR);
    e.serialize(&mut data)?;
    Ok(data)
}


pub const EVENT_IX_CAP: usize = 488;





pub fn self_cpi<E: anchor_lang::Discriminator + AnchorSerialize>(authority: &AccountInfo, e: &E) -> Result<()> {
    let ix = anchor_lang::solana_program::instruction::Instruction {
        program_id: crate::ID,
        accounts: vec![anchor_lang::solana_program::instruction::AccountMeta::new_readonly(*authority.key, true)],
        data: event_ix_data(e)?,
    };
    anchor_lang::solana_program::program::invoke_signed_unchecked(&ix, core::slice::from_ref(authority), &[&[b"__event_authority", &[crate::EVENT_AUTHORITY_AND_BUMP.1]]])?;
    Ok(())
}


macro_rules! emit_event {
    ($ctx:ident, $e:expr) => {
        $crate::events::self_cpi(&$ctx.accounts.event_authority, &$e)?
    };
}
pub(crate) use emit_event;



#[event]
pub struct TraderRefCleared {
    pub trader: Pubkey,
    pub records: u16,
}


#[event]
pub struct OgUserSet {
    pub referrer: Pubkey,
    pub from: i64,
    pub until: i64,
    pub count: u16,
}


#[event]
pub struct OgUserRevoked {
    pub referrer: Pubkey,
    pub until: i64,
    pub count: u16,
}


#[event]
pub struct OgSynced {
    pub referrer: Pubkey,
    pub records: u16,
}




#[event]
pub struct DealFeePaid {
    pub launch: Pubkey,
    pub place: u8,
    pub member: Pubkey,
    pub owed: u64,
    pub fee: u64,


    pub agency_part: u64,
}



#[event]
pub struct PlatformCredited {
    pub launch: Pubkey,
    pub payer: Pubkey,
    pub quote_mint: Pubkey,
    pub amount: u64,
    pub memo: [u8; 32],
}


#[event]
pub struct TeamSlotDealFee {
    pub launch: Pubkey,
    pub index: u8,
    pub key: [u8; 32],
    pub deal_fee_bps: u16,
}


#[event]
pub struct TeamSlotAgency {
    pub launch: Pubkey,
    pub index: u8,
    pub key: [u8; 32],
    pub agency: Pubkey,
    pub agency_bps: u16,
}


#[event]
pub struct DealFeeCapSet {
    pub cap_bps: u16,
}



#[event]
pub struct DealEscrowOpened {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub launcher: Pubkey,
    pub kol: Pubkey,
    pub ref32: [u8; 32],
    pub asset_mint: Pubkey,
    pub kind: u8,
    pub n: u8,
    pub targets: [u128; 8],
    pub amounts: [u64; 8],
    pub total: u64,
    pub expiry: i64,
}



#[event]
pub struct DealEscrowArmed {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub step: u8,
    pub market_cap: u128,
    pub armed_at: i64,
    pub armed_slot: u64,
}



#[event]
pub struct DealEscrowReleased {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub step: u8,
    pub kol: Pubkey,
    pub amount: u64,
    pub fee: u64,
    pub market_cap: u128,
}


#[event]
pub struct DealEscrowRefunded {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub launcher: Pubkey,
    pub amount: u64,
}



#[event]
pub struct DealEscrowCancelAgreed {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub by: Pubkey,
    pub party: u8,
    pub agreed: u8,
}



#[event]
pub struct DealEscrowCancelled {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub launcher: Pubkey,
    pub amount: u64,
}




#[event]
pub struct RefVolumeOpened {
    pub launch: Pubkey,
    pub referrer: Pubkey,
}



#[event]
pub struct DealEscrowTermsV3 {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub kinds: [u8; 8],
    pub proof_mask: u8,
    pub agency: Pubkey,
    pub agency_bps: u16,
    pub vol_at_lock: u128,
}



#[event]
pub struct DealEscrowSplit {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub step: u8,
    pub kind: u8,
    pub kol: Pubkey,
    pub kol_part: u64,
    pub agency: Pubkey,
    pub agency_part: u64,
    pub tiers: [Pubkey; 3],
    pub refs: [u64; 3],
    pub fee_rest: u64,
}



#[event]
pub struct DealEscrowProofSubmitted {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub step: u8,
    pub proof_hash: [u8; 32],
    pub state: u8,
    pub window_ends: i64,
}


#[event]
pub struct DealEscrowProofObjected {
    pub launch: Pubkey,
    pub escrow: Pubkey,
    pub ref32: [u8; 32],
    pub step: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use anchor_lang::Event;


    fn anchors<E: Event>(e: &E) -> Vec<u8> {
        anchor_lang::event::EVENT_IX_TAG_LE.iter().copied().chain(e.data()).collect()
    }

    fn same<E: Event + anchor_lang::Discriminator + AnchorSerialize>(e: &E) -> usize {
        let ours = event_ix_data(e).unwrap();
        assert_eq!(ours, anchors(e), "the inner instruction's bytes");
        assert!(ours.len() <= EVENT_IX_CAP, "{} B over the buffer", ours.len());
        ours.len()
    }

    #[test]
    fn the_events_inner_data_is_anchors_byte_for_byte() {
        let k = |b: u8| Pubkey::new_from_array([b; 32]);

        let trade = crate::v2::events::TradeV2 {
            launch: k(1),
            trader: k(2),
            is_buy: true,
            quote_gross: u64::MAX,
            quote_net: 1,
            refund: 2,
            tokens: 3,
            fees: [4, 5, 6, 7, 8],
            trader_ref: 9,
            from_resale: 10,
            from_first: 11,
            unfilled: 12,
            sqrt_before: 13 << 64,
            sqrt_after: 14 << 64,
            sqrt_f: 15 << 64,
            floor: 16,
            cushion: 18,
            s_circ: 20,
            steps: 21,
            budget_hit: true,
            slot: 22,
            ts: -23,
            kind: 2,
            creator_ref: 25,
            recipient: k(26),
            bid_money: 27,
            ms_paid: [28, 29, 30, 31],
        };
        same(&trade);
        same(&Graduated { launch: k(4), window_price_x64: 9 << 64, window_raised: 1, window_tokens: 2, slot: 3, ts: 4, price_x64: 10 << 64 });
        same(&Claimed { wallet: k(5), sender: k(6), launch: k(7), quote_mint: k(8), types: 63, creator: 1, creator_ref: 2, team_slot: 3, trader_ref: 4, extra: 5, amount: 15, team_buy: 16, share_bought: 17, types_hi: 1 });
        same(&HolderWithdrawn { launch: k(15), quote_mint: k(16), destination: k(17), amount: 1, owed_after: 2 });
        same(&MetadataBaseSet { base: [0xab; 72], len: 72 });
        same(&PotsSwept { launch: k(9), amount: 1, reason: 1 });
        same(&BurnsSynced { launch: k(14), incinerated: 1, supply: 2, s_out: 3, floor_after_x64: 4 << 64, slot: 5 });
        same(&TokensBurned { launch: k(18), wallet: k(19), role: 2, place: 1, from_team_buy: 2, from_wallet: 13, balance_before: 14, owed_after: 3, split: [4, 5, 6, 7, 8, 0, 0, 0, 0, 0], supply: 9, s_out: 10, floor_after_x64: 11 << 64, slot: 12, from_share_bought: 15 });
        let created = LaunchCreated {
            launch: k(10),
            mint: k(11),
            quote_mint: k(12),
            creator: k(13),
            id: 1,
            preset_id: 2,
            preset_version: 3,
            preset_hash: [4; 32],
            p0_x64: 5 << 64,
            raise: 6,
            window_tokens: 7,
            creator_buy_tokens: 8,
            create_fee: 9,
            name: [b'n'; 32],
            symbol: [b's'; 10],
            slot: 10,
            ts: 11,
            listed: true,
            quote_usd_cents_x64: 12 << 64,
            native_create_fee: 13,
        };
        assert_eq!(same(&created), 16 + 304);

        let split = DealEscrowSplit { launch: k(1), escrow: k(2), ref32: [3; 32], step: 4, kind: 1, kol: k(5), kol_part: 6, agency: k(7), agency_part: 8, tiers: [k(9), k(10), k(11)], refs: [12, 13, 14], fee_rest: 15 };
        assert_eq!(same(&split), 16 + 306);

        same(&DealFeePaid { launch: k(1), place: 2, member: k(3), owed: 4, fee: 5, agency_part: 6 });
        same(&TeamSlotAgency { launch: k(1), index: 2, key: [3; 32], agency: k(4), agency_bps: 2_000 });
        same(&DealEscrowTermsV3 { launch: k(1), escrow: k(2), ref32: [3; 32], kinds: [1; 8], proof_mask: 5, agency: k(6), agency_bps: 2_000, vol_at_lock: u128::MAX });
        same(&DealEscrowProofSubmitted { launch: k(1), escrow: k(2), ref32: [3; 32], step: 4, proof_hash: [5; 32], state: 2, window_ends: 6 });
        same(&DealEscrowProofObjected { launch: k(1), escrow: k(2), ref32: [3; 32], step: 4 });
        same(&RefVolumeOpened { launch: k(1), referrer: k(2) });
    }
}
