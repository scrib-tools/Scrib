//! A class of one's own from the menu to the finished character, over made-up records and the shipped flow and form.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::CompassOctant::{East, North, South};
use mw_game_core::player::HOST_KEY;
use sf_rpg::chargen::ChargenShow;
use sf_ui_bevy::Toasts;
use sf_ui_screens::ChargenWindowsPart::{Done as DoneButton, Field, Item};
use sf_ui_screens::{ChargenBody, ChargenIntent, ChargenScreen, ChargenScreenEvent, ChargenWindowsPart, ChargenWindowsScreen};
use tes3::esp::{Birthsign, Race, RaceData, RaceFlags, Skill, SkillData, SkillId};

use super::*;
use crate::chargen::tests::stat;
use crate::chargen_made::become_new;
use crate::chargen_questions::IniQuestions;
use crate::chargen_screen::looks_tests::app_over;
use crate::chargen_screen::{ChargenConfirmed, OpenChargen};
use crate::chargen_windows::tests::{back, done, pick, records, send, shown, type_name};
use crate::created::CreatedRecords;

/// The records of the windows' tests with a race of numbers, the skills' specializations, and `edit` over the files.
fn people(edit: impl Fn(String) -> String) -> Arc<RecordDb> {
    let mut shared = records(edit);
    let db = Arc::get_mut(&mut shared).unwrap();
    let src = db.add_source("ways", &[]);
    let mut data = RaceData {
        strength: [99, 40],
        intelligence: [99, 35],
        willpower: [99, 45],
        agility: [99, 50],
        speed: [99, 30],
        endurance: [99, 43],
        personality: [99, 20],
        luck: [99, 41],
        flags: RaceFlags::PLAYABLE,
        ..RaceData::default()
    };
    let b = &mut data.skill_bonuses;
    (b.skill_0, b.bonus_0, b.skill_1, b.bonus_1) = (SkillId::LongBlade, 5, SkillId::Sneak, 10);
    db.define(src, RecordId::new("reed kin"), Race { id: "reed kin".into(), name: "Reed Kin".into(), data, ..Race::default() }).unwrap();
    // Nine of each, in the records' order.
    let skills: Vec<(RecordId, Skill)> = db.iter::<Skill>().map(|(id, s)| (id.clone(), s.clone())).collect();
    for (id, skill) in skills {
        let data = SkillData { specialization: skill.skill_id as i32 / 9, ..skill.data.clone() };
        db.define(src, id, Skill { data, ..skill }).unwrap();
    }
    shared
}

/// The windows of a new game, the class's menu open. The player's game has no questions.
fn at_menu(edit: impl Fn(String) -> String) -> (App, Entity) {
    at_menu_with(edit, IniQuestions::default())
}

/// The same with the questions of the player's game.
pub(crate) fn at_menu_with(edit: impl Fn(String) -> String, questions: IniQuestions) -> (App, Entity) {
    let db = people(edit);
    let (mut app, _) = app_over(db.clone());
    app.insert_resource(CreatedRecords::new(db)).init_resource::<Toasts>().insert_resource(questions);
    app.world_mut().write_message(OpenChargen { new_game: true, show: Some(ChargenShow::Windows) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    type_name(&mut app, screen, "Ash");
    assert_eq!(done(&mut app, screen), "race");
    pick(&mut app, screen, 0, "Reed Kin");
    pick(&mut app, screen, 1, "chargen-sex-female");
    assert_eq!(done(&mut app, screen), "class");
    (app, screen)
}

pub(crate) fn labels(app: &App, screen: Entity, part: usize) -> Vec<String> {
    let ChargenWindowPart::Buttons { labels, .. } = shown(app, screen).parts[part].clone() else { panic!("no buttons") };
    labels
}

/// Opens the place `link` of `part` and takes `name` there.
fn choose(app: &mut App, screen: Entity, (part, link): (usize, usize), name: &str) {
    send(app, screen, ChargenWindowsIntent::Open { part, link });
    let found = (0..shown(app, screen).parts.len()).find_map(|p| Some((p, labels(app, screen, p).iter().position(|l| l == name)?)));
    let (group, place) = found.unwrap_or_else(|| panic!("no {name}"));
    send(app, screen, ChargenWindowsIntent::Open { part: group, link: place });
    assert_eq!(shown(app, screen).window, "class/1");
}

fn form(app: &mut App, screen: Entity) {
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 1 });
    assert_eq!(shown(app, screen).window, "class/1");
}

