//! The step of shaping a person, played through the creation screen over made-up people; and the shipped step, people and words.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_math::CompassOctant::{self, East, South, West};
use bevy::prelude::{Assets, Mesh, StandardMaterial, Transform, TransformPlugin};
use sf_character_bevy::Character;
use sf_human_bevy::{Human, HumanBody, HumanPlugin, HumanSettings};
use sf_human_bevy::sf_human::measures::{HUMAN_RECORDS, apply_default_records, register_kinds};
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_rpg::chargen::{ChargenFlow, ChargenShow, StepKind};
use sf_ui_screens::{ChargenPart, ChargenScreen};

use super::*;
use crate::chargen::{NEW_GAME_FLOW, PlayerIdentity};
use crate::chargen_screen::looks_tests::{app_over, db, flow_file, names, open_screen, send, tab};
use crate::chargen_figure::{ChargenFigure, PersonJoints, framed};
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

/// The creation with bodies for its figure.
fn creation_with_a_figure(enabled: bool) -> App {
    let mut app = creation(true, Some(enabled));
    let db = app.world().resource::<crate::stats::MwStats>().db.clone();
    app.insert_resource(names(db));
    app
}

/// Every figure there is: a shaped person's shape, or none for the game's own body.
fn figures(app: &mut App) -> Vec<(Entity, Option<HumanShape>)> {
    let mut q = app.world_mut().query_filtered::<(Entity, Option<&Human>, Has<Character>), With<ChargenFigure>>();
    let figures = q.iter(app.world()).map(|(e, human, character)| {
        assert_ne!(human.is_some(), character, "one of the two");
        (e, human.map(|h| h.shape.clone()))
    });
    figures.collect()
}

fn figure(app: &mut App) -> (Entity, Option<HumanShape>) {
    let [one] = &figures(app)[..] else { panic!("one figure") };
    one.clone()
}

/// The shape of the picks.
fn drafted(app: &App, screen: Entity) -> HumanShape {
    app.world().get::<ChargenHost>(screen).unwrap().draft().unwrap().shape.clone()
}

#[test]
fn chargen_the_figure_is_the_person_being_shaped_and_the_games_own_body_again() {
    let mut app = creation_with_a_figure(true);
    let before = app.world().entities().count_spawned();
    let screen = at_the_step(&mut app, true);
    let (own, none) = figure(&mut app);
    assert_eq!(none, None, "the game's own look");

    on(&mut app, screen, "chargen-shape-from", Some(East));
    let (person, shape) = figure(&mut app);
    assert_eq!(shape, Some(drafted(&app, screen)));
    assert!(app.world().get_entity(own).is_err());
    let human = app.world().get::<Human>(person).unwrap();
    assert_eq!((human.model.as_str(), &human.worn[..]), (sf_human_bevy::MADE_UP, &[][..]), "a step that names no model");
    on(&mut app, screen, "reach", Some(East));
    let slid = drafted(&app, screen);
    assert_ne!(Some(&slid), shape.as_ref());
    assert_eq!(figure(&mut app), (person, Some(slid)), "at once, and the same one");

    on(&mut app, screen, "chargen-shape-from", Some(West));
    assert_eq!(figure(&mut app).1, None, "the game's own look again");
    // The switch, with a person on the screen.
    on(&mut app, screen, "chargen-shape-from", Some(East));
    assert!(figure(&mut app).1.is_some());
    app.insert_resource(HumanSettings { enabled: false });
    app.update();
    assert_eq!(figure(&mut app).1, None);
    app.insert_resource(HumanSettings { enabled: true });
    app.update();
    assert!(figure(&mut app).1.is_some());
    app.world_mut().despawn(screen);
    app.update();
    assert_eq!((figures(&mut app).len(), app.world().entities().count_spawned()), (0, before), "nothing left");
}

/// Somebody who has a shape: their person when the human is on, also in the windows, which do not ask for it; else the game's body.
#[test]
fn chargen_the_figure_of_a_living_character_has_the_shape_they_have_only_with_the_human_on() {
    let shape = HumanShape(vec![("reach".into(), 0.45)]);
    for (enabled, show) in [(true, None), (false, None), (true, Some(ChargenShow::Windows))] {
        let mut app = creation_with_a_figure(enabled);
        app.world_mut().get_resource_or_init::<PlayerIdentity>().shape = shape.clone();
        app.world_mut().write_message(OpenChargen { new_game: false, show });
        app.update();
        app.update();
        for (_, shown) in figures(&mut app) {
            assert_eq!(shown, enabled.then(|| shape.clone()), "{show:?}");
        }
        assert!(show.is_some() || figures(&mut app).len() == 1);
    }
}

