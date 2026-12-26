//! The streamed game view (app-split.md slice 13): `exterior::run` composes every game plugin
//! crate into the App; `level` holds the synthetic test levels (TS1) it can open, `pause_menu`
//! the Esc menu, `main_menu` the title menu of a release start and `phase` the app phases (menus.md
//! "App phases": the menu shows with no world). The binary keeps the CLI
//! (`view level:` parses its flags there). `worldgen` opens a generated world as the exterior (`view world:`).

pub mod ai_ambient;
pub mod anim_hot;
pub mod ai_concerns;
pub mod ai_places;
pub mod ai_schedules;
mod catalog_warm;
mod console_names;
mod crash_report;
pub mod exposure;
pub mod exterior;
mod water_over;
pub mod fog_ground;
pub mod strike_land;
pub mod advanced_page;
pub mod display_page;
pub mod graphics_page;
mod gi_volume;
pub mod groundcover;
pub mod groundcover_statics;
mod intro;
pub use intro::SEEN_FILE as INTRO_SEEN_FILE;
mod teardown;
pub mod level;
mod loading_screen;
mod foot_shapes;
mod surface_looks;
mod item_surfaces;
pub mod nav_links;
mod item_lamp_mobility;
pub mod quality_presets;
pub mod restream;
pub mod shop_locks;
pub mod rock_materials;
pub mod main_menu;
pub mod menu_backdrop;
mod menu_saves;
mod start_times;
pub mod pause_menu;
mod looks_option;
pub mod prepare_again;
pub mod phase;
#[cfg(test)]
mod player_view_options_tests;
#[cfg(test)]
mod come_back_tests;
#[cfg(test)]
mod hud_edit_reach_tests;
#[cfg(test)]
mod fixed_schedule_tests;
#[cfg(test)]
mod still_world_tests;
#[cfg(test)]
mod long_life_tests;
#[cfg(test)]
mod npc_slots_reach_tests;
mod shelter_casters;
#[cfg(test)]
mod breakables_reach_tests;
#[cfg(test)]
mod lamp_shadows_reach_tests;
#[cfg(test)]
mod terrain_blend_reach_tests;
#[cfg(test)]
mod puddle_reach_tests;
#[cfg(test)]
mod sit_repro_tests;
#[cfg(test)]
mod swim_reach_tests;
#[cfg(test)]
mod swing_contact_tests;
mod trails;
pub mod tree_models;
mod lens_rain;
pub mod reacts;
mod weather_effects;
pub mod worldgen;
pub mod worldgen_roads;