/// The screen as keys and a pad move it: directions and confirm. It enters a window that is new, as the running screen does.
struct Hands(ChargenWindowsScreen);

impl Hands {
    fn go(&mut self, app: &mut App, screen: Entity, way: &[bevy_math::CompassOctant]) -> ChargenWindowsPart {
        for direction in way {
            if let Some(intent) = self.0.navigate(*direction) {
                send(app, screen, intent);
                self.look(app, screen);
            }
        }
        self.0.focus().unwrap()
    }

    fn confirm(&mut self, app: &mut App, screen: Entity) -> String {
        let intent = self.0.activate(self.0.focus().unwrap(), false).expect("a button");
        send(app, screen, intent);
        self.look(app, screen);
        self.0.model.window.clone()
    }

    fn look(&mut self, app: &App, screen: Entity) {
        let Some(view) = app.world().get::<ChargenWindowsScreen>(screen) else { return };
        if view.model.window == self.0.model.window { self.0.model = view.model.clone() } else { self.0 = ChargenWindowsScreen::new(view.model.clone()) }
    }
}

/// From the menu to the finished character by directions and confirm alone, but for the letters of the name; then the numbers
/// of `buildPlayer`, by hand.
#[test]
fn a_class_is_made_by_directions_and_the_character_has_its_numbers() {
    let (mut app, screen) = at_menu(|t| t);
    let menu = shown(&app, screen);
    let app = &mut app;
    assert_eq!((menu.done.clone(), menu.back.as_deref(), menu.parts.len()), (None, Some("Return"), 1));
    let mut hands = Hands(ChargenWindowsScreen::new(menu));
    assert_eq!(hands.go(app, screen, &[South]), Item(0, 1));
    assert_eq!(hands.confirm(app, screen), "class/1");
    assert_eq!(hands.0.focus(), Some(Field(0)), "the name, as in the original");
    let values = |app: &App| [1, 2, 4, 5].map(|p| labels(app, screen, p).join(" "));
    assert_eq!(values(app), ["sSpecializationCombat", "Strength Agility", "Block Armorer Mediumarmor Heavyarmor Bluntweapon", "Longblade Axe Spear Athletics Enchant"]);
    assert!(matches!(&hands.0.model.parts[0], ChargenWindowPart::Text { value, .. } if value == "Wayfarer"), "the game's own name for it");
    type_name(app, screen, " Pebble Counter ");
    hands.look(app, screen);
    // Specialization: the third.
    assert_eq!(hands.go(app, screen, &[South]), Item(1, 0));
    assert_eq!(hands.confirm(app, screen), "class/1/1.0");
    assert_eq!(hands.go(app, screen, &[South, South]), Item(0, 2));
    assert_eq!(hands.confirm(app, screen), "class/1");
    assert_eq!(hands.0.focus(), Some(Item(1, 0)), "back where one came from");
    // The first attribute becomes the second's: they change places. Then the second another.
    assert_eq!(hands.go(app, screen, &[South]), Item(2, 0));
    hands.confirm(app, screen);
    assert_eq!(hands.0.focus(), Some(Item(0, 0)), "on what holds now");
    hands.go(app, screen, &[South, South, South]);
    hands.confirm(app, screen);
    assert_eq!(values(app)[1], "Agility Strength");
    hands.go(app, screen, &[South]);
    hands.confirm(app, screen);
    hands.go(app, screen, &[South, South, South, South, South]);
    hands.confirm(app, screen);
    assert_eq!(values(app)[1], "Agility Endurance");
    // The first major skill becomes the first minor's: across the two lists. By name: Armorer, Athletics, Axe, Block, Bluntweapon, Heavyarmor, Longblade.
    assert_eq!(hands.go(app, screen, &[East, North, North]), Item(4, 0));
    hands.confirm(app, screen);
    assert_eq!((hands.0.focus(), hands.0.model.parts.len()), (Some(Item(0, 3)), 3), "three columns, by specialization");
    hands.go(app, screen, &[South, South, South]);
    hands.confirm(app, screen);
    assert_eq!(values(app)[2..], ["Longblade Armorer Mediumarmor Heavyarmor Bluntweapon", "Block Axe Spear Athletics Enchant"]);
    // The second one of the third column that nobody has: no swap.
    choose(app, screen, (4, 1), "Sneak");
    hands.look(app, screen);
    assert_eq!(values(app)[2..], ["Longblade Sneak Mediumarmor Heavyarmor Bluntweapon", "Block Axe Spear Athletics Enchant"]);
    assert_eq!(hands.go(app, screen, &[South, South, South, South, South]), DoneButton);
    assert_eq!(hands.confirm(app, screen), "birthsign");
    pick(app, screen, 0, "The Kettle");
    assert_eq!(done(app, screen), "review");
    let ChargenWindowPart::Links(links) = shown(app, screen).parts[0].clone() else { panic!("the review") };
    assert_eq!(links[2].value, "Pebble Counter");
    assert!(shown(app, screen).detail.contains("Sneak  45"), "the review has the numbers already");
    assert!(app.world().resource::<CreatedRecords>().overlay().created.is_empty());
    send(app, screen, ChargenWindowsIntent::Done);
    let taken = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().last().expect("confirmed");
    assert_eq!(taken.made.as_ref().map(|c| c.name.as_str()), Some("Pebble Counter"));
    become_new(app.world_mut(), HOST_KEY, taken.identity, taken.made.as_ref()).unwrap();
    assert_eq!(app.world().resource::<CreatedRecords>().overlay().created.len(), 1);
    // Race (female) and +10 on the two attributes.
    let attributes = mw_stats::ATTRIBUTES.map(|a| stat(app, a).0.to_bits());
    assert_eq!(attributes, [40.0, 35.0, 45.0, 60.0, 30.0, 53.0, 20.0, 41.0].map(f32::to_bits));
    assert_eq!(stat(app, "health").1.to_bits(), 46.0_f32.to_bits(), "(40 + 53) / 2, whole");
    // 5; the race's 5 and 10; major 25, minor 10; the nine of the specialization 5.
    let combat = [15.0, 5.0, 30.0, 30.0, 30.0, 35.0, 15.0, 15.0, 15.0];
    let magic = [15.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0];
    let stealth = [10.0, 45.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0];
    let skills: Vec<f32> = mw_stats::SKILLS.iter().map(|s| stat(app, s).0).collect();
    assert_eq!(skills, [combat, magic, stealth].concat());
}

