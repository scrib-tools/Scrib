//! Tunables overrides of a game run (`superfargoth/docs/specs/tunables.md` "Live in Bevy", slice T3):
//! `--set name=value` and `--tunables <file.toml>` (view flags, [`super::PerfFlags`]) and, in
//! interactive runs only, the user dev file `<user data>/tunables.toml` (UE `ConsoleVariables.ini`),
//! all at the `CommandLine` layer, applied once every plugin registered its tunables
//! ([`sf_tunables_bevy::CommandLineOverrides`]). A refused name or value fails the run before the
//! first frame ([`FailOnRefusals`]): a typo must not silently measure the default. Benchmark runs
//! record every non-default value in their report ([`TUNABLES_META`]).
//!
//! [`CATALOG`] lists every crate's `TUNABLES` slice, for `bevyrrowind tunables --md` (no window, no
//! app); a run warns about a declared tunable missing from it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{error, info, warn};
use sf_diag_bevy::DiagSettings;
pub use sf_tunables_bevy::overrides::OverrideSet;
use sf_tunables_bevy::overrides::{apply_overrides, parse_file, parse_set};
use sf_tunables_bevy::sf_tunables::{self, AnyDef, SetBy};
use sf_tunables_bevy::{CommandLineOverrides, OverrideRefusals, Tunables, TunablesAppExt};

/// Report metadata key: every tunable not at its default, `name=value (layer: note)`, `; `-separated
/// (`none` when all are defaults), so a ledger line can be reproduced.
pub const TUNABLES_META: &str = "tunables";

/// The file name of the user dev file in the user data folder.
pub const USER_FILE_NAME: &str = "tunables.toml";

