



use anchor_lang::prelude::*;
use anchor_lang::solana_program::bpf_loader_upgradeable;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, ConfigWritten, MetadataBaseSet};
use crate::state::{Config, CONFIG_SIZE, VERSION};












pub const UPGRADE_TIMELOCK_PROGRAM_ID: Pubkey = pubkey!("87UhRsuVHieTz8ZTWHW7YMGQCYgh5TJQjogQ9UbxTiME");

#[event_cpi]
#[derive(Accounts)]
pub struct InitializeConfig<'info> {
    #[account(mut)]
    pub upgrade_authority: Signer<'info>,
    #[account(init, payer = upgrade_authority, space = 8 + CONFIG_SIZE, seeds = [CONFIG_SEED], bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(
        seeds = [crate::ID.as_ref()],
        bump,
        seeds::program = bpf_loader_upgradeable::ID,
        constraint = program_data.upgrade_authority_address == Some(upgrade_authority.key()) @ FloorError::NotUpgradeAuthority,
    )]
    pub program_data: Box<Account<'info, ProgramData>>,
    pub system_program: Program<'info, System>,
}

fn written(c: &Config) -> ConfigWritten {
    ConfigWritten {
        authority: c.authority,
        pending_authority: c.pending_authority,
        timelock: c.timelock,
        referral_authority: c.referral_authority,
        create_paused: c.create_paused != 0,
        holder_dest: c.holder_dest,
        native_create_fee: c.native_create_fee,
        treasury: c.treasury,
        price_updater: c.price_updater,
    }
}

pub fn initialize_config(ctx: Context<InitializeConfig>, authority: Pubkey, timelock: Pubkey, referral_authority: Pubkey) -> Result<()> {
    require!(authority != Pubkey::default(), FloorError::BadArgument);
    let e = {
        let mut c = ctx.accounts.config.load_init()?;
        c.version = VERSION;
        c.bump = ctx.bumps.config;
        c.next_preset_id = 1;
        c.deal_fee_cap_bps = floor_math::v2::team::DEAL_FEE_CAP_DEFAULT_BPS;
        c.authority = authority;
        c.timelock = timelock;
        c.referral_authority = referral_authority;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}

#[event_cpi]
#[derive(Accounts)]
pub struct Govern<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
}

#[event_cpi]
#[derive(Accounts)]
pub struct ConfigSigner<'info> {
    pub signer: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
}

pub fn transfer_authority(ctx: Context<Govern>, new: Pubkey) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        c.pending_authority = new;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}

pub fn accept_authority(ctx: Context<ConfigSigner>) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        require!(c.pending_authority != Pubkey::default() && c.pending_authority == ctx.accounts.signer.key(), FloorError::NotAuthority);
        c.authority = c.pending_authority;
        c.pending_authority = Pubkey::default();
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}



pub fn set_timelock(ctx: Context<ConfigSigner>, timelock: Pubkey) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        let signer = ctx.accounts.signer.key();
        if c.timelock == Pubkey::default() {
            require_keys_eq!(signer, c.authority, FloorError::NotAuthority);
        } else {
            require_keys_eq!(signer, c.timelock, FloorError::NotAuthority);
        }
        c.timelock = timelock;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}



pub fn set_treasury(ctx: Context<ConfigSigner>, treasury: Pubkey) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        require!(c.timelock != Pubkey::default(), FloorError::NotAuthority);
        require_keys_eq!(ctx.accounts.signer.key(), c.timelock, FloorError::NotAuthority);
        require!(treasury != Pubkey::default(), FloorError::BadArgument);
        c.treasury = treasury;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}


pub fn set_price_updater(ctx: Context<Govern>, price_updater: Pubkey) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        c.price_updater = price_updater;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}


pub fn set_create_paused(ctx: Context<ConfigSigner>, paused: bool) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        require_keys_eq!(ctx.accounts.signer.key(), c.authority, FloorError::NotAuthority);
        c.create_paused = paused as u8;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}

pub fn set_referral_authority(ctx: Context<Govern>, referral_authority: Pubkey) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        c.referral_authority = referral_authority;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}


pub fn set_holder_dest(ctx: Context<Govern>, holder_dest: Pubkey) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        c.holder_dest = holder_dest;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}



pub fn set_deal_fee_cap(ctx: Context<Govern>, cap_bps: u16) -> Result<()> {
    require!(cap_bps <= floor_math::v2::team::DEAL_FEE_CAP_MAX_BPS, FloorError::DealFeeOverCap);
    ctx.accounts.config.load_mut()?.deal_fee_cap_bps = cap_bps;
    emit_event!(ctx, crate::events::DealFeeCapSet { cap_bps });
    Ok(())
}


pub fn set_native_create_fee(ctx: Context<Govern>, lamports: u64) -> Result<()> {
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        c.native_create_fee = lamports;
        written(&c)
    };
    emit_event!(ctx, e);
    Ok(())
}