#[test]
fn going_back_takes_the_class_too_and_the_form_keeps_what_is_in_it() {
    let (mut app, screen) = at_menu(|t| t);
    let app = &mut app;
    form(app, screen);
    // OK without a name says so, Back without one takes nothing.
    type_name(app, screen, "  ");
    assert_eq!(done(app, screen), "class/1");
    assert_eq!(shown(app, screen).notice, "chargen-note-missing Called");
    assert_eq!(back(app, screen), "class");
    assert_eq!(app.world().get::<ChargenHost>(screen).unwrap().choices.get("class"), Some("miller"));
    form(app, screen);
    assert_eq!(shown(app, screen).notice, "");
    type_name(app, screen, "Pebble Counter");
    // Cancel changes nothing.
    send(app, screen, ChargenWindowsIntent::Open { part: 5, link: 4 });
    assert_eq!((shown(app, screen).window.as_str(), shown(app, screen).done), ("class/1/5.4", None));
    let before = labels(app, screen, 0);
    assert_eq!((before.len(), back(app, screen)), (9, "class/1".to_owned()));
    // The description has a window of its own, and stays however that closes.
    send(app, screen, ChargenWindowsIntent::Open { part: 3, link: 0 });
    assert!(matches!(&shown(app, screen).parts[..], [ChargenWindowPart::Text { long: true, value, .. }] if value.is_empty()));
    type_name(app, screen, "Counts pebbles.");
    assert_eq!(done(app, screen), "class/1");
    choose(app, screen, (1, 0), "sSpecializationMagic");
    assert_eq!(back(app, screen), "class");
    let host = app.world().get::<ChargenHost>(screen).unwrap();
    let made = host.ways.made.clone().expect("taken by Back");
    assert_eq!((host.choices.get("class"), made.name.as_str(), made.description.as_str()), (Some(DRAFT), "Pebble Counter", "Counts pebbles."));
    // The list has no line for it: its Done is refused until something is picked.
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
    assert_eq!((shown(app, screen).detail.as_str(), done(app, screen)), ("", "class/0".to_owned()));
    assert_eq!(shown(app, screen).notice, "chargen-note-missing chargen-step-class");
    assert_eq!(back(app, screen), "class");
    form(app, screen);
    assert_eq!(labels(app, screen, 1), ["sSpecializationMagic"], "as it was left");
    assert_eq!(done(app, screen), "birthsign");
    assert_eq!(back(app, screen), "class", "the menu again");
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
    pick(app, screen, 0, "Weaver");
    assert_eq!((done(app, screen), done(app, screen)), ("birthsign".to_owned(), "review".to_owned()));
    send(app, screen, ChargenWindowsIntent::Done);
    let taken = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().last().expect("confirmed");
    assert_eq!((taken.identity.class, taken.made), (RecordId::new("weaver"), None), "picked after all: nothing is made");
}

