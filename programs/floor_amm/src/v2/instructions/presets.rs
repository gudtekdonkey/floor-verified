













use anchor_lang::prelude::*;
use anchor_lang::Discriminator;
use solana_sha256_hasher::hashv;

use crate::constants::*;
use crate::errors::FloorError;
use crate::events::{emit_event, PresetWritten};
use crate::instructions::genesis::create_owned;
use crate::state::Config;
use crate::v2::state::*;
use floor_math::v2::preset::{row_read, spec_ok, spec_ok_genesis, RowV2};
use floor_math::MathError;


fn row_err(e: MathError) -> Error {
    match e {
        MathError::RowTooManyRanges => error!(FloorError::RowTooManyRanges),
        _ => error!(FloorError::RowNotFeasible),
    }
}


#[inline(never)]
pub(crate) fn row_decode_v2(b: &[u8; ROW_LEN]) -> Result<Box<RowV2>> {
    let mut r = unsafe { Box::<RowV2>::new_zeroed().assume_init() };
    row_read(b, &mut r).map_err(row_err)?;
    Ok(r)
}


#[inline(never)]
fn row_checks_v2(b: &[u8; ROW_LEN], genesis: bool) -> Result<()> {
    let r = row_decode_v2(b)?;
    if genesis { spec_ok_genesis(&r) } else { spec_ok(&r) }.map_err(row_err)
}


#[derive(Accounts)]
#[instruction(id: u8)]
pub struct WritePresetChunk<'info> {
    #[account(mut, constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    /// CHECK:
    #[account(mut, seeds = [PRESET_SEED, &[id]], bump)]
    pub preset: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(id: u8)]
pub struct AddPresetV2<'info> {
    #[account(mut, constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,

    #[account(mut, seeds = [PRESET_SEED, &[id]], bump = preset.load()?.bump)]
    pub preset: AccountLoader<'info, PresetRowV2>,
    pub system_program: Program<'info, System>,
}

#[event_cpi]
#[derive(Accounts)]
#[instruction(id: u8)]
pub struct EditPresetV2<'info> {
    #[account(constraint = authority.key() == config.load()?.authority @ FloorError::NotAuthority)]
    pub authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.load()?.bump)]
    pub config: AccountLoader<'info, Config>,
    #[account(mut, seeds = [PRESET_SEED, &[id]], bump = preset.load()?.bump)]
    pub preset: AccountLoader<'info, PresetRowV2>,
}

fn row_event(p: &PresetRowV2) -> PresetWritten {
    PresetWritten { id: p.id, row_version: p.version, enabled: p.enabled != 0, deleted: p.deleted != 0 }
}


fn next_id(id: u8) -> Result<u8> {
    let mut n = id.checked_add(1).ok_or(FloorError::PresetIdNotNext)?;
    while floor_math::v2::team::preset_retired(n) {
        n = n.checked_add(1).ok_or(FloorError::PresetIdNotNext)?;
    }
    Ok(n)
}


pub fn write_preset_chunk_v2(ctx: Context<WritePresetChunk>, id: u8, offset: u16, data: Vec<u8>) -> Result<()> {
    require!(id != 0 && !floor_math::v2::team::preset_retired(id), FloorError::PresetIdNotNext);
    let a = &ctx.accounts;
    let pa = a.preset.to_account_info();
    let space = 8 + PRESET_ROW_V2_SIZE;
    if *pa.owner != crate::ID {
        let bump = ctx.bumps.preset;
        create_owned(&a.authority.to_account_info(), &pa, &a.system_program.to_account_info(), space, &crate::ID, &[PRESET_SEED, &[id], &[bump]])?;
        let mut d = pa.try_borrow_mut_data()?;
        d[..8].copy_from_slice(PresetRowV2::DISCRIMINATOR);
        let p: &mut PresetRowV2 = bytemuck::from_bytes_mut(&mut d[8..space]);
        p.id = id;
        p.bump = bump;
    }
    let mut d = pa.try_borrow_mut_data()?;
    require!(d.len() >= space && d[..8] == *PresetRowV2::DISCRIMINATOR, FloorError::BadAccount);
    let p: &mut PresetRowV2 = bytemuck::from_bytes_mut(&mut d[8..space]);
    require!(p.deleted == 0, FloorError::PresetDeleted);
    let (o, n) = (offset as usize, data.len());
    require!(n > 0 && o + n <= ROW_LEN, FloorError::BadAccount);
    p.row[o..o + n].copy_from_slice(&data);
    p.enabled = 0;
    p.checked = 0;
    p.row_hash = [0; 32];
    Ok(())
}


