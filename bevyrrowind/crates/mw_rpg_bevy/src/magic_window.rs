//! The magic window's host (ui-adapter.md U-P6): the spells and powers the player knows as `sf_ui_screens::sheet_screen`
//! rows, and the pick of the one the cast press uses. Which groups, in which column: `sf.effects.book_section` records
//! (`records/magic_window.ron`). The screen's own record: `ui/screens.ron`. Opened by the pause menu ([`MagicOpen`]); the
//! world pauses.
//!
//! A row nothing would come of now is quiet and its first line says why: a spell that only flies while no bolts do, one
//! none of whose effects is built, one the caster is refused. Only the first cannot be picked. The pick is
//! [`PickSpell`]; the mark follows [`Readied`], so it moves at once though the world waits.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::warn;
use mw_effects::{MwEffects, effect_label, flag};
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::page::{BookSection, arrange};
use sf_effects_bevy::sf_effects::{ArgRef, CastPlan, EffectEntry, EffectTable, Range, SourceClass, SourceDef, SourceTable};
use sf_effects_bevy::{EffectIndex, EffectTableRes, Effects, SourceTableRes};
use sf_records::{RecordDb, RecordFormat, RecordId};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_ui::{FluentArgs, FluentValue, Layer, Localizer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{LoadingScreen, ScreenSystems, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView};
use tes3::esp::Spell;

use crate::cast::bolts::BoltSettings;
use crate::cast::readied::{PickSpell, Plans, Readied, keep_ready, leaves_as, reason_key};
use crate::character_sheet::{stat_name, text};
use crate::effects::MwEffectsRes;
use crate::inventory::ItemRecords;
use crate::stats::MwStats;

/// The window's screen id.
pub const MAGIC: &str = "magic";

/// The screens' file in the game's base.
const FILE: &str = "ui/screens.ron";

/// Opens the window (the pause menu's entry).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicOpen;

/// Registers the host (without effects nothing opens).
pub fn add(app: &mut App) {
    app.add_message::<MagicOpen>().add_message::<PickSpell>();
    add_screens(app);
    let ready = resource_exists::<UiRegistryRes>
        .and_then(resource_exists::<ScreenStackRes>)
        .and_then(resource_exists::<MwStats>)
        .and_then(resource_exists::<Readied>)
        .and_then(resource_exists::<BoltSettings>);
    app.add_systems(
        Update,
        (
            open.before(ScreenSystems::Spawn),
            pick.after(ScreenSystems::Input).before(keep_ready),
            refresh.after(ScreenSystems::Input).after(keep_ready).before(ScreenSystems::Sync),
        )
            .run_if(ready),
    );
}

/// The game's own screens, known to the UI (again: the same ones).
pub(crate) fn add_screens(app: &mut App) {
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
}

/// The screens of [`FILE`].
fn screens() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, &mw_base::GAME.text(FILE), RecordFormat::Ron).expect("screens");
    assert!(outcome.errors.is_empty(), "screens: {:?}", outcome.errors);
    UiRegistry::build(&db).0
}

/// Only on a living game, as the character window: a player with a book, no menu, no message box, no loading screen.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn open(
    mut commands: Commands,
    mut asks: MessageReader<MagicOpen>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    index: Option<Res<EffectIndex>>,
    loading: Query<(), With<LoadingScreen>>,
) {
    let asked = asks.read().count() > 0;
    let free = stack.0.top(Layer::Menu).is_none() && stack.0.top(Layer::Modal).is_none() && loading.is_empty();
    if asked && free && index.is_some_and(|i| i.get(StatOwner::Player(HOST_KEY)).is_some()) {
        commands.spawn((UiScreenRoot(MAGIC.into()), SheetScreen::default()));
        if let Err(e) = stack.0.push(&registry.0, MAGIC) {
            warn!("magic window: {e:?}");
        }
    }
}

/// A chosen row is picked; one that cannot be cast yet says so and changes nothing. The window stays open.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn pick(
    mut chosen: MessageReader<SheetRowChosen>,
    sources: Option<Res<SourceTableRes>>,
    bolts: Res<BoltSettings>,
    localizer: Option<Res<UiLocalizer>>,
    mut toasts: Option<ResMut<Toasts>>,
    mut picks: MessageWriter<PickSpell>,
) {
    for row in chosen.read().filter(|m| m.screen.as_str() == MAGIC) {
        let id = RecordId::new(&row.key);
        let Some(def) = sources.as_ref().and_then(|s| s.0.get(&id)) else { continue };
        if leaves_as(def, bolts.enabled).is_some() {
            picks.write(PickSpell(id));
        } else if let Some(toasts) = toasts.as_mut() {
            toasts.push(say(localizer.as_deref().map(|l| &l.0), not_offered(def), &[]));
        }
    }
}

