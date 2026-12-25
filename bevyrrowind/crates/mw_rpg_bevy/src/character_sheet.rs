//! The character window's host (ui-adapter.md U-P7): the player's sheet as `sf_ui_screens::sheet_screen` rows. Which
//! stats, in which sections: `sf.stats.section` records (`records/character_sheet.ron`); names: the stat table's GMSTs; what a stat
//! does: Fluent `stat-<key>-about`, a skill's words and its governing attribute: the content's `Skill` record. The level's row tells
//! what the next level would give; while the menu may offer one, choosing it asks for the level-up as the pause menu does.
//! Opened by the pause menu ([`CharacterOpen`]); the `character` action, which has no default input, opens and closes it
//! once the player binds it. The world pauses.
//! It opens only on a living game: a player sheet exists, no menu or message box is open (the main menu and the creation
//! screen are menus) and no loading screen covers the world.

use std::collections::HashMap;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::{Action, ActionEvents};
use bevy_log::warn;
use mw_controls_bevy::CharacterAction;
use mw_game_core::player::HOST_KEY;
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::page::SheetSection;
use sf_stats_bevy::sf_stats::{SheetRead, StatDef, StatIdx, StatOwner};
use sf_stats_bevy::{StatIndex, StatRules, Stats};
use sf_ui::{FluentArgs, FluentValue, Layer, Localizer};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{DetailBlock, DetailLine, LoadingScreen, ScreenSystems, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView, SheetTone};
use tes3::esp::{Birthsign, Class, GameSetting, GameSettingValue, Race, Skill};

use crate::chargen::PlayerIdentity;
use crate::level_up::{self, LEVEL_UP, LevelUpAsk, LevelUpState, OfferTrigger};
use crate::stats::MwStats;

/// The window's screen id.
pub const CHARACTER: &str = "character";

/// Opens the window (the pause menu's entry).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterOpen;

/// Registers the host (without stats nothing opens).
pub fn add(app: &mut App) {
    app.add_message::<CharacterOpen>().add_message::<LevelUpAsk>();
    mw_boot_bevy::ui_screens::add(app);
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>).and_then(resource_exists::<MwStats>);
    app.add_systems(Update, (toggle.before(ScreenSystems::Spawn), refresh.after(ScreenSystems::Input).before(ScreenSystems::Sync)).run_if(ready));
    app.add_systems(Update, choose.after(ScreenSystems::Input).run_if(on_message::<SheetRowChosen>));
}

/// The level's row chosen while the menu may offer a level-up → the ask for it.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn choose(mut chosen: MessageReader<SheetRowChosen>, state: Option<Res<LevelUpState>>, mut asks: MessageWriter<LevelUpAsk>) {
    let asked = chosen.read().filter(|c| c.screen.as_str() == CHARACTER && c.key == LEVEL_UP).count() > 0;
    if asked && state.is_some_and(|s| s.menu_entry) {
        asks.write(LevelUpAsk(OfferTrigger::Menu));
    }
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
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn refresh(
    stats: Res<MwStats>,
    live: Option<Res<mw_boot_bevy::hot_reload::LiveRecords>>,
    identity: Option<Res<PlayerIdentity>>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    (rules, level_up): (Option<Res<StatRules>>, Option<Res<LevelUpState>>),
    localizer: Option<Res<UiLocalizer>>,
    mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>,
) {
    // The magic window is a `SheetScreen` too: each host writes only its own.
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == CHARACTER) {
        let Some(sheet) = index.as_ref().and_then(|i| i.get(StatOwner::Player(HOST_KEY))).and_then(|e| sheets.get(e).ok()) else { continue };
        let db = live.as_ref().map_or(&*stats.db, |l| &*l.0);
        let level_up = level_up.as_deref().copied().unwrap_or_default();
        let model = model(db, localizer.as_deref().map(|l| &l.0), &stats, identity.as_deref(), &sheet.view(&stats.table.table), (rules.as_deref(), level_up));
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

/// What the rows are worded from.
struct Words<'a> {
    db: &'a RecordDb,
    l: Option<&'a Localizer>,
    stats: &'a MwStats,
    /// The content's record of a skill.
    skills: HashMap<StatIdx, &'a Skill>,
    rules: Option<&'a StatRules>,
    level_up: LevelUpState,
}

