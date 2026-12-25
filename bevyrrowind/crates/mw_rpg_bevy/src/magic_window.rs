//! The magic window's host (ui-adapter.md U-P6): the spells and powers the player knows as `sf_ui_screens::list_screen`
//! rows, and the pick of the one the cast press uses. Which groups, in which order: `sf.effects.book_section` records
//! (`records/magic_window.ron`). The screen's own record: `records/screens.ron`. Opened by the pause menu ([`MagicOpen`]); the
//! world pauses.
//!
//! A row nothing would come of now is quiet and the words under its name say why: a spell that only flies while no bolts do, one that
//! the caster is refused. One none of whose effects is built (or whose switch is off, [`EffectsOff`]) is quiet too, and says so once, small,
//! under its effects ([`ListDetail::aside`]). Only the first cannot be picked. The pick is
//! [`PickSpell`]; the mark follows [`Readied`], so it moves at once though the world waits.
//!
//! While spells are made of words, the first row opens the window that makes one (`crate::cast::make`; the owner, 2026-12-25: anywhere
//! outside a fight). The new spell stands in the list, readied, though the world waits ([`Learning`]).
//!
//! The items cast by hand ([`CastItems`]; none while `magic.items.enabled` is off) stand in the sections that name what
//! they cost (`items: [Charge]`, `[Piece]`), one row per stack: the charge left of the full one, or how many there are.
//! The pick is [`PickItem`], which puts on what must be worn. Listed as `OpenMW` lists them (`ca5e2576`
//! `apps/openmw/mwgui/spellmodel.cpp` 108-165); not as there: scrolls stand apart, and one not worn is not quiet.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::warn;
use mw_effects::{EnchantTrigger, FOOT_M, MagnitudeUnit, MwEffects, MwEnchantment, effect_label, flag, magnitude_unit};
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::page::{BookSection, ItemUse, Listed, arrange};
use sf_effects_bevy::sf_effects::{ArgRef, CastFailReason, CastPlan, EffectDef, EffectEntry, EffectKey, EffectTable, Range, SourceClass, SourceDef, SourceTable};
use sf_effects_bevy::{EffectIndex, EffectTableRes, Effects, SourceTableRes, WordsEnabled};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Attrs, StackId};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_ui::{FluentArgs, FluentValue, Layer, Localizer};
use sf_ui_inventory::InventoryData;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{LoadingScreen, ScreenSystems, DetailBlock, DetailLine, ListDetail, ListGroup, ListPicture, ListRow, ListRowChosen, ListScreen, ListScreenModel};
use tes3::esp::Spell;

use crate::cast::EffectsOff;
use crate::cast::bolts::BoltSettings;
use crate::cast::items::{CastItem, CastItems, PickItem, charge_of, wear_picked};
use crate::cast::readied::{Learning, PickSpell, Plans, Readied, keep_ready, leaves_by, reason_key};
use crate::cast::words::{is_word, offered_as, title};
use crate::character_sheet::{stat_name, text};
use crate::effects::MwEffectsRes;
use crate::fight_gate::FightGate;
use crate::inventory::ItemRecords;
use crate::inventory_ui::{carry_info, icon_path};
use crate::stats::MwStats;

/// The window's screen id.
pub const MAGIC: &str = "magic";

/// Before the stack in an item row's key. No record's id has an upper case letter, so it is no spell's.
const ITEM_KEY: &str = "ITEM ";

/// The key of the row that makes a spell; as [`ITEM_KEY`], no spell's.
const MAKE_KEY: &str = "MAKE";

/// Opens the window (the pause menu's entry).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicOpen;

/// Registers the host (without effects nothing opens).
pub fn add(app: &mut App) {
    app.add_message::<MagicOpen>().add_message::<PickSpell>().add_message::<PickItem>();
    mw_boot_bevy::ui_screens::add(app);
    let ready = resource_exists::<UiRegistryRes>
        .and_then(resource_exists::<ScreenStackRes>)
        .and_then(resource_exists::<MwStats>)
        .and_then(resource_exists::<Readied>)
        .and_then(resource_exists::<BoltSettings>);
    app.add_systems(
        Update,
        (
            open.before(ScreenSystems::Spawn),
            pick.after(ScreenSystems::Input).before(wear_picked).before(keep_ready),
            refresh.after(ScreenSystems::Input).after(keep_ready).before(ScreenSystems::Sync),
        )
            .run_if(ready),
    );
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
        commands.spawn((UiScreenRoot(MAGIC.into()), ListScreen::default()));
        if let Err(e) = stack.0.push(&registry.0, MAGIC) {
            warn!("magic window: {e:?}");
        }
    }
}

