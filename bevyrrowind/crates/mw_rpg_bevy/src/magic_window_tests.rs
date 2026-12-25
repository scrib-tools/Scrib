//! The window over the shipped groups file and a made-up player's real book.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Time, TimePlugin, TimeUpdateStrategy, Virtual};
use mw_effects::{MagnitudeUnit, MwModernEffectRules};
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::{CastModel, CastPlan, CastQuery, EffectOp, EffectRules};
use sf_effects_bevy::{EffectCommand, EffectRulesRes};
use sf_combat_bevy::{CastCue, CastMoment};
use sf_records::RecordId;
use sf_rpg::{Attrs, StackId};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer};
use sf_ui_screens::{ListRow, ListRowChosen, ListScreen, SheetScreen};
use tes3::esp::{AttributeId2, Effect, EffectId, EffectId2, EffectRange, MagicEffect, SkillId2, Spell, SpellData, SpellType};

use super::{MAGIC, MagicOpen};
use crate::cast::items_tests::{self, RING, SCROLL};
use crate::cast::readied::Readied;
use crate::dialogue::Rpg;
use crate::effects::test_records::{HARM_SPELL, HEAL_SPELL, RACE_ABILITY, RACE_POWER, TARGET_SPELL, TOUCH_SPELL, magic_db};

/// SPEL: Mark on self, which nothing in the game does yet.
const DEAD_SPELL: &str = "made_up_mark";
/// SPEL: Dispel on self, of Mysticism.
const SCHOOL_SPELL: &str = "made_up_dispel";
/// SPEL: Soul Trap on self.
const TRAP_SPELL: &str = "made_up_trap";

fn spell(id: &str, magic_effect: EffectId2) -> Spell {
    let effect = Effect { magic_effect, skill: SkillId2::None, attribute: AttributeId2::None, range: EffectRange::OnSelf, area: 0, duration: 3, min_magnitude: 2, max_magnitude: 4 };
    Spell { id: id.into(), name: format!("The {id}"), effects: vec![effect], data: SpellData { spell_type: SpellType::Spell, cost: 12, ..SpellData::default() }, ..Spell::default() }
}

/// The player knows the made-up spells.
fn playing() -> App {
    playing_over(magic_db([spell(DEAD_SPELL, EffectId2::Mark), spell(SCHOOL_SPELL, EffectId2::Dispel)]))
}

/// As [`playing`], with a bag, items cast by hand allowed, and where the player stands.
fn with_a_bag() -> (App, Entity) {
    with_a_bag_of(|_| {})
}

/// As [`with_a_bag`], with `more` records.
pub(crate) fn with_a_bag_of(more: impl FnOnce(&mut sf_records::RecordDb)) -> (App, Entity) {
    let mut db = magic_db([]);
    let records = Arc::get_mut(&mut db).expect("not shared yet");
    items_tests::define_items(records);
    more(records);
    let mut app = playing_built(db.clone(), |app| items_tests::add_bag(app, db));
    items_tests::switch(&mut app, true);
    let body = items_tests::stand(&mut app);
    frames(&mut app);
    (app, body)
}

/// The host with the real UI and the shipped words over `db`.
fn playing_over(db: Arc<sf_records::RecordDb>) -> App {
    playing_built(db, |_| {})
}