/// Every crate's `TUNABLES` list (crate, list). A crate that declares tunables adds its list here, so
/// `bevyrrowind tunables --md` shows them; a run logs a warning for a declared tunable that isn't, and CI fails
/// (`node tools/tunables-catalog.mjs --check`, which reads this list and `live_switches::LIVE`).
pub const CATALOG: &[(&str, &[&dyn AnyDef])] = &[
    // Game copies carrying the old env names first: a def listed twice keeps its first metadata.
    ("mw_environment_bevy::shadow_tunables", mw_environment_bevy::shadow_tunables::ALIASES),
    ("sf_fx", sf_fx::TUNABLES),
    ("sf_effects", sf_effects::TUNABLES),
    ("sf_audio", sf_audio::TUNABLES),
    ("mw_assets", mw_assets::TUNABLES),
    ("sf_character_bevy", sf_character_bevy::TUNABLES),
    ("sf_app_bevy::executors", sf_app_bevy::executors::TUNABLES),
    ("sf_world", sf_world::TUNABLES),
    ("sf_physics", sf_physics_bevy::sf_physics::TUNABLES),
    ("sf_physics_bevy::body_block", sf_physics_bevy::body_block::TUNABLES),
    ("sf_water_bevy", mw_environment_bevy::water::WATER_TUNABLES),
    ("sf_water_fx_bevy", mw_environment_bevy::water::WATER_SPRAY_TUNABLES),
    ("mw_water::sea_state", mw_environment_bevy::water::SEA_STATE_TUNABLES),
    ("mw_water::optics", mw_environment_bevy::water::WATER_OPTICS_TUNABLES),
    ("sf_water_bevy::caustics", mw_environment_bevy::water::WATER_CAUSTICS_TUNABLES),
    ("sf_water::caustics", mw_environment_bevy::water::WATER_CAUSTICS_LOOK_TUNABLES),
    ("sf_water_bevy::shafts", mw_environment_bevy::water::WATER_SHAFTS_TUNABLES),
    ("sf_water::shafts", mw_environment_bevy::water::WATER_SHAFTS_LOOK_TUNABLES),
    ("sf_water", mw_environment_bevy::water::WATER_CORE_TUNABLES),
    ("mw_environment_bevy::water_network", mw_environment_bevy::water_network::TUNABLES),
    ("sf_water::lens", mw_environment_bevy::water::WATER_LENS_LOOK_TUNABLES),
    ("sf_water::waterline", mw_environment_bevy::water::WATERLINE_TUNABLES),
    ("sf_water::level_map", mw_environment_bevy::water::WATER_LEVEL_MAP_TUNABLES),
    ("sf_lod_bevy", sf_lod_bevy::TUNABLES),
    ("sf_bigworld", sf_bigworld::tunables::TUNABLES),
    ("sf_rockgen::boulder", sf_rockgen::boulder::tunables::TUNABLES),
    ("sf_rockgen_bevy", sf_rockgen_bevy::tunables::TUNABLES),
    ("sf_scatter_bevy", sf_scatter_bevy::tunables::TUNABLES),
    ("sf_scenekit", sf_scenekit_bevy::sf_scenekit::TUNABLES),
    ("sf_terrain_bevy", sf_terrain_bevy::TUNABLES),
    ("sf_bake", sf_bake::TUNABLES),
    ("sf_shore", sf_shore::TUNABLES),
    ("sf_terrain::ground_shapes", sf_terrain_bevy::GROUND_SHAPE_TUNABLES),
    ("sf_surface_bevy", sf_surface_bevy::TUNABLES),
    ("sf_picture_bevy", sf_picture_bevy::TUNABLES),
    ("sf_stage_bevy", sf_stage_bevy::TUNABLES),
    ("sf_groundcover", sf_groundcover::tunables::TUNABLES),
    ("sf_groundcover::statics", sf_groundcover::tunables::STATICS_TUNABLES),
    ("sf_groundcover_bevy", sf_groundcover_bevy::tunables::TUNABLES),
    ("sf_atmos_bevy", sf_atmos_bevy::TUNABLES),
    ("sf_weather_bevy", sf_weather_bevy::TUNABLES),
    ("sf_sky::exposure", sf_sky_bevy::sf_sky::exposure::TUNABLES),
    ("sf_sky::fill", sf_sky_bevy::sf_sky::fill::TUNABLES),
    ("sf_sky::lamp_cache", sf_sky_bevy::sf_sky::lamp_cache::TUNABLES),
    ("sf_sky::local_shadows", sf_sky_bevy::sf_sky::local_shadows::TUNABLES),
    ("sf_sky::shadow_atlas", sf_sky_bevy::sf_sky::shadow_atlas::TUNABLES),
    ("sf_sky::sun_gate", sf_sky_bevy::sf_sky::sun_gate::TUNABLES),
    ("sf_sky::sun_step", sf_sky_bevy::sf_sky::sun_step::TUNABLES),
    ("sf_sky::cascade_hold", sf_sky_bevy::sf_sky::cascade_hold::TUNABLES),
    ("sf_sky_bevy::moon", sf_sky_bevy::MOON_TUNABLES),
    ("sf_sky_bevy::shadow_budget", sf_sky_bevy::SHADOW_BUDGET_TUNABLES),
    ("sf_sky_bevy::quality", sf_sky_bevy::quality::TUNABLES),
    ("sf_diag_bevy::crash", sf_diag_bevy::crash::TUNABLES),
    ("mw_devtools_bevy::perf_panel", crate::perf_panel::TUNABLES),
    ("mw_devtools_bevy::switch_probe", crate::switch_probe::TUNABLES),
    ("mw_devtools_bevy::perf::flip_ab", crate::perf::flip_ab::TUNABLES),
    ("mw_devtools_bevy::perf::console_ab", crate::perf::console_ab::TUNABLES),
    ("mw_environment_bevy::quality_tunables", mw_environment_bevy::quality_tunables::TUNABLES),
    ("mw_environment_bevy::look", mw_environment_bevy::look::TUNABLES),
    ("mw_environment_bevy::worldgen_water", mw_environment_bevy::worldgen_water::TUNABLES),
    ("sf_water::swim", mw_environment_bevy::swim::TUNABLES),
    ("sf_controller::body_turn", mw_walkers_bevy::walkers::TURN_TUNABLES),
    ("sf_anim_graph::foot", mw_walkers_bevy::walkers::FOOT_TUNABLES),
    ("sf_anim_graph::body", mw_walkers_bevy::walkers::BODY_TUNABLES),
    ("sf_anim_graph::join", mw_walkers_bevy::walkers::JOIN_TUNABLES),
    ("sf_controller::swim", mw_environment_bevy::swim::SPEED_TUNABLES),
    ("sf_action::swim", mw_environment_bevy::swim::STROKE_TUNABLES),
    ("sf_water::breath", mw_environment_bevy::breath::TUNABLES),
    ("sf_buoyancy_bevy", mw_environment_bevy::float::TUNABLES),
    ("mw_environment_bevy::float", mw_environment_bevy::float::CORPSE_TUNABLES),
    ("mw_environment_bevy::water_fx", mw_environment_bevy::water_fx::TUNABLES),
    ("sf_tunables::presets", sf_tunables::presets::TUNABLES),
    ("sf_ai_bevy::perception", sf_ai_bevy::perception::PERCEPTION_TUNABLES),
    ("sf_ai_bevy::concerns", sf_ai_bevy::concerns::CONCERN_TUNABLES),
    ("sf_ai_bevy::combat", sf_ai_bevy::combat::COMBAT_TUNABLES),
    ("sf_ai_bevy::fighter", sf_ai_bevy::fighter::FIGHTER_TUNABLES),
    ("sf_ai_bevy::link_cross", sf_ai_bevy::link_cross::TUNABLES),
    ("sf_ai_bevy::flight", sf_ai_bevy::flight::FLIGHT_TUNABLES),
    ("sf_anim::tint", sf_anim::tint::TUNABLES),
    ("sf_anim::foot_lock", sf_anim::foot_lock::TUNABLES),
    ("sf_ai_bevy::discovery", sf_ai_bevy::discovery::DISCOVER_TUNABLES),
    ("sf_ai_bevy::exec", sf_ai_bevy::exec::TUNABLES),
    ("sf_ai_bevy::alloc", sf_ai_bevy::alloc::ALLOC_TUNABLES),
    ("sf_ai_bevy::labels", sf_ai_bevy::labels::TUNABLES),
    ("sf_ai_bevy::slots", sf_ai_bevy::slots::TUNABLES),
    ("sf_ai_bevy::errand", sf_ai_bevy::errand::TUNABLES),
    ("sf_ai_bevy::follow", sf_ai_bevy::follow::TUNABLES),
    ("sf_ai_bevy::schedule", sf_ai_bevy::schedule::SCHEDULE_TUNABLES),
    ("sf_ai_bevy::logical", sf_ai_bevy::PROMOTE_TUNABLES),
    ("sf_ai_bevy::ambient", sf_ai_bevy::AMBIENT_TUNABLES),
    ("sf_crime_bevy", sf_crime_bevy::TUNABLES),
    ("sf_save_bevy", sf_save_bevy::TUNABLES),
    ("sf_death_bevy", sf_death_bevy::TUNABLES),
    ("mw_walkers_bevy::ambient", mw_walkers_bevy::ambient::SHELTER_TUNABLES),
    ("mw_walkers_bevy::in_view", mw_walkers_bevy::in_view::TUNABLES),
    ("mw_walkers_bevy::door_openers", mw_walkers_bevy::door_openers::SCHEDULE_TUNABLES),
    ("sf_crime_bevy::host", sf_crime_bevy::HOST_TUNABLES),
    ("sf_crime_bevy::challenge", sf_crime_bevy::CHALLENGE_TUNABLES),
    ("sf_crime_bevy::reports", sf_crime_bevy::REPORT_TUNABLES),
    ("sf_crime_bevy::pursuit", sf_crime_bevy::PURSUIT_TUNABLES),
    ("sf_crime_bevy::walk_report", sf_crime_bevy::WALK_TUNABLES),
    ("sf_crime_bevy::concern", sf_crime_bevy::CONCERN_TUNABLES),
    ("sf_crime_bevy::arrest", sf_crime_bevy::ARREST_TUNABLES),
    ("sf_crime_bevy::jail", sf_crime_bevy::JAIL_TUNABLES),
    ("sf_interaction_bevy", sf_interaction_bevy::TUNABLES),
    ("mw_interaction", mw_interaction::TUNABLES),
    ("mw_walkers_bevy::follow_doors", mw_walkers_bevy::follow_doors::TUNABLES),
    ("mw_walkers_bevy::head_track", mw_walkers_bevy::head_track::TUNABLES),
    ("mw_walkers_bevy::labels", mw_walkers_bevy::labels::TUNABLES),
    ("mw_walkers_bevy::stand_in", mw_walkers_bevy::stand_in::TUNABLES),
    ("mw_walkers_bevy::lamp_round", mw_walkers_bevy::lamp_round::TUNABLES),
    ("mw_walkers_bevy::light_inputs", mw_walkers_bevy::light_inputs::TUNABLES),
    ("mw_walkers_bevy::mannerism", mw_walkers_bevy::mannerism::TUNABLES),
    ("sf_interaction_bevy::mannerism", sf_interaction_bevy::mannerism::MANNERISM_TUNABLES),
    ("mw_walkers_bevy::noise_emitters", mw_walkers_bevy::noise_emitters::TUNABLES),
    ("mw_walkers_bevy::reactions", mw_walkers_bevy::reactions::TUNABLES),
    ("mw_walkers_bevy::relations", mw_walkers_bevy::relations::TUNABLES),
    ("mw_walkers_bevy::walkers", mw_walkers_bevy::walkers::TUNABLES),
    ("sf_nav_bevy::residency", mw_walkers_bevy::nav::RING_TUNABLES),
    ("sf_nav_bevy::arrival", mw_walkers_bevy::nav::ARRIVAL_TUNABLES),
    ("sf_nav_bevy::rebuild", mw_walkers_bevy::nav::REBUILD_TUNABLES),
    ("sf_nav_bevy::queries", mw_walkers_bevy::nav::QUERY_TUNABLES),
    ("sf_nav_bevy::corridor", mw_walkers_bevy::nav::CORRIDOR_TUNABLES),
    ("sf_nav_bevy::link_view", mw_walkers_bevy::nav::LINK_VIEW_TUNABLES),
    ("sf_nav_bake::area", mw_walkers_bevy::nav::AREA_BAKE_TUNABLES),
    ("sf_nav_bevy::free_place", mw_walkers_bevy::nav::FREE_PLACE_TUNABLES),
    ("sf_nav_bake::links", mw_walkers_bevy::nav::LINK_BAKE_TUNABLES),
    ("mw_ai::nav", mw_walkers_bevy::nav::DOOR_APPROACH_TUNABLES),
    ("sf_nav_bake::routes", mw_walkers_bevy::nav::ROUTE_BAKE_TUNABLES),
    ("sf_texture::stream", sf_texture::stream::TUNABLES),
    ("sf_rpg", mw_rpg_bevy::dialogue::RPG_TUNABLES),
    ("sf_rpg_ui", mw_rpg_bevy::dialogue::RPG_UI_TUNABLES),
    ("mw_rpg_bevy::dialogue", mw_rpg_bevy::dialogue::TUNABLES),
    ("mw_script", mw_script::SCRIPT_TUNABLES),
    ("mw_rpg_bevy::dialogue::spellmaking", mw_rpg_bevy::dialogue::spellmaking::TUNABLES),
    ("mw_rpg_bevy::item_drop", mw_rpg_bevy::item_drop::TUNABLES),
    ("mw_rpg_bevy::alchemy", mw_rpg_bevy::alchemy::TUNABLES),
    ("mw_rpg_bevy::chargen_figure", mw_rpg_bevy::chargen_figure::TUNABLES),
    ("mw_rpg_bevy::rest", mw_rpg_bevy::rest::TUNABLES),
    ("mw_rpg_bevy::self_repair", mw_rpg_bevy::self_repair::TUNABLES),
    ("mw_rpg_bevy::cast", mw_rpg_bevy::cast::readied::TUNABLES),
    ("mw_rpg_bevy::cast::items", mw_rpg_bevy::cast::items::TUNABLES),
    ("mw_rpg_bevy::wear", mw_rpg_bevy::wear::TUNABLES),
    ("mw_rpg_bevy::cast::strikes", mw_rpg_bevy::cast::strikes::TUNABLES),
    ("mw_rpg_bevy::cast::souls", mw_rpg_bevy::cast::souls::TUNABLES),
    ("mw_rpg_bevy::worn", mw_rpg_bevy::worn::TUNABLES),
    ("mw_rpg_bevy::cast::bolts", mw_rpg_bevy::cast::bolts::TUNABLES),
    ("mw_rpg_bevy::cast::bolt_look", mw_rpg_bevy::cast::bolt_look::TUNABLES),
    ("sf_rpg::level_up", mw_rpg_bevy::level_up::TUNABLES),
    ("mw_player_bevy::dummy", mw_player_bevy::dummy::TUNABLES),
    ("sf_held_page_bevy", mw_player_bevy::held_page::TUNABLES),
    ("mw_player_bevy::sneak_use", mw_player_bevy::sneak_use::TUNABLES),
    ("mw_player_bevy::console_pick", mw_player_bevy::console_pick::TUNABLES),
    ("sf_ui::legend", mw_rpg_bevy::feel::LEGEND_TUNABLES),
    ("mw_player_bevy::ladder_climb", mw_player_bevy::ladder_climb::TUNABLES),
    ("sf_ui::backdrop", mw_rpg_bevy::player_options::BACKDROP_TUNABLES),
    ("sf_ui::hud_layout", mw_player_bevy::hud::HUD_TUNABLES),
    ("sf_ui_screens::chargen_screen", mw_rpg_bevy::chargen_screen::CHARGEN_TUNABLES),
    ("sf_ui_screens::stealth_eye", mw_player_bevy::hud::STEALTH_EYE_TUNABLES),
    ("sf_ui::main_menu", mw_rpg_bevy::player_options::MAIN_MENU_TUNABLES),
    ("mw_boot_bevy::first_start", mw_rpg_bevy::player_options::SETUP_TUNABLES),
    ("sf_ui::progress", mw_rpg_bevy::player_options::PROGRESS_TUNABLES),
    ("sf_ui_screens::start_page", mw_rpg_bevy::player_options::START_TUNABLES),
    ("sf_ui::sizes", mw_rpg_bevy::player_options::SIZE_TUNABLES),
    ("sf_ui::theme", mw_rpg_bevy::player_options::THEME_TUNABLES),
    ("mw_player_bevy::use_gesture", mw_player_bevy::use_gesture::TUNABLES),
    ("sf_ui::motion", mw_rpg_bevy::feel::MOTION_TUNABLES),
    ("sf_ui::page", mw_rpg_bevy::feel::PAGE_TUNABLES),
    ("sf_ui::scroll", mw_rpg_bevy::feel::SCROLL_TUNABLES),
    ("sf_ui::turn", mw_rpg_bevy::feel::TURN_TUNABLES),
    ("sf_ui_inventory", mw_rpg_bevy::inventory_ui::INVENTORY_TUNABLES),
    ("sf_combat", sf_combat::ALL_TUNABLES),
    ("mw_combat", mw_combat::ALL_TUNABLES),
    ("sf_camera::aim", sf_camera_bevy::AIM_TUNABLES),
    ("sf_camera::player", sf_camera_bevy::PLAYER_VIEW_TUNABLES),
    ("sf_camera::talk", sf_camera_bevy::TALK_TUNABLES),
    ("sf_camera::eye", sf_camera_bevy::EYE_TUNABLES),
    ("sf_camera::feel", sf_camera_bevy::FEEL_TUNABLES),
    ("sf_camera::edges", sf_camera_bevy::EDGE_TUNABLES),
    ("sf_action::view", sf_action_bevy::VIEW_FACING_TUNABLES),
    ("sf_action::input", sf_action_bevy::INPUT_TUNABLES),
    ("sf_travel", sf_travel::TUNABLES),
    ("sf_map", sf_map::TUNABLES),
    ("mw_rpg::travel", mw_rpg::travel::TUNABLES),
    ("mw_bake::nav::routes", mw_walkers_bevy::nav::ROUTE_JOIN_TUNABLES),
    ("sf_nav::world_graph", mw_walkers_bevy::nav::TRAVERSE_TUNABLES),
    ("sf_anim_graph::style", mw_walkers_bevy::walkers::STYLE_TUNABLES),
    ("sf_anim::distance", sf_anim::DISTANCE_TUNABLES),
    ("sf_anim::pelvis_fit", sf_anim::PELVIS_FIT_TUNABLES),
    ("sf_controller::mover", sf_controller::MOVER_TUNABLES),
    ("sf_sky::night", sf_sky_bevy::sf_sky::MOON_GLOW_TUNABLES),
    ("sf_map_bake", mw_rpg_bevy::map_ui::MAP_BAKE_TUNABLES),
];

