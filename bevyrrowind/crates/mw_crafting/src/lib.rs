//! Morrowind's crafting rules (`docs/specs/crafting-adapter.md`): pure functions, every number they read an input.
//! The game side (bag, rolls, records made in play, screen) is `mw_rpg_bevy::alchemy`. Bevy-free.
//!
//! So far [`alchemy`] (slice A1) and [`spellmaking`] (A3). Enchanting and recharge follow in modules of their own.

pub mod alchemy;
pub mod brewing;
pub mod spellmaking;
