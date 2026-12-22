//! The head and hair steps over made-up records and the shipped flow file: what is offered to whom, what a pick shows, and
//! what happens to a pick its race, sex or mod no longer has.

use std::sync::Arc;

use mw_actors::Look::{Hair, Head};
use mw_game_core::player::PlayerAvatar;
use sf_character::Person;
use sf_character_bevy::Character;
use sf_records::{RecordFormat, apply_record_file};
use tes3::esp::{Bodypart, BodypartData, BodypartFlags, BodypartId, BodypartType, ClassData, RaceData};

use super::*;
use crate::chargen::tests::game;
use crate::chargen::{console, quick_start, show_identity};
use crate::effects::test_records;

const FEMALE: BodypartFlags = BodypartFlags::FEMALE;

fn part(id: &str, race: &str, part: BodypartId, flags: BodypartFlags) -> Bodypart {
    Bodypart { id: id.into(), race: race.into(), data: BodypartData { part, vampire: false, flags, bodypart_type: BodypartType::Skin }, ..Bodypart::default() }
}

/// Two races, one class, the shipped flow with their ids as its defaults, and `more` parts.
fn db(more: &[Bodypart]) -> Arc<RecordDb> {
    let mut shared = test_records::spell_db(&[]);
    let db = Arc::get_mut(&mut shared).expect("not shared yet");
    sf_rpg::chargen::register_kinds(db).unwrap();
    let src = db.add_source("looks", &[]);
    for name in ["Hill Folk", "Marsh Folk"] {
        let data = RaceData { flags: RaceFlags::PLAYABLE, ..RaceData::default() };
        db.define(src, RecordId::new(name), Race { id: name.into(), name: name.into(), data, ..Race::default() }).unwrap();
    }
    let data = ClassData { flags: ClassFlags::PLAYABLE, ..ClassData::default() };
    db.define(src, RecordId::new("miller"), Class { id: "miller".into(), name: "Miller".into(), data, ..Class::default() }).unwrap();
    let (head, hair, none) = (BodypartId::Head, BodypartId::Hair, BodypartFlags::empty());
    let mut parts = vec![
        part("hill_face_round", "Hill Folk", head, none),
        part("hill_face_long", "hill folk", head, none),
        part("hill_face_kind", "Hill Folk", head, FEMALE),
        part("hill_hair_short", "Hill Folk", hair, none),
        part("hill_hair_braid", "Hill Folk", hair, FEMALE),
        part("marsh_face_flat", "Marsh Folk", head, none),
        // Not to be picked: another part, a head only the game's people have, first person's.
        part("hill_neck", "Hill Folk", BodypartId::Neck, none),
        part("hill_face_king", "Hill Folk", head, BodypartFlags::NOT_PLAYABLE),
        part("hill_face_round.1st", "Hill Folk", head, none),
    ];
    let mut pale = part("hill_face_pale", "Hill Folk", head, none);
    pale.data.vampire = true;
    let mut helmet = part("hill_face_helmet", "Hill Folk", head, none);
    helmet.data.bodypart_type = BodypartType::Armor;
    parts.extend([pale, helmet]);
    for p in parts.iter().chain(more) {
        db.define(src, RecordId::new(&p.id), p.clone()).unwrap();
    }
    let flow = mw_base::GAME.text("records/chargen.ron").replace("\"Dark Elf\"", "\"Hill Folk\"").replace("\"Spellsword\"", "\"miller\"").replace("Lady's Favor", test_records::SIGN);
    let outcome = apply_record_file(db, src, &flow, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    shared
}

fn app(more: &[Bodypart]) -> (App, Entity) {
    let mut app = game(db(more));
    app.insert_resource(UiRegistryRes(screens())).init_resource::<ScreenStackRes>();
    add(&mut app);
    app.add_systems(Update, show_identity.after(ScreenSystems::Sync));
    let avatar = app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")))).id();
    app.update();
    (app, avatar)
}

fn open_screen(app: &mut App, new_game: bool) -> Entity {
    app.world_mut().write_message(OpenChargen { new_game });
    app.update();
    app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap()
}

fn send(app: &mut App, screen: Entity, intent: ChargenIntent) {
    app.world_mut().write_message(ChargenScreenEvent { screen, intent });
    app.update();
}

fn tab(app: &App, screen: Entity, step: &str) -> usize {
    app.world().get::<ChargenHost>(screen).unwrap().flow.steps.iter().position(|s| s.id == step).unwrap_or_else(|| panic!("no step {step}"))
}

/// Picks `option` of the tab `step` as the player does: the tab opened, the entry activated.
fn pick(app: &mut App, screen: Entity, step: &str, option: usize) {
    let tab = tab(app, screen, step);
    let mut view = app.world_mut().get_mut::<ChargenScreen>(screen).unwrap();
    view.open_tab(tab);
    let intent = view.activate(sf_ui_screens::ChargenPart::Option(option)).expect("an entry of the tab");
    send(app, screen, intent);
}

/// The step's names on the screen and the picked one's record.
fn offered(app: &App, screen: Entity, step: &str) -> (Vec<String>, Option<String>) {
    let ChargenBody::Options { options, picked } = app.world().get::<ChargenScreen>(screen).unwrap().model.tabs[tab(app, screen, step)].body.clone() else { panic!("a list") };
    let ids = &app.world().get::<ChargenHost>(screen).unwrap().options[tab(app, screen, step)];
    (options.into_iter().map(|o| o.name).collect(), picked.map(|p| ids[p].0.clone()))
}

fn body(app: &App, avatar: Entity) -> Option<Person> {
    let Some(Character::Record { state, .. }) = app.world().get::<Character>(avatar) else { panic!("a record character") };
    state.person.clone()
}

/// Head and hair as text.
fn looks_of(p: Option<Person>) -> (Option<String>, Option<String>) {
    let p = p.expect("a person");
    (p.head.map(|h| h.as_str().to_owned()), p.hair.map(|h| h.as_str().to_owned()))
}

fn both(head: &str, hair: &str) -> (Option<String>, Option<String>) {
    (Some(head.into()), Some(hair.into()))
}

#[test]
fn heads_and_hairs_are_those_of_the_race_and_sex_and_a_new_record_is_one_more() {
    let ids = |db: &RecordDb, race: &str, female, look| mw_actors::looks(db, &RecordId::new(race), female, look).iter().map(|id| id.as_str().to_owned()).collect::<Vec<_>>();
    let plain = db(&[]);
    assert_eq!(ids(&plain, "Hill Folk", false, Head), ["hill_face_long", "hill_face_round"]);
    assert_eq!(ids(&plain, "Hill Folk", true, Head), ["hill_face_kind"]);
    assert_eq!(ids(&plain, "Hill Folk", true, Hair), ["hill_hair_braid"]);
    assert_eq!(ids(&plain, "Marsh Folk", false, Head), ["marsh_face_flat"]);
    let (mut app, _) = app(&[part("mod_face_scar", "Hill Folk", BodypartId::Head, BodypartFlags::empty())]);
    let screen = open_screen(&mut app, true);
    let (names, picked) = offered(&app, screen, "head");
    assert_eq!((names.len(), picked.as_deref()), (3, Some("hill_face_long")));
    assert!(names.iter().all(|n| !n.contains("face_")), "no record id as a name: {names:?}");
}

/// The words of the shipped English file.
#[test]
fn a_head_is_called_by_its_number() {
    let l = mw_controls_bevy::strings().0;
    assert_eq!((numbered(Some(&l), "head", 3).name, numbered(Some(&l), "hair", 2).name), ("Face 3".to_owned(), "Hair 2".to_owned()));
    assert_eq!((tr(Some(&l), "chargen-step-head"), tr(Some(&l), "chargen-step-hair")), ("Face".to_owned(), "Hair".to_owned()));
}

#[test]
fn a_pick_shows_on_the_body_at_once_and_leaving_takes_it_back() {
    let (mut app, avatar) = app(&[]);
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_long", "hill_hair_short"), "the quick start");
    let screen = open_screen(&mut app, false);
    pick(&mut app, screen, "head", 1);
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_round", "hill_hair_short"));
    assert_eq!(app.world().resource::<PlayerIdentity>().head, Some(RecordId::new("hill_face_long")), "not confirmed");
    // The screen gone without a confirm.
    app.world_mut().despawn(screen);
    app.update();
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_long", "hill_hair_short"));

    app.world_mut().resource_mut::<ScreenStackRes>().0.close(CHARGEN);
    let screen = open_screen(&mut app, false);
    pick(&mut app, screen, "head", 1);
    send(&mut app, screen, ChargenIntent::Confirm);
    app.update();
    assert_eq!(app.world().resource::<PlayerIdentity>().head, Some(RecordId::new("hill_face_round")));
    assert_eq!(looks_of(body(&app, avatar)).0.as_deref(), Some("hill_face_round"));
}

#[test]
fn another_race_or_sex_brings_its_own_first_head_and_a_race_without_hair_still_starts() {
    let (mut app, _) = app(&[]);
    let screen = open_screen(&mut app, true);
    pick(&mut app, screen, "head", 1);
    pick(&mut app, screen, "class", 0);
    assert_eq!(offered(&app, screen, "head").1.as_deref(), Some("hill_face_round"), "another step leaves it");
    pick(&mut app, screen, "sex", 0);
    assert_eq!(offered(&app, screen, "head").1.as_deref(), Some("hill_face_kind"));
    assert_eq!(offered(&app, screen, "hair").1.as_deref(), Some("hill_hair_braid"));
    pick(&mut app, screen, "race", 1);
    let model = &app.world().get::<ChargenScreen>(screen).unwrap().model;
    assert!(model.ready, "{}", model.note);
    assert_eq!(offered(&app, screen, "hair"), (Vec::new(), None));
    send(&mut app, screen, ChargenIntent::Confirm);
    let confirmed: Vec<ChargenConfirmed> = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().collect();
    let who = &confirmed[0].identity;
    // No head for a woman of the marsh: the race's own, never none.
    assert_eq!((who.head.clone(), who.hair.clone()), (Some(RecordId::new("marsh_face_flat")), None));
}

/// A loaded character whose head came from a mod that is gone, one from before heads were asked, and one whose race is gone.
#[test]
fn a_head_that_is_gone_is_the_first_one_and_the_pick_is_kept() {
    let (mut app, avatar) = app(&[]);
    let who = quick_start(&app.world().resource::<MwStats>().db.clone()).unwrap();
    let gone = PlayerIdentity { head: Some(RecordId::new("mod_face_scar")), hair: Some(RecordId::new("hill_hair_braid")), ..who.clone() };
    app.insert_resource(gone.clone());
    app.update();
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_long", "hill_hair_short"));
    assert_eq!(app.world().resource::<PlayerIdentity>(), &gone, "saved again as it was: the mod may come back");
    app.insert_resource(PlayerIdentity { head: None, hair: None, ..who.clone() });
    app.update();
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_long", "hill_hair_short"), "a save from before");
    app.insert_resource(PlayerIdentity { race: RecordId::new("cloud folk"), ..who });
    app.update();
    assert_eq!(body(&app, avatar), None, "no such race: the record's own body");
}

#[test]
fn the_console_changes_the_head_and_refuses_one_that_does_not_fit() {
    let (mut app, avatar) = app(&[]);
    let said = console(app.world_mut(), "head hill_face_round").unwrap();
    assert!(said.contains("hill_face_round"), "{said}");
    app.update();
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_round", "hill_hair_short"));
    let refused = console(app.world_mut(), "head hill_face_kind").unwrap_err();
    assert!(refused.contains("hill_face_long, hill_face_round"), "{refused}");
    console(app.world_mut(), "sex female").unwrap();
    app.update();
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_kind", "hill_hair_braid"));
}
