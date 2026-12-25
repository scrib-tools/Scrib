//! The head and hair steps over made-up records and the shipped flow file: what is offered to whom, what a pick shows, and
//! what happens to a pick its race, sex or mod no longer has.

use std::sync::Arc;

use mw_actors::Look::{Hair, Head};
use mw_actors::{MwActors, PartModel, wearable_id};
use mw_game_core::player::PlayerAvatar;
use sf_character::{Person, ShapeWeights};
use sf_character_bevy::Character;
use sf_records::{RecordFormat, apply_record_file};
use sf_ui_screens::ChargenPart;
use tes3::esp::{Armor, BipedObject, BipedObjectType, Bodypart, BodypartData, BodypartFlags, BodypartId, BodypartType, ClassData, RaceData};

use super::*;
use crate::chargen::tests::game;
use crate::chargen::{console, quick_start, show_identity};
use crate::effects::test_records;

const FEMALE: BodypartFlags = BodypartFlags::FEMALE;

fn part(id: &str, race: &str, part: BodypartId, flags: BodypartFlags) -> Bodypart {
    Bodypart { id: id.into(), race: race.into(), data: BodypartData { part, vampire: false, flags, bodypart_type: BodypartType::Skin }, ..Bodypart::default() }
}

/// The shipped flow, its defaults the ids of [`db`].
pub(crate) fn flow_file() -> String {
    mw_base::GAME.text("records/chargen.ron").replace("\"Dark Elf\"", "\"Hill Folk\"").replace("\"Spellsword\"", "\"miller\"").replace("Lady's Favor", test_records::SIGN)
}

/// Two races, one class, the shipped flow with their ids as its defaults, and `more` parts.
pub(crate) fn db(more: &[Bodypart]) -> Arc<RecordDb> {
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
    let flow = flow_file();
    let outcome = apply_record_file(db, src, &flow, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    shared
}

fn app(more: &[Bodypart]) -> (App, Entity) {
    app_over(db(more))
}

/// The host over `db`, and the player's body.
pub(crate) fn app_over(db: Arc<RecordDb>) -> (App, Entity) {
    let mut app = game(db);
    app.insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens())).init_resource::<ScreenStackRes>();
    add(&mut app);
    app.add_systems(Update, show_identity.after(ScreenSystems::Sync));
    let avatar = app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")))).id();
    app.update();
    (app, avatar)
}

pub(crate) fn open_screen(app: &mut App, new_game: bool) -> Entity {
    app.world_mut().write_message(OpenChargen { new_game, show: None });
    app.update();
    app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap()
}

pub(crate) fn send(app: &mut App, screen: Entity, intent: ChargenIntent) {
    app.world_mut().write_message(ChargenScreenEvent { screen, intent });
    app.update();
}

pub(crate) fn tab(app: &App, screen: Entity, step: &str) -> usize {
    app.world().get::<ChargenHost>(screen).unwrap().flow.steps.iter().position(|s| s.id == step).unwrap_or_else(|| panic!("no step {step}"))
}

