//! The window over the shipped groups file and a made-up player's real book.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Time, TimePlugin, TimeUpdateStrategy, Virtual};
use mw_effects::MwModernEffectRules;
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::{CastModel, CastPlan, CastQuery, EffectOp, EffectRules};
use sf_effects_bevy::{EffectCommand, EffectRulesRes};
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::StatOwner;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer};
use sf_ui_screens::{SheetRow, SheetRowChosen, SheetScreen};
use tes3::esp::{AttributeId2, Effect, EffectId2, EffectRange, SkillId2, Spell, SpellData, SpellType};

use super::{MAGIC, MagicOpen};
use crate::cast::readied::Readied;
use crate::effects::test_records::{HARM_SPELL, HEAL_SPELL, RACE_ABILITY, RACE_POWER, TARGET_SPELL, TOUCH_SPELL, magic_db};

/// SPEL: Mark on self, which nothing in the game does yet.
const DEAD_SPELL: &str = "made_up_mark";
/// SPEL: Dispel on self, of Mysticism.
const SCHOOL_SPELL: &str = "made_up_dispel";

fn spell(id: &str, magic_effect: EffectId2) -> Spell {
    let effect = Effect { magic_effect, skill: SkillId2::None, attribute: AttributeId2::None, range: EffectRange::OnSelf, area: 0, duration: 3, min_magnitude: 2, max_magnitude: 4 };
    Spell { id: id.into(), name: format!("The {id}"), effects: vec![effect], data: SpellData { spell_type: SpellType::Spell, cost: 12, ..SpellData::default() }, ..Spell::default() }
}

/// The host with the real UI and the shipped words; the player knows the made-up spells.
fn playing() -> App {
    use bevy::prelude::*;
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(magic_db([spell(DEAD_SPELL, EffectId2::Mark), spell(SCHOOL_SPELL, EffectId2::Dispel)])));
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
fn rows(app: &mut App) -> Vec<(String, SheetRow)> {
    let model = &app.world_mut().query::<&SheetScreen>().single(app.world()).unwrap().model;
    model.columns.iter().flatten().flat_map(|s| s.rows.iter().map(|r| (s.title.clone(), r.clone()))).collect()
}

fn row(app: &mut App, id: &str) -> SheetRow {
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
    }
}

#[test]
fn a_spell_without_a_built_effect_says_so() {
    let mut app = playing();
    open(&mut app);
    let dead = row(&mut app, DEAD_SPELL);
    assert!(dead.muted && dead.detail.starts_with("This does nothing yet.\n"), "{}", dead.detail);
    assert_eq!(dead.name, "The made_up_mark");
    let flies = row(&mut app, TARGET_SPELL);
    assert!(flies.muted && flies.detail.starts_with("Spells that fly at a target cannot be cast yet.\n"), "{}", flies.detail);
    assert_eq!(row(&mut app, TOUCH_SPELL).detail, "fortifyattribute: Strength, 10 points, for 10 s, on touch");
}

/// A pick while the world is paused is marked at once; the one that flies says why not and moves nothing.
#[test]
fn a_chosen_row_is_picked_and_marked_while_the_window_is_open() {
    let mut app = playing();
    open(&mut app);
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    let choose = |app: &mut App, id: &str| {
        app.world_mut().write_message(SheetRowChosen { screen: MAGIC.into(), key: id.into() });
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
    let heading = |app: &App, e| app.world().get::<SheetScreen>(e).unwrap().model.heading.clone();
    let magic = app.world_mut().query::<(Entity, &sf_ui_bevy::UiScreenRoot)>().iter(app.world()).find(|(_, r)| r.0.as_str() == MAGIC).unwrap().0;
    assert_eq!((heading(&app, magic).as_str(), heading(&app, other).as_str()), ("Magic", "Ash"));
    app.world_mut().despawn(other);
    assert_eq!(rows(&mut app), before);
}
