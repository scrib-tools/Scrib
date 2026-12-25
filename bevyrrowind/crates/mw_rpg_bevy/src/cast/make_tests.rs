//! A spell put together from the shipped words over the real screen: chosen, made, cast's source, saved.

use std::time::Duration;

use bevy_ecs::system::RunSystemOnce;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_effects_bevy::SourceTableRes;
use sf_effects_bevy::sf_effects::Range;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui_screens::ComposeOption;

use super::*;
use crate::created::CreatedRecords;
use crate::effects::test_records::words_db;

fn app() -> App {
    let db = words_db(&[&mw_base::GAME.text("records/magic_window.ron")]);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::alchemy_screen_tests::real_ui(&mut app);
    app.insert_resource(crate::dialogue::Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    crate::stats::add(&mut app, Some(db));
    crate::magic_window::add(&mut app);
    app.insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()));
    app.finish();
    for id in ["magic.words.enabled", "magic.bolt.enabled"] {
        app.world_mut().write_message(SetTunable::new(id, "true".to_owned(), SetBy::Console));
    }
    ticks(&mut app);
    assert!(!is_open(&app));
    assert_eq!(open(app.world_mut()), Ok(()));
    ticks(&mut app);
    assert!(is_open(&app));
    app
}

fn ticks(app: &mut App) {
    (0..4).for_each(|_| app.update());
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(SPELL_WORDS)
}

fn shown_now(app: &mut App) -> ComposeScreenModel {
    app.world_mut().query::<&ComposeScreen>().single(app.world()).unwrap().model.clone()
}

fn intent(app: &mut App, intent: ComposeIntent) {
    let screen = app.world_mut().query_filtered::<Entity, With<ComposeScreen>>().single(app.world()).unwrap();
    app.world_mut().write_message(ComposeScreenEvent { screen, intent });
    ticks(app);
}

fn option(app: &mut App, name: &str) -> ComposeOption {
    shown_now(app).options.into_iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no word {name}"))
}

fn say_words(app: &mut App, words: &[&str]) {
    for word in words {
        let option = option(app, word);
        assert_eq!(option.refused, "", "{word}");
        intent(app, ComposeIntent::Add(option.key));
    }
}

fn source(app: &App, id: &RecordId) -> Option<SourceDef> {
    app.world().resource::<SourceTableRes>().0.get(id).cloned()
}

fn book(app: &mut App) -> (Vec<RecordId>, Option<RecordId>) {
    let index = app.world().resource::<EffectIndex>().get(StatOwner::Player(HOST_KEY)).unwrap();
    let book = &app.world().get::<Effects>(index).unwrap().book;
    (book.known().to_vec(), book.selected().cloned())
}

fn made(app: &mut App) -> Option<RecordId> {
    book(app).0.into_iter().find(|id| id.as_str().starts_with("save:"))
}

#[test]
fn a_spell_is_put_together_made_and_ready() {
    let mut app = app();
    let start = shown_now(&mut app);
    assert!(!start.ready && start.entries.is_empty() && start.note.contains("how it travels"), "{start:?}");
    let groups: Vec<_> = start.options.iter().map(|o| o.group.as_str()).fold(Vec::new(), |mut all, g| {
        if all.last() != Some(&g) {
            all.push(g);
        }
        all
    });
    assert_eq!(groups.len(), 5, "each kind stands together: {groups:?}");
    let every = start.options.iter().map(|o| &o.refused).chain([&start.note, &start.heading]);
    assert!(every.clone().all(|t| !t.contains("spellwords-")), "every text is there: {:?}", every.collect::<Vec<_>>());

    assert!(option(&mut app, "Flame").refused.contains("how it travels"));
    say_words(&mut app, &["Bolt"]);
    assert!(option(&mut app, "Stronger").refused.contains("before you change it"));
    say_words(&mut app, &["Flame", "Stronger", "Gathered"]);
    let now = shown_now(&mut app);
    assert!(now.ready, "{now:?}");
    assert_eq!(now.entries.len(), 4);
    assert!(now.entries[1].starts_with("Gathered") && now.entries[2].starts_with("Flame"), "{:?}", now.entries);
    assert_eq!((now.name.as_str(), now.note.as_str()), ("Flame Bolt", ""));
    assert!(now.totals.iter().any(|t| t.value.contains("1.2")), "{:?}", now.totals);

    intent(&mut app, ComposeIntent::Name("My Fire".into()));
    intent(&mut app, ComposeIntent::Make);
    assert!(!is_open(&app));
    let id = made(&mut app).expect("the player knows it");
    assert_eq!(book(&mut app).1, Some(id.clone()), "and has it ready");
    let source = source(&app, &id).unwrap();
    assert!(matches!(source.casting, Some(Casting::WindUp { .. })) && source.effects[0].range == Range::Target, "{source:?}");
    let name = app.world_mut().run_system_once(move |texts: SpellTexts| texts.page().unwrap().name(&id)).unwrap();
    assert_eq!(name, "My Fire");
}

