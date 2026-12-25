//! The difficulty and assist settings (C28c, combat-difficulty.md "Settings (options screen)").
//!
//! Data only, no screen code: [`records`] are `ui.setting` records on the options screen's
//! "gameplay" page (`sf_ui_screens::options` builds the rows): [`DIFFICULTY_KEY`] (a choice over
//! the [`CombatDifficulty`] table's ids, default the table's default) and the assist toggles
//! ([`SLOW_WINDUPS_KEY`], [`WIDE_PARRY_KEY`], [`EARLY_BUFFER_KEY`]; off by default). The wide
//! perfect-dodge toggle joins them when perfect dodge exists (C26). The enemy bar toggles
//! ([`ENEMY_BARS_KEY`], on; [`POISE_KEY`], off; group `hud`, C30) feed [`CombatHudSettings`]
//! through [`hud_from_settings`]. Owner `sf`: values are kept
//! in the profile's `[settings.sf]`, never in a save.
//!
//! [`CombatSettingsPlugin`] adds the rows to the registry and the settings store once every
//! plugin is built (`cleanup`, as the game's advanced page), then [`difficulty_from_settings`]
//! turns the store into [`CombatData::difficulty`], each player's [`CombatAssists`] and the
//! early-buffer ticks of its `CharacterParams` in `PostUpdate`, the frame the store changes (or a
//! player appears). Without a settings store nothing is set: no damage scaling, no assists.

use std::fmt::Write as _;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use sf_action_bevy::{ActionCharacter, PlayerControls};
use sf_combat::difficulty::{AssistTuning, Assists, DifficultyRow, DifficultyTable, buffer_early_ticks};
use sf_records::{RecordDb, RecordFormat};
use sf_ui::{SettingValue, SettingsStore, UiRegistry};
use sf_ui_bevy::{UiRegistryRes, UiSettingsStore};

use crate::CombatData;
use crate::bars::CombatHudSettings;

/// The options page the rows sit on (`set-page-gameplay`).
pub const PAGE: &str = "gameplay";
/// The difficulty choice (option ids: the table's row ids).
pub const DIFFICULTY_KEY: &str = "sf.combat_difficulty";
/// Assist: enemy windups aimed at this player play slower.
pub const SLOW_WINDUPS_KEY: &str = "sf.combat_assist_slow_windups";
/// Assist: a wider parry window.
pub const WIDE_PARRY_KEY: &str = "sf.combat_assist_wide_parry";
/// Assist: a press just before a move accepts input is kept.
pub const EARLY_BUFFER_KEY: &str = "sf.combat_assist_early_buffer";
/// HUD: the enemy target and boss bars (C30, combat-hud.md; default on).
pub const ENEMY_BARS_KEY: &str = "sf.combat_hud_enemy_bars";
/// HUD: the poise (stance) meter under the enemy bars (C30; default off).
pub const POISE_KEY: &str = "sf.combat_hud_poise";

/// The difficulty table and assist strengths the settings pick from. Defaults: the shipped table
/// and the `combat.assist.*` tunables' defaults.
#[derive(Resource, Clone, Debug)]
pub struct CombatDifficulty {
    pub table: DifficultyTable,
    /// `combat.assist.*`, live by `tuning.rs`.
    pub assist: AssistTuning,
    /// Players have the early buffer whatever their option says (`combat.assist.early_buffer.enabled`, live as well).
    pub early_buffer: bool,
}

impl Default for CombatDifficulty {
    fn default() -> Self {
        Self { table: DifficultyTable::builtin(), assist: AssistTuning::default(), early_buffer: false }
    }
}

/// A player character's assist toggles, from the settings (never saved in the game). The combat
/// systems that grow assist behaviour (C6e windups, C2d parry, C26 dodge) read it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CombatAssists(pub Assists);

/// The page's `ui.setting` records (TOML), the difficulty options from `table`.
pub fn records(table: &DifficultyTable) -> String {
    let options: Vec<String> = table.rows.iter().map(|r| format!("{:?}", r.id)).collect();
    let mut out = format!(
        "[[define]]\nkind = \"ui.setting\"\nid = \"{DIFFICULTY_KEY}\"\nvalue = {{ label = \"set-combat-difficulty\", description = \"set-combat-difficulty-desc\", page = \"{PAGE}\", group = \"difficulty\", kind = {{ Choice = {{ default = {:?}, options = [{}] }} }} }}\n",
        table.default,
        options.join(", "),
    );
    for (key, label) in [
        (SLOW_WINDUPS_KEY, "set-combat-assist-slow-windups"),
        (WIDE_PARRY_KEY, "set-combat-assist-wide-parry"),
        (EARLY_BUFFER_KEY, "set-combat-assist-early-buffer"),
    ] {
        let _ = write!(
            out,
            "\n[[define]]\nkind = \"ui.setting\"\nid = \"{key}\"\nvalue = {{ label = \"{label}\", description = \"{label}-desc\", page = \"{PAGE}\", group = \"assists\", kind = {{ Bool = {{ default = false }} }} }}\n"
        );
    }
    let hud = CombatHudSettings::default();
    for (key, label, default) in [(ENEMY_BARS_KEY, "set-combat-hud-enemy-bars", hud.enemy_bars), (POISE_KEY, "set-combat-hud-poise", hud.poise)] {
        let _ = write!(
            out,
            "\n[[define]]\nkind = \"ui.setting\"\nid = \"{key}\"\nvalue = {{ label = \"{label}\", description = \"{label}-desc\", page = \"{PAGE}\", group = \"hud\", kind = {{ Bool = {{ default = {default} }} }} }}\n"
        );
    }
    out
}