/// A chosen row is picked; one that cannot be cast yet says so and changes nothing. The window stays open.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn pick(
    mut commands: Commands,
    mut chosen: MessageReader<ListRowChosen>,
    (sources, words): (Option<Res<SourceTableRes>>, Option<Res<WordsEnabled>>),
    items: CastItems,
    bolts: Res<BoltSettings>,
    localizer: Option<Res<UiLocalizer>>,
    mut toasts: Option<ResMut<Toasts>>,
    mut picks: MessageWriter<PickSpell>,
    mut item_picks: MessageWriter<PickItem>,
) {
    for row in chosen.read().filter(|m| m.screen.as_str() == MAGIC) {
        if row.key == MAKE_KEY {
            commands.queue(|world: &mut World| {
                if let Err(why) = crate::cast::make::open(world)
                    && let Some(mut toasts) = world.get_resource_mut::<Toasts>()
                {
                    toasts.push(why);
                }
            });
            continue;
        }
        if let Some(stack) = row.key.strip_prefix(ITEM_KEY) {
            let Some(item) = stack.parse().ok().and_then(|n| items.get(StackId(n))) else { continue };
            let effects = &item.magic.source.effects;
            if leaves_by(effects, bolts.enabled).is_some() {
                item_picks.write(PickItem(item.stack.id));
            } else if let Some(toasts) = toasts.as_mut() {
                toasts.push(say(localizer.as_deref().map(|l| &l.0), not_offered(effects), &[]));
            }
            continue;
        }
        let id = RecordId::new(&row.key);
        let Some(def) = sources.as_ref().and_then(|s| s.0.get(&id)) else { continue };
        if offered_as(def, bolts.enabled, words.as_ref().is_some_and(|w| w.0)).is_some() {
            picks.write(PickSpell(id));
        } else if let Some(toasts) = toasts.as_mut() {
            toasts.push(say(localizer.as_deref().map(|l| &l.0), not_offered(&def.effects), &[]));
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
    off: Option<Res<'w, EffectsOff>>,
    bolts: Option<Res<'w, BoltSettings>>,
    words: Option<Res<'w, WordsEnabled>>,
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
            defs: Acting { defs: &self.defs.as_ref()?.0, off: self.off.as_deref() },
            bolts: self.bolts.as_ref().is_some_and(|b| b.enabled),
            words: self.words.as_ref().is_some_and(|w| w.0),
        })
    }

    /// The switch of an effect, or of the bolts, changed since the reader's last run.
    pub(crate) fn switched(&self) -> bool {
        self.off.as_ref().is_some_and(DetectChanges::is_changed) || self.bolts.as_ref().is_some_and(DetectChanges::is_changed)
            || self.words.as_ref().is_some_and(DetectChanges::is_changed)
    }
}