#[test]
fn a_word_goes_out_with_what_needs_it_and_an_emptied_name_stays_empty() {
    let mut app = app();
    say_words(&mut app, &["Bolt", "Flame", "Stronger"]);
    intent(&mut app, ComposeIntent::Name(String::new()));
    let now = shown_now(&mut app);
    assert!(!now.ready && now.name.is_empty() && now.note.contains("name"), "{now:?}");
    intent(&mut app, ComposeIntent::Open(1));
    assert!(shown_now(&mut app).remove_label.contains("1 more word"), "{}", shown_now(&mut app).remove_label);
    intent(&mut app, ComposeIntent::Remove(1));
    let now = shown_now(&mut app);
    assert_eq!((now.entries.len(), now.open, now.ready), (1, None, false));
    say_words(&mut app, &["Mend"]);
    assert_eq!(shown_now(&mut app).name, "Mend Bolt", "other words, another suggestion");
    intent(&mut app, ComposeIntent::Close);
    assert!(!is_open(&app) && made(&mut app).is_none());
}

#[test]
fn it_is_there_after_a_load_and_the_same_spell_is_not_made_twice() {
    let mut app = app();
    say_words(&mut app, &["Self", "Mend"]);
    intent(&mut app, ComposeIntent::Make);
    let id = made(&mut app).unwrap();
    let whole = source(&app, &id);
    open(app.world_mut()).unwrap();
    ticks(&mut app);
    say_words(&mut app, &["Self", "Mend"]);
    intent(&mut app, ComposeIntent::Make);
    assert!(is_open(&app) && shown_now(&mut app).note.contains("already"));

    let saved = app.world().resource::<CreatedRecords>().overlay().clone();
    assert_eq!(saved.created.len(), 1);
    crate::created::replace(app.world_mut(), <_>::default());
    assert_eq!(source(&app, &id), None, "another game does not have it");
    crate::created::replace(app.world_mut(), saved);
    assert!(whole.is_some() && source(&app, &id) == whole);
}

/// Content that no longer takes the sentence leaves the player a spell that does nothing, not a hole in the book.
#[test]
fn a_spell_whose_words_no_longer_fit_stays_in_the_book() {
    let mut app = app();
    say_words(&mut app, &["Self", "Mend"]);
    intent(&mut app, ComposeIntent::Make);
    let id = made(&mut app).unwrap();
    let limits = app.world().resource::<WordLimits>().0;
    app.world_mut().resource_mut::<WordLimits>().0.max = 1;
    ticks(&mut app);
    assert_eq!(source(&app, &id).expect("still a source").effects.len(), 0);
    app.world_mut().resource_mut::<WordLimits>().0 = limits;
    ticks(&mut app);
    assert!(!source(&app, &id).unwrap().effects.is_empty(), "the words fit again, and so does the spell");
}

fn magic_rows(app: &mut App) -> Vec<sf_ui_screens::ListRow> {
    app.world_mut().query::<&sf_ui_screens::ListScreen>().single(app.world()).unwrap().model.rows().cloned().collect()
}