/// Picks `option` of the tab `step` as the player does: the tab opened, the entry activated.
fn pick(app: &mut App, screen: Entity, step: &str, option: usize) {
    let tab = tab(app, screen, step);
    let mut view = app.world_mut().get_mut::<ChargenScreen>(screen).unwrap();
    view.open_tab(tab);
    // Already the pick: nothing to say.
    if let Some(intent) = view.activate(ChargenPart::Option(option), true) {
        send(app, screen, intent);
    }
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

/// Character content without a single model: a recipe names what it was asked for, no body is ever built. What an item
/// covers is the game's own answer.
struct Names(MwActors);

pub(crate) fn names(db: Arc<RecordDb>) -> sf_character_bevy::Characters {
    let actors = MwActors::with_probe(db, Arc::new(sf_vfs::Vfs::builder().build()), Box::new(|_| Some(PartModel::new(true))));
    sf_character_bevy::Characters::new(Arc::new(Names(actors)))
}

impl sf_character::CharacterSource for Names {
    fn recipe(&self, _: &str, _: &RecordId, state: &sf_character::CharacterState) -> Result<sf_character::CharacterRecipe, sf_character::CharacterError> {
        let person = state.person.clone().expect("the picks");
        let path = |p: &str| VfsPath::new(p).unwrap();
        Ok(sf_character::CharacterRecipe {
            skeleton: path("a.nif"),
            rig: sf_character::RigRef::Profile(path("a.nif")),
            base: vec![person.race],
            head: person.head,
            hair: person.hair,
            worn: state.worn.iter().flatten().map(|id| wearable_id(id.as_str(), person.female)).collect(),
            held: state.held.clone().expect("empty hands"),
            scale: bevy_math::Vec3::ONE,
            graph: path("a.ron"),
            tint: sf_character::TintParams::default(),
            shape: ShapeWeights::default(),
            first_person: None,
        })
    }
    fn rig_maps(&self) -> Vec<(VfsPath, sf_character::RigMap)> {
        Vec::new()
    }
}

impl sf_character_bevy::CharacterContent for Names {
    fn source(&self) -> &dyn sf_character::CharacterSource {
        self
    }
    fn parts(&self) -> &dyn sf_character::PartLookup {
        &self.0
    }
    fn slots(&self) -> &sf_character::SlotRegistry {
        self.0.slots()
    }
    fn cooked(&self, _: &VfsPath) -> Result<sf_model::Cooked, String> {
        Err("no models".into())
    }
    fn animation(&self, _: &sf_character::CharacterRecipe) -> Result<sf_anim_bevy::AnimAsset, String> {
        Err("no clips".into())
    }
}

/// The figures there are: head and hair of each.
fn figures(app: &mut App) -> Vec<(Option<String>, Option<String>)> {
    let mut q = app.world_mut().query_filtered::<&Character, With<crate::chargen_figure::ChargenFigure>>();
    let looks = q.iter(app.world()).map(|c| {
        let Character::Recipe(r) = c else { panic!("a record would get stats, a voice and talk") };
        assert!(r.held.is_empty());
        (r.head.as_ref().map(|h| h.as_str().to_owned()), r.hair.as_ref().map(|h| h.as_str().to_owned()))
    });
    looks.collect()
}

/// `n` frames of a sixtieth of a second.
fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// How many bodies the figures were asked for since the last call.
#[derive(Resource, Default)]
struct Asked(usize);

fn asked(app: &mut App) -> usize {
    std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0)
}

/// New Game's screen over seven faces, its first body there.
fn seven_faces() -> (App, Entity) {
    let more = ["a", "b", "c", "d", "e"].map(|n| part(&format!("mod_face_{n}"), "Hill Folk", BodypartId::Head, BodypartFlags::empty()));
    let (mut app, _) = app(&more);
    app.insert_resource(names(db(&more))).init_resource::<Asked>();
    app.add_systems(Last, |q: Query<(), (With<crate::chargen_figure::ChargenFigure>, Changed<Character>)>, mut asked: ResMut<Asked>| asked.0 += q.iter().count());
    let screen = open_screen(&mut app, true);
    app.update();
    assert_eq!((asked(&mut app), figures(&mut app)), (1, vec![both("hill_face_long", "hill_hair_short")]), "the first at once");
    (app, screen)
}

/// Five faces passed as a held key does: one body, the last one's, once it stands.
#[test]
fn chargen_faces_passed_by_a_held_key_get_no_body_and_the_last_one_does() {
    let (mut app, screen) = seven_faces();
    for face in 2..7 {
        pick(&mut app, screen, "head", face);
        frames(&mut app, 4);
    }
    assert_eq!((asked(&mut app), figures(&mut app)), (0, vec![both("hill_face_long", "hill_hair_short")]), "the one before stays meanwhile");
    frames(&mut app, 6);
    assert_eq!((asked(&mut app), figures(&mut app)), (1, vec![both("mod_face_e", "hill_hair_short")]));
    frames(&mut app, 50);
    assert_eq!(asked(&mut app), 0, "nothing more while nothing changes");
    // Away and back again before it was built: it is there already.
    pick(&mut app, screen, "head", 3);
    pick(&mut app, screen, "head", 6);
    frames(&mut app, 50);
    assert_eq!(asked(&mut app), 0);
}