/// As [`playing_over`], with `more` before the app is finished: a host may bring plugins.
fn playing_built(db: Arc<sf_records::RecordDb>, more: impl FnOnce(&mut App)) -> App {
    use bevy::prelude::*;
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db));
    app.add_plugins((TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy_enhanced_input::prelude::EnhancedInputPlugin))
        .add_plugins((sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin))
        .insert_resource(sf_ui_bevy::UiRegistryRes(sf_ui::UiRegistry::build(&sf_records::RecordDb::new()).0));
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = sf_ui::L10nSource { mod_id: "bevyrrowind".into(), locale: en.clone(), path: "l10n/en/bevyrrowind.ftl".into(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl") };
    let (localizer, issues) = sf_ui::Localizer::build(&[en], &[words], false);
    assert!(issues.is_empty(), "{issues:?}");
    app.insert_resource(UiLocalizer(localizer));
    super::add(&mut app);
    crate::character_sheet::add(&mut app);
    more(&mut app);
    app.finish();
    frames(&mut app);
    let learn = [HEAL_SPELL, TOUCH_SPELL, HARM_SPELL, TARGET_SPELL, DEAD_SPELL, SCHOOL_SPELL, RACE_ABILITY].map(|id| EffectOp::Learn { source: RecordId::new(id) });
    app.world_mut().write_message(EffectCommand::new(StatOwner::Player(HOST_KEY), learn.to_vec()));
    frames(&mut app);
    app
}

fn frames(app: &mut App) {
    (0..3).for_each(|_| app.update());
}

fn open(app: &mut App) {
    app.world_mut().write_message(MagicOpen);
    frames(app);
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(MAGIC));
}

/// `(section title, row)` of the open window.
fn rows(app: &mut App) -> Vec<(String, ListRow)> {
    let model = &app.world_mut().query::<&ListScreen>().single(app.world()).unwrap().model;
    model.groups.iter().flat_map(|s| s.rows.iter().map(|r| (s.title.clone(), r.clone()))).collect()
}

/// What stands about a row: its notes, a line per effect, the remark under them.
fn told(row: &ListRow) -> String {
    let effects = row.detail.blocks.last().into_iter().flat_map(|b| &b.lines).map(|l| format!("{}, {}", l.name, l.about));
    let aside = Some(row.detail.aside.clone()).filter(|a| !a.is_empty());
    row.detail.notes.iter().cloned().chain(effects).chain(aside).collect::<Vec<_>>().join("\n")
}

fn row(app: &mut App, id: &str) -> ListRow {
    rows(app).into_iter().find(|(_, r)| r.key == id).unwrap_or_else(|| panic!("{id}")).1
}

#[test]
fn the_shipped_groups_list_every_castable_source_of_the_book_once() {
    let mut app = playing();
    open(&mut app);
    let shown = rows(&mut app);
    let listed = |title: &str| shown.iter().filter(|(t, _)| t == title).map(|(_, r)| r.key.as_str()).collect::<Vec<_>>();
    assert_eq!(listed("Powers"), [RACE_POWER]);
    assert_eq!(listed("sSkillMysticism"), [DEAD_SPELL, SCHOOL_SPELL]);
    // The other made-up effects keep the records' default school.
    assert_eq!(listed("sSkillAlteration"), [HEAL_SPELL, TOUCH_SPELL, HARM_SPELL, TARGET_SPELL]);
    assert_eq!(shown.len(), 7, "each once, and no ability");
    assert_eq!(shown.iter().filter(|(_, r)| r.chosen).count(), 1);
}

#[test]
fn cost_and_chance_show_and_chance_only_below_certain() {
    /// Costs 7; as sure as it says.
    struct Shaky(f32);
    impl CastModel for Shaky {
        fn plan(&self, _: &CastQuery<'_>) -> CastPlan {
            CastPlan::Ready { cost: 7.0, chance: self.0, cooldown: 0 }
        }
    }
    let mut app = playing();
    open(&mut app);
    assert_eq!((row(&mut app, HEAL_SPELL).value.as_str(), row(&mut app, HEAL_SPELL).muted), ("5", false), "modern: no chance");
    for (chance, value) in [(0.85, "7 · 85%"), (1.0, "7")] {
        let mut rules = EffectRules::from_model(&MwModernEffectRules::default());
        rules.cast = Box::new(Shaky(chance));
        app.insert_resource(EffectRulesRes(Arc::new(rules)));
        frames(&mut app);
        let bare: String = row(&mut app, HEAL_SPELL).value.chars().filter(|c| !matches!(c, '\u{2068}' | '\u{2069}')).collect();
        assert_eq!(bare, value);
        // At the right each number has its word.
        let facts = row(&mut app, HEAL_SPELL).detail.blocks[0].lines.iter().map(|l| super::unmarked(format!("{} {}", l.name, l.value))).collect::<Vec<_>>();
        assert_eq!(facts, ["Magicka 7", "Chance to succeed 85%"][..facts.len()]);
        assert_eq!(facts.len(), if chance < 1.0 { 2 } else { 1 });
    }
}