/// A class made earlier is the player's, not one to pick; who has it reads its name. In the tabs, where a move through the list picks,
/// it is a line for who has it and for nobody else.
#[test]
fn a_made_class_is_in_nobody_elses_list() {
    for (show, new_game) in [(ChargenShow::Tabs, false), (ChargenShow::Tabs, true), (ChargenShow::Windows, false)] {
        let (mut app, _) = app_over(people(|t| t));
        let db = app.world().resource::<MwStats>().db.clone();
        app.insert_resource(CreatedRecords::new(db));
        let class = Class { data: class_of(&filled(app.world().resource::<MwStats>())).unwrap().data, name: "Pebble Counter".into(), ..Class::default() };
        let identity = crate::chargen::PlayerIdentity { name: "Ash".into(), race: RecordId::new("reed kin"), class: RecordId::new(DRAFT), ..Default::default() };
        become_new(app.world_mut(), HOST_KEY, identity, Some(&class)).unwrap();
        app.world_mut().write_message(OpenChargen { new_game, show: Some(show) });
        app.update();
        let mut hosts = app.world_mut().query::<&ChargenHost>();
        let host = hosts.single(app.world()).unwrap();
        let step = host.flow.step("class").unwrap();
        let listed = host.options[step].iter().any(|o| o.1.name == "Pebble Counter");
        assert_eq!((host.options[step].is_empty(), listed), (false, show == ChargenShow::Tabs && !new_game));
        if new_game {
            continue;
        }
        assert_eq!(host.picked_name(&app.world().resource::<MwStats>().db, step).as_deref(), Some("Pebble Counter"));
    }
}

