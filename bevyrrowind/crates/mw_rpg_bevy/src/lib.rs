//! The RPG layer in the streamed view: dialogue and journal glue (`Rpg`), item pickup and containers,
//! the inventory screen (app-split.md slice 9), a container window's open and close as a
//! `DoorChanged` (`container_door`), item use (potions) and the breakables' stage hook
//! (`breakable`, `IN38b2`), and the bash inputs: the player's blow and the rules (`bash`, `IN37c3`).

pub mod bash;
pub mod alchemy;
#[cfg(test)]
mod alchemy_tests;
pub mod alchemy_screen;
#[cfg(test)]
mod alchemy_screen_tests;
pub mod body_loot;
pub mod breakable;
pub mod cast;
pub mod character_sheet;
pub mod chargen;
pub mod chargen_figure;
pub mod chargen_made;
pub mod chargen_questions;
pub mod chargen_screen;
pub mod chargen_shape;
mod chargen_ways;
mod chargen_windows;
pub mod container_door;
#[cfg(test)]
mod counts;
pub mod created;
#[cfg(test)]
mod created_tests;
pub mod dialogue;
pub mod effects;
pub mod fall;
pub mod fight_gate;
mod hidden;
pub mod inventory;
pub mod inventory_ui;
pub mod magic_window;
pub mod map_ui;
pub mod feel;
pub mod wear;
pub mod wear_camera;
mod window_work;
pub mod item_drop;
pub mod item_pictures;
pub mod item_magic;
pub mod item_use;
pub mod level_up;
pub mod place;
pub mod prop_blows;
pub mod player_options;
pub mod quest_track;
mod player_hands;
pub mod reading;
#[cfg(test)]
mod reading_page_tests;
#[cfg(test)]
mod reading_tests;
pub mod recharge;
#[cfg(test)]
mod recharge_tests;
pub mod rest;
pub mod visitors;
pub mod self_repair;
pub mod self_repair_screen;
#[cfg(test)]
mod self_repair_screen_tests;
#[cfg(test)]
mod self_repair_tests;
pub mod shot;
pub use sf_shots_bevy::hand as shot_look;
pub mod shot_body;
pub mod shot_items;
pub mod stage_idle;
pub mod stats;
pub mod struck;
pub mod use_loop;
pub mod use_outcome;
pub mod worn;

#[cfg(test)]
mod level_up_tests;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod visitors_tests;
#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod tests_breakable;
#[cfg(test)]
mod container_limit_tests;
#[cfg(test)]
mod tests_bash;
#[cfg(test)]
mod shot_tests;
#[cfg(test)]
mod shot_look_tests;
#[cfg(test)]
mod stock_words_tests;
#[cfg(test)]
mod created_look_tests;