#[test]
fn an_empty_book_says_so() {
    let mut app = playing();
    let mut books = app.world_mut().query::<&mut sf_effects_bevy::Effects>();
    books.iter_mut(app.world_mut()).for_each(|mut e| e.book = sf_effects_bevy::sf_effects::SpellBook::default());
    open(&mut app);
    let model = app.world_mut().query::<&ListScreen>().single(app.world()).unwrap().model.clone();
    assert_eq!((model.rows().count(), model.empty.as_str()), (0, "You know no spell you can cast."));
}

/// BG-409: not everything is counted in points.
#[test]
fn a_strength_is_told_in_its_own_unit() {
    let app = playing();
    let l = &app.world().resource::<UiLocalizer>().0;
    let told = |unit, low, high| super::unmarked(super::magnitude_text(Some(l), unit, low, high));
    assert_eq!(told(MagnitudeUnit::Points, 1.0, 1.0), "1 point");
    assert_eq!(told(MagnitudeUnit::Percent, 20.0, 20.0), "20 %");
    assert_eq!(told(MagnitudeUnit::Percent, 10.0, 25.0), "10 to 25 %");
    assert_eq!(told(MagnitudeUnit::Feet, 10.0, 100.0), "3 to 30.5 m");
    assert_eq!(told(MagnitudeUnit::Levels, 1.0, 1.0), "1 level");
    assert_eq!(told(MagnitudeUnit::Levels, 5.0, 5.0), "5 levels");
    assert_eq!(told(MagnitudeUnit::TimesIntelligence, 5.0, 20.0), "0.5 to 2 times Intelligence");
}

#[test]
fn a_spell_without_a_built_effect_says_so() {
    let mut app = playing();
    open(&mut app);
    let dead = row(&mut app, DEAD_SPELL);
    assert!(dead.muted && dead.detail.notes.is_empty() && dead.detail.aside == "This does nothing yet.", "said once, under its effects: {:?}", dead.detail);
    assert_eq!(dead.name, "The made_up_mark");
    let flies = row(&mut app, TARGET_SPELL);
    assert!(flies.muted && told(&flies).starts_with("Spells that fly at a target cannot be cast yet.\n"), "{}", told(&flies));
    assert_eq!(told(&row(&mut app, TOUCH_SPELL)), "fortifyattribute: Strength, 10 points, for 10 s, on touch");
}

/// An effect that is built and has a switch of its own reads as not built while that is off, at once.
#[test]
fn a_spell_whose_effect_is_switched_off_says_so() {
    let (mut app, _) = with_a_bag_of(|d| {
        let src = d.add_source("trap", &[]);
        d.define(src, RecordId::new("soultrap"), MagicEffect { effect_id: EffectId::SoulTrap, ..MagicEffect::default() }).unwrap();
        d.define(src, RecordId::new(TRAP_SPELL), spell(TRAP_SPELL, EffectId2::SoulTrap)).unwrap();
    });
    app.world_mut().write_message(EffectCommand::new(StatOwner::Player(HOST_KEY), vec![EffectOp::Learn { source: RecordId::new(TRAP_SPELL) }]));
    frames(&mut app);
    open(&mut app);
    for on in [false, true, false] {
        let mut t = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let id = t.id("magic.souls.enabled").expect("registered");
        t.set_text(id, if on { "true" } else { "false" }).expect("a switch value");
        frames(&mut app);
        let trap = row(&mut app, TRAP_SPELL);
        assert_eq!((trap.muted, told(&trap).contains("This does nothing yet.")), (!on, !on), "{on}: {}", told(&trap));
        assert!(!row(&mut app, HEAL_SPELL).muted, "the others are as they were");
    }
}