/// The open window follows the book, the sheet, the readied spell and the records.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(
    texts: SpellTexts,
    index: Option<Res<EffectIndex>>,
    books: Query<&Effects>,
    plans: Plans,
    items: CastItems,
    (readied, learning, fight): (Res<Readied>, Res<Learning>, FightGate),
    mut screens: Query<(&UiScreenRoot, &mut ListScreen)>,
) {
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == MAGIC) {
        let Some(book) = index.as_ref().and_then(|i| i.get(StatOwner::Player(HOST_KEY))).and_then(|e| books.get(e).ok()) else { continue };
        let Some(page) = texts.page() else { continue };
        let bag = items.iter().map(|i| (i, if i.charge().is_some() { ItemUse::Charge } else { ItemUse::Piece }));
        let known: Vec<_> = book.book.known().iter().chain(learning.0.iter().filter(|id| !book.book.knows(id))).cloned().collect();
        let sections = arrange(page.db.iter::<BookSection>().map(|(_, s)| s), &known, page.sources, bag);
        let row = |listed: &Listed<CastItem>| match listed {
            Listed::Source(id) => page.sources.get(id).map(|def| page.row(def, plans.plan(book, def), readied.source.as_ref() == Some(id))),
            Listed::Item(item) => Some(page.item_row(item, items.name(&item.stack.item), plans.item_refused(book, item), readied.item == Some(item.stack.id))),
        };
        let mut model = page.model(&sections, row);
        if page.words {
            model.groups.insert(0, page.make_group(fight.fighting()));
        }
        if screen.model != model {
            let first = screen.model == ListScreenModel::default();
            screen.model = model;
            let in_use = readied.item.map(item_key).or_else(|| readied.source.as_ref().map(ToString::to_string));
            // One just made is what the player comes back for.
            let new = readied.is_changed() && readied.source.as_ref().is_some_and(|id| learning.0.contains(id));
            if let Some(key) = in_use.filter(|_| first || new) {
                screen.focus_key(&key);
            }
        }
    }
}

/// The key of an item's row.
fn item_key(stack: StackId) -> String {
    format!("{ITEM_KEY}{}", stack.0)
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

/// How strong an effect is, in its own unit; `low` under `high`: a range.
pub(crate) fn magnitude_text(l: Option<&Localizer>, unit: MagnitudeUnit, low: f32, high: f32) -> String {
    let (one, range, scale) = match unit {
        MagnitudeUnit::Points => ("magic-effect-points", "magic-effect-range-points", 1.0),
        MagnitudeUnit::Percent => ("magic-effect-percent", "magic-effect-range-percent", 1.0),
        MagnitudeUnit::Feet => ("magic-effect-metres", "magic-effect-range-metres", FOOT_M),
        MagnitudeUnit::Levels => ("magic-effect-levels", "magic-effect-range-levels", 1.0),
        MagnitudeUnit::TimesIntelligence => ("magic-effect-times-int", "magic-effect-range-times-int", 0.1),
    };
    if low < high { say(l, range, &[("low", number(low * scale)), ("high", number(high * scale))]) } else { say(l, one, &[("points", number(high * scale))]) }
}

/// The charge `left` of `full`. Rounded down: one short of a use reads as short of it.
pub(crate) fn charge_text(l: Option<&Localizer>, left: f32, full: f32) -> String {
    let whole = |v: f32| FluentValue::from(f64::from(v.floor()));
    say(l, "magic-charge", &[("left", whole(left)), ("full", whole(full))])
}

/// The text of a source none of whose effects is built.
const NO_EFFECT: &str = "magic-no-effect"; // tunables: const (a text's key)

/// Why a source the cast press never uses is left out: it only flies, or there is nothing in it.
fn not_offered(effects: &[EffectEntry]) -> &'static str {
    if effects.is_empty() { NO_EFFECT } else { "magic-not-yet" }
}

/// The effects that do something in this run: built, and not switched off.
#[derive(Clone, Copy)]
pub(crate) struct Acting<'a> {
    pub defs: &'a EffectTable,
    pub off: Option<&'a EffectsOff>,
}

impl Acting<'_> {
    fn get(&self, effect: &EffectKey) -> Option<&EffectDef> {
        self.defs.get(effect).filter(|_| !self.off.is_some_and(|off| off.has(effect)))
    }
}

/// Nothing `effects` do is built.
fn nothing(effects: &[EffectEntry], defs: Acting) -> bool {
    effects.iter().all(|e| defs.get(&e.effect).is_none())
}

/// Why nothing would come of casting `def`, whoever casts it: a text's key. Also what a seller goes by
/// (`dialogue/services.rs`).
pub(crate) fn idle(def: &SourceDef, defs: Acting, bolts: bool) -> Option<&'static str> {
    if def.is_castable() { idle_by(&def.effects, defs, bolts) } else { Some(not_offered(&def.effects)) }
}

/// As [`idle`], for what an item casts.
fn idle_by(effects: &[EffectEntry], defs: Acting, bolts: bool) -> Option<&'static str> {
    if leaves_by(effects, bolts).is_none() { Some(not_offered(effects)) } else { nothing(effects, defs).then_some(NO_EFFECT) }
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

