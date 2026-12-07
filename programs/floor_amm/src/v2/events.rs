


use anchor_lang::prelude::*;

#[derive(Clone, Copy)]
#[event]
pub struct TradeV2 {
    pub launch: Pubkey,
    pub trader: Pubkey,
    pub is_buy: bool,
    pub quote_gross: u64,
    pub quote_net: u64,
    pub refund: u64,
    pub tokens: u64,

    pub fees: [u64; 5],
    pub trader_ref: u64,
    pub from_resale: u64,
    pub from_first: u64,
    pub unfilled: u64,
    pub sqrt_before: u128,
    pub sqrt_after: u128,
    pub sqrt_f: u128,
    pub floor: u64,

    pub cushion: u64,
    pub s_circ: u64,
    pub steps: u8,
    pub budget_hit: bool,
    pub slot: u64,
    pub ts: i64,


    pub kind: u8,


    pub creator_ref: u64,


    pub recipient: Pubkey,

    pub bid_money: u64,

    pub ms_paid: [u64; 4],
}








#[event]
pub struct RefSlices {
    pub launch: Pubkey,
    pub trader: Pubkey,
    pub trader_parts: [u64; 3],
    pub creator_parts: [u64; 3],
    pub og: u8,
    pub ref_wallet: Pubkey,
}




#[event]
pub struct GenesisRaiseBought {
    pub trade: TradeV2,
}

#[event]
pub struct HolderPositionOpened {
    pub launch: Pubkey,
    pub owner: Pubkey,
    pub amount: u64,
}

#[event]
pub struct HolderPositionClosed {
    pub launch: Pubkey,
    pub owner: Pubkey,
    pub amount: u64,
    pub paid: u64,
}

#[event]
pub struct HolderIndexRolled {
    pub launch: Pubkey,
    pub index: u128,
    pub w_matured: u64,
    pub w_pending: u64,
    pub carry: u64,
}

#[event]
pub struct DeadSynced {
    pub launch: Pubkey,
    pub added: u64,
    pub dead_tokens: u64,
    pub s_circ: u64,
}