/// The owner, 2026-12-25: anywhere outside a fight, and free. The world waits meanwhile, and the new spell is ready all the same.
#[test]
fn the_magic_window_makes_a_spell_that_is_ready_though_the_world_waits() {
    use crate::cast::readied::{PickSpell, Readied};
    use crate::magic_window::{MAGIC, MagicOpen};
    let mut app = app();
    intent(&mut app, ComposeIntent::Close);
    app.world_mut().resource_mut::<Time<bevy_time::Virtual>>().pause();
    app.world_mut().write_message(MagicOpen);
    ticks(&mut app);
    let first = magic_rows(&mut app).remove(0);
    assert_eq!((first.name.as_str(), first.act.as_str(), first.muted), ("Make a spell", "Make a spell", false));
    app.world_mut().write_message(sf_ui_screens::ListRowChosen { screen: MAGIC.into(), key: first.key.clone() });
    ticks(&mut app);
    assert!(is_open(&app));
    say_words(&mut app, &["Self", "Mend"]);
    intent(&mut app, ComposeIntent::Make);
    assert!(!is_open(&app) && app.world().resource::<ScreenStackRes>().0.is_open(MAGIC), "back in the magic window");
    assert!(made(&mut app).is_none(), "the book waits for the world");
    let rows = magic_rows(&mut app);
    let new = rows.iter().find(|r| r.chosen && r.name == "Mend Self");
    let id = new.unwrap_or_else(|| panic!("listed and ready: {rows:?} {:?} {:?}", app.world().resource::<Readied>(), EffectCommand::waiting(app.world()))).key.clone();

    // It can be picked like any other, and is still the one when the world goes on.
    let id = RecordId::new(&id);
    app.world_mut().write_message(PickSpell(id.clone()));
    ticks(&mut app);
    assert_eq!(app.world().resource::<Readied>().source, Some(id.clone()));
    open(app.world_mut()).unwrap();
    ticks(&mut app);
    say_words(&mut app, &["Self", "Mend"]);
    intent(&mut app, ComposeIntent::Make);
    assert!(is_open(&app) && shown_now(&mut app).note.contains("already"), "not twice, also while the world waits");
    intent(&mut app, ComposeIntent::Close);
    app.world_mut().resource_mut::<Time<bevy_time::Virtual>>().unpause();
    ticks(&mut app);
    assert_eq!(book(&mut app).1, Some(id.clone()));
    assert_eq!(magic_rows(&mut app).iter().filter(|r| r.key == id.as_str()).count(), 1);
}

#[test]
fn nobody_makes_a_spell_in_a_fight() {
    use crate::magic_window::{MAGIC, MagicOpen};
    use sf_ai_bevy::{AiActor, AiHostilities};
    let mut app = app();
    say_words(&mut app, &["Self", "Mend"]);
    assert!(shown_now(&mut app).ready);
    app.init_resource::<AiHostilities>();
    let key = sf_rpg::ActorKey(7);
    app.world_mut().spawn(AiActor(key));
    let now = sf_ai::PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
    let cfg = sf_ai_bevy::AiCombatConfig::default().0;
    let target = sf_ai::PerceptTarget::Player(HOST_KEY);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(key).add(target, sf_ai::HostileReason::Script, now, &cfg);
    ticks(&mut app);
    let now = shown_now(&mut app);
    assert!(!now.ready && now.note.contains("fighting"), "{now:?}");
    intent(&mut app, ComposeIntent::Make);
    assert!(is_open(&app) && made(&mut app).is_none());
    intent(&mut app, ComposeIntent::Close);
    assert!(open(app.world_mut()).unwrap_err().contains("fighting"));
    app.world_mut().write_message(MagicOpen);
    ticks(&mut app);
    let first = magic_rows(&mut app).remove(0);
    assert!(first.muted && first.detail.notes[0].contains("fighting"));
    app.world_mut().write_message(sf_ui_screens::ListRowChosen { screen: MAGIC.into(), key: first.key });
    ticks(&mut app);
    assert!(!is_open(&app));
}

/// Switched off, as in the game today, the magic window has no such row.
#[test]
fn without_spells_of_words_there_is_nothing_to_make() {
    let mut app = app();
    intent(&mut app, ComposeIntent::Close);
    app.world_mut().write_message(SetTunable::new("magic.words.enabled", "false".to_owned(), SetBy::Console));
    ticks(&mut app);
    app.world_mut().write_message(crate::magic_window::MagicOpen);
    ticks(&mut app);
    assert!(magic_rows(&mut app).iter().all(|r| r.name != "Make a spell"));
}
