//! The other ways to a class from the full screen's question: there, through them, and back to it.

use super::*;
use crate::chargen_questions::tests::{made_up, reply};
use sf_ui_screens::ChargenPart;

/// The full screen of a new game with the questions of the player's game, `edit` over the files, open at the class.
fn at_class(edit: impl Fn(String) -> String) -> (App, Entity) {
    let db = people(edit);
    let (mut app, _) = app_over(db.clone());
    app.insert_resource(CreatedRecords::new(db)).init_resource::<Toasts>().insert_resource(made_up());
    app.world_mut().write_message(OpenChargen { new_game: true, show: Some(ChargenShow::Tabs) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    let mut host = app.world_mut().get_mut::<ChargenHost>(screen).unwrap();
    host.ways.seed = 7;
    let class = host.flow.step("class").unwrap();
    tabs(&mut app, screen).open_tab(class);
    choose_class(&mut app, screen, "Weaver");
    (app, screen)
}

fn tabs(app: &mut App, screen: Entity) -> Mut<'_, ChargenScreen> {
    app.world_mut().get_mut::<ChargenScreen>(screen).expect("the question")
}

/// The open step's options and the pick's name.
fn offered(app: &mut App, screen: Entity) -> (Vec<String>, Option<String>) {
    let s = tabs(app, screen);
    let ChargenBody::Options { options, picked } = &s.model.tabs[s.tab()].body else { panic!("a list") };
    let names: Vec<String> = options.iter().map(|o| o.name.clone()).collect();
    let pick = picked.map(|p| names[p].clone());
    (names, pick)
}

fn choose_class(app: &mut App, screen: Entity, name: &str) {
    let option = offered(app, screen).0.iter().position(|n| n == name).unwrap_or_else(|| panic!("no {name}"));
    press(app, screen, ChargenPart::Option(option), true);
}

/// Activates `part` of the question, as the running screen does.
fn press(app: &mut App, screen: Entity, part: ChargenPart, click: bool) {
    if let Some(intent) = tabs(app, screen).activate(part, click) {
        app.world_mut().write_message(ChargenScreenEvent { screen, intent });
    }
    app.update();
}

/// A direction in the question.
fn go(app: &mut App, screen: Entity, way: bevy_math::CompassOctant) -> Option<ChargenPart> {
    if let Some(intent) = tabs(app, screen).navigate(way) {
        app.world_mut().write_message(ChargenScreenEvent { screen, intent });
        app.update();
    }
    tabs(app, screen).focus()
}

/// The pick as the line of steps and the review say it.
fn answers(app: &mut App, screen: Entity) -> [String; 2] {
    let s = tabs(app, screen);
    let at = s.tab();
    let review = s.model.tabs.iter().find_map(|t| if let ChargenBody::Review { rows, .. } = &t.body { rows.iter().find(|r| r.tab == at) } else { None });
    [s.model.tabs[at].answer.clone(), review.expect("in the review").value.clone()]
}

/// The window of the flow has three ways; the list stands in the question itself, so two are left. No other step has any.
#[test]
fn the_full_chargen_screen_offers_the_files_other_ways() {
    let (mut app, screen) = at_class(|t| t);
    let ways: Vec<Vec<String>> = tabs(&mut app, screen).model.tabs.iter().map(|t| t.ways.clone()).filter(|w| !w.is_empty()).collect();
    assert_eq!(ways, [["sClassChoiceMenu1", "sClassChoiceMenu3"]]);
    // One more step gets them by its window in the file.
    let ways = r#"steps: [(id: "birthsign")], ways: [(title: Host("sName"), way: questionnaire("class_questions"))]"#;
    let (mut app, screen) = at_class(|t| t.replace(r#"steps: [(id: "birthsign")]"#, ways));
    let s = tabs(&mut app, screen);
    assert_eq!(s.model.tabs[s.tab() + 1].ways, ["Called"]);
}

#[test]
fn chargen_questions_from_the_full_screen_find_a_class_and_lead_back() {
    let (mut app, screen) = at_class(|t| t.replace("\"Monk\"", "\"Spellsword\""));
    let app = &mut app;
    press(app, screen, ChargenPart::Way(0), true);
    assert!(app.world().get::<ChargenScreen>(screen).is_none(), "one screen at a time");
    assert_eq!((shown(app, screen).window.as_str(), shown(app, screen).detail.as_str()), ("class/0/0", "Riddle 1?"));
    // Left in the middle: the old pick, the focus on the way's button.
    reply(app, screen, &[("Fight", 2)]);
    send(app, screen, ChargenWindowsIntent::Back);
    assert!(app.world().get::<ChargenWindowsScreen>(screen).is_none());
    assert_eq!((answers(app, screen), tabs(app, screen).focus()), (["Weaver", "Weaver"].map(str::to_owned), Some(ChargenPart::Way(0))));
    // From the first again; the result refused, then taken.
    press(app, screen, ChargenPart::Way(0), true);
    app.world_mut().get_mut::<ChargenHost>(screen).unwrap().ways.seed = 7;
    assert_eq!(shown(app, screen).detail, "Riddle 1?");
    reply(app, screen, &[("Fight", 10)]);
    // Nothing called Warrior is in the data: said, and nothing changes.
    let note = tabs(app, screen).model.note.clone();
    assert!(note.contains("Warrior"), "{note}");
    assert_eq!(answers(app, screen)[0], "Weaver");
    press(app, screen, ChargenPart::Way(0), true);
    send(app, screen, ChargenWindowsIntent::Back);
    assert!(tabs(app, screen).model.note.is_empty(), "said once");
}

/// The result is a class of the list.
#[test]
fn chargen_a_found_class_is_taken_by_done_and_not_by_back() {
    let (mut app, screen) = at_class(|t| t.replace("\"Warrior\"", "\"Weaver\""));
    let app = &mut app;
    // Nothing picked before.
    app.world_mut().get_mut::<ChargenHost>(screen).unwrap().choices.set("class", "nobody");
    for (intent, pick) in [(ChargenWindowsIntent::Back, "nobody"), (ChargenWindowsIntent::Done, "Weaver")] {
        press(app, screen, ChargenPart::Way(0), true);
        reply(app, screen, &[("Fight", 10)]);
        assert!(shown(app, screen).detail.ends_with("Weaver"), "{}", shown(app, screen).detail);
        send(app, screen, intent.clone());
        assert_eq!(app.world().get::<ChargenHost>(screen).unwrap().choices().get("class"), Some(pick), "{intent:?}");
    }
    assert_eq!((answers(app, screen), tabs(app, screen).focus()), (["Weaver", "Weaver"].map(str::to_owned), Some(ChargenPart::Next)));
}

/// Directions and confirm alone: to the form, a new specialization, back with the class, and Begin.
#[test]
fn chargen_a_class_is_made_from_the_full_screen_by_a_pad_alone() {
    let (mut app, screen) = at_class(|t| t);
    let app = &mut app;
    let mut at = tabs(app, screen).focus();
    for _ in 0..20 {
        if at == Some(ChargenPart::Way(1)) {
            break;
        }
        at = go(app, screen, South);
    }
    assert_eq!(at, Some(ChargenPart::Way(1)), "under the list");
    assert_eq!(answers(app, screen)[0], "Weaver", "no class passed on the way is the pick");
    let part = ChargenPart::Way(1);
    press(app, screen, part, false);
    let mut hands = Hands(ChargenWindowsScreen::new(shown(app, screen)));
    assert_eq!((hands.0.model.window.as_str(), hands.0.focus()), ("class/2", Some(Field(0))));
    assert_eq!(hands.go(app, screen, &[South]), Item(1, 0));
    assert_eq!(hands.confirm(app, screen), "class/2/1.0");
    hands.go(app, screen, &[South, South]);
    assert_eq!(hands.confirm(app, screen), "class/2", "a chooser leads back to its form");
    for _ in 0..12 {
        if hands.0.focus() == Some(DoneButton) {
            break;
        }
        hands.go(app, screen, &[South]);
    }
    let intent = hands.0.activate(DoneButton, false).unwrap();
    send(app, screen, intent);

    assert_eq!((answers(app, screen), tabs(app, screen).focus()), (["Wayfarer", "Wayfarer"].map(str::to_owned), Some(ChargenPart::Next)));
    let (names, pick) = offered(app, screen);
    assert_eq!((names[0].as_str(), pick.as_deref()), ("Wayfarer", Some("Wayfarer")), "in the list from now on");
    let facts = tabs(app, screen).chosen().facts;
    let first: Vec<(&str, &str)> = facts.iter().map(|f| (f.title.as_str(), f.lines[0].0.as_str())).collect();
    assert_eq!(first, [("chargen-attributes", "Strength"), ("chargen-major", "Block"), ("chargen-minor", "Longblade")], "this data has no word for a specialization");

    // Begin asks for the name first, then the game has the class.
    press(app, screen, ChargenPart::Confirm, false);
    press(app, screen, ChargenPart::Confirm, false);
    let taken = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().last().expect("confirmed");
    assert_eq!((taken.identity.class.as_str(), taken.made.as_ref().map(|c| c.name.as_str())), (DRAFT, Some("Wayfarer")));
    assert_eq!(taken.made.as_ref().map(|c| c.data.specialization), Some(tes3::esp::Specialization::Stealth));
    become_new(app.world_mut(), HOST_KEY, taken.identity, taken.made.as_ref()).unwrap();
    assert_eq!(app.world().resource::<CreatedRecords>().overlay().created.len(), 1);
}

/// Directions, confirm and Back alone: the class chosen before the walk to a way is still chosen after it.
#[test]
fn chargen_a_look_at_another_way_keeps_the_class() {
    let (mut app, screen) = at_class(|t| t);
    let app = &mut app;
    let names = offered(app, screen).0;
    assert!(names.len() > 1, "{names:?}");
    // Up to the first class, then down over all the others.
    while go(app, screen, North) != Some(ChargenPart::Option(0)) {}
    let first = &names[0];
    assert_eq!(answers(app, screen)[0], *first);
    for way in [0, 1] {
        while go(app, screen, South) != Some(ChargenPart::Way(way)) {}
        assert_eq!(answers(app, screen), [first.clone(), first.clone()]);
        press(app, screen, ChargenPart::Way(way), false);
        assert!(app.world().get::<ChargenScreen>(screen).is_none());
        send(app, screen, ChargenWindowsIntent::Back);
        assert_eq!((answers(app, screen)[0].as_str(), tabs(app, screen).focus()), (first.as_str(), Some(ChargenPart::Way(way))));
    }
    go(app, screen, North);
    assert_eq!(go(app, screen, North), Some(ChargenPart::Option(0)), "into the list: to the pick");
}

/// `ui.chargen.stay_s` reaches the screen.
#[test]
fn the_chargen_tunables_reach_the_screen() {
    use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
    use sf_ui_screens::chargen_screen::ChargenStay;
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    crate::chargen_screen::tune(&mut app);
    app.update();
    assert_eq!(*app.world().resource::<ChargenStay>(), ChargenStay::default());
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id("ui.chargen.stay_s").unwrap();
    tunables.set_noted(id, Value::Float(3.0), SetBy::Console, None).unwrap();
    app.update();
    assert_eq!(*app.world().resource::<ChargenStay>(), ChargenStay(3.0));
}

/// Back never takes, the form keeps what was typed, and a made class is not lost by a look at the list.
#[test]
fn chargen_back_from_the_form_keeps_the_old_pick_and_a_made_class_stays_in_the_list() {
    let (mut app, screen) = at_class(|t| t);
    let app = &mut app;
    press(app, screen, ChargenPart::Way(1), true);
    type_name(app, screen, "Pebble Counter");
    send(app, screen, ChargenWindowsIntent::Open { part: 1, link: 0 });
    send(app, screen, ChargenWindowsIntent::Back);
    assert_eq!(shown(app, screen).window, "class/2", "from the chooser to the form");
    send(app, screen, ChargenWindowsIntent::Back);
    assert_eq!(answers(app, screen)[0], "Weaver");
    assert!(!offered(app, screen).0.contains(&"Pebble Counter".to_owned()));
    // Without a name it is not taken; with one it is.
    press(app, screen, ChargenPart::Way(1), true);
    assert!(matches!(&shown(app, screen).parts[0], ChargenWindowPart::Text { value, .. } if value == "Pebble Counter"));
    type_name(app, screen, " ");
    send(app, screen, ChargenWindowsIntent::Done);
    assert!(!shown(app, screen).notice.is_empty());
    type_name(app, screen, "Pebble Counter");
    send(app, screen, ChargenWindowsIntent::Done);
    assert_eq!(answers(app, screen)[0], "Pebble Counter");
    // Another one from the list, the form left half changed: still the other one, and the made one as it was.
    choose_class(app, screen, "Weaver");
    press(app, screen, ChargenPart::Way(1), true);
    type_name(app, screen, "Half");
    send(app, screen, ChargenWindowsIntent::Back);
    assert_eq!(answers(app, screen)[0], "Weaver");
    choose_class(app, screen, "Pebble Counter");
    assert_eq!(answers(app, screen)[1], "Pebble Counter");
    // Confirmed with a class of the list, nobody is given the made one.
    choose_class(app, screen, "Weaver");
    press(app, screen, ChargenPart::Confirm, false);
    press(app, screen, ChargenPart::Confirm, false);
    let taken = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().last().expect("confirmed");
    assert_eq!((taken.identity.class.as_str(), taken.made), ("weaver", None));
}