/// Who has a class of their own keeps it through the windows by directions and confirm; the class just made too.
#[test]
fn a_class_of_ones_own_is_kept_from_the_menu() {
    let (mut app, _) = app_over(people(|t| t));
    let db = app.world().resource::<MwStats>().db.clone();
    app.insert_resource(CreatedRecords::new(db)).init_resource::<Toasts>();
    let class = Class { data: class_of(&filled(app.world().resource::<MwStats>())).unwrap().data, name: "Pebble Counter".into(), ..Class::default() };
    let sign = Some(RecordId::new("the kettle"));
    let identity = crate::chargen::PlayerIdentity { name: "Ash".into(), race: RecordId::new("reed kin"), class: RecordId::new(DRAFT), birthsign: sign, ..Default::default() };
    become_new(app.world_mut(), HOST_KEY, identity, Some(&class)).unwrap();
    app.world_mut().write_message(OpenChargen { new_game: false, show: Some(ChargenShow::Windows) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    let app = &mut app;
    let had = app.world().get::<ChargenHost>(screen).unwrap().choices.get("class").unwrap().to_owned();
    assert_eq!((done(app, screen), done(app, screen)), ("race".to_owned(), "class".to_owned()));
    let menu = shown(app, screen);
    assert_eq!((menu.detail.as_str(), menu.done.as_deref()), ("Pebble Counter", Some("Onward")), "it says what stays");
    // A look into the list and into the form, with something picked in each, then Back: it stays.
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
    pick(app, screen, 0, "Weaver");
    assert_eq!((back(app, screen), shown(app, screen).detail), ("class".to_owned(), "Pebble Counter".to_owned()));
    form(app, screen);
    type_name(app, screen, "Somebody Else");
    assert_eq!((back(app, screen), shown(app, screen).detail), ("class".to_owned(), "Pebble Counter".to_owned()));
    assert_eq!(app.world().get::<ChargenHost>(screen).unwrap().choices.get("class"), Some(had.as_str()));
    let mut hands = Hands(ChargenWindowsScreen::new(ChargenWindowsModel { start: None, ..shown(app, screen) }));
    assert_eq!(hands.0.focus(), Some(Item(0, 0)), "the ways first");
    let ways = labels(app, screen, 0).len();
    assert_eq!(hands.go(app, screen, &vec![South; ways]), DoneButton);
    assert_eq!(hands.confirm(app, screen), "birthsign");
    assert_eq!(done(app, screen), "review");
    send(app, screen, ChargenWindowsIntent::Done);
    let taken = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().last().expect("confirmed");
    assert_eq!((taken.identity.class, taken.made), (RecordId::new(&had), None), "the same record, no second one");

    // A new game: one made and come back to stays as well; a class of the list has no Done here.
    let (mut app, screen) = at_menu(|t| t);
    let app = &mut app;
    assert_eq!((shown(app, screen).done, done(app, screen)), (None, "class".to_owned()));
    form(app, screen);
    type_name(app, screen, "Reed Cutter");
    assert_eq!((done(app, screen), back(app, screen)), ("birthsign".to_owned(), "class".to_owned()));
    assert_eq!(shown(app, screen).detail, "Reed Cutter");
    assert_eq!(done(app, screen), "birthsign");
    assert_eq!(app.world().get::<ChargenHost>(screen).unwrap().choices.get("class"), Some(DRAFT));
}

fn filled(stats: &MwStats) -> FormValues {
    fill(stats, None, "class_form").unwrap().1
}

/// One more field is a line in the file; a form no class comes from takes its way out of the menu.
#[test]
fn the_form_and_the_menu_are_the_files() {
    let more = r#"(id: "omen", title: Some(Text("t-omen")), kind: pick(source: Host("attribute"), first: ["luck"])), (id: "major""#;
    let (mut app, screen) = at_menu(|t| t.replace(r#"(id: "major""#, more));
    form(&mut app, screen);
    assert_eq!((shown(&app, screen).parts.len(), labels(&app, screen, 4)), (7, vec!["Luck".to_owned()]));
    choose(&mut app, screen, (4, 0), "Agility");
    assert_eq!((labels(&app, screen, 4), labels(&app, screen, 2)[1].as_str()), (vec!["Agility".to_owned()], "Agility"), "no set: nothing changes places");
    assert_eq!(done(&mut app, screen), "birthsign");
    for (was, broken) in [(r#", "agility"]"#, "]"), (r#"["combat"]"#, r#"["juggling"]"#), (r#"id: "class_form""#, r#"id: "elsewhere""#)] {
        let (app, screen) = at_menu(|t| t.replace(was, broken));
        assert_eq!(labels(&app, screen, 0).len(), 1, "{broken}");
    }
}

/// The ways from the full screen's question and back.
#[path = "chargen_aside_tests.rs"]
mod aside;

/// The full screen of a new game over the same records.
fn full_screen() -> (App, Entity) {
    let (mut app, _) = app_over(people(|file| file));
    app.world_mut().write_message(OpenChargen { new_game: true, show: Some(ChargenShow::Tabs) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    (app, screen)
}

/// What a pick gives stands beside it with its values, the pick in the line of steps, and all of it in the review.
#[test]
fn the_full_chargen_screen_says_what_a_pick_gives_and_what_was_answered() {
    let (mut app, screen) = full_screen();
    let model = |app: &App| app.world().get::<ChargenScreen>(screen).unwrap().model.clone();
    let race = |app: &App| app.world().get::<ChargenHost>(screen).unwrap().flow.step("race").unwrap();
    let ChargenBody::Options { options, .. } = model(&app).tabs[race(&app)].body.clone() else { panic!("a list") };
    let at = options.iter().position(|o| o.name == "Reed Kin").unwrap();
    let facts: Vec<(&str, &[(String, String)])> = options[at].facts.iter().map(|f| (f.title.as_str(), f.lines.as_slice())).collect();
    let lines = [("Longblade".to_owned(), "+5".to_owned()), ("Sneak".to_owned(), "+10".to_owned())];
    assert_eq!(facts, [("chargen-skills", &lines[..])], "no heading over nothing");

    let intent = ChargenIntent::Pick { tab: race(&app), option: at };
    app.world_mut().write_message(ChargenScreenEvent { screen, intent });
    app.update();
    let shown = model(&app);
    assert_eq!((shown.tabs[race(&app)].answer.as_str(), shown.tabs[race(&app)].question.as_str()), ("Reed Kin", "chargen-question-race"));
    let Some(ChargenBody::Review { rows, facts }) = shown.tabs.iter().map(|t| &t.body).find(|b| matches!(b, ChargenBody::Review { .. })) else { panic!("a review") };
    assert_eq!(rows.len() + 1, shown.tabs.len(), "every step but itself");
    assert!(rows.iter().any(|r| r.value == "Reed Kin" && r.tab == race(&app)), "{rows:?}");
    let sneak = facts.iter().flat_map(|f| &f.lines).find(|(words, _)| words == "Sneak").expect("one of the best skills");
    assert!(sneak.1.parse::<f32>().unwrap() >= 15.0, "{sneak:?}");
    assert!(shown.note.is_empty() && shown.ready, "{}", shown.note);
}

/// The flow's file says where a picture is and what stands in for it; the first that is there is taken.
#[test]
fn a_chargen_picture_is_the_first_file_of_the_flow_that_is_there() {
    let mut db = people(|file| file);
    let edit = Arc::get_mut(&mut db).unwrap();
    let src = edit.add_source("signs", &[]);
    let sign = Birthsign { id: "the ladle".into(), name: "The Ladle".into(), texture: r"Signs\Ladle.tga".into(), ..Birthsign::default() };
    edit.define(src, RecordId::new("the ladle"), sign).unwrap();
    let flow = db.get::<ChargenFlow>(&RecordId::new("new_game")).unwrap();
    let file = |step: &str, id: &str, there: &[&str]| {
        let step = &flow.steps[flow.step(step).unwrap()];
        crate::chargen_screen::picture_file(&db, step, id, |f| there.contains(&f))
    };
    let (own, other) = ("textures/levelup/weaver.dds", "textures/levelup/warrior.dds");
    assert_eq!(file("class", "weaver", &[other, own]).as_deref(), Some(own));
    assert_eq!(file("class", "weaver", &[other]).as_deref(), Some(other), "the stand-in of the file");
    assert_eq!(file("class", "weaver", &[]), None);
    assert_eq!(file("birthsign", "the ladle", &["textures/Signs/Ladle.dds"]).as_deref(), Some("textures/Signs/Ladle.dds"));
    assert_eq!(file("birthsign", "the kettle", &["textures/.dds"]), None, "a sign without a picture");
    assert_eq!(file("race", "reed kin", &[own, other]), None, "a step without pictures");
}