/// Every [`CATALOG`] def registered in a fresh store (defaults only): the source of
/// `bevyrrowind tunables --md` / `--json`. A def listed twice is registered once.
pub fn catalog_store() -> Result<sf_tunables::Tunables, String> {
    let mut store = sf_tunables::Tunables::default();
    for (krate, def) in catalog_defs() {
        if store.id(def.name()).is_none() {
            store.register_any(def).map_err(|e| format!("{krate}: {}: {e}", def.name()))?;
        }
    }
    Ok(store)
}

/// The index `bevyrrowind tunables --md` writes: a generated header, the catalog's dump table, then the graphics preset
/// levels (the builtin mod's `sf.tunable_preset` records, this build's capabilities).
pub fn index_markdown() -> Result<String, String> {
    let store = catalog_store()?;
    let crates: Vec<&str> = CATALOG.iter().map(|(k, _)| *k).collect();
    Ok(format!(
        "# Tunables index\n\n\
         Generated by `bevyrrowind tunables --md` (a local copy, not in git: do not edit; run it again for the current one). \
         Every tunable a crate declares in its `TUNABLES` list ({}), at its default: set one for a run with \
         `--set name=value` or a `--tunables <file.toml>`, live in the console (`<name> <value>`, `help <name>`, \
         `tunables diff`). Spec: `superfargoth/docs/specs/tunables.md`.\n\n{}\n{}",
        crates.join(", "),
        store.dump_markdown(),
        levels_markdown(&store)
    ))
}

