


use anchor_lang::prelude::*;

use crate::constants::*;
use crate::errors::FloorError;
use crate::state::*;



#[event_cpi]
#[derive(Accounts)]
pub struct SetGenesisWagmiCap<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [GENESIS_RAISE_SEED], bump = genesis_raise.load()?.bump)]
    pub genesis_raise: AccountLoader<'info, GenesisRaise>,
}



pub fn set_genesis_wagmi_cap(ctx: Context<SetGenesisWagmiCap>, cap_tokens: u64) -> Result<()> {
    let mut g = ctx.accounts.genesis_raise.load_mut()?;
    require!(g.accepted == 1 && g.wagmi_opened == 0, FloorError::GenesisWagmiWrongState);
    g.wagmi_cap_tokens = cap_tokens;
    Ok(())
}



pub fn wagmi_claim(c: u64, raised_final: u64, tokens_out: u64, floor_refund: u64) -> Result<(u64, u64)> {
    let (t, q) = floor_math::v2::genesis::fixed_raise_claim(c as u128, raised_final as u128, tokens_out as u128, floor_refund as u128).map_err(|_| error!(FloorError::Overflow))?;
    Ok((u64::try_from(t).map_err(|_| error!(FloorError::Overflow))?, u64::try_from(q).map_err(|_| error!(FloorError::Overflow))?))
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn the_wagmi_errors_are_appended_at_6057() {
        let code = |e: FloorError| u32::from(e);
        assert_eq!(code(FloorError::GenesisDustNotYet), 6052);
        assert_eq!(code(FloorError::GenesisConvertCapped), 6053);
        assert_eq!(code(FloorError::GenesisSolNotConverted), 6056);
        assert_eq!(code(FloorError::GenesisWagmiWrongState), 6057);
        assert_eq!(code(FloorError::GenesisWagmiNoPreset), 6058);
        assert_eq!(code(FloorError::GenesisWagmiQuoteNotListed), 6059);
    }




    #[test]
    fn the_wagmi_claim_is_pro_rata_by_plain_credit_and_never_overpays() {
        let credits = [7_000_000_000u64, 3_000_000_000, 1, 123_456_789, 2_000_000_000_000];
        let raised: u64 = credits.iter().sum();
        let (out, refund) = (200_000_000_000u64, 9_999_999_999u64);
        let (mut t, mut q) = (0u64, 0u64);
        for c in credits {
            let (a, b) = wagmi_claim(c, raised, out, refund).unwrap();
            assert_eq!(a as u128, out as u128 * c as u128 / raised as u128);
            assert_eq!(b as u128, refund as u128 * c as u128 / raised as u128);
            t += a;
            q += b;
        }
        assert!(t <= out && out - t < credits.len() as u64, "tokens: Σ {t} of {out}");
        assert!(q <= refund && refund - q < credits.len() as u64, "refund: Σ {q} of {refund}");
        assert_eq!(wagmi_claim(raised, raised, out, refund).unwrap(), (out, refund), "one wallet takes it all");
        assert_eq!(wagmi_claim(0, raised, out, refund).unwrap(), (0, 0));
        assert!(wagmi_claim(raised + 1, raised, out, refund).is_err(), "more than the raise");
        assert!(wagmi_claim(1, 0, out, refund).is_err(), "nothing raised");
    }
}
