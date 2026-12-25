//! The step of shaping a person, played through the creation screen over made-up people; and the shipped step, people and words.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use bevy_math::CompassOctant::{self, East, South, West};
use sf_human_bevy::HumanSettings;
use sf_human_bevy::sf_human::measures::{HUMAN_RECORDS, apply_default_records, register_kinds};
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_rpg::chargen::{ChargenFlow, ChargenShow, StepKind};
use sf_ui_screens::{ChargenPart, ChargenScreen};

use super::*;
use crate::chargen::{NEW_GAME_FLOW, PlayerIdentity};
use crate::chargen_screen::looks_tests::{app_over, db, flow_file, open_screen, send, tab};
use crate::chargen_screen::{ChargenConfirmed, ChargenHost, OpenChargen};

const PEOPLE: &str = r#"[
  define(kind: "sf.human.slider", id: "reach", value: (page: "limbs", changes: {}, uses: [], range: (-2, 2))),
  define(kind: "sf.human.slider", id: "brow", value: (page: "mask", changes: {}, uses: [], range: (-2, 2))),
  define(kind: "sf.human.slider", id: "snout", value: (page: "mask", changes: {}, uses: [], range: (-2, 2))),
  define(kind: "sf.human.preset", id: "heron", value: (weights: { "reach": 1, "snout": 1 })),
  define(kind: "sf.human.preset", id: "badger", value: (weights: { "reach": -1, "brow": 1, "snout": -1 })),
]"#;

/// The creation with the made-up people and a step that offers them, or the shipped ones.
fn creation(made_up: bool, enabled: Option<bool>) -> App {
    let mut shared = db(&[]);
    let records = Arc::get_mut(&mut shared).expect("not shared yet");
    register_kinds(records).unwrap();
    let source = records.add_source("people", &[]);
    if made_up {
        let flow = flow_file();
        let (before, step) = flow.split_once("shape: Some((").expect("the shipped flow has the step");
        let (_, after) = step.split_once("))),\n").unwrap();
        let step = r#"shape: Some((front: ["reach", "nobody has it"], pages: [("mask", "t-mask"), ("empty", "t-empty"), ("limbs", "t-limbs")], mixes: ["mask"]"#;
        for file in [PEOPLE.to_owned(), format!("{before}{step}))),\n{after}")] {
            let done = apply_record_file(records, source, &file, RecordFormat::Ron).unwrap();
            assert!(done.errors.is_empty(), "{:?}", done.errors);
        }
    } else {
        let done = apply_default_records(records, source).unwrap();
        assert!(done.errors.is_empty(), "{HUMAN_RECORDS}: {:?}", done.errors);
    }
    let (mut app, _) = app_over(shared);
    if let Some(enabled) = enabled {
        app.insert_resource(HumanSettings { enabled });
    }
    app
}

fn view(app: &mut App, screen: Entity) -> Mut<'_, ChargenScreen> {
    app.world_mut().get_mut::<ChargenScreen>(screen).unwrap()
}

/// The open step's page and rows.
fn page(app: &mut App, screen: Entity) -> (usize, Vec<ChargenRow>) {
    let view = view(app, screen);
    let ChargenBody::Rows { page, rows } = view.model.tabs[view.tab()].body.clone() else { panic!("rows") };
    (page, rows)
}

/// The rows as the player reads them.
fn read(app: &mut App, screen: Entity) -> Vec<String> {
    page(app, screen).1.iter().map(|r| format!("{} {}", r.label, r.value).trim_end().to_owned()).collect()
}

/// Down to the row called `label`, then `key`, or Confirm without one.
fn on(app: &mut App, screen: Entity, label: &str, key: Option<CompassOctant>) {
    let row = page(app, screen).1.iter().position(|r| r.label == label).unwrap_or_else(|| panic!("no row {label}"));
    let mut view = view(app, screen);
    let step = view.tab();
    view.open_tab(step);
    for _ in 0..row {
        assert_eq!(view.navigate(South), None);
    }
    assert_eq!(view.focus(), Some(ChargenPart::Row(row)));
    let intent = if let Some(key) = key { view.navigate(key) } else { view.activate(ChargenPart::Row(row), false) };
    send(app, screen, intent.unwrap_or_else(|| panic!("{label} says nothing")));
}

fn confirmed(app: &mut App, screen: Entity) -> PlayerIdentity {
    send(app, screen, ChargenIntent::Confirm);
    let made: Vec<ChargenConfirmed> = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().collect();
    assert_eq!(made.len(), 1);
    made[0].identity.clone()
}