/// The value each graphics preset level writes, per `sg.*` group (the `Preset` layer; switch with
/// `preset <level>`, `set sg.<group> <level>`, the options menu's Graphics page).
fn levels_markdown(store: &sf_tunables::Tunables) -> String {
    use sf_tunables::presets::{LEVELS, MergedPresets, PresetBook};
    let db = mw_environment_bevy::shadow_tunables::base_records();
    let records = sf_tunables_bevy::presets::preset_records(db);
    let merged = MergedPresets::merge(records.iter().map(|(r, m)| (r, m)), mw_environment_bevy::render::capabilities());
    let (book, _) = PresetBook::build(store, &merged);
    let mut out = format!(
        "## Graphics preset levels\n\n\
         `sf.graphics_preset` sets every `sg.*` group to its level; each group writes these values at the `Preset` \
         layer (records: `bevyrrowind/base/records/graphics_presets.ron`; this build: {}).\n\n\
         | group | tunable | {} |\n|---|---|{}\n",
        if cfg!(feature = "dlss") { "with DLSS" } else { "without DLSS" },
        LEVELS.join(" | "),
        "---|".repeat(LEVELS.len())
    );
    for driver in book.drivers.iter().filter(|d| d.levels.iter().all(|l| l.values.iter().all(|m| !m.driver))) {
        let mut names: Vec<&str> = driver.levels.iter().flat_map(|l| l.values.iter().map(|m| m.name.as_str())).collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            let cells: Vec<String> = LEVELS
                .iter()
                .map(|level| {
                    let value = driver.level(level).and_then(|l| l.values.iter().find(|m| m.name == name));
                    value.map_or_else(|| "-".to_owned(), |m| m.value.to_string())
                })
                .collect();
            let _ = writeln!(out, "| `{}` | `{name}` | {} |", driver.name, cells.join(" | "));
        }
    }
    out
}