/// The page's settings as a registry (for `UiRegistry::extend_settings` and
/// `SettingsStore::add_settings`).
///
/// # Panics
/// If the records don't parse (a table id that is not a plain string would): the table is
/// checked at load, so this is a bug.
pub fn registry(table: &DifficultyTable) -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    // The source names the owner: `sf` (sf_ui's framework owner) keeps the values in
    // `[settings.sf]` beside the framework's built-ins, as the `sf.` keys say.
    let base = db.add_source("sf", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, &records(table), RecordFormat::Toml).expect("combat settings records");
    assert!(outcome.errors.is_empty(), "combat settings: {:?}", outcome.errors);
    let (registry, conflicts) = UiRegistry::build(&db);
    assert!(conflicts.is_empty(), "combat settings: {conflicts:?}");
    registry
}

/// The difficulty row and assists `store` holds (a missing or unknown id: the table's default
/// row; a missing toggle: off).
pub fn from_store(store: &SettingsStore, table: &DifficultyTable) -> (DifficultyRow, Assists) {
    let id = match store.get(DIFFICULTY_KEY) {
        Some(SettingValue::Text(id)) => id.as_str(),
        _ => table.default.as_str(),
    };
    let on = |key| store.get_bool(key).unwrap_or(false);
    let assists = Assists { slow_windups: on(SLOW_WINDUPS_KEY), wide_parry: on(WIDE_PARRY_KEY), wide_dodge: false, early_buffer: on(EARLY_BUFFER_KEY) };
    (table.row(id).clone(), assists)
}

/// Registers the rows and runs the bridge (add after `SfUiPlugin` and the combat plugin).
pub struct CombatSettingsPlugin;

impl Plugin for CombatSettingsPlugin {
    fn build(&self, app: &mut App) {
        crate::tuning::add(app);
        app.init_resource::<CombatDifficulty>()
            .init_resource::<CombatData>()
            .init_resource::<CombatHudSettings>()
            .add_systems(PostUpdate, (difficulty_from_settings, hud_from_settings.before(crate::bars::update_enemy_bars)));
    }

    fn cleanup(&self, app: &mut App) {
        let world = app.world_mut();
        let page = registry(&world.resource::<CombatDifficulty>().table);
        if let Some(mut ui) = world.get_resource_mut::<UiRegistryRes>() {
            ui.0.extend_settings(&page);
        }
        // Kept changed (no bypass): the bridge's first run reads the saved values.
        if let Some(mut store) = world.get_resource_mut::<UiSettingsStore>() {
            for issue in store.0.add_settings(&page) {
                bevy_log::warn!("combat settings: {issue:?}");
            }
        }
    }
}

/// Copies the settings into [`CombatData::difficulty`] and [`CombatData::assist`], each player's [`CombatAssists`] and its
/// early-buffer ticks, when the store or the table changed or a player appeared.
pub fn difficulty_from_settings(
    store: Option<Res<UiSettingsStore>>,
    difficulty: Res<CombatDifficulty>,
    mut data: ResMut<CombatData>,
    mut players: Query<(Entity, &mut ActionCharacter, Option<&mut CombatAssists>), With<PlayerControls>>,
    added: Query<(), Added<PlayerControls>>,
    mut commands: Commands,
) {
    let Some(store) = store else { return };
    if !store.is_changed() && !difficulty.is_changed() && added.is_empty() {
        return;
    }
    let (row, mut assists) = from_store(&store.0, &difficulty.table);
    assists.early_buffer |= difficulty.early_buffer;
    if data.difficulty.as_ref() != Some(&row) {
        data.difficulty = Some(row);
    }
    if data.assist != difficulty.assist {
        data.assist = difficulty.assist;
    }
    let early = buffer_early_ticks(assists, &difficulty.assist);
    for (entity, mut character, current) in &mut players {
        if character.params.accept_early_ticks != early {
            character.params.accept_early_ticks = early;
        }
        match current {
            Some(mut current) if current.0 != assists => current.0 = assists,
            Some(_) => {}
            None => {
                commands.entity(entity).insert(CombatAssists(assists));
            }
        }
    }
}

/// The enemy bar toggles `store` holds (a missing toggle: its default).
pub fn hud_from_store(store: &SettingsStore) -> CombatHudSettings {
    let d = CombatHudSettings::default();
    CombatHudSettings { enemy_bars: store.get_bool(ENEMY_BARS_KEY).unwrap_or(d.enemy_bars), poise: store.get_bool(POISE_KEY).unwrap_or(d.poise) }
}

/// Copies the enemy bar toggles into [`CombatHudSettings`] when the store changed (before the
/// view-model, so a toggle shows the same frame).
#[allow(clippy::needless_pass_by_value)]
pub fn hud_from_settings(store: Option<Res<UiSettingsStore>>, mut hud: ResMut<CombatHudSettings>) {
    let Some(store) = store else { return };
    if store.is_changed() {
        hud.set_if_neq(hud_from_store(&store.0));
    }
}