/// The content's sources, built effects and effect labels.
/// What a spell is described from ([`Page`]): this window's rows and a seller's (`dialogue/service_list_screen.rs`).
#[derive(SystemParam)]
pub(crate) struct SpellTexts<'w> {
    stats: Option<Res<'w, MwStats>>,
    live: Option<Res<'w, mw_boot_bevy::hot_reload::LiveRecords>>,
    records: Option<Res<'w, ItemRecords>>,
    sources: Option<Res<'w, SourceTableRes>>,
    defs: Option<Res<'w, EffectTableRes>>,
    fx: Option<Res<'w, MwEffectsRes>>,
    bolts: Option<Res<'w, BoltSettings>>,
    localizer: Option<Res<'w, UiLocalizer>>,
}

impl SpellTexts<'_> {
    /// `None` in a run without magic.
    pub(crate) fn page(&self) -> Option<Page<'_>> {
        let stats = self.stats.as_deref()?;
        Some(Page {
            // The start's own content (`stats.db`) lacks the spells made in play.
            db: self.live.as_ref().map(|l| &*l.0).or(self.records.as_ref().map(|r| &*r.0)).unwrap_or(&stats.db),
            l: self.localizer.as_deref().map(|l| &l.0),
            stats,
            sources: &self.sources.as_ref()?.0,
            fx: &self.fx.as_ref()?.0,
            defs: &self.defs.as_ref()?.0,
            bolts: self.bolts.as_ref().is_some_and(|b| b.enabled),
        })
    }
}

/// The open window follows the book, the sheet, the readied spell and the records.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(
    texts: SpellTexts,
    index: Option<Res<EffectIndex>>,
    books: Query<&Effects>,
    plans: Plans,
    readied: Res<Readied>,
    mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>,
) {
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == MAGIC) {
        let Some(book) = index.as_ref().and_then(|i| i.get(StatOwner::Player(HOST_KEY))).and_then(|e| books.get(e).ok()) else { continue };
        let Some(page) = texts.page() else { continue };
        let sections = arrange(page.db.iter::<BookSection>().map(|(_, s)| s), book.book.known(), page.sources);
        let row = |id: &RecordId| page.sources.get(id).map(|def| page.row(def, plans.plan(book, def), readied.source.as_ref() == Some(id)));
        let model = page.model(&sections, row);
        if screen.model != model {
            let first = screen.model == SheetScreenModel::default();
            screen.model = model;
            if let Some(source) = readied.source.as_ref().filter(|_| first) {
                screen.focus_key(source.as_str());
            }
        }
    }
}

/// A Fluent text with its values, else the key.
pub(crate) fn say(l: Option<&Localizer>, key: &str, args: &[(&str, FluentValue<'static>)]) -> String {
    let mut fluent = FluentArgs::new();
    for (k, v) in args {
        fluent.set(*k, v.clone());
    }
    l.map_or_else(|| key.to_owned(), |l| l.format(key, Some(&fluent)).into_owned())
}

/// `text` without the invisible marks Fluent puts around the parts of a sentence: for a name that is kept in a record.
pub(crate) fn unmarked(mut text: String) -> String {
    text.retain(|c| !matches!(c, '\u{2068}' | '\u{2069}'));
    text
}

/// A number for a text, to a tenth.
pub(crate) fn number(v: f32) -> FluentValue<'static> {
    FluentValue::from((f64::from(v) * 10.0).round() / 10.0)
}

/// Why a source the cast press never uses is left out: it only flies, or there is nothing in it.
fn not_offered(def: &SourceDef) -> &'static str {
    if def.effects.is_empty() { "magic-no-effect" } else { "magic-not-yet" }
}

/// Nothing `def` does is built.
fn nothing(def: &SourceDef, defs: &EffectTable) -> bool {
    def.effects.iter().all(|e| defs.get(&e.effect).is_none())
}

/// Why nothing would come of casting `def`, whoever casts it: a text's key. Also what a seller goes by
/// (`dialogue/services.rs`).
pub(crate) fn idle(def: &SourceDef, defs: &EffectTable, bolts: bool) -> Option<&'static str> {
    if leaves_as(def, bolts).is_none() { Some(not_offered(def)) } else { nothing(def, defs).then_some("magic-no-effect") }
}

/// [`idle`] in the running game.
pub(crate) fn idle_of(texts: &SpellTexts, def: &SourceDef) -> Option<&'static str> {
    let page = texts.page()?;
    idle(def, page.defs, page.bolts)
}

/// What casting `def` costs and its chance in percent, as a row says it: a refused plan names no cost, so the content's own;
/// no chance when it never fails.
pub(crate) fn shown(def: &SourceDef, plan: Option<CastPlan>) -> (f32, Option<f32>) {
    let (cost, chance) = match plan {
        Some(CastPlan::Ready { cost, chance, .. }) => (cost, if def.flags.always_succeeds { 1.0 } else { chance }),
        _ => (def.cost.unwrap_or(0.0), 1.0),
    };
    (cost, (chance < 1.0).then(|| (chance.max(0.0) * 100.0).floor()))
}

/// What the rows are read against.
pub(crate) struct Page<'a> {
    db: &'a RecordDb,
    l: Option<&'a Localizer>,
    stats: &'a MwStats,
    sources: &'a SourceTable,
    fx: &'a MwEffects,
    defs: &'a EffectTable,
    bolts: bool,
}