/// `bevyrrowind tunables --json`: the catalog's dump rows.
pub fn index_json() -> Result<String, String> {
    Ok(sf_tunables_bevy::brp::rows_json(&catalog_store()?))
}

static USER_FILE: OnceLock<PathBuf> = OnceLock::new();

/// Names the user dev file (`<user data>/tunables.toml`); the app calls it once, for interactive
/// commands only. Benchmark runs ignore it whatever is set ([`run_overrides`]).
pub fn set_user_file(path: PathBuf) {
    let _ = USER_FILE.set(path);
}

/// The user dev file named by [`set_user_file`], if any.
pub fn user_file() -> Option<&'static Path> {
    USER_FILE.get().map(PathBuf::as_path)
}

/// Checks a `--set` value before the perf harness starts any run: its shape, `name=value`, and for a tunable of the
/// [`CATALOG`] the value itself. A name the catalog does not have (a feature switch) is left to the game.
pub fn check_set(arg: &str) -> Result<(), String> {
    let set = parse_set(arg).map_err(|e| e.to_string())?;
    check_value(&set.name, &set.value).map_err(|e| format!("--set {arg}: {e}"))
}

/// Refuses a value text that tunable `name` of the [`CATALOG`] does not take.
pub fn check_value(name: &str, value: &str) -> Result<(), String> {
    let mut store = catalog_store()?;
    let Some(id) = store.id(name) else { return Ok(()) };
    store.set_text_by(id, value, SetBy::CommandLine).map(|_| ())
}