fn steps(app: &App, screen: Entity) -> Vec<StepKind> {
    app.world().get::<ChargenHost>(screen).unwrap().flow.steps.iter().map(|s| s.kind).collect()
}

/// The screen on the step.
fn at_the_step(app: &mut App, new_game: bool) -> Entity {
    let screen = open_screen(app, new_game);
    let step = tab(app, screen, "person");
    view(app, screen).open_tab(step);
    screen
}

#[test]
fn a_person_picked_mixed_and_moved_is_the_character_confirmed() {
    let mut app = creation(true, Some(true));
    let screen = at_the_step(&mut app, true);
    let own = "chargen-shape-from chargen-shape-own";
    assert_eq!(read(&mut app, screen), [own], "the game's own look has nothing more to say");
    on(&mut app, screen, "chargen-shape-from", Some(East));
    let first = ["chargen-shape-from badger", "chargen-shape-like chargen-shape-nobody", "reach -1.0", "chargen-shape-further"];
    assert_eq!(read(&mut app, screen), first, "by name, and only sliders there are");
    on(&mut app, screen, "chargen-shape-like", Some(West));
    assert_eq!(read(&mut app, screen)[1..4], ["chargen-shape-like heron", "chargen-shape-how-much 40 %", "reach -1.0"], "round the end of the list");
    on(&mut app, screen, "chargen-shape-how-much", Some(East));
    assert_eq!(read(&mut app, screen)[2], "chargen-shape-how-much 45 %");
    on(&mut app, screen, "reach", Some(East));
    on(&mut app, screen, "reach", Some(East));
    assert_eq!(read(&mut app, screen)[3], "reach -0.6");

    on(&mut app, screen, "chargen-shape-further", None);
    assert_eq!(read(&mut app, screen), ["chargen-shape-part t-mask", "brow +0.5", "snout -0.1", "chargen-back"]);
    on(&mut app, screen, "brow", Some(West));
    let mask = page(&mut app, screen).0;
    on(&mut app, screen, "chargen-shape-part", Some(East));
    assert_eq!(read(&mut app, screen), ["chargen-shape-part t-limbs", "reach -0.6", "chargen-back"], "a part without a slider is none");
    assert_eq!(BTreeSet::from([0, mask, page(&mut app, screen).0]).len(), 3, "a page each");
    on(&mut app, screen, "chargen-back", None);
    assert_eq!(read(&mut app, screen)[0], "chargen-shape-from badger");

    let step = tab(&app, screen, "person");
    assert_eq!(view(&mut app, screen).model.tabs[step].answer, "badger", "in the line of steps");
    let shape = confirmed(&mut app, screen).shape;
    let near = |name: &str, to: f32| assert!((shape.get(name).unwrap() - to).abs() < 1e-4, "{name}: {shape:?}");
    near("reach", -0.6);
    near("brow", 0.4);
    near("snout", -0.1);
}

#[test]
fn the_games_own_look_has_no_shape() {
    let mut app = creation(true, Some(true));
    let screen = at_the_step(&mut app, true);
    on(&mut app, screen, "chargen-shape-from", Some(East));
    on(&mut app, screen, "chargen-shape-from", Some(West));
    assert_eq!(confirmed(&mut app, screen).shape, HumanShape::default());
}