/// `ui.chargen.body_rest_s` from the store: none is a body for each one passed, a long one waits longer.
#[test]
fn chargen_the_rest_before_a_body_is_a_tunable() {
    use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
    let (mut app, screen) = seven_faces();
    app.add_plugins(TunablesPlugin);
    let set = |app: &mut App, to| {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id("ui.chargen.body_rest_s").unwrap();
        tunables.set_noted(id, Value::Float(to), SetBy::Console, None).unwrap();
        app.update();
    };
    set(&mut app, 0.0);
    for face in 2..7 {
        pick(&mut app, screen, "head", face);
    }
    assert_eq!(asked(&mut app), 5);
    set(&mut app, 1.0);
    pick(&mut app, screen, "head", 0);
    frames(&mut app, 45);
    assert_eq!(asked(&mut app), 0);
    frames(&mut app, 20);
    assert_eq!((asked(&mut app), figures(&mut app)), (1, vec![both("hill_face_long", "hill_hair_short")]));
}

/// New Game's screen, with no player's body anywhere: its figure has the picks, follows them, and goes with the screen,
/// confirmed or left.
#[test]
fn the_figure_has_the_picks_and_goes_with_the_screen() {
    let (mut app, avatar) = app(&[]);
    app.world_mut().despawn(avatar);
    app.insert_resource(names(db(&[])));
    app.update();
    let before = app.world().entities().count_spawned();
    let screen = open_screen(&mut app, true);
    app.update();
    assert!(app.world().get::<ChargenScreen>(screen).unwrap().model.figure, "the column is there");
    assert_eq!(figures(&mut app), [both("hill_face_long", "hill_hair_short")]);
    pick(&mut app, screen, "head", 1);
    frames(&mut app, 12);
    assert_eq!(figures(&mut app), [both("hill_face_round", "hill_hair_short")]);
    pick(&mut app, screen, "sex", 0);
    frames(&mut app, 12);
    assert_eq!(figures(&mut app), [both("hill_face_kind", "hill_hair_braid")]);
    let figure = app.world_mut().query_filtered::<Entity, With<crate::chargen_figure::ChargenFigure>>().single(app.world()).unwrap();
    assert!(app.world().get::<Stats>(figure).is_none(), "nobody in the game");
    app.world_mut().despawn(screen);
    app.update();
    assert_eq!((figures(&mut app).len(), app.world().entities().count_spawned()), (0, before), "nothing left");
    // Opened and gone before the figure is made: none is left either.
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(CHARGEN);
    let screen = open_screen(&mut app, true);
    app.world_mut().despawn(screen);
    app.update();
    assert_eq!(app.world().entities().count_spawned(), before);
}