fn finalise(p: &mut PresetRowV2) -> Result<()> {
    row_decode_v2(&p.row)?;
    p.row_hash = hashv(&[&p.row]).to_bytes();
    p.enabled = 0;
    p.checked = 0;
    Ok(())
}

pub fn add_preset_v2(ctx: Context<AddPresetV2>, id: u8) -> Result<()> {
    add_row(ctx, id, false)
}


pub fn add_genesis_preset_v2(ctx: Context<AddPresetV2>, id: u8) -> Result<()> {
    add_row(ctx, id, true)
}

fn add_row(ctx: Context<AddPresetV2>, id: u8, genesis: bool) -> Result<()> {
    {
        let mut c = ctx.accounts.config.load_mut()?;
        require!(id != 0 && !floor_math::v2::team::preset_retired(id) && id == c.next_preset_id, FloorError::PresetIdNotNext);
        c.next_preset_id = next_id(id)?;
    }
    let e = {
        let mut p = ctx.accounts.preset.load_mut()?;

        require!(p.deleted == 0 && p.version == 0, FloorError::PresetIdNotNext);
        finalise(&mut p)?;
        p.version = 1;
        p.genesis_row = genesis as u8;
        row_event(&p)
    };
    emit_event!(ctx, e);
    Ok(())
}


pub fn update_preset_v2(ctx: Context<EditPresetV2>, _id: u8) -> Result<()> {
    let e = {
        let mut p = ctx.accounts.preset.load_mut()?;
        require!(p.deleted == 0, FloorError::PresetDeleted);
        require!(p.version != 0, FloorError::BadAccount);
        finalise(&mut p)?;
        p.version = p.version.checked_add(1).ok_or(FloorError::Overflow)?;
        row_event(&p)
    };
    emit_event!(ctx, e);
    Ok(())
}

pub fn set_preset_enabled_v2(ctx: Context<EditPresetV2>, _id: u8, enabled: bool) -> Result<()> {
    let e = {
        let mut p = ctx.accounts.preset.load_mut()?;
        require!(p.deleted == 0, FloorError::PresetDeleted);

        require!(!enabled || p.checked == 1, FloorError::PresetUnchecked);
        require!(!enabled || p.genesis_row == 0, FloorError::PresetInvalid);
        p.enabled = enabled as u8;
        row_event(&p)
    };
    emit_event!(ctx, e);
    Ok(())
}

pub fn delete_preset_v2(ctx: Context<EditPresetV2>, _id: u8) -> Result<()> {
    let e = {
        let mut p = ctx.accounts.preset.load_mut()?;

        require!(p.deleted == 0, FloorError::PresetDeleted);


        require!(p.version != 0, FloorError::PresetInvalid);
        p.deleted = 1;
        p.enabled = 0;
        row_event(&p)
    };
    emit_event!(ctx, e);
    Ok(())
}



pub fn check_preset_v2(ctx: Context<EditPresetV2>, _id: u8) -> Result<()> {
    let e = {
        let mut p = ctx.accounts.preset.load_mut()?;
        require!(p.deleted == 0, FloorError::PresetDeleted);
        require!(p.version != 0 && p.checked == 0, FloorError::PresetUnchecked);
        let genesis = p.genesis_row != 0;
        row_checks_v2(&p.row, genesis)?;
        p.checked = 1;
        p.enabled = (!genesis) as u8;
        row_event(&p)
    };
    emit_event!(ctx, e);
    Ok(())
}
