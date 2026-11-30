use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token};
use crate::constants::{DEPLOYER, PETZ_DECIMALS};
use crate::errors::PetError;
use crate::events::MintInitialized;
use crate::state::MintAuthority;

// ── InitializeMint context ────────────────────────────────────────────────────

#[derive(Accounts)]
pub struct InitializeMint<'info> {
    // S-01: gate to hard-coded deployer — prevents any arbitrary signer from racing to init
    #[account(mut, constraint = authority.key() == DEPLOYER @ PetError::Unauthorized)]
    pub authority: Signer<'info>,
    #[account(
        init,
        payer = authority,
        space = MintAuthority::SIZE,
        seeds = [b"mint_authority"],
        bump,
    )]
    pub mint_authority: Account<'info, MintAuthority>,
    #[account(
        init,
        payer = authority,
        seeds = [b"petz_mint"],
        bump,
        mint::decimals = PETZ_DECIMALS,
        mint::authority = mint_authority,
        mint::freeze_authority = mint_authority,
    )]
    pub petz_mint: Account<'info, Mint>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

// ── Handler ───────────────────────────────────────────────────────────────────

pub(crate) fn handle_initialize_mint(ctx: Context<InitializeMint>) -> Result<()> {
    // 1. Cache bumps
    let mint_authority = &mut ctx.accounts.mint_authority;
    mint_authority.bump = ctx.bumps.mint_authority;
    mint_authority.mint_bump = ctx.bumps.petz_mint; // S-02: cache petz_mint bump
    mint_authority.mint = ctx.accounts.petz_mint.key();
    mint_authority.total_minted = 0;

    // 2. Emit event
    let now = Clock::get()?.unix_timestamp;
    emit!(MintInitialized {
        mint: ctx.accounts.petz_mint.key(),
        authority: ctx.accounts.mint_authority.key(),
        decimals: PETZ_DECIMALS,
        timestamp: now,
    });
    Ok(())
}
