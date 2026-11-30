use anchor_lang::prelude::*;
use crate::errors::PetError;
use crate::events::ItemUsed;
use crate::helpers::{apply_stat_delta, apply_time_decay, refresh_needs_and_health};
use crate::items::ITEMS;
use crate::state::{Inventory, Pet};

// ── UseItem context ───────────────────────────────────────────────────────────

#[derive(Accounts)]
#[instruction(item_id: u8, pet_name: String)]
pub struct UseItem<'info> {
    pub owner: Signer<'info>,
    #[account(
        mut,
        seeds = [b"inventory", owner.key().as_ref()],
        bump = inventory.bump,
        has_one = owner @ PetError::Unauthorized,
    )]
    pub inventory: Account<'info, Inventory>,
    #[account(
        mut,
        seeds = [b"pet", owner.key().as_ref(), pet_name.as_bytes()],
        bump = pet.bump,
        has_one = owner @ PetError::Unauthorized,
        constraint = pet.is_alive @ PetError::PetDeceased,
    )]
    pub pet: Account<'info, Pet>,
}

// ── Handler ───────────────────────────────────────────────────────────────────

pub(crate) fn handle_use_item(ctx: Context<UseItem>, item_id: u8, _pet_name: String) -> Result<()> {
    require!(item_id < ITEMS.len() as u8, PetError::ItemUnknown);

    let inv = &mut ctx.accounts.inventory;
    let slot = inv
        .slots
        .iter_mut()
        .find(|s| s.qty > 0 && s.item_id == item_id)
        .ok_or(PetError::InsufficientItems)?;
    slot.qty -= 1;

    let effect = ITEMS[item_id as usize];

    let now = Clock::get()?.unix_timestamp;
    let pet = &mut ctx.accounts.pet;
    apply_time_decay(pet, now)?;

    pet.hunger = apply_stat_delta(pet.hunger, effect.hunger_delta);
    pet.hygiene = apply_stat_delta(pet.hygiene, effect.hygiene_delta);
    pet.happiness = apply_stat_delta(pet.happiness, effect.happiness_delta);
    pet.tiredness = apply_stat_delta(pet.tiredness, effect.tiredness_delta);

    refresh_needs_and_health(pet);
    pet.last_interaction = now;

    emit!(ItemUsed {
        pet: pet.key(),
        item_id,
        hunger: pet.hunger,
        hygiene: pet.hygiene,
        happiness: pet.happiness,
        tiredness: pet.tiredness,
    });
    Ok(())
}
