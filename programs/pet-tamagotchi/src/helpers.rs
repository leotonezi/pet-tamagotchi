use anchor_lang::prelude::*;
use anchor_lang::solana_program::hash::hashv;
use crate::constants::{
    BASE_REWARD, HAPPINESS_BONUS, HAPPINESS_BONUS_THRESHOLD, HEALTH_BONUS,
    HEALTH_BONUS_THRESHOLD, MAX_REWARD_PER_CLAIM, MAX_SPECIES_LEN, PERFECT_CARE_BONUS,
    PERFECT_CARE_HUNGER_MAX, PERFECT_CARE_HYGIENE_MIN,
};
use crate::errors::PetError;
use crate::state::Pet;

// ── Helpers ───────────────────────────────────────────────────────────────────

pub fn apply_stat_delta(stat: u8, delta: i16) -> u8 {
    let result = (stat as i16).saturating_add(delta);
    result.clamp(0, 100) as u8
}

pub fn compute_health(hunger: u8, tiredness: u8, hygiene: u8, happiness: u8) -> u8 {
    let score = (100u16.saturating_sub(hunger as u16)
        + 100u16.saturating_sub(tiredness as u16)
        + hygiene as u16
        + happiness as u16)
        / 4;
    score as u8
}

pub fn apply_time_decay(pet: &mut Pet, now: i64) -> Result<()> {
    let elapsed_secs = now
        .checked_sub(pet.last_interaction)
        .ok_or(PetError::MathOverflow)?;

    if elapsed_secs <= 0 {
        return Ok(());
    }

    // SECURITY [S-01 P2 FIXED]: clamp before casting. A bare `as u16` wrapped to 0 at
    // multiples of 65536h, zeroing all decay so neglected pets survived. Every delta
    // below caps at 100, so saturating at u16::MAX preserves behavior.
    let hours = (elapsed_secs / 3600).min(u16::MAX as i64) as u16;

    // hunger +1 per 4 hours
    let hunger_gain = (hours / 4).min(100) as u8;
    pet.hunger = pet.hunger.saturating_add(hunger_gain).min(100);

    // tiredness −1 per 4 hours (natural rest)
    let tired_loss = (hours / 4).min(100) as u8;
    pet.tiredness = pet.tiredness.saturating_sub(tired_loss);

    // hygiene −1 per 6 hours
    let hygiene_loss = (hours / 6).min(100) as u8;
    pet.hygiene = pet.hygiene.saturating_sub(hygiene_loss);

    Ok(())
}

pub fn refresh_needs_and_health(pet: &mut Pet) {
    pet.health = compute_health(pet.hunger, pet.tiredness, pet.hygiene, pet.happiness);
    pet.needs_meal = pet.hunger > 70;
    pet.needs_walk = pet.happiness < 60;
    pet.needs_bath = pet.hygiene < 40;

    if pet.hunger > 95 || pet.hygiene < 10 || pet.happiness < 5 {
        pet.is_alive = false;
    }
}

/// Daily reward for `pet`: (happiness_bonus, health_bonus, perfect_care_bonus, total).
/// Total is capped at MAX_REWARD_PER_CLAIM.
pub fn reward_breakdown(pet: &Pet) -> (u64, u64, u64, u64) {
    let happiness_bonus = if pet.happiness >= HAPPINESS_BONUS_THRESHOLD {
        HAPPINESS_BONUS
    } else {
        0u64
    };
    let health_bonus = if pet.health >= HEALTH_BONUS_THRESHOLD {
        HEALTH_BONUS
    } else {
        0u64
    };
    let perfect_care_bonus =
        if pet.hunger <= PERFECT_CARE_HUNGER_MAX && pet.hygiene >= PERFECT_CARE_HYGIENE_MIN {
            PERFECT_CARE_BONUS
        } else {
            0u64
        };

    let amount = BASE_REWARD
        .saturating_add(happiness_bonus)
        .saturating_add(health_bonus)
        .saturating_add(perfect_care_bonus)
        .min(MAX_REWARD_PER_CLAIM);
    (happiness_bonus, health_bonus, perfect_care_bonus, amount)
}

/// Breeding RNG byte from SlotHashes sysvar data + tx-unique inputs.
pub fn breed_rng_byte(
    slot_hashes: &[u8],
    owner: &Pubkey,
    pet_a: &Pubkey,
    pet_b: &Pubkey,
    offspring_name: &str,
) -> Result<u8> {
    // SECURITY [B-05 P1 FIXED → B-05-R P2]: hashv over full 32-byte slot hash +
    // tx-unique inputs raises manipulation cost vs a raw single byte. Residual risk:
    // all inputs except the slot hash are attacker-controlled (owner, pet PDAs,
    // offspring_name). An attacker enumerates offspring_name values offline (~16
    // SHA-256 ops on average) to hit any of the 16 possible stat-inheritance patterns.
    // A commit-reveal scheme is the production fix (deferred R8+).
    //
    // SlotHashes layout: 8-byte count, then entries of (u64 slot, [u8;32] hash).
    // Minimum bytes to read the full first hash: 8 (count) + 8 (slot) + 32 (hash) = 48.
    const MIN_SLOT_HASHES_LEN: usize = 8 + 8 + 32;
    let clock_slot;
    let hash_bytes: &[u8] = if slot_hashes.len() >= MIN_SLOT_HASHES_LEN {
        &slot_hashes[16..48]
    } else {
        // SECURITY [B-06 P3]: localnet edge case — clock slot is publicly
        // predictable; remove or cfg-gate for production builds.
        clock_slot = Clock::get()?.slot.to_le_bytes();
        &clock_slot[..]
    };
    let digest = hashv(&[
        hash_bytes,
        owner.as_ref(),
        pet_a.as_ref(),
        pet_b.as_ref(),
        offspring_name.as_bytes(),
    ]);
    Ok(digest.to_bytes()[0])
}

/// Offspring species: first half of `a` + second half of `b`, capped at
/// MAX_SPECIES_LEN; falls back to `a` if empty. Caller must ensure both are ASCII.
pub fn blend_species(a: &str, b: &str) -> String {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    let mut species_bytes: Vec<u8> = a_bytes[..a_bytes.len() / 2].to_vec();
    species_bytes.extend_from_slice(&b_bytes[b_bytes.len() / 2..]);
    species_bytes.truncate(MAX_SPECIES_LEN);
    // ASCII-validated by caller, so from_utf8 cannot fail; fallback is belt-and-suspenders.
    match String::from_utf8(species_bytes) {
        Ok(s) if !s.is_empty() => s,
        _ => a.to_string(),
    }
}