#[test]
fn the_step_is_asked_only_with_the_human_on_and_never_in_windows() {
    for off in [None, Some(false)] {
        let mut app = creation(true, off);
        let screen = open_screen(&mut app, true);
        assert!(!steps(&app, screen).contains(&StepKind::Shape), "{off:?}");
    }
    let mut app = creation(true, Some(true));
    app.world_mut().write_message(OpenChargen { new_game: true, show: Some(ChargenShow::Windows) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    assert!(!steps(&app, screen).contains(&StepKind::Shape));
}

#[test]
fn a_living_character_stays_as_they_are_until_something_is_touched() {
    let shape = HumanShape(vec![("reach".into(), 0.45), ("a shape of the model".into(), 7.0)]);
    for on_ in [true, false] {
        let mut app = creation(true, Some(on_));
        app.world_mut().get_resource_or_init::<PlayerIdentity>().shape = shape.clone();
        let screen = open_screen(&mut app, false);
        assert_eq!(confirmed(&mut app, screen).shape, shape, "asked: {on_}");
    }
    let mut app = creation(true, Some(true));
    app.world_mut().get_resource_or_init::<PlayerIdentity>().shape = shape.clone();
    let screen = at_the_step(&mut app, false);
    assert_eq!(read(&mut app, screen)[0], "chargen-shape-from chargen-shape-now");
    on(&mut app, screen, "chargen-shape-from", Some(East));
    on(&mut app, screen, "chargen-shape-from", Some(West));
    assert_eq!(read(&mut app, screen)[0], "chargen-shape-from chargen-shape-now", "one can come back to oneself");
    on(&mut app, screen, "reach", Some(East));
    let made = confirmed(&mut app, screen).shape;
    assert_eq!((made.get("a shape of the model"), made.get("reach").map(signed)), (Some(7.0), Some("+0.6".into())), "on the slider's grid");
    // A new game over them starts without a shape.
    let mut app = creation(true, Some(true));
    app.world_mut().get_resource_or_init::<PlayerIdentity>().shape = shape;
    let screen = at_the_step(&mut app, true);
    assert_eq!(read(&mut app, screen).len(), 1);
}

/// `ui.chargen.slider_step` from the store.
#[test]
fn chargen_how_far_a_slider_goes_at_a_press_is_a_tunable() {
    use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
    let mut app = creation(true, Some(true));
    app.add_plugins(TunablesPlugin);
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id("ui.chargen.slider_step").unwrap();
    tunables.set_noted(id, Value::Float(0.25), SetBy::Console, None).unwrap();
    app.update();
    let screen = at_the_step(&mut app, true);
    on(&mut app, screen, "chargen-shape-from", Some(East));
    on(&mut app, screen, "reach", Some(East));
    assert_eq!(read(&mut app, screen)[2], "reach 0");
}

#[test]
fn an_ask_that_no_row_of_now_answers_changes_nothing() {
    let mut app = creation(true, Some(true));
    let screen = at_the_step(&mut app, true);
    let step = tab(&app, screen, "person");
    for asked in [ChargenIntent::Slide { tab: step, row: 0, to: 1.0 }, ChargenIntent::Step { tab: step, row: 5, by: 1 }, ChargenIntent::Press { tab: 0, row: 0 }] {
        send(&mut app, screen, asked);
        assert_eq!(read(&mut app, screen), ["chargen-shape-from chargen-shape-own"]);
    }
    assert_eq!((turned(0, -1, 3), turned(2, 1, 3), turned(1, -5, 3), turned(0, i32::MIN, 1)), (2, 0, 2, 0));
    assert_eq!([0.0, -0.04, 1.5, -10.0].map(signed), ["0", "0", "+1.5", "-10.0"]);
}

/// The shipped step fits the shipped people and sliders, and all of them have a word.
#[test]
fn the_shipped_chargen_step_people_and_words_fit_together() {
    let app = creation(false, Some(true));
    let records = app.world().resource::<crate::stats::MwStats>().db.clone();
    let book = Book::from_records(&records);
    let flow = records.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)).unwrap();
    let step = flow.steps.iter().find_map(|s| s.shape.as_ref()).unwrap();
    let pages: BTreeSet<&str> = step.pages.iter().map(|p| p.0.as_str()).collect();
    assert!(!step.front.is_empty() && step.front.iter().all(|s| book.sliders.contains_key(s)), "{:?}", step.front);
    assert_eq!(pages, book.sliders.values().map(|s| s.page.as_str()).collect(), "every slider is in a part, every part has one");
    assert!(!step.mixes.is_empty() && step.mixes.iter().all(|m| pages.contains(m.as_str())), "{:?}", step.mixes);
    assert!(book.presets.len() > 1);

    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = sf_ui::L10nSource { mod_id: "base".into(), locale: en.clone(), path: "l10n/en/bevyrrowind.ftl".into(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl") };
    let (localizer, issues) = Localizer::build(&[en], &[words], false);
    assert!(issues.is_empty(), "{issues:?}");
    let people = book.presets.keys().map(|id| word_key("person", id));
    let sliders = book.sliders.keys().map(|id| word_key("slider", id));
    let fixed = ["from", "like", "how-much", "further", "part", "own", "now", "nobody", "percent"].map(|k| format!("chargen-shape-{k}"));
    let titles = flow.steps.iter().filter(|s| s.kind == StepKind::Shape).flat_map(|s| [Some(s.title.clone()), s.question.clone()]).flatten();
    let parts = step.pages.iter().map(|p| p.1.clone());
    let missing: Vec<String> = people.chain(sliders).chain(fixed).chain(titles).chain(parts).filter(|key| !localizer.has(key)).collect();
    assert!(missing.is_empty(), "no word for {missing:?}");
    assert_eq!(percent(Some(&localizer), 0.4), "40 %");
    let shown = ShapeHost::asked(&records, Some(&localizer), step, &HumanShape::default());
    assert!(shown.starts.iter().skip(1).map(|s| &s.1).is_sorted(), "by name");
}