impl Page<'_> {
    fn model(&self, sections: &[(&BookSection, Vec<RecordId>)], row: impl Fn(&RecordId) -> Option<SheetRow>) -> SheetScreenModel {
        let mut columns: Vec<Vec<SheetSectionView>> = Vec::new();
        let mut last = None;
        for (section, ids) in sections {
            if last.replace(section.column) != Some(section.column) {
                columns.push(Vec::new());
            }
            if let Some(column) = columns.last_mut() {
                column.push(SheetSectionView { title: text(self.db, self.l, &section.title, &[]), rows: ids.iter().filter_map(&row).collect() });
            }
        }
        let about = if columns.is_empty() { say(self.l, "spell-none", &[]) } else { String::new() };
        SheetScreenModel { heading: say(self.l, "magic-title", &[]), about, columns }
    }

    /// What the player calls the spell `id`.
    pub(crate) fn name(&self, id: &RecordId) -> String {
        self.db.get::<Spell>(id).map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_string())
    }

    fn row(&self, def: &SourceDef, plan: Option<CastPlan>, chosen: bool) -> SheetRow {
        let name = self.name(&def.id);
        let (cost, percent) = shown(def, plan);
        let cost_shown = ("cost", FluentValue::from(f64::from(cost.round())));
        let value = if let Some(percent) = percent {
            say(self.l, "magic-cost-chance", &[cost_shown, ("chance", FluentValue::from(f64::from(percent)))])
        } else if def.class == SourceClass::Power && cost <= 0.0 {
            String::new()
        } else {
            say(self.l, "magic-cost", &[cost_shown])
        };
        let refused = match plan {
            Some(CastPlan::Refused(reason)) => Some(reason_key(reason)),
            _ => None,
        };
        let why = idle(def, self.defs, self.bolts).or(refused);
        SheetRow { name, value, detail: self.lines(def, why).join("\n"), key: def.id.as_str().to_owned(), chosen, muted: why.is_some(), ..SheetRow::default() }
    }

    /// `why` it is quiet, then a line per effect.
    fn lines(&self, def: &SourceDef, why: Option<&str>) -> Vec<String> {
        let nothing = nothing(def, self.defs);
        why.map(|key| say(self.l, key, &[])).into_iter().chain(def.effects.iter().map(|e| self.effect(e, nothing))).collect()
    }

    /// What `spell` does, for someone who does not have it yet: the lines of its row here, without why it is quiet (the seller's
    /// row says that itself).
    pub(crate) fn about(&self, spell: &RecordId) -> Option<String> {
        self.sources.get(spell).map(|def| self.lines(def, None).join("\n"))
    }

    /// What an effect is called, with the skill or attribute it works on.
    pub(crate) fn effect_name(&self, e: &EffectEntry) -> String {
        let info = self.fx.info_by_key(&e.effect);
        // The label's own key means the game has no text for it.
        let label = info.and_then(|i| effect_label(i.index)).unwrap_or_default();
        let mut name = text(self.db, self.l, label, &[]);
        if name == label {
            e.effect.as_str().clone_into(&mut name);
        }
        if let Some(arg) = &e.arg {
            let table = &self.stats.table.table;
            let stat = match arg {
                ArgRef::Stat(key) => table.find(key.as_str()).map_or_else(|| key.as_str().to_owned(), |i| stat_name(self.db, self.l, table.def(i))),
                ArgRef::Record(id) => id.to_string(),
            };
            name = say(self.l, "magic-effect-stat", &[("effect", name.into()), ("stat", stat.into())]);
        }
        name
    }

    /// One effect: what it is, on what, how much, how long, how far around, on whom. `all_nothing`: the row says already
    /// that nothing comes of the spell.
    pub(crate) fn effect(&self, e: &EffectEntry, all_nothing: bool) -> String {
        let info = self.fx.info_by_key(&e.effect);
        let has = |f: u32| info.is_none_or(|i| i.flags & f == 0);
        let mut name = self.effect_name(e);
        if !all_nothing && self.defs.get(&e.effect).is_none() {
            name = say(self.l, "magic-effect-nothing", &[("effect", name.into())]);
        }
        let mut parts = vec![name];
        let (low, high) = e.magnitude;
        if has(flag::NO_MAGNITUDE) && high > 0.0 {
            parts.push(if low < high {
                say(self.l, "magic-effect-range-points", &[("low", number(low)), ("high", number(high))])
            } else {
                say(self.l, "magic-effect-points", &[("points", number(high))])
            });
        }
        if has(flag::NO_DURATION) && e.duration > 0.0 {
            parts.push(say(self.l, "magic-effect-seconds", &[("seconds", number(e.duration))]));
        }
        if e.area > 0.0 {
            parts.push(say(self.l, "magic-effect-area", &[("metres", number(e.area))]));
        }
        let on = match e.range {
            Range::OnSelf => "magic-on-self",
            Range::Touch => "magic-on-touch",
            Range::Target => "magic-on-target",
        };
        parts.push(say(self.l, on, &[]));
        parts.join(", ")
    }
}

#[cfg(test)]
#[path = "magic_window_tests.rs"]
mod tests;
