//! The character window's host (ui-adapter.md U-P7): the player's sheet as `sf_ui_screens::sheet_screen` rows. Which
//! stats, in which sections: `sf.stats.section` records (`records/character_sheet.ron`); names: the stat table's GMSTs.
//! Opened by the pause menu ([`CharacterOpen`]); the `character` action, which has no default input, opens and closes it
//! once the player binds it. The world pauses.
//! It opens only on a living game: a player sheet exists, no menu or message box is open (the main menu and the creation
//! screen are menus) and no loading screen covers the world.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::{Action, ActionEvents};
use bevy_log::warn;
use mw_controls_bevy::CharacterAction;
use mw_game_core::player::HOST_KEY;
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::page::SheetSection;
use sf_stats_bevy::sf_stats::{SheetRead, StatDef, StatIdx, StatOwner};
use sf_stats_bevy::{StatIndex, Stats};
use sf_ui::{FluentArgs, FluentValue, Layer, Localizer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{LoadingScreen, ScreenSystems, SheetRow, SheetScreen, SheetScreenModel, SheetSectionView, SheetTone};
use tes3::esp::{Birthsign, Class, GameSetting, GameSettingValue, Race};

use crate::chargen::PlayerIdentity;
use crate::stats::MwStats;

/// The window's screen id.
pub const CHARACTER: &str = "character";

const SCREENS: &str = r#"
[[define]]
kind = "ui.screen"
id = "character"
value = { layer = "Menu", pause = "WhileOpen", implementation = { Template = "character" } }
"#;

/// Opens the window (the pause menu's entry).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterOpen;

/// Registers the host (without stats nothing opens).
pub fn add(app: &mut App) {
    app.add_message::<CharacterOpen>();
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>).and_then(resource_exists::<MwStats>);
    app.add_systems(Update, (toggle.before(ScreenSystems::Spawn), refresh.after(ScreenSystems::Input).before(ScreenSystems::Sync)).run_if(ready));
}

fn screens() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, SCREENS, sf_records::RecordFormat::Toml).expect("character screen");
    assert!(outcome.errors.is_empty(), "character screen: {:?}", outcome.errors);
    UiRegistry::build(&db).0
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn toggle(
    mut commands: Commands,
    actions: Query<&ActionEvents, With<Action<CharacterAction>>>,
    mut asks: MessageReader<CharacterOpen>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    index: Option<Res<StatIndex>>,
    loading: Query<(), With<LoadingScreen>>,
) {
    let asked = asks.read().count() > 0;
    let pressed = actions.iter().any(|e| e.contains(ActionEvents::START));
    let free = stack.0.top(Layer::Menu).is_none() && stack.0.top(Layer::Modal).is_none() && loading.is_empty();
    if pressed && stack.0.is_open(CHARACTER) {
        stack.0.close(CHARACTER);
    } else if (pressed || asked) && free && index.is_some_and(|i| i.get(StatOwner::Player(HOST_KEY)).is_some()) {
        commands.spawn((UiScreenRoot(CHARACTER.into()), SheetScreen::default()));
        if let Err(e) = stack.0.push(&registry.0, CHARACTER) {
            warn!("character window: {e:?}");
        }
    }
}

/// The open window follows the sheet, the identity and the records.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(
    stats: Res<MwStats>,
    live: Option<Res<mw_boot_bevy::hot_reload::LiveRecords>>,
    identity: Option<Res<PlayerIdentity>>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    localizer: Option<Res<UiLocalizer>>,
    mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>,
) {
    // The magic window is a `SheetScreen` too: each host writes only its own.
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == CHARACTER) {
        let Some(sheet) = index.as_ref().and_then(|i| i.get(StatOwner::Player(HOST_KEY))).and_then(|e| sheets.get(e).ok()) else { continue };
        let db = live.as_ref().map_or(&*stats.db, |l| &*l.0);
        let model = model(db, localizer.as_deref().map(|l| &l.0), &stats, identity.as_deref(), &sheet.view(&stats.table.table));
        if screen.model != model {
            screen.model = model;
        }
    }
}