pub fn metadata_base_ok(base: &str) -> bool {
    if base.is_empty() {
        return true;
    }
    base.len() <= MAX_METADATA_BASE_LEN
        && METADATA_BASE_SCHEMES.iter().any(|s| base.starts_with(s) && base.len() > s.len())
        && base.bytes().all(|b| (0x21..=0x7e).contains(&b))
        && !base.ends_with('/')
}


pub fn metadata_uri(base: &str, mint: &Pubkey) -> String {
    format!("{base}/{mint}{METADATA_URI_SUFFIX}")
}



pub fn genesis_uri(base: &str, mint: &Pubkey, given: &str) -> Option<String> {
    let uri = metadata_uri(base, mint);
    (given.is_empty() || given == uri).then_some(uri)
}



pub fn set_metadata_base(ctx: Context<Govern>, base: String) -> Result<()> {
    require!(metadata_base_ok(&base), FloorError::MetadataBaseInvalid);
    let e = {
        let mut c = ctx.accounts.config.load_mut()?;
        c.metadata_base = [0; MAX_METADATA_BASE_LEN];
        c.metadata_base[..base.len()].copy_from_slice(base.as_bytes());
        c.metadata_base_len = base.len() as u8;
        MetadataBaseSet { base: c.metadata_base, len: c.metadata_base_len }
    };
    emit_event!(ctx, e);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_metadata_base_is_validated_and_the_uri_is_mint_addressed() {
        for ok in ["", "https://floor.supply/api/meta/solana/mainnet", "ipfs://bafy", "ar://x"] {
            assert!(metadata_base_ok(ok), "{ok}");
        }
        let long = format!("https://{}", "a".repeat(MAX_METADATA_BASE_LEN - 7));
        for bad in ["http://floor.supply", "https://", "https://floor.supply/", "https://floor supply", "HTTPS://x", "ftp://x", long.as_str()] {
            assert!(!metadata_base_ok(bad), "{bad}");
        }
        let mint = Pubkey::new_from_array([7; 32]);
        let uri = metadata_uri("https://floor.supply/api/meta/solana/mainnet", &mint);
        assert_eq!(uri, format!("https://floor.supply/api/meta/solana/mainnet/{mint}.json"));
        let longest = metadata_uri(&format!("https://{}", "a".repeat(MAX_METADATA_BASE_LEN - 8)), &Pubkey::new_from_array([255; 32]));
        assert!(longest.len() <= MAX_URI_LEN);
    }


    #[test]
    fn the_genesis_uri_is_derived_too() {
        let base = "https://floor.supply/api/meta/solana/mainnet";
        let mint = Pubkey::new_from_array([9; 32]);
        let want = format!("{base}/{mint}.json");
        assert_eq!(genesis_uri(base, &mint, "").as_deref(), Some(want.as_str()));
        assert_eq!(genesis_uri(base, &mint, &want).as_deref(), Some(want.as_str()));
        for bad in ["<FLOOR_METADATA_URI>", "https://floor.example/floor.json", &format!("{want} "), &format!("{base}/x.json")] {
            assert_eq!(genesis_uri(base, &mint, bad), None, "{bad}");
        }

        let src = include_str!("../genesis_v2/ix.rs");
        assert!(src.contains("genesis_uri(&base, &a.base_mint.key(), &args.uri)"), "the open does not derive the uri");
        assert!(src.contains("make_hooked_token(&m, &args.name, &args.symbol, &uri, signer)"), "the metadata CPI is not handed the derived uri");
    }


    #[test]
    fn the_create_takes_no_uri() {
        let src = include_str!("create_launch.rs");
        let args = &src[src.find("pub struct CreateArgs").unwrap()..];
        let args = &args[..args.find('}').unwrap()];
        assert!(!args.contains("uri"), "CreateArgs carries a uri");

        let create = include_str!("../v2/instructions/create.rs");
        assert!(create.contains("metadata_uri(&base, &mint_key)") && create.contains("&metadata_ix(a, &args.name, &args.symbol, &uri)"), "the uri is not the derived one");
    }


    #[test]
    fn no_trading_path_reads_a_pause() {
        for (name, src) in [
            ("market.rs", include_str!("../market.rs")),
            ("v2 trade.rs", include_str!("../v2/instructions/trade.rs")),
            ("claim.rs", include_str!("claim.rs")),
            ("referrals.rs", include_str!("referrals.rs")),
            ("team_slot.rs", include_str!("team_slot.rs")),
        ] {
            let code: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            assert!(!code.contains("paused"), "{name} reads a pause");
        }
        assert!(include_str!("../v2/instructions/create.rs").contains("create_paused == 0"), "creates read the governance switch");
    }

    #[test]
    fn the_timelock_program_id_is_pinned() {
        assert_eq!(super::UPGRADE_TIMELOCK_PROGRAM_ID.to_string(), "87UhRsuVHieTz8ZTWHW7YMGQCYgh5TJQjogQ9UbxTiME");
    }
}