/// A pick while the world is paused is marked at once; the one that flies says why not and moves nothing.
#[test]
fn a_chosen_row_is_picked_and_marked_while_the_window_is_open() {
    let mut app = playing();
    open(&mut app);
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    let choose = |app: &mut App, id: &str| {
        app.world_mut().write_message(ListRowChosen { screen: MAGIC.into(), key: id.into() });
        frames(app);
    };
    choose(&mut app, TOUCH_SPELL);
    assert!(row(&mut app, TOUCH_SPELL).chosen);
    app.init_resource::<Toasts>();
    choose(&mut app, TARGET_SPELL);
    assert!(row(&mut app, TOUCH_SPELL).chosen && !row(&mut app, TARGET_SPELL).chosen);
    let said: Vec<String> = app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect();
    assert!(said.iter().any(|t| t.contains("cannot be cast yet")), "{said:?}");
    choose(&mut app, DEAD_SPELL);
    assert!(row(&mut app, DEAD_SPELL).chosen, "nothing comes of it, and it can still be picked");
    assert!(row(&mut app, DEAD_SPELL).detail.notes.is_empty(), "nothing is ready to cast");
    assert_eq!(app.world().resource::<Readied>().source, Some(RecordId::new(DEAD_SPELL)));
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(MAGIC), "it stays open");
}

#[test]
fn the_character_window_leaves_the_magic_window_alone() {
    let mut app = playing();
    app.insert_resource(crate::chargen::PlayerIdentity { name: "Ash".into(), ..Default::default() });
    open(&mut app);
    let before = rows(&mut app);
    // As if both were there: neither host writes into the other's.
    let other = app.world_mut().spawn((sf_ui_bevy::UiScreenRoot(crate::character_sheet::CHARACTER.into()), SheetScreen::default())).id();
    app.update();
    let magic = app.world_mut().query::<(Entity, &sf_ui_bevy::UiScreenRoot)>().iter(app.world()).find(|(_, r)| r.0.as_str() == MAGIC).unwrap().0;
    let titles = |app: &App| {
        let title = app.world().get::<ListScreen>(magic).unwrap().model.title.clone();
        (title, app.world().get::<SheetScreen>(other).unwrap().model.heading.clone())
    };
    assert_eq!(titles(&app), ("Magic".to_owned(), "Ash".to_owned()));
    app.world_mut().despawn(other);
    assert_eq!(rows(&mut app), before);
}

fn give(app: &mut App, item: &str, count: u32) -> StackId {
    let stack = app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(item), count, Attrs::new()).unwrap();
    frames(app);
    stack
}

/// `(section, name, value, chosen, muted)` of every item row, the isolation marks left out.
fn item_rows(app: &mut App) -> Vec<(String, String, String, bool, bool)> {
    let bare = |s: String| s.replace(['\u{2068}', '\u{2069}'], "");
    rows(app).into_iter().filter(|(_, r)| r.key.starts_with(super::ITEM_KEY)).map(|(t, r)| (t, r.name, bare(r.value), r.chosen, r.muted)).collect()
}

fn choose(app: &mut App, stack: StackId) {
    app.world_mut().write_message(ListRowChosen { screen: MAGIC.into(), key: super::item_key(stack) });
    frames(app);
}

fn cast(app: &mut App, who: Entity) {
    for at in [CastMoment::Start, CastMoment::Release] {
        app.world_mut().write_message(CastCue { who, at });
        frames(app);
    }
}