/// A Fluent text, a GMST's, else the key.
pub(crate) fn text(db: &RecordDb, l: Option<&Localizer>, key: &str, args: &[(&str, f32)]) -> String {
    if let Some(l) = l.filter(|l| l.has(key)) {
        let mut fluent = FluentArgs::new();
        for (k, v) in args {
            fluent.set(*k, FluentValue::from(f64::from(v.round())));
        }
        return l.format(key, Some(&fluent)).into_owned();
    }
    match db.get::<GameSetting>(&RecordId::new(key)).map(|g| &g.value) {
        Some(GameSettingValue::String(s)) if !s.is_empty() => s.clone(),
        _ => key.to_owned(),
    }
}

/// The whole window for the sheet now.
pub fn model(db: &RecordDb, l: Option<&Localizer>, stats: &MwStats, identity: Option<&PlayerIdentity>, sheet: &SheetRead<'_>) -> SheetScreenModel {
    let mut sections: Vec<&SheetSection> = db.iter::<SheetSection>().map(|(_, s)| s).collect();
    sections.sort_by_key(|s| (s.column, s.order));
    let mut columns: Vec<Vec<SheetSectionView>> = Vec::new();
    let mut last = None;
    for section in sections {
        let rows: Vec<SheetRow> = section.rows(&stats.table.table, sheet).into_iter().map(|i| row(db, l, stats, section, sheet, i)).collect();
        if rows.is_empty() {
            continue;
        }
        if last.replace(section.column) != Some(section.column) {
            columns.push(Vec::new());
        }
        if let Some(column) = columns.last_mut() {
            column.push(SheetSectionView { title: text(db, l, &section.title, &[]), rows });
        }
    }
    let about = identity.map_or_else(String::new, |i| {
        let race = db.get::<Race>(&i.race).map(|r| r.name.clone());
        let class = db.get::<Class>(&i.class).map(|c| c.name.clone());
        let sign = i.birthsign.as_ref().and_then(|b| db.get::<Birthsign>(b)).map(|b| b.name.clone());
        [race, class, sign].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
    });
    SheetScreenModel { heading: identity.map_or_else(String::new, |i| i.name.clone()), about, columns }
}

/// A stat's name: its label's text, else ours (`stat-<key>`), else its key.
pub(crate) fn stat_name(db: &RecordDb, l: Option<&Localizer>, def: &StatDef) -> String {
    let key = if def.label.is_empty() { def.key.as_str() } else { &*def.label };
    let name = text(db, l, key, &[]);
    if name != key {
        return name;
    }
    let ours = format!("stat-{}", def.key.as_str());
    let name = text(db, l, &ours, &[]);
    if name == ours { def.key.as_str().to_owned() } else { name }
}

fn row(db: &RecordDb, l: Option<&Localizer>, stats: &MwStats, section: &SheetSection, sheet: &SheetRead<'_>, stat: StatIdx) -> SheetRow {
    let (table, idx) = (&stats.table.table, &stats.table.idx);
    let name = stat_name(db, l, table.def(stat));
    let (now, base) = (sheet.modified(stat), sheet.base(stat));
    let value = if table.is_pool(stat) { text(db, l, "character-pool", &[("now", sheet.current(stat)), ("max", now)]) } else { format!("{now:.0}") };
    let changed = !table.is_pool(stat) && (now - base).abs() >= 0.5; // tunables: const (what rounds to another whole number)
    let tone = match changed {
        true if now > base => SheetTone::Better,
        true => SheetTone::Worse,
        false => SheetTone::Plain,
    };
    let mut progress = section.progress(table, sheet, stat);
    let mut details = Vec::new();
    if stat == idx.level {
        let (tally, total) = (sheet.base(idx.level_progress), stats.gmst.level_up_total);
        progress = Some((tally / total.max(1.0)).clamp(0.0, 1.0));
        details.push(text(db, l, "character-detail-level", &[("now", tally), ("total", total), ("next", base + 1.0)]));
    } else if let Some(p) = progress {
        details.push(text(db, l, "character-detail-next", &[("percent", (p * 100.0).floor()), ("next", base + 1.0)]));
    }
    if changed {
        details.push(text(db, l, "character-detail-changed", &[("value", now), ("base", base)]));
    }
    SheetRow { name, value, tone, progress, detail: details.join("   "), ..SheetRow::default() }
}

#[cfg(test)]
#[path = "character_sheet_tests.rs"]
mod tests;