/// Over a running game the figure wears what the player wears, but for what covers the head or the hair being picked. The
/// player keeps it all on.
#[test]
fn the_figure_takes_off_what_covers_head_or_hair_and_the_player_does_not() {
    let mut shared = db(&[]);
    let records = Arc::get_mut(&mut shared).unwrap();
    let src = records.add_source("wardrobe", &[]);
    let of = |part, body: &str| BipedObject { biped_object_type: part, male_bodypart: body.into(), female_bodypart: String::new() };
    let wardrobe = [
        ("pot helmet", vec![of(BipedObjectType::Head, "hill_face_helmet")]),
        ("closed helmet", vec![of(BipedObjectType::Head, "")]),
        ("hair net", vec![of(BipedObjectType::Hair, "")]),
        ("mail shirt", vec![of(BipedObjectType::Chest, ""), of(BipedObjectType::Neck, "hill_neck")]),
    ];
    for (id, biped_objects) in wardrobe.clone() {
        records.define(src, RecordId::new(id), Armor { id: id.into(), biped_objects, ..Armor::default() }).unwrap();
    }
    let worn: Vec<RecordId> = wardrobe.iter().map(|(id, _)| RecordId::new(id)).collect();
    let (mut app, avatar) = app_over(shared.clone());
    app.insert_resource(names(shared));
    let mut body = app.world_mut().get_mut::<Character>(avatar).unwrap();
    let Character::Record { state, .. } = &mut *body else { panic!("a record character") };
    state.worn = Some(worn.clone());
    let screen = open_screen(&mut app, false);
    app.update();
    let figure = |app: &mut App| {
        let Character::Recipe(r) = app.world_mut().query_filtered::<&Character, With<crate::chargen_figure::ChargenFigure>>().single(app.world()).unwrap() else { panic!("a recipe") };
        r.worn.clone()
    };
    assert_eq!(figure(&mut app), [wearable_id("mail shirt", false)]);
    pick(&mut app, screen, "sex", 0);
    frames(&mut app, 12);
    assert_eq!(figure(&mut app), [wearable_id("mail shirt", true)]);
    let Some(Character::Record { state, .. }) = app.world().get::<Character>(avatar) else { panic!("a record character") };
    assert_eq!(state.worn.as_ref(), Some(&worn));
}

/// The open tab's own row, then the whole body's; a row for a slot of the inventory is never one.
#[test]
fn a_step_is_framed_by_its_row_or_the_whole_body() {
    let mut db = RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let src = db.add_source("t", &[]);
    let row = |id: &str, slot: &str, fov: f32| format!("define(kind: \"inv.framing\", id: \"{id}\", value: (slots: [\"{slot}\"], offset: (0.0, 1.0, 1.0), aim: (0.0, 1.0, 0.0), fov_deg: {fov:?})),");
    let text = format!("[{}{}{}]", row("near", "chargen_nose", 20.0), row("all", "chargen", 30.0), row("hat", "hat", 40.0));
    assert!(apply_record_file(&mut db, src, &text, RecordFormat::Ron).unwrap().errors.is_empty());
    let fovs = |step: Option<&str>| crate::chargen_figure::rows(&db, step.as_slice()).iter().map(|f| f.fov_deg).collect::<Vec<_>>();
    assert_eq!((fovs(Some("nose")), fovs(Some("class")), fovs(None)), (vec![20.0, 30.0], vec![30.0], vec![30.0]));
    let part = crate::chargen_figure::rows(&db, &["nose_tip", "nose"]).iter().map(|f| f.fov_deg).collect::<Vec<_>>();
    assert_eq!(part, [20.0, 30.0], "a part without a row of its own has its step's");
}