/// The whole window for the sheet now. Without rules it does not say what the next level would give.
pub fn model(
    db: &RecordDb,
    l: Option<&Localizer>,
    stats: &MwStats,
    identity: Option<&PlayerIdentity>,
    sheet: &SheetRead<'_>,
    (rules, level_up): (Option<&StatRules>, LevelUpState),
) -> SheetScreenModel {
    let place = |s: &Skill| usize::try_from(s.skill_id as i32).ok();
    let skills = db.iter::<Skill>().filter_map(|(_, s)| Some((*stats.table.idx.skills.get(place(s)?)?, s))).collect();
    let words = Words { db, l, stats, skills, rules, level_up };
    let mut sections: Vec<&SheetSection> = db.iter::<SheetSection>().map(|(_, s)| s).collect();
    sections.sort_by_key(|s| (s.column, s.order));
    let mut columns: Vec<Vec<SheetSectionView>> = Vec::new();
    let mut last = None;
    for section in sections {
        let rows: Vec<SheetRow> = section.rows(&stats.table.table, sheet).into_iter().map(|i| words.row(section, sheet, i)).collect();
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
    SheetScreenModel { heading: identity.map_or_else(String::new, |i| i.name.clone()), about, columns, ..SheetScreenModel::default() }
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

impl Words<'_> {
    fn text(&self, key: &str, args: &[(&str, f32)]) -> String {
        text(self.db, self.l, key, args)
    }

    fn name(&self, stat: StatIdx) -> String {
        stat_name(self.db, self.l, self.stats.table.table.def(stat))
    }

    /// What a stat does: a skill's words are the content's, the others ours.
    fn about(&self, stat: StatIdx) -> Option<String> {
        let skill = self.skills.get(&stat).map(|s| s.description.trim()).filter(|d| !d.is_empty());
        skill.map(str::to_owned).or_else(|| level_up::about(self.l, self.stats.table.table.def(stat).key.as_str()))
    }

    fn row(&self, section: &SheetSection, sheet: &SheetRead<'_>, stat: StatIdx) -> SheetRow {
        let (table, idx) = (&self.stats.table.table, &self.stats.table.idx);
        let (now, base, pool) = (sheet.modified(stat), sheet.base(stat), table.is_pool(stat));
        let changed = (now - base).abs() >= 0.5; // tunables: const (what rounds to another whole number)
        let tone = match changed && !pool {
            true if now > base => SheetTone::Better,
            true => SheetTone::Worse,
            false => SheetTone::Plain,
        };
        let value = if pool {
            self.text("character-pool", &[("now", sheet.current(stat)), ("max", now)])
        } else if changed {
            level_up::tr(self.l, "character-value-changed", &[("value", format!("{now:.0}").into()), ("by", format!("{:+.0}", now.round() - base.round()).into())])
        } else {
            format!("{now:.0}")
        };
        let mut row = SheetRow { name: self.name(stat), value, tone, progress: section.progress(table, sheet, stat), over: self.text(&section.title, &[]), ..SheetRow::default() };
        let mut notes: Vec<String> = self.about(stat).into_iter().collect();
        let mut lines = Vec::new();
        if stat == idx.level {
            let (tally, total) = (sheet.base(idx.level_progress), self.stats.gmst.level_up_total);
            row.progress = Some((tally / total.max(1.0)).clamp(0.0, 1.0));
            let name = self.text("character-detail-level", &[("now", tally), ("total", total), ("next", base + 1.0)]);
            lines.push(DetailLine { name, fraction: row.progress, ..DetailLine::default() });
            if self.level_up.menu_entry {
                LEVEL_UP.clone_into(&mut row.key);
                notes.insert(0, self.text("character-level-ready", &[]));
            } else if self.level_up.ready {
                notes.insert(0, self.text("level-up-ready-other", &[]));
            }
        } else if let Some(p) = row.progress {
            let name = self.text("character-detail-next", &[("percent", (p * 100.0).floor()), ("next", base + 1.0)]);
            lines.push(DetailLine { name, fraction: Some(p), ..DetailLine::default() });
        }
        if changed {
            lines.push(DetailLine { name: self.text("character-without-effects", &[]), value: format!("{base:.0}"), ..DetailLine::default() });
        }
        let governing = self.skills.get(&stat).and_then(|s| idx.attributes.get(usize::try_from(s.data.governing_attribute).ok()?));
        if let Some(&attribute) = governing {
            lines.push(DetailLine { name: self.text("character-governed-by", &[]), value: self.name(attribute), ..DetailLine::default() });
        }
        row.detail = notes.join("\n");
        row.blocks = (!lines.is_empty()).then(|| DetailBlock { title: String::new(), lines }).into_iter().chain(self.next_level(sheet).filter(|_| stat == idx.level)).collect();
        row
    }

    /// What each attribute would gain if the level came now.
    fn next_level(&self, sheet: &SheetRead<'_>) -> Option<DetailBlock> {
        let offer = self.rules?.0.leveling.offer(sheet);
        let line = |&(stat, gain): &(StatIdx, f32)| {
            let value = self.text("level-up-row", &[("value", sheet.base(stat)), ("next", sheet.base(stat) + gain)]);
            DetailLine { name: self.name(stat), value, ..DetailLine::default() }
        };
        (!offer.gains.is_empty()).then(|| DetailBlock { title: self.text("character-next-level", &[("picks", f32::from(offer.picks))]), lines: offer.gains.iter().map(line).collect() })
    }
}

#[cfg(test)]
#[path = "character_sheet_tests.rs"]
mod tests;
