use anchor_lang::prelude::*;
use crate::errors::PetError;
use crate::events::ClaimStateInitialized;
use crate::state::{ClaimState, Pet};

// ── InitClaimState context ────────────────────────────────────────────────────

#[derive(Accounts)]
#[instruction(pet_name: String)]
pub struct InitClaimState<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    #[account(
        seeds = [b"pet", owner.key().as_ref(), pet_name.as_bytes()],
        bump = pet.bump,
        has_one = owner @ PetError::Unauthorized,
    )]
    pub pet: Account<'info, Pet>,
    #[account(
        init,
        payer = owner,
        space = ClaimState::SIZE,
        seeds = [b"claim_state", owner.key().as_ref(), pet_name.as_bytes()],
        bump,
    )]
    pub claim_state: Account<'info, ClaimState>,
    pub system_program: Program<'info, System>,
}

// ── Handler ───────────────────────────────────────────────────────────────────

pub(crate) fn handle_init_claim_state(
    ctx: Context<InitClaimState>,
    pet_name: String,
) -> Result<()> {
    // 1. Validate pet exists and owner matches (enforced by has_one constraint)
    let claim_state = &mut ctx.accounts.claim_state;
    claim_state.owner = ctx.accounts.owner.key();
    claim_state.pet = ctx.accounts.pet.key();
    // SECURITY: last_claim_ts = 0 (Unix epoch) means first claim is immediately eligible.
    // now - 0 >> DAILY_CLAIM_COOLDOWN_SECS always, so no 24h wait on first claim.
    // Do NOT change to = now: that would force a 24h wait after account creation.
    claim_state.last_claim_ts = 0;
    claim_state.total_claims = 0;
    claim_state.bump = ctx.bumps.claim_state;
    claim_state._padding = [0u8; 7];

    // 2. Emit event
    let now = Clock::get()?.unix_timestamp;
    emit!(ClaimStateInitialized {
        owner: ctx.accounts.owner.key(),
        pet: ctx.accounts.pet.key(),
        timestamp: now,
    });

    let _ = pet_name; // used in seeds derivation via #[instruction]
    Ok(())
}