/// A run's override sets, weakest first: the user dev file (interactive runs only: `bench` false,
/// and only if it exists), each `--tunables` file in order, then `--set` (on the same layer a
/// later set wins). A bad `--set`, an unreadable or malformed file is an error.
pub fn run_overrides(set: &[String], files: &[PathBuf], bench: bool, user_file: Option<&Path>) -> Result<Vec<OverrideSet>, String> {
    let mut sets = Vec::new();
    let read = |path: &Path| -> Result<Vec<sf_tunables_bevy::overrides::Override>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("--tunables {}: {e}", path.display()))?;
        parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))
    };
    if let Some(path) = user_file.filter(|p| !bench && p.is_file()) {
        sets.push(OverrideSet { origin: format!("user file {}", path.display()), overrides: read(path)? });
    }
    for path in files {
        sets.push(OverrideSet { origin: format!("file {}", path.display()), overrides: read(path)? });
    }
    if !set.is_empty() {
        let overrides = set.iter().map(|a| parse_set(a).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        sets.push(OverrideSet { origin: "--set".to_owned(), overrides });
    }
    Ok(sets)
}

/// The store of a command without a window (`bevyrrowind bake`): the [`CATALOG`] at its defaults, then `sets`.
/// An unknown name or a bad value is an error, as in a run.
pub fn store_with(sets: &[OverrideSet]) -> Result<sf_tunables::Tunables, String> {
    let mut store = catalog_store()?;
    for s in sets {
        let refused = apply_overrides(&mut store, &s.overrides, SetBy::CommandLine, Some(&s.origin));
        if let Some(r) = refused.first() {
            return Err(format!("{}: tunable override refused: {r}", s.origin));
        }
    }
    Ok(store)
}

/// The run's overrides, the refusal check, the catalog check and (benchmarks) the report section.
pub(super) fn add(app: &mut App, sets: Vec<OverrideSet>, bench: bool) {
    // What the start before the game reads, in an app of its own: the player's file may name it, so every app that reads the file knows it.
    use mw_rpg_bevy::player_options::{PROGRESS_TUNABLES, SETUP_TUNABLES, START_TUNABLES};
    for known in [SETUP_TUNABLES, START_TUNABLES, PROGRESS_TUNABLES] {
        app.register_tunables(known);
    }
    // Plugin order is `finish` order: apply, then check.
    app.add_plugins((CommandLineOverrides(sets), FailOnRefusals));
    if bench {
        app.add_systems(Update, record_tunables);
    }
}

/// Fails the run when an override was refused (`--set`, a tunables file, an env alias): logs every
/// refusal and exits with code 2 before the first frame. Add after [`CommandLineOverrides`].
pub struct FailOnRefusals;

impl Plugin for FailOnRefusals {
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        let world = app.world();
        if let Some(tunables) = world.get_resource::<Tunables>() {
            for name in uncatalogued(tunables) {
                warn!("tunable {name} is declared but not in mw_devtools_bevy::perf::tunables::CATALOG: `bevyrrowind tunables --md` won't list it");
            }
        }
        let Some(refused) = world.get_resource::<OverrideRefusals>().filter(|r| !r.0.is_empty()) else { return };
        for r in &refused.0 {
            error!("tunable override refused: {r}");
            eprintln!("error: tunable override refused: {r}");
        }
        eprintln!("error: {} tunable override(s) refused; fix the name or value (`bevyrrowind tunables --md` lists them)", refused.0.len());
        sf_diag_bevy::sf_diag::crash::exit(2);
    }
}