#[test]
fn a_pick_leaves_the_living_body_alone_until_it_is_confirmed() {
    let (mut app, avatar) = app(&[]);
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_long", "hill_hair_short"), "the quick start");
    let screen = open_screen(&mut app, false);
    pick(&mut app, screen, "head", 1);
    app.update();
    assert_eq!(looks_of(body(&app, avatar)), both("hill_face_long", "hill_hair_short"));
    assert_eq!(app.world().resource::<PlayerIdentity>().head, Some(RecordId::new("hill_face_long")), "not confirmed");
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

/// The shape goes to the living body, stays with a character whose looks are picked again, and is not a new character's.
#[test]
fn the_shape_is_the_characters_own() {
    let (mut app, avatar) = app(&[]);
    let said = console(app.world_mut(), "shape jaw width -0.5").unwrap();
    assert!(said.contains("jaw width -0.5"), "{said}");
    app.update();
    let shape = body(&app, avatar).unwrap().shape;
    assert_eq!(shape.get("jaw width"), Some(-0.5));
    assert!(console(app.world_mut(), "shape jaw width NaN").is_err());
    let drafted = |app: &App, screen| app.world().get::<ChargenHost>(screen).unwrap().draft().unwrap().shape.clone();
    let screen = open_screen(&mut app, false);
    assert_eq!(drafted(&app, screen), shape, "on the figure too");
    pick(&mut app, screen, "race", 1);
    send(&mut app, screen, ChargenIntent::Confirm);
    let made: Vec<ChargenConfirmed> = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().collect();
    assert_eq!(made[0].identity.shape, shape);
    console(app.world_mut(), "shape none").unwrap();
    app.update();
    assert_eq!(body(&app, avatar).unwrap().shape, ShapeWeights::default());
    // A new game over a character that has one.
    let (mut app, _) = self::app(&[]);
    console(app.world_mut(), "shape jaw width -0.5").unwrap();
    let screen = open_screen(&mut app, true);
    assert_eq!(drafted(&app, screen), ShapeWeights::default());
}

/// The owner's order (2026-12-23): who the character is first, the name last, then Confirm.
#[test]
fn the_name_is_asked_last_and_enter_goes_on_to_confirm() {
    let (mut app, _) = app(&[]);
    let screen = open_screen(&mut app, true);
    let last = tab(&app, screen, "name");
    let mut view = app.world_mut().get_mut::<ChargenScreen>(screen).unwrap();
    assert!(matches!(view.model.tabs[0].body, ChargenBody::Options { .. }), "the screen opens on a choice");
    assert_eq!(last + 1, view.model.tabs.len());
    for _ in 0..last {
        view.step_tab(true);
    }
    assert_eq!((view.tab(), view.focus()), (last, Some(ChargenPart::Text)));
    view.activate(ChargenPart::Text, false);
    assert_eq!(view.activate(ChargenPart::Confirm, false), Some(ChargenIntent::Confirm));
    send(&mut app, screen, ChargenIntent::Text { tab: last, value: "Tamsin".into() });
    send(&mut app, screen, ChargenIntent::Confirm);
    let made: Vec<ChargenConfirmed> = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().collect();
    assert!(made.len() == 1 && made[0].identity.name == "Tamsin", "{made:?}");
}

/// Confirm on the first tab: the defaults are a character, but nobody was asked for the name yet.
#[test]
fn confirm_before_the_name_was_asked_leads_to_it() {
    let (mut app, _) = app(&[]);
    let screen = open_screen(&mut app, true);
    let name = tab(&app, screen, "name");
    let mut view = app.world_mut().get_mut::<ChargenScreen>(screen).unwrap();
    assert!(view.model.ready);
    assert_eq!(view.model.tabs.iter().map(|t| t.must_see).collect::<Vec<_>>(), (0..view.model.tabs.len()).map(|i| i == name).collect::<Vec<_>>(), "nothing else");
    assert_eq!(view.activate(ChargenPart::Confirm, false), None);
    assert_eq!((view.tab(), view.focus()), (name, Some(ChargenPart::Text)));
    // A pick and its new model later it is still asked.
    pick(&mut app, screen, "race", 1);
    let mut view = app.world_mut().get_mut::<ChargenScreen>(screen).unwrap();
    assert_eq!(view.activate(ChargenPart::Confirm, false), Some(ChargenIntent::Confirm));
}

/// In windows the figure is there while its window is open, and gone with it.
#[test]
fn the_windows_have_the_figure_only_where_it_is_shown() {
    use crate::chargen_windows::tests::{back, done, records, type_name};
    let (mut app, avatar) = app_over(records(|file| file));
    app.world_mut().despawn(avatar);
    app.insert_resource(names(db(&[])));
    app.world_mut().write_message(OpenChargen { new_game: true, show: Some(ChargenShow::Windows) });
    app.update();
    let screen = app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap();
    type_name(&mut app, screen, "Ash");
    let mut there = Vec::new();
    for step in [None, Some(true), Some(true), Some(false), Some(false)] {
        let window = step.map(|on| if on { done(&mut app, screen) } else { back(&mut app, screen) });
        app.update();
        app.update();
        there.push((window.unwrap_or_default(), figures(&mut app).len()));
    }
    let wanted = [("", 0), ("race", 1), ("class", 0), ("race", 1), ("name", 0)].map(|(w, n)| (w.to_owned(), n));
    assert_eq!(there, wanted);
}