/// The game's own picture of an effect with this icon: the large one of its two, `b_` before the file's name (`OpenMW` ca5e2576
/// `components/misc/resourcehelpers.cpp` `correctBigIconPath`), so nothing small is enlarged.
pub(crate) fn effect_picture(icon: &str) -> Option<ListPicture> {
    let small = icon_path(icon)?;
    let (folder, file) = small.rsplit_once('/')?;
    Some(ListPicture::image(format!("{folder}/b_{file}")))
}

/// What the rows are read against.
pub(crate) struct Page<'a> {
    db: &'a RecordDb,
    l: Option<&'a Localizer>,
    stats: &'a MwStats,
    sources: &'a SourceTable,
    fx: &'a MwEffects,
    defs: Acting<'a>,
    bolts: bool,
    words: bool,
}

impl Page<'_> {
    fn model<K>(&self, sections: &[(&BookSection, Vec<Listed<K>>)], row: impl Fn(&Listed<K>) -> Option<ListRow>) -> ListScreenModel {
        let group = |(section, listed): &(&BookSection, Vec<Listed<K>>)| {
            let title = text(self.db, self.l, &section.title, &[]);
            // What the numbers at the right are: a group of items has what is left of them there, one of spells their price.
            let value = if section.items.is_empty() { "magic-head-cost" } else { "magic-head-left" };
            let of = |mut row: ListRow| {
                row.detail.over.clone_from(&title);
                row
            };
            ListGroup { rows: listed.iter().filter_map(&row).map(of).collect(), title: title.clone(), value_title: say(self.l, value, &[]) }
        };
        ListScreenModel {
            title: say(self.l, "magic-title", &[]),
            groups: sections.iter().map(group).collect(),
            empty: say(self.l, "spell-none", &[]),
            act: say(self.l, "magic-ready", &[]),
            ..ListScreenModel::default()
        }
    }

    /// The row that opens the window for a spell of one's own, under no heading.
    fn make_group(&self, fighting: bool) -> ListGroup {
        let note = if fighting { crate::cast::make::FIGHTING } else { "spellwords-about" };
        let detail = ListDetail { notes: vec![say(self.l, note, &[])], ..ListDetail::default() };
        let act = say(self.l, "spellwords-open", &[]);
        ListGroup { rows: vec![ListRow { key: MAKE_KEY.to_owned(), name: act.clone(), act, muted: fighting, detail, ..ListRow::default() }], ..ListGroup::default() }
    }

    /// What the player calls the spell `id`.
    pub(crate) fn name(&self, id: &RecordId) -> String {
        let name = self.db.get::<Spell>(id).map(|s| s.name.clone()).filter(|n| !n.is_empty());
        name.or_else(|| title(self.db, self.l, id)).unwrap_or_else(|| id.to_string())
    }

    fn row(&self, def: &SourceDef, plan: Option<CastPlan>, chosen: bool) -> ListRow {
        let (cost, percent) = shown(def, plan);
        let free = def.class == SourceClass::Power && cost <= 0.0;
        let whole = |v: f32| FluentValue::from(f64::from(v.round()));
        let value = if let Some(percent) = percent {
            say(self.l, "magic-cost-chance", &[("cost", whole(cost)), ("chance", whole(percent))])
        } else if free {
            String::new()
        } else {
            say(self.l, "magic-cost", &[("cost", whole(cost))])
        };
        let mut facts = Vec::new();
        if !free {
            facts.push(self.fact("magic-fact-cost", say(self.l, "magic-cost", &[("cost", whole(cost))])));
        }
        if let Some(percent) = percent {
            facts.push(self.fact("magic-fact-chance", say(self.l, "magic-chance", &[("chance", whole(percent))])));
        }
        let refused = match plan {
            Some(CastPlan::Refused(reason)) => Some(reason_key(reason)),
            _ => None,
        };
        let off = (!self.words && is_word(def)).then_some("magic-words-off");
        let why = off.or_else(|| idle(def, self.defs, self.bolts)).or(refused);
        let picture = def.effects.first().and_then(|e| self.picture(e));
        ListRow { name: self.name(&def.id), value, picture, detail: self.detail(&def.effects, why, facts, chosen), key: def.id.as_str().to_owned(), chosen, muted: why.is_some(), ..ListRow::default() }
    }

    /// The row of an item cast by hand, refused for `refused`.
    fn item_row(&self, item: &CastItem, name: String, refused: Option<CastFailReason>, chosen: bool) -> ListRow {
        let effects = &item.magic.source.effects;
        let (value, fact) = if let Some(left) = item.charge() {
            let full = item.magic.max_charge;
            let value = self.charge(left, full);
            let fraction = (full > 0.0).then(|| (left / full).clamp(0.0, 1.0));
            (value.clone(), DetailLine { fraction, ..self.fact("magic-fact-charge", value) })
        } else {
            let value = say(self.l, "magic-pieces", &[("count", FluentValue::from(item.stack.count))]);
            (value.clone(), self.fact("magic-fact-pieces", value))
        };
        let why = idle_by(effects, self.defs, self.bolts).or(refused.map(reason_key));
        let picture = Some(ListPicture::of(&carry_info(self.db, &InventoryData::default(), &item.stack.item)));
        ListRow { name, value, picture, detail: self.detail(effects, why, vec![fact], chosen), key: item_key(item.stack.id), chosen, muted: why.is_some(), ..ListRow::default() }
    }

    /// A number and what it is.
    fn fact(&self, name: &str, value: String) -> DetailLine {
        DetailLine { name: say(self.l, name, &[]), value, ..DetailLine::default() }
    }

    fn picture(&self, e: &EffectEntry) -> Option<ListPicture> {
        effect_picture(&self.fx.info_by_key(&e.effect)?.presentation.icon)
    }

    /// Everything about what the player can cast: that it is ready, else `why` it is quiet, its numbers, a line per effect.
    fn detail(&self, effects: &[EffectEntry], why: Option<&str>, facts: Vec<DetailLine>, chosen: bool) -> ListDetail {
        let nothing = nothing(effects, self.defs);
        let (idle, why) = (why == Some(NO_EFFECT), why.filter(|w| *w != NO_EFFECT));
        let notes = why.or((chosen && !idle).then_some("magic-is-ready")).map(|key| say(self.l, key, &[])).into_iter().collect();
        let aside = if idle { say(self.l, NO_EFFECT, &[]) } else { String::new() };
        let parts = self.effect_block(effects, nothing, false);
        let blocks = [DetailBlock { title: String::new(), lines: facts }, parts].into_iter().filter(|b| !b.lines.is_empty()).collect();
        ListDetail { notes, blocks, aside, ..ListDetail::default() }
    }

    /// A line per effect, with its picture (`all_nothing`, `worn`: [`Page::effect`]).
    fn effect_block(&self, effects: &[EffectEntry], all_nothing: bool, worn: bool) -> DetailBlock {
        let line = |e: &EffectEntry| {
            let (name, about) = self.effect_parts(e, all_nothing, worn);
            DetailLine { picture: self.picture(e), name, about: about.join(", "), ..DetailLine::default() }
        };
        DetailBlock { title: say(self.l, "magic-effects", &[]), lines: effects.iter().map(line).collect() }
    }

    /// The magic of an item for a list of items ([`Page::item`] in parts): that nothing comes of it (else empty), how it is cast, its effects.
    pub(crate) fn item_detail(&self, magic: &MwEnchantment, acts: bool) -> (String, DetailBlock) {
        let (nothing, worn) = (self.item_idle(magic, acts), magic.trigger == EnchantTrigger::Constant);
        let idle = if nothing { say(self.l, NO_EFFECT, &[]) } else { String::new() };
        let mut block = self.effect_block(&magic.source.effects, nothing, worn);
        block.title = self.item_how(magic);
        (idle, block)
    }

    /// How the magic of an item is cast.
    fn item_how(&self, magic: &MwEnchantment) -> String {
        let how = match magic.trigger {
            EnchantTrigger::Once => "item-magic-once",
            EnchantTrigger::OnStrike => "item-magic-strike",
            EnchantTrigger::OnUse => "item-magic-use",
            EnchantTrigger::Constant => "item-magic-constant",
        };
        say(self.l, how, &[])
    }

    /// Nothing comes of the magic of an item. A strike lands its target entries on whom it struck: no bolt is asked for.
    fn item_idle(&self, magic: &MwEnchantment, acts: bool) -> bool {
        let effects = &magic.source.effects;
        let by_hand = matches!(magic.trigger, EnchantTrigger::Once | EnchantTrigger::OnUse);
        !acts || nothing(effects, self.defs) || by_hand && leaves_by(effects, self.bolts).is_none()
    }

    fn charge(&self, left: f32, full: f32) -> String {
        charge_text(self.l, left, full)
    }

    /// The magic of an item whose stack holds `attrs`, for a window that lists items: how it is cast and the charge left of full
    /// when it keeps one, then a line per effect. What it does while worn has no time and nobody it is cast on (`OpenMW`
    /// ca5e2576 `mwgui/widgets.cpp` `MWSpellEffect::updateWidgets`, `mIsConstant`). When nothing comes of it, not `acts` (its
    /// kind is switched off), it only flies while no bolts do, or not built, the first line says so.
    pub(crate) fn item(&self, magic: &MwEnchantment, attrs: &Attrs, acts: bool) -> String {
        let mut how = self.item_how(magic);
        if let Some(left) = charge_of(magic, attrs) {
            how = say(self.l, "item-magic-charge", &[("how", how.into()), ("charge", self.charge(left, magic.max_charge).into())]);
        }
        let effects = &magic.source.effects;
        let nothing = self.item_idle(magic, acts);
        let idle = nothing.then(|| say(self.l, NO_EFFECT, &[]));
        let worn = magic.trigger == EnchantTrigger::Constant;
        let lines = effects.iter().map(|e| self.effect(e, nothing, worn));
        idle.into_iter().chain([how]).chain(lines).collect::<Vec<_>>().join("\n")
    }

    /// What `spell` does, for someone who does not have it yet: a line per effect, without why it is quiet (the seller's row says
    /// that itself).
    pub(crate) fn about(&self, spell: &RecordId) -> Option<String> {
        let def = self.sources.get(spell)?;
        let nothing = nothing(&def.effects, self.defs);
        Some(def.effects.iter().map(|e| self.effect(e, nothing, false)).collect::<Vec<_>>().join("\n"))
    }

    /// What an effect is called, with the skill or attribute it works on.
    pub(crate) fn effect_name(&self, e: &EffectEntry) -> String {
        let info = self.fx.info_by_key(&e.effect);
        // The label's own key means the game has no text for it.
        let own = self.defs.defs.get(&e.effect).map(|d| d.label.as_str());
        let label = info.map_or(own, |i| effect_label(i.index)).unwrap_or_default();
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
    /// that nothing comes of the spell. `worn`: no time and nobody to name.
    pub(crate) fn effect(&self, e: &EffectEntry, all_nothing: bool, worn: bool) -> String {
        let (name, parts) = self.effect_parts(e, all_nothing, worn);
        std::iter::once(name).chain(parts).collect::<Vec<_>>().join(", ")
    }

    /// As [`Page::effect`]: what it is, then the rest, part by part.
    fn effect_parts(&self, e: &EffectEntry, all_nothing: bool, worn: bool) -> (String, Vec<String>) {
        let info = self.fx.info_by_key(&e.effect);
        let has = |f: u32| info.is_none_or(|i| i.flags & f == 0);
        let mut name = self.effect_name(e);
        if !all_nothing && self.defs.get(&e.effect).is_none() {
            name = say(self.l, "magic-effect-nothing", &[("effect", name.into())]);
        }
        let mut parts = Vec::new();
        let (low, high) = e.magnitude;
        if has(flag::NO_MAGNITUDE) && high > 0.0 {
            parts.push(magnitude_text(self.l, info.map_or_else(MagnitudeUnit::default, |i| magnitude_unit(i.index)), low, high));
        }
        if worn {
            return (name, parts);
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
        (name, parts)
    }
}

#[cfg(test)]
#[path = "magic_window_tests.rs"]
pub(crate) mod tests;