/// The old figure stays on the stage until the stage has turned to the new one, and one that never came there does not stay.
#[test]
fn chargen_the_figure_before_goes_once_the_next_is_on_the_stage() {
    use sf_character_bevy::OnStage;
    let on_stage = |app: &mut App, e: Entity| _ = app.world_mut().entity_mut(e).insert(OnStage(bevy::camera::visibility::RenderLayers::layer(1)));
    let mut app = creation_with_a_figure(true);
    let before = app.world().entities().count_spawned();
    let screen = at_the_step(&mut app, true);
    let own = figure(&mut app).0;
    on_stage(&mut app, own);
    on(&mut app, screen, "chargen-shape-from", Some(East));
    let there = |app: &mut App| figures(app).into_iter().map(|f| f.0).collect::<Vec<_>>();
    let both = there(&mut app);
    assert!(both.len() == 2 && both.contains(&own));
    let person = both.into_iter().find(|&e| e != own).unwrap();
    // Back and there again before the person was ready.
    on(&mut app, screen, "chargen-shape-from", Some(West));
    let now = there(&mut app);
    assert!(now.len() == 2 && now.contains(&own) && !now.contains(&person));
    on(&mut app, screen, "chargen-shape-from", Some(East));
    let person = there(&mut app).into_iter().find(|&e| e != own).unwrap();
    app.world_mut().entity_mut(own).remove::<OnStage>();
    on_stage(&mut app, person);
    app.update();
    assert_eq!(there(&mut app), [person]);
    on(&mut app, screen, "chargen-shape-from", Some(West));
    assert_eq!(there(&mut app).len(), 2);
    app.world_mut().despawn(screen);
    app.update();
    assert_eq!((figures(&mut app).len(), app.world().entities().count_spawned()), (0, before), "both go with the screen");
}

/// The person that is really built: turned by the screen's slider, framed by the shipped rows.
#[test]
fn chargen_the_figure_of_a_person_is_turned_and_framed() {
    let mut app = creation_with_a_figure(true);
    app.add_plugins((bevy::app::TaskPoolPlugin::default(), bevy::asset::AssetPlugin::default(), TransformPlugin))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
        .add_plugins(HumanPlugin);
    app.update();
    app.insert_resource(HumanSettings { enabled: true });
    let screen = at_the_step(&mut app, true);
    on(&mut app, screen, "chargen-shape-from", Some(East));
    let person = figure(&mut app).0;
    let root = (0..1000).find_map(|_| {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.world().get::<HumanBody>(person)?.root()
    });
    let root = root.expect("a person");
    let at = |app: &App| app.world().get::<Transform>(root).unwrap().rotation;
    app.update();
    let straight = at(&app);
    view(&mut app, screen).turn(900.0);
    app.update();
    let wanted = bevy_math::Quat::from_rotation_y(sf_ui::turn::angle(900.0));
    assert!(at(&app).angle_between(wanted) < 1e-3 && straight.angle_between(wanted) > 0.1);

    // The shipped shots, wherever the person stands.
    let mut db = RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let source = db.add_source("shots", &[]);
    // Its patches of the framework's records have nothing to patch here.
    apply_record_file(&mut db, source, &mw_base::GAME.text("records/inventory.ron"), RecordFormat::Ron).unwrap();
    app.world_mut().get_mut::<Transform>(person).unwrap().translation = bevy_math::Vec3::new(5.0, -2.0, 3.0);
    app.update();
    let head = app.world().get::<HumanBody>(person).unwrap().model().unwrap().joint("head").unwrap();
    let head = app.world().get::<HumanBody>(person).unwrap().joints()[usize::from(head)];
    let head = app.world().get::<bevy_transform::components::GlobalTransform>(head).unwrap().translation().y + 2.0;
    let shots = move |joints: PersonJoints| {
        let shot = |shots: &[&str]| framed(&db, shots, |name| joints.find_on(person, name)).expect("a picture");
        [shot(&["person"]), shot(&["head"]), shot(&["person_body", "person"]), shot(&["person_face", "person"])]
    };
    let [whole, head_step, body_part, face_part] = app.world_mut().run_system_once(shots).unwrap();
    assert_eq!((head_step, body_part), (whole, whole), "a bone only the game's bodies have");
    assert!((face_part.shown.y - head).abs() < 1e-3 && face_part.shown.x.abs() < 1e-3, "{face_part:?} for a head at {head}");
    assert!(face_part.eye.z < whole.eye.z, "closer");
}

/// The shipped step's person has a model, and what they wear fits it.
#[test]
fn chargen_the_shipped_person_wears_what_there_is_for_their_model() {
    let mut app = creation(false, Some(true));
    let screen = open_screen(&mut app, true);
    let human = app.world().get::<ChargenHost>(screen).unwrap().human.clone();
    assert_eq!(human.model, sf_human_bevy::MADE_UP, "until a real one is there");
    let (library, mut model) = (sf_human_bevy::HumanLibrary::default(), sf_human_bevy::sf_human::sample::made_up());
    model.add_parts(&sf_human_bevy::sf_human::Parts::framework().expect("the framework's parts of a body"));
    assert!(!human.worn.is_empty());
    for name in &human.worn {
        assert!(library.wardrobe().garment(&model, name).is_some_and(|g| g.is_ok()), "{name}");
    }
}
