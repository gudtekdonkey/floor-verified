

use anchor_lang::prelude::*;

use crate::errors::FloorError;




#[cfg(feature = "cu-trace")]
macro_rules! cu {
    ($l:expr) => {{
        anchor_lang::solana_program::msg!($l);
        #[cfg(target_os = "solana")]
        unsafe {
            solana_define_syscall::definitions::sol_log_compute_units_();
            let pos = core::ptr::read_volatile(0x3_0000_0000usize as *const usize);
            let used = if pos == 0 { 0 } else { (0x3_0000_0000usize + 32 * 1024).saturating_sub(pos) };
            anchor_lang::solana_program::msg!("heap used {}", used);
        };
    }};
}
#[cfg(not(feature = "cu-trace"))]
macro_rules! cu {
    ($l:expr) => {{}};
}
pub(crate) use cu;

pub const TOTAL_WHOLE: u128 = 1_000_000_000;


pub fn bought_ppm(bought: u64, price: u64) -> u32 {
    if price == 0 {
        return 0;
    }
    (((bought.min(price) as u128) * floor_math::v2::team::PPM as u128) / price as u128) as u32
}


pub fn total_supply(decimals: u8) -> Result<u128> {
    10u128.checked_pow(decimals as u32).and_then(|u| u.checked_mul(TOTAL_WHOLE)).ok_or(error!(FloorError::MathFailed))
}


#[derive(Clone, Copy, Debug, Default)]
pub struct TraderCtx {


    pub tiers: [bool; 3],


    pub og_until: [u64; 3],

    pub wallet: Pubkey,
}