/// Every catalogued def: the [`CATALOG`] slices, then the live A/B switches' tunables
/// (`live_switches::LIVE`, built per row, so not a `TUNABLES` slice of their own).
pub fn catalog_defs() -> impl Iterator<Item = (&'static str, &'static dyn AnyDef)> {
    let listed = CATALOG.iter().flat_map(|(krate, defs)| defs.iter().map(move |d| (*krate, *d)));
    let live = crate::live_switches::LIVE.iter().map(|row| ("mw_devtools_bevy::live_switches", row.def as &'static dyn AnyDef));
    listed.chain(live)
}

/// Registered tunables declared with `def!` (they carry a source location) that no catalogued list
/// holds ([`catalog_defs`]). Console variables (no location) are not defs.
fn uncatalogued(tunables: &sf_tunables::Tunables) -> Vec<String> {
    tunables
        .iter()
        .filter(|(_, t)| t.meta().location.is_some())
        .filter(|(_, t)| !catalog_defs().any(|(_, d)| d.name() == t.name()))
        .map(|(_, t)| t.name().to_owned())
        .collect()
}

/// `name=value (layer: note)` for every tunable not at its default, sorted; `none` when all are.
pub fn non_default_label(tunables: &sf_tunables::Tunables) -> String {
    let parts: Vec<String> = tunables
        .rows()
        .into_iter()
        .filter(|r| r.set_by != SetBy::Default.describe())
        .map(|r| match r.note {
            Some(n) => format!("{}={} ({}: {n})", r.name, r.value, r.set_by),
            None => format!("{}={} ({})", r.name, r.value, r.set_by),
        })
        .collect();
    if parts.is_empty() { "none".to_owned() } else { parts.join("; ") }
}

/// Keeps the report's [`TUNABLES_META`] current (it is written at the end of the run).
fn record_tunables(tunables: Option<Res<Tunables>>, settings: Option<ResMut<DiagSettings>>, mut seen: Local<Option<u64>>) {
    let (Some(tunables), Some(mut settings)) = (tunables, settings) else { return };
    if *seen == Some(tunables.revision()) {
        return;
    }
    *seen = Some(tunables.revision());
    let label = non_default_label(&tunables);
    if *seen == Some(0) || settings.meta.get(TUNABLES_META) != Some(&label) {
        info!("tunables not at default: {label}");
    }
    settings.meta.insert(TUNABLES_META.to_owned(), label);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mw-tunables-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(USER_FILE_NAME);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_bench_run_ignores_the_user_dev_file() {
        let user = temp("bench", "shadow.lamp.count = 4\n");
        let interactive = run_overrides(&[], &[], false, Some(&user)).unwrap();
        assert_eq!(interactive.len(), 1);
        assert!(interactive[0].origin.starts_with("user file "));
        assert_eq!(interactive[0].overrides[0].name, "shadow.lamp.count");
        assert!(run_overrides(&[], &[], true, Some(&user)).unwrap().is_empty());
        // Passed explicitly, a bench run reads it.
        let explicit = run_overrides(&[], std::slice::from_ref(&user), true, Some(&user)).unwrap();
        assert_eq!(explicit.len(), 1);
        assert!(explicit[0].origin.starts_with("file "));
        // A missing user file is no error.
        assert!(run_overrides(&[], &[], false, Some(Path::new("no/such/tunables.toml"))).unwrap().is_empty());
    }

    #[test]
    fn sets_come_last_and_bad_ones_are_errors() {
        let file = temp("order", "[select]\ngate = true\n");
        let sets = run_overrides(&["select.gate=off".into()], std::slice::from_ref(&file), false, None).unwrap();
        assert_eq!(sets.iter().map(|s| s.origin.split(' ').next().unwrap()).collect::<Vec<_>>(), ["file", "--set"]);
        assert_eq!(sets[1].overrides[0].value, "off");
        assert!(run_overrides(&["select.gate".into()], &[], false, None).unwrap_err().contains("expected name=value"));
        let bad = temp("bad", "not toml = = 1\n");
        assert!(run_overrides(&[], &[bad], false, None).is_err());
    }

    /// `bevyrrowind bake --set bake.chains_at_once=1`: one chain after another.
    #[test]
    fn a_bake_takes_how_many_chains_run_at_once() {
        let store = |args: &[String]| store_with(&run_overrides(args, &[], true, None).unwrap());
        let at_once = |args: &[String]| store(args).map(|s| s.read(s.id_of(&sf_bake::CHAINS_AT_ONCE).unwrap()));
        assert_eq!(at_once(&[]), Ok(sf_bake::CHAINS_AT_ONCE.default_value()));
        assert_eq!(at_once(&["bake.chains_at_once=1".into()]), Ok(1));
    }

    /// `bevyrrowind bake --set` reaches the link bake, and a misspelt name stops it.
    #[test]
    fn a_bake_reads_its_sets_from_the_catalog() {
        let store = |arg: &str| store_with(&run_overrides(&[arg.into()], &[], true, None).unwrap());
        let on = store("ai.nav.link.enabled=true").unwrap();
        assert!(on.flag(on.id("ai.nav.link.enabled").unwrap()));
        assert!(!store_with(&[]).unwrap().flag(on.id("ai.nav.link.enabled").unwrap()));
        assert!(store("ai.nav.link.enable=true").unwrap_err().contains("no such tunable"));
        assert!(store("ai.nav.link.enabled=maybe").is_err());
    }

    #[test]
    fn the_catalog_registers_and_every_tunable_is_listed_once() {
        let store = catalog_store().unwrap();
        assert!(store.len() >= CATALOG.len());
        assert!(uncatalogued(&store).is_empty());
        assert_eq!(non_default_label(&store), "none");
        assert!(["map.hand.enabled", "journal.hand.enabled"].iter().all(|name| store.id(name).is_some()));
    }

    /// AI48: the AI perception, light and noise tunables the game registers are catalogued.
    #[test]
    fn the_catalog_lists_the_ai_perception_light_and_noise_tunables() {
        const PERCEPTION: &[&str] = &[
            "sight_range_m", "lose_sight_range_m", "near_m", "keep_m", "central_half_deg", "peripheral_half_deg",
            "peripheral_mul", "rate", "skip_gain", "sight_period_s", "tier1_period_s", "max_rays_per_tick",
            "sight_cache_s", "cache_move_m", "search_ttl_s", "search_error_m", "search_widen_mps",
            "search_ring_points", "search_look_half_deg", "search_uncertain_mul", "search_inner_frac",
            "closed_door_m", "light_search_m", "light_rays", "dark_threshold", "roof_sky_mul", "light_falloff_exp",
            "noise_max_hops",
        ];
        const AWARENESS: &[&str] = &[
            "curious", "suspicious", "searching", "band_hysteresis", "alert_hold_s", "decay_delay_s",
            "decay_curious", "decay_suspicious", "decay_searching", "noise_gain", "noise_cap", "noise_confidence",
            "asleep_wake_m", "groggy_s", "max_entries", "distraction_ttl_s", "alert_alertness", "groggy_alertness",
            "notify_speed_mps", "notify_react_s", "notify_confidence_mul", "notify_max_hops",
        ];
        const LIGHT: &[&str] = &[
            "sky_dark_lux", "sky_day_lux", "interior_ambient_ref", "source_lift_m", "lamp_intensity", "twilight_horizon_lux",
            "twilight_civil_lux",
        ];
        const NOISE: &[&str] = &[
            "sneak_step_m", "walk_step_m", "run_step_m", "sprint_step_m", "sneak_stride_m", "walk_stride_m",
            "run_stride_m", "sprint_stride_m", "land_min_drop_m", "land_base_m", "land_per_drop", "land_max_m",
        ];
        let store = catalog_store().unwrap();
        let groups = [("ai.perception.", PERCEPTION), ("ai.awareness.", AWARENESS), ("mw.ai.light.", LIGHT), ("mw.ai.noise.", NOISE)];
        for (prefix, keys) in groups {
            for key in keys {
                let name = format!("{prefix}{key}");
                assert!(store.id(&name).is_some(), "{name} is not in CATALOG");
            }
        }
        // One of each list a run of 2026-12-23 reported missing.
        for name in [
            "ai.exec.stuck_timeout_s", "mw.ai.wander.walk_slack_s", "ai.shelter.cover_rays", "ai.tier.promote_per_tick", "mw.ai.view.max_m",
            "mw.nav.door_approach_m", "groundcover.statics.reach_m", "sky.lightning.flash_max", "sky.moon.sky_scatter",
        ] {
            assert!(store.id(name).is_some(), "{name} is not in CATALOG");
        }
    }

    /// TUN-W: every def of the water and swim lane's lists is catalogued (so `bevyrrowind tunables
    /// --md` and the console list it).
    #[test]
    fn the_catalog_lists_every_water_and_swim_tunable() {
        let store = catalog_store().unwrap();
        let missing: Vec<String> = mw_environment_bevy::water::LANE_TUNABLES
            .iter()
            .flat_map(|(list, defs)| defs.iter().map(move |d| (*list, d.name())))
            .filter(|(_, name)| store.id(name).is_none())
            .map(|(list, name)| format!("{list}: {name}"))
            .collect();
        assert!(missing.is_empty(), "not in CATALOG: {missing:?}");
    }

    /// IN-TUN (BG-135): every def of the interaction lists (`interact.*`, `mw.interact.*`,
    /// `mw.rules.interaction.*`) is catalogued.
    #[test]
    fn the_catalog_lists_every_interaction_tunable() {
        let store = catalog_store().unwrap();
        let missing: Vec<&str> = sf_interaction_bevy::TUNABLES
            .iter()
            .chain(mw_interaction::TUNABLES)
            .map(|d| d.name())
            .filter(|name| store.id(name).is_none())
            .collect();
        assert!(missing.is_empty(), "not in CATALOG: {missing:?}");
    }

    /// A refused value would end the run (here: the test program).
    #[test]
    fn a_players_own_value_for_the_start_page_does_not_end_the_game() {
        let user = temp("start", "ui.setup.start_page = true\nui.setup.mods_settle_s = 2.0\nui.setup.known_after_s = 9.0\n");
        let mut app = App::new();
        app.add_plugins(sf_tunables_bevy::TunablesPlugin);
        add(&mut app, run_overrides(&[], &[], false, Some(&user)).unwrap(), false);
        app.finish();
        assert!(app.world().resource::<OverrideRefusals>().0.is_empty());
        let tunables = app.world().resource::<Tunables>();
        assert!(tunables.flag(tunables.id("ui.setup.start_page").unwrap()));
        assert!(!catalog_store().unwrap().flag(catalog_store().unwrap().id("ui.setup.start_page").unwrap()), "off as shipped");
    }

    #[test]
    fn a_refused_set_is_collected_for_the_run_to_fail() {
        let mut app = App::new();
        app.add_plugins(CommandLineOverrides(run_overrides(&["select.gat=on".into(), "select.gate=maybe".into()], &[], true, None).unwrap()));
        app.world_mut().get_resource_or_init::<Tunables>().register_all(sf_world::TUNABLES).unwrap();
        app.finish();
        let refused = &app.world().resource::<OverrideRefusals>().0;
        assert_eq!(refused.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["select.gat", "select.gate"]);
        let tunables = app.world().resource::<Tunables>();
        assert_eq!(non_default_label(tunables), "none");
    }
}
