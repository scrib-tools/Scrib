//! The windows' host over made-up records and the shipped flow file: the original's order, its texts from the game's settings,
//! and the same character as the tabs make.

use std::sync::Arc;

use bevy_app::prelude::*;
use sf_records::{RecordFormat, apply_record_file};
use sf_rpg::chargen::ChargenShow;
use sf_ui_screens::{ChargenIntent, ChargenScreen, ChargenScreenEvent, ChargenWindowsPart, ChargenWindowsScreen};
use tes3::esp::{BodypartData, BodypartFlags, BodypartId, BodypartType, Bodypart, ClassData, ClassFlags, GameSetting, GameSettingValue};

use super::*;
use crate::chargen::PlayerIdentity;
use crate::chargen_screen::looks_tests::{app_over, db, flow_file};
use crate::chargen_screen::{ChargenConfirmed, OpenChargen};

/// The records of the looks tests with a second class and sign, a few settings, and `edit` over the flow's file.
pub(crate) fn records(edit: impl Fn(String) -> String) -> Arc<RecordDb> {
    let braid = Bodypart {
        id: "marsh_hair_reed".into(),
        race: "Marsh Folk".into(),
        data: BodypartData { part: BodypartId::Hair, vampire: false, flags: BodypartFlags::empty(), bodypart_type: BodypartType::Skin },
        ..Bodypart::default()
    };
    let mut shared = db(&[braid]);
    let db = Arc::get_mut(&mut shared).expect("not shared yet");
    let src = db.add_source("windows", &[]);
    let data = ClassData { flags: ClassFlags::PLAYABLE, ..ClassData::default() };
    db.define(src, RecordId::new("weaver"), Class { id: "weaver".into(), name: "Weaver".into(), data, ..Class::default() }).unwrap();
    db.define(src, RecordId::new("the kettle"), Birthsign { id: "the kettle".into(), name: "The Kettle".into(), ..Birthsign::default() }).unwrap();
    for (id, words) in [("sNext", "Onward"), ("sOK", "So be it"), ("sBack", "Return"), ("sName", "Called"), ("sNotifyMessage37", "Say a name."), ("sRaceMenu5", "People"), ("sCustomClassName", "Wayfarer")] {
        db.define(src, RecordId::new(id), GameSetting { id: id.into(), value: GameSettingValue::String(words.into()), ..GameSetting::default() }).unwrap();
    }
    for file in [flow_file(), mw_base::GAME.text("records/chargen_class.ron"), mw_base::GAME.text("records/chargen_questions.ron")] {
        let outcome = apply_record_file(db, src, &edit(file), RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    shared
}

/// The screen a new game opens.
fn open(edit: impl Fn(String) -> String, show: Option<ChargenShow>) -> (App, Entity) {
    let (mut app, _) = app_over(records(edit));
    app.world_mut().write_message(OpenChargen { new_game: true, show });
    app.update();
    let root = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    (app, root)
}

fn windows() -> (App, Entity) {
    open(|t| t, Some(ChargenShow::Windows))
}

pub(crate) fn send(app: &mut App, screen: Entity, intent: ChargenWindowsIntent) {
    let window = shown(app, screen).window;
    app.world_mut().write_message(ChargenWindowsEvent { screen, window, intent });
    app.update();
}

pub(crate) fn shown(app: &App, screen: Entity) -> ChargenWindowsModel {
    app.world().get::<ChargenWindowsScreen>(screen).expect("the windows").model.clone()
}

pub(crate) fn done(app: &mut App, screen: Entity) -> String {
    send(app, screen, ChargenWindowsIntent::Done);
    shown(app, screen).window
}

pub(crate) fn back(app: &mut App, screen: Entity) -> String {
    send(app, screen, ChargenWindowsIntent::Back);
    shown(app, screen).window
}

pub(crate) fn type_name(app: &mut App, screen: Entity, name: &str) {
    send(app, screen, ChargenWindowsIntent::Text { part: 0, value: name.into() });
}

/// From the class's menu to its list.
fn list(app: &mut App, screen: Entity) {
    assert_eq!(shown(app, screen).window, "class", "the menu first");
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
    assert_eq!(shown(app, screen).window, "class/0");
}

/// Clicks the option `name` of part `part`, as the player does.
pub(crate) fn pick(app: &mut App, screen: Entity, part: usize, name: &str) {
    let options = match shown(app, screen).parts[part].clone() {
        ChargenWindowPart::List { options, .. } => options,
        ChargenWindowPart::Stepper { options, .. } => {
            let option = options.iter().position(|o| o == name).unwrap_or_else(|| panic!("no {name} in {options:?}"));
            return send(app, screen, ChargenWindowsIntent::Pick { part, option });
        }
        _ => panic!("a list"),
    };
    let option = options.iter().position(|o| o == name).unwrap_or_else(|| panic!("no {name} in {options:?}"));
    let intent = app.world_mut().get_mut::<ChargenWindowsScreen>(screen).unwrap().activate(ChargenWindowsPart::Item(part, option), true);
    if let Some(intent) = intent {
        send(app, screen, intent);
    }
}

fn picks(app: &App, screen: Entity) -> Vec<String> {
    let of = |part| match part {
        ChargenWindowPart::Lines { text, .. } => text,
        ChargenWindowPart::List { options, picked, .. } | ChargenWindowPart::Stepper { options, picked, .. } => picked.map_or_else(|| "-".to_owned(), |p: usize| options[p].clone()),
        ChargenWindowPart::Text { value, .. } => value,
        ChargenWindowPart::Buttons { labels, .. } => labels.join(", "),
        ChargenWindowPart::Links(links) => links.into_iter().map(|l| l.value).collect::<Vec<_>>().join(", "),
    };
    shown(app, screen).parts.into_iter().map(of).collect()
}

pub(crate) fn confirmed(app: &mut App) -> Vec<PlayerIdentity> {
    app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().map(|c| c.identity).collect()
}

/// The same character by the tabs.
fn by_tabs(wanted: &[(&str, &str)], name: &str) -> PlayerIdentity {
    let (mut app, screen) = open(|t| t, None);
    let tab = |app: &App, id: &str| app.world().get::<ChargenHost>(screen).unwrap().flow.step(id).unwrap();
    let mut intents = Vec::new();
    for (step, option) in wanted {
        let tab = tab(&app, step);
        let options = &app.world().get::<ChargenHost>(screen).unwrap().options[tab];
        let option = options.iter().position(|o| o.1.name == *option).unwrap_or_else(|| panic!("no {step} {option}"));
        intents.push(ChargenIntent::Pick { tab, option });
        app.world_mut().write_message(ChargenScreenEvent { screen, intent: intents.pop().unwrap() });
        app.update();
    }
    for intent in [ChargenIntent::Text { tab: tab(&app, "name"), value: name.into() }, ChargenIntent::Confirm] {
        app.world_mut().write_message(ChargenScreenEvent { screen, intent });
        app.update();
    }
    confirmed(&mut app).pop().expect("confirmed")
}

#[test]
fn the_shipped_file_opens_the_tabs_and_one_word_in_it_the_windows() {
    let (app, screen) = open(|t| t, None);
    assert!(app.world().get::<ChargenScreen>(screen).is_some() && app.world().get::<ChargenWindowsScreen>(screen).is_none());
    let edit = |t: String| {
        t.replace("show: tabs,", "show: windows,")
    };
    assert!(flow_file().contains("show: tabs,"), "the line the file's comment names");
    let (mut app, screen) = open(edit, None);
    assert_eq!(shown(&app, screen).window, "name");
    // Another order is a line moved: the sign asked before the race.
    let moved = |t: String| {
        let sign = t.lines().find(|l| l.trim_start().starts_with("(id: \"birthsign\", title: Host(")).unwrap_or_default().trim_end().to_owned();
        if sign.is_empty() { t } else { edit(t.replace(&sign, "").replace("    (id: \"race\", title: Host(", &format!("{sign}\n    (id: \"race\", title: Host("))) }
    };
    type_name(&mut app, screen, "Ash");
    assert_eq!([done(&mut app, screen), done(&mut app, screen)], ["race", "class"]);
    list(&mut app, screen);
    assert_eq!(done(&mut app, screen), "birthsign");
    let (mut app, screen) = open(moved, None);
    type_name(&mut app, screen, "Ash");
    assert_eq!([done(&mut app, screen), done(&mut app, screen), done(&mut app, screen)], ["birthsign", "race", "class"]);
    // The menu is the file's too: without its lines the list opens at once.
    let no_ways = |t: String| t.replace("ways: [", "ways: [], /*").replace("    ]),\n    (id: \"birthsign\"", "*/),\n    (id: \"birthsign\"");
    let (mut app, screen) = open(no_ways, Some(ChargenShow::Windows));
    type_name(&mut app, screen, "Ash");
    assert_eq!([done(&mut app, screen), done(&mut app, screen), done(&mut app, screen)], ["race", "class", "birthsign"]);
    // Windows nobody could finish: the tabs.
    let (app, screen) = open(|t| edit(t).replace("(id: \"class\")]", "(id: \"guild\")]"), None);
    assert!(app.world().get::<ChargenScreen>(screen).is_some());
}

#[test]
fn the_windows_make_the_same_character_as_the_tabs() {
    let (mut app, screen) = windows();
    let first = shown(&app, screen);
    assert_eq!((first.window.as_str(), first.back, first.done.as_deref()), ("name", None, Some("Onward")));
    let suggest = Some("chargen-suggest".to_owned());
    assert_eq!(first.parts, [ChargenWindowPart::Text { title: "Called".into(), value: String::new(), suggest, long: false }], "nothing typed yet, whatever the quick start is called");
    assert_eq!(done(&mut app, screen), "name", "an empty name stays");
    assert_eq!(shown(&app, screen).notice, "Say a name.");
    type_name(&mut app, screen, "Ash");
    assert_eq!(shown(&app, screen).notice, "");
    assert_eq!(done(&mut app, screen), "race");

    let race = shown(&app, screen);
    assert_eq!(race.back.as_deref(), Some("Return"));
    assert!(matches!(&race.parts[0], ChargenWindowPart::List { title, .. } if title == "People"));
    assert_eq!(race.parts.len(), 6, "race, sex, face, hair, powers, skills");
    pick(&mut app, screen, 0, "Marsh Folk");
    assert_eq!(done(&mut app, screen), "class");
    list(&mut app, screen);
    pick(&mut app, screen, 0, "Weaver");
    assert_eq!(picks(&app, screen), ["Weaver"]);
    // Back keeps what was picked, all the way.
    assert_eq!([back(&mut app, screen), back(&mut app, screen), back(&mut app, screen)], ["class", "race", "name"]);
    assert_eq!(picks(&app, screen), ["Ash"]);
    assert_eq!(done(&mut app, screen), "race");
    assert_eq!(picks(&app, screen)[0], "Marsh Folk");
    pick(&mut app, screen, 0, "Hill Folk");
    pick(&mut app, screen, 1, "chargen-sex-female");
    assert_eq!(done(&mut app, screen), "class");
    list(&mut app, screen);
    assert_eq!(picks(&app, screen), ["Weaver"]);
    assert_eq!(done(&mut app, screen), "birthsign");
    pick(&mut app, screen, 0, "The Kettle");
    assert_eq!(done(&mut app, screen), "review");

    let review = shown(&app, screen);
    assert_eq!(review.done.as_deref(), Some("So be it"));
    let ChargenWindowPart::Links(links) = &review.parts[0] else { panic!("the review's lines") };
    assert_eq!(links[0], ChargenLink { label: "Called".into(), value: "Ash".into() });
    assert_eq!(links[1..].iter().map(|l| l.value.as_str()).collect::<Vec<_>>(), ["Hill Folk", "Weaver", "The Kettle"]);
    assert!(review.detail.contains("Strength") || review.detail.contains("strength"), "{}", review.detail);
    // From the review into a window and straight back; then its own Back and Done again.
    send(&mut app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
    assert_eq!(shown(&app, screen).window, "name");
    assert_eq!(back(&mut app, screen), "name", "nothing before it, and the review is not thrown away");
    type_name(&mut app, screen, "Rowan");
    assert_eq!(done(&mut app, screen), "review");
    assert_eq!([back(&mut app, screen), done(&mut app, screen)], ["birthsign", "review"]);
    assert!(confirmed(&mut app).is_empty());
    send(&mut app, screen, ChargenWindowsIntent::Done);
    assert!(!app.world().resource::<ScreenStackRes>().0.is_open(CHARGEN));
    let tabs = by_tabs(&[("race", "Hill Folk"), ("sex", "chargen-sex-female"), ("class", "Weaver"), ("birthsign", "The Kettle")], "Rowan");
    assert_eq!(confirmed(&mut app), [tabs]);
}

#[test]
fn leaving_the_first_window_gives_up_the_creation() {
    let (mut app, screen) = windows();
    send(&mut app, screen, ChargenWindowsIntent::Back);
    assert!(!app.world().resource::<ScreenStackRes>().0.is_open(CHARGEN));
    assert!(confirmed(&mut app).is_empty(), "the main menu again");
}

#[test]
fn a_running_character_starts_from_who_they_are() {
    let (mut app, _) = app_over(records(|t| t));
    crate::chargen::console(app.world_mut(), "screen windows").unwrap();
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    assert_eq!(picks(&app, screen), ["Varen"]);
    assert_eq!(done(&mut app, screen), "race");
    assert_eq!(picks(&app, screen)[0], "Hill Folk");
}

/// Enter right after the last letter: both events come in one frame, and what comes after the window changed is nobody's.
#[test]
fn what_was_asked_in_one_window_is_never_applied_to_another() {
    let (mut app, screen) = windows();
    let event = |intent| ChargenWindowsEvent { screen, window: "name".into(), intent };
    let typed = |value: &str| event(ChargenWindowsIntent::Text { part: 0, value: value.into() });
    app.world_mut().write_message_batch([typed("As"), typed("Ash"), event(ChargenWindowsIntent::Done), typed("Asher"), event(ChargenWindowsIntent::Done)]);
    app.update();
    assert_eq!(shown(&app, screen).window, "race", "one Done, one window");
    assert_eq!(picks(&app, screen)[0], "Hill Folk", "the name is not the race");
    assert_eq!(back(&mut app, screen), "name");
    assert_eq!(picks(&app, screen), ["Ash"], "the last letter before Done counts");
}

#[test]
fn a_suggested_name_gets_one_past_the_first_window_and_the_file_can_turn_it_off() {
    let (mut app, screen) = windows();
    let ask = ChargenWindowsIntent::Suggest { part: 0 };
    send(&mut app, screen, ask.clone());
    assert_eq!(picks(&app, screen), [""], "no people of that kind in these records");
    let person = |id: &str, name: &str| tes3::esp::Npc { id: id.into(), name: name.into(), race: "Hill Folk".into(), ..Default::default() };
    let mut shared = records(|t| t);
    let db = Arc::get_mut(&mut shared).unwrap();
    let src = db.add_source("people", &[]);
    for (id, name) in [("a", "Reed Miller"), ("b", "Ash Potter")] {
        db.define(src, RecordId::new(id), person(id, name)).unwrap();
    }
    let (mut app, _) = app_over(shared);
    app.world_mut().write_message(OpenChargen { new_game: true, show: Some(ChargenShow::Windows) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    send(&mut app, screen, ask);
    let name = picks(&app, screen).remove(0);
    assert!(["Reed", "Ash"].contains(&name.split(' ').next().unwrap()), "{name}");
    assert_eq!(done(&mut app, screen), "race");

    let (app, screen) = open(|t| t.replace("blank: true, suggest: true", "blank: true"), Some(ChargenShow::Windows));
    assert!(matches!(&shown(&app, screen).parts[0], ChargenWindowPart::Text { suggest: None, .. }));
}

/// Done in the review with something missing: the window that asks for it, saying so, and from there back to the review.
#[test]
fn the_review_leads_to_what_is_missing() {
    // The class starts without a pick, its window moved behind the review's place: nobody passed it.
    let (mut app, screen) = open(|t| t.replace("steps: [(id: \"birthsign\")]", "steps: [(id: \"birthsign\", blank: true)]"), Some(ChargenShow::Windows));
    type_name(&mut app, screen, "Ash");
    assert_eq!([done(&mut app, screen), done(&mut app, screen)], ["race", "class"]);
    list(&mut app, screen);
    assert_eq!(done(&mut app, screen), "birthsign");
    assert_eq!(done(&mut app, screen), "birthsign", "its own Done asks for it");
    assert_eq!(shown(&app, screen).notice, "chargen-note-missing chargen-step-birthsign", "a window without words of its own for it");
    pick(&mut app, screen, 0, "The Kettle");
    assert_eq!(done(&mut app, screen), "review");
    // A name emptied on the way round: back out of the window, straight on to the review.
    send(&mut app, screen, ChargenWindowsIntent::Open { part: 0, link: 1 });
    assert_eq!(back(&mut app, screen), "name");
    type_name(&mut app, screen, "");
    let mut host = app.world().get::<ChargenHost>(screen).unwrap().clone();
    host.walk.as_mut().unwrap().open(4);
    let stats = app.world().resource::<MwStats>().clone();
    show(app.world_mut(), &stats, screen, host);
    assert_eq!(shown(&app, screen).window, "review");
    assert_eq!(done(&mut app, screen), "name");
    assert_eq!(shown(&app, screen).notice, "Say a name.");
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(CHARGEN) && confirmed(&mut app).is_empty());
    type_name(&mut app, screen, "Ash");
    assert_eq!(done(&mut app, screen), "review");
    // A pick whose record is gone (a mod): its window, the same way.
    app.world_mut().get_mut::<ChargenHost>(screen).unwrap().choices.set("class", "tinker");
    assert_eq!(done(&mut app, screen), "class");
    assert_eq!(shown(&app, screen).notice, "chargen-note-missing chargen-step-class");
    list(&mut app, screen);
    pick(&mut app, screen, 0, "Weaver");
    assert_eq!(done(&mut app, screen), "review");
    send(&mut app, screen, ChargenWindowsIntent::Done);
    assert_eq!(confirmed(&mut app).len(), 1);
}

/// The buttons' words and the headings are the file's.
#[test]
fn a_word_of_the_buttons_is_a_line_in_the_file() {
    let edit = |t: String| t.replace("\"next\": Host(\"sNext\")", "\"next\": Text(\"made-up-go\")").replace("\"back\": Host(\"sBack\")", "\"unused\": Host(\"sBack\")");
    let (mut app, screen) = open(edit, Some(ChargenShow::Windows));
    type_name(&mut app, screen, "Ash");
    assert_eq!(done(&mut app, screen), "race");
    let race = shown(&app, screen);
    assert_eq!((race.done.as_deref(), race.back.as_deref()), (Some("made-up-go"), Some("chargen-back")), "left out: ours");
}

/// What a pick gives stands under the original's headings, its description nowhere.
#[test]
fn a_window_says_what_its_pick_gives() {
    let (mut app, screen) = windows();
    type_name(&mut app, screen, "Ash");
    done(&mut app, screen);
    done(&mut app, screen);
    list(&mut app, screen);
    done(&mut app, screen);
    let ChargenWindowPart::List { options, .. } = shown(&app, screen).parts[0].clone() else { panic!("the signs") };
    let sign = options.into_iter().find(|o| o != "The Kettle").expect("the test records' sign");
    pick(&mut app, screen, 0, &sign);
    let detail = shown(&app, screen).detail;
    println!("{detail}");
    assert!(detail.starts_with("chargen-gives\n"), "no such setting here: the fallback's heading, then the spells");
    pick(&mut app, screen, 0, "The Kettle");
    assert_eq!(shown(&app, screen).detail, "", "a sign without spells has no heading");
}

/// The race window as the original has it: what stands where, and another race or sex begins at the first face and hair.
#[test]
fn another_race_or_sex_takes_the_first_face_and_hair() {
    let (mut app, screen) = windows();
    type_name(&mut app, screen, "Ash");
    assert_eq!(done(&mut app, screen), "race");
    let model = shown(&app, screen);
    let figure = model.figure.clone().expect("the figure's column");
    assert_eq!((figure.turned, figure.shown, model.detail.as_str()), (600, false, ""), "no bodies in this test");
    let under = |p: &ChargenWindowPart| if let ChargenWindowPart::Lines { under, .. } = p { Some(*under) } else { None };
    assert_eq!(model.parts.iter().filter_map(under).collect::<Vec<_>>(), [true, false], "powers under the races, skills beside");
    assert_eq!(model.parts.iter().filter(|p| matches!(p, ChargenWindowPart::Stepper { .. })).count(), 3);
    // Two faces of one body: the second stays with the same sex and race, and goes with another sex.
    let at = |app: &App, part: usize| match &shown(app, screen).parts[part] {
        ChargenWindowPart::Stepper { options, picked, .. } | ChargenWindowPart::List { options, picked, .. } => (options.len(), picked.unwrap()),
        _ => panic!("a list"),
    };
    for changed in [1, 0] {
        let before = at(&app, changed).1;
        assert!(at(&app, 2).0 > 1, "a second face");
        send(&mut app, screen, ChargenWindowsIntent::Pick { part: 2, option: 1 });
        send(&mut app, screen, ChargenWindowsIntent::Pick { part: changed, option: before });
        assert_eq!(at(&app, 2).1, 1, "the same again changes nothing");
        let option = (before + 1) % at(&app, changed).0;
        send(&mut app, screen, ChargenWindowsIntent::Pick { part: changed, option });
        assert_eq!((at(&app, 2).1, at(&app, 3).1), (0, 0), "part {changed}");
        send(&mut app, screen, ChargenWindowsIntent::Pick { part: changed, option: before });
    }
}