#[test]
fn an_item_is_worn_and_marked_while_the_world_waits_and_its_row_shows_what_a_cast_costs() {
    let (mut app, body) = with_a_bag();
    let ring = give(&mut app, RING, 1);
    open(&mut app);
    let ring_row = |value: &str, chosen, muted| vec![("Magic items".to_owned(), RING.to_owned(), value.to_owned(), chosen, muted)];
    assert_eq!(item_rows(&mut app), ring_row("50 / 50", false, false));
    assert_eq!(told(&row(&mut app, &super::item_key(ring))), "fortifyattribute: Strength, 7 points, for 600 s, on yourself");

    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    choose(&mut app, ring);
    assert!(app.world().resource::<Rpg>().state.pc.loadout.is_equipped(ring), "put on");
    assert_eq!(app.world().resource::<Readied>().item, Some(ring));
    assert_eq!(item_rows(&mut app), ring_row("50 / 50", true, false));
    assert_eq!(rows(&mut app).iter().filter(|(_, r)| r.chosen).count(), 1, "the spell's mark is gone");
    app.world_mut().write_message(ListRowChosen { screen: MAGIC.into(), key: HEAL_SPELL.into() });
    frames(&mut app);
    assert!(row(&mut app, HEAL_SPELL).chosen && item_rows(&mut app) == ring_row("50 / 50", false, false), "and back to a spell");
    choose(&mut app, ring);

    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    cast(&mut app, body);
    let left = item_rows(&mut app)[0].2.clone();
    let spent = crate::breakable::charge_left(&app.world().resource::<Rpg>().state.pc.loadout.inventory().get(ring).unwrap().attrs).expect("spent");
    assert_eq!(left, format!("{} / 50", spent.floor()));
    cast(&mut app, body);
    let empty = row(&mut app, &super::item_key(ring));
    assert!(empty.muted && empty.chosen && told(&empty).starts_with("The item does not have enough charge.\n"), "{empty:?}");
}

#[test]
fn scrolls_count_down_and_the_last_leaves_the_list() {
    let (mut app, body) = with_a_bag();
    let scrolls = give(&mut app, SCROLL, 2);
    open(&mut app);
    choose(&mut app, scrolls);
    assert_eq!(item_rows(&mut app), [("Scrolls".to_owned(), SCROLL.to_owned(), "2".to_owned(), true, false)]);
    cast(&mut app, body);
    assert_eq!(item_rows(&mut app)[0].2, "1");
    cast(&mut app, body);
    assert_eq!(item_rows(&mut app), []);
    assert_eq!(rows(&mut app).iter().filter(|(_, r)| r.chosen).count(), 1, "the book's spell again");
}

/// One worn, one in the bag: the pick lands on the one at hand, whichever row it was.
#[test]
fn of_two_equal_rings_one_is_marked() {
    let (mut app, body) = with_a_bag();
    let ring = give(&mut app, RING, 2);
    open(&mut app);
    choose(&mut app, ring);
    let marked = |app: &mut App| rows(app).iter().filter(|(_, r)| r.chosen).map(|(_, r)| r.key.clone()).collect::<Vec<_>>();
    let worn = app.world().resource::<Readied>().item.expect("readied");
    assert_eq!((item_rows(&mut app).len(), marked(&mut app)), (2, vec![super::item_key(worn)]));
    let other = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().find(|s| s.id != worn).unwrap().id;
    choose(&mut app, other);
    assert_eq!(marked(&mut app), [super::item_key(worn)], "its twin is on the finger already");
    cast(&mut app, body);
    let values = |app: &mut App| item_rows(app).into_iter().map(|r| r.2 == "50 / 50").collect::<Vec<_>>();
    assert_eq!(values(&mut app).iter().filter(|full| **full).count(), 1, "one paid");
    choose(&mut app, other);
    assert_eq!(marked(&mut app), [super::item_key(other)], "no longer twins: the other is put on");
}

#[test]
fn no_item_is_listed_while_the_switch_is_off() {
    let (mut app, _) = with_a_bag();
    let ring = give(&mut app, RING, 1);
    give(&mut app, SCROLL, 1);
    items_tests::switch(&mut app, false);
    open(&mut app);
    assert_eq!(item_rows(&mut app), []);
    choose(&mut app, ring);
    assert_eq!(app.world().resource::<Readied>().item, None);
    items_tests::switch(&mut app, true);
    frames(&mut app);
    assert_eq!(item_rows(&mut app).len(), 2, "live");
}
