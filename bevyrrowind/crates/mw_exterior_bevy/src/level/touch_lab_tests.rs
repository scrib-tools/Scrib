//! `IN49b`, `IN34`: the touch lab as the player meets it. The shipped level, records and texts, the bodies `level::spawn` makes, the
//! game's focus ray and prompt, a tap of the interact button (CONTRIBUTING "A check is proven reachable first"). No install is
//! needed: the items the records name are made up here under the real ids.

use std::time::Duration;

use bevy::app::FixedUpdate;
use bevy::ecs::system::RunSystemOnce;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use mw_doors_bevy::DoorUser;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_player_bevy::{ButtonEdges, InteractButtons};
use mw_interaction_bevy::FurnitureDefs;
use mw_player_bevy::Focus;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::effects::test_records::spell_db;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::stats::MwStats;
use sf_audio_bevy::{AudioCues, PlaySound};
use sf_interaction_bevy::sf_interaction::{DOOR_STATE_OWNER, TagId};
use sf_interaction_bevy::{DoorPivots, Doors, HeldUses, InteractionStateTags, LinkReport, OutcomeRequested};
use sf_physics_bevy::PhysicsPlugin;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_script_bevy::ScriptsPlugin;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, Stats};
use sf_tunables_bevy::TunablesPlugin;
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world::{Location, PlacementId};
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};
use tes3::esp::{Alchemy, Ingredient, MiscItem};

use sf_action::{ActionClass, ActionState, BASE_RULES, CharacterId, CharacterParams, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotTable, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, SfActionPlugin};
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery, SurfaceId};

use super::aim_tests::{look, stand};
use super::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::NextState;

mod breaks;

const BOTTLE: &str = "misc_com_bottle_01";
const JELLY: &str = "ingred_scrib_jelly_01";
const BONEMEAL: &str = "ingred_bonemeal_01";
const FILLED: &str = "p_restore_health_b";
const COOKED: &str = "p_restore_health_s";
/// The sounds `touch.ron` names.
const SOUNDS: [&str; 5] = ["Item Armor Heavy Down", "Item Misc Up", "Drink", "Item Potion Down", "Item Apparatus Down"];
/// The cues `touch.ron` defines itself.
const CUES: [&str; 4] = ["ring_bell", "pour_water", "cook_pot", "lever_pulled"];

#[derive(Resource, Default)]
struct Heard(Vec<RecordId>);

fn hear(mut heard: ResMut<Heard>, mut sounds: MessageReader<PlaySound>) {
    heard.0.extend(sounds.read().map(|s| s.cue.clone()));
}

/// The outcomes asked of the game, by record.
#[derive(Resource, Default)]
struct Uses(Vec<RecordId>);

fn uses(mut uses: ResMut<Uses>, mut asked: MessageReader<OutcomeRequested>) {
    uses.0.extend(asked.read().map(|o| o.outcome.clone()));
}

fn shipped() -> Level {
    Level::parse(&mw_base::GAME.text("levels/touch-lab.ron")).expect("touch-lab.ron parses")
}

fn records() -> RecordDb {
    let mut db = RecordDb::new();
    sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).expect("interaction kinds");
    let source = db.add_source("base", &[]);
    for file in ["records/interaction.ron", "records/touch.ron"] {
        let done = apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).expect(file);
        assert!(done.errors.is_empty(), "{file}: {:?}", done.errors);
    }
    db
}

fn items() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(spell_db(&[])).expect("nobody else holds it");
    let source = db.add_source("made_up", &[]);
    db.define(source, RecordId::new(BOTTLE), MiscItem { id: BOTTLE.into(), ..MiscItem::default() }).expect("a bottle");
    for id in [JELLY, BONEMEAL] {
        db.define(source, RecordId::new(id), Ingredient { id: id.into(), ..Ingredient::default() }).expect("an ingredient");
    }
    for id in [FILLED, COOKED] {
        db.define(source, RecordId::new(id), Alchemy { id: id.into(), ..Alchemy::default() }).expect("a potion");
    }
    Arc::new(db)
}

/// The player at the lab's start with an empty bag.
fn lab() -> App {
    lab_with(WorldOverlay::default())
}

/// As [`lab`], over what a save kept of its objects.
fn lab_with(saved: WorldOverlay) -> App {
    let mut app = built(saved, items());
    frames(&mut app, 6);
    app
}

/// The lab over records `db` before its first frame.
fn built(saved: WorldOverlay, db: Arc<RecordDb>) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default(), TunablesPlugin, ScriptsPlugin))
        .insert_resource(ActiveWorldspace(Some(worldspace("touch-lab"))))
        .insert_resource(saved)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Toasts>()
        .init_resource::<Heard>()
        .init_resource::<Uses>()
        .add_systems(Last, (hear, uses));
    mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db));
    let en: sf_ui::LanguageIdentifier = "en".parse().expect("a locale");
    let words = sf_ui::L10nSource { mod_id: "bevyrrowind".into(), locale: en.clone(), path: "l10n/en/bevyrrowind.ftl".into(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl") };
    let (localizer, issues) = sf_ui::Localizer::build(std::slice::from_ref(&en), &[words], false);
    assert!(issues.is_empty(), "{issues:?}");
    app.insert_resource(UiLocalizer(localizer));
    let mut cues = AudioCues::default();
    for sound in SOUNDS.into_iter().chain(CUES) {
        let group = cues.0.default_group.clone();
        cues.0.insert(RecordId::new(sound), group);
    }
    app.insert_resource(cues);

    let level = shipped();
    mw_interaction_bevy::add_with_defs(&mut app, FurnitureDefs::default());
    mw_rpg_bevy::use_outcome::add(&mut app);
    sf_level_bevy::points::add(&mut app, &level);
    link_names::add(&mut app, &level);
    // As the game: the records are in before the level stands (the gate's def makes its body one that moves).
    mw_interaction_bevy::data::insert_records(&mut app, &records());
    stand(&mut app, level);
    app.world_mut().spawn(PlayerBody);
    app
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

/// Walks up to object `name` and looks at it from a standing man's eyes, 1.5 m before its middle.
fn face(app: &mut App, name: &str) {
    let level = app.world().resource::<ActiveLevel>().0.level.clone();
    let object = level.objects.iter().find(|o| o.name.as_deref() == Some(name)).expect("in the level");
    let height = match object.shape {
        Shape::Box { size } => size.y,
        Shape::Cylinder { height, .. } => height,
        _ => panic!("{name}: a box or a cylinder"),
    };
    look(app, Vec3::new(object.at.x, 1.7, object.at.z + 1.5), object.at + Vec3::Y * (height - 0.1));
    frames(app, 4);
}

/// The prompt: what the interact key does, on what, and what the second key does.
fn prompt(app: &App) -> Option<(String, String, Option<String>)> {
    let t = app.world().resource::<Focus>().target.as_ref()?;
    Some((t.verb.as_deref()?.to_owned(), t.name.clone(), t.extras.secondary.as_deref().map(str::to_owned)))
}

#[allow(clippy::unnecessary_wraps)] // as `prompt` gives it
fn offers(verb: &str, name: &str, second: Option<&str>) -> Option<(String, String, Option<String>)> {
    Some((verb.into(), name.into(), second.map(str::to_owned)))
}

/// A tap of the interact key (`second`: of the second action's) and the frames its answer takes.
fn tap(app: &mut App, second: bool) {
    for edges in [ButtonEdges { down: true, pressed: true, released: false }, ButtonEdges { down: false, pressed: false, released: true }] {
        let mut buttons = InteractButtons::default();
        *(if second { &mut buttons.secondary } else { &mut buttons.use_btn }) = edges;
        app.insert_resource(buttons);
        app.update();
    }
    app.insert_resource(InteractButtons::default());
    frames(app, 6);
}

fn bag(app: &App) -> [u64; 5] {
    let loadout = &app.world().resource::<Rpg>().state.pc.loadout;
    [BOTTLE, JELLY, BONEMEAL, FILLED, COOKED].map(|i| loadout.count(&RecordId::new(i)))
}

/// The toasts and sounds so far, taken.
fn noticed(app: &mut App) -> (Vec<String>, Vec<String>) {
    let toasts = std::mem::take(&mut *app.world_mut().resource_mut::<Toasts>());
    let told = toasts.queue().visible().iter().map(|t| t.text.clone()).collect();
    let heard = std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0);
    (told, heard.iter().map(|c| c.as_str().to_owned()).collect())
}

fn notice(text: &str, sound: Option<&str>) -> (Vec<String>, Vec<String>) {
    (vec![text.to_owned()], sound.iter().map(|s| RecordId::new(s).as_str().to_owned()).collect())
}

fn pool(app: &mut App, name: &str) -> f32 {
    let stats = app.world().resource::<MwStats>().clone();
    let table = &stats.table.table;
    let sheet = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>().single(app.world()).expect("a sheet");
    sheet.sheet.view(table).current(table.find(name).expect("a pool"))
}

fn drain(app: &mut App, name: &str, by: f32) {
    let pool = app.world().resource::<MwStats>().table.table.find(name).expect("a pool");
    let op = StatOp::PoolAdjust { pool, delta: -by, below_zero: false, above_max: false };
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, vec![op]));
    frames(app, 3);
}

#[test]
fn the_labs_records_and_texts_have_no_issue() {
    let app = lab();
    let data = app.world().resource::<InteractionData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    let kit = sf_scenekit_bevy::sf_scenekit::Kit::parse(&mw_base::GAME.text("levels/touch-lab.kit.ron")).expect("the kit parses");
    assert_eq!(kit.checks.len(), 6);
    let words = &app.world().resource::<UiLocalizer>().0;
    for p in sf_level_bevy::points::points(&shipped()) {
        assert!(words.has(&mw_player_bevy::focus_bodies::name_key(p.def.as_str())), "{}: a name", p.def);
    }
}

#[test]
fn the_bell_rings_and_is_not_offered_until_it_is_still() {
    let mut app = lab();
    face(&mut app, "bell");
    assert_eq!(prompt(&app), offers("Ring", "Bell", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("The bell rings out.", Some("ring_bell")));
    assert_eq!(app.world().resource::<Uses>().0, [RecordId::new("touch/bell_ring")]);
    assert_eq!(prompt(&app), None, "it still rings");
    tap(&mut app, false);
    assert!(noticed(&mut app).0.is_empty(), "nothing to press");
    frames(&mut app, 5 * 60);
    assert_eq!(prompt(&app), offers("Ring", "Bell", None), "still again");
}

#[test]
fn the_crate_the_basin_and_the_cookpot_trade() {
    let mut app = lab();
    face(&mut app, "basin");
    assert_eq!(prompt(&app), offers("Drink", "Basin", Some("Fill a bottle")));
    tap(&mut app, true);
    assert_eq!(noticed(&mut app), notice("You do not have what this needs.", None), "no bottle");
    face(&mut app, "cookpot");
    assert_eq!(prompt(&app), offers("Cook", "Cookpot", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You do not have what this needs.", None), "no ingredients");
    assert_eq!(bag(&app), [0; 5]);

    face(&mut app, "supply crate");
    assert_eq!(prompt(&app), offers("Unpack", "Supply crate", None));
    tap(&mut app, false);
    assert_eq!(bag(&app), [1, 1, 1, 0, 0]);
    assert_eq!(noticed(&mut app), notice("You take a bottle, scrib jelly and bonemeal.", Some("Item Misc Up")));

    face(&mut app, "basin");
    tap(&mut app, true);
    assert_eq!(bag(&app), [0, 1, 1, 1, 0], "the bottle is filled");
    assert_eq!(noticed(&mut app), notice("You fill the bottle.", Some("pour_water")));

    face(&mut app, "cookpot");
    tap(&mut app, false);
    assert_eq!(bag(&app), [0, 0, 0, 1, 1]);
    assert_eq!(noticed(&mut app), notice("The brew thickens into a potion.", Some("cook_pot")));
}

#[test]
fn a_drink_from_the_basin_restores_fatigue() {
    let mut app = lab();
    drain(&mut app, "fatigue", 80.0);
    face(&mut app, "basin");
    let before = pool(&mut app, "fatigue");
    tap(&mut app, false);
    let gained = pool(&mut app, "fatigue") - before;
    assert!((45.0..60.0).contains(&gained), "{gained}");
    assert_eq!(noticed(&mut app), notice("Cool water. You feel less tired.", Some("Drink")));
}

#[test]
fn the_shrine_says_why_it_does_not_bless_twice() {
    let mut app = lab();
    face(&mut app, "shrine");
    assert_eq!(prompt(&app), offers("Pray", "Shrine", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You feel blessed.", None));
    assert_eq!(prompt(&app), offers("Pray", "Shrine", None), "offered all the same");
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You are still blessed. Come back later.", None));
}

#[test]
fn the_board_is_knocked_on_and_the_stand_washes_once() {
    let mut app = lab();
    face(&mut app, "knocking board");
    assert_eq!(prompt(&app), offers("Knock", "Knocking board", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), (vec![], vec![RecordId::new("Item Misc Up").as_str().to_owned()]));
    assert_eq!(prompt(&app), None, "it still shakes");
    let mut widest = 0.0_f32;
    for _ in 0..90 {
        app.update();
        widest = widest.max(off(&mut app, "knocking board")[0].abs());
    }
    assert!((0.5..=3.0).contains(&widest), "{widest}");
    stands(&mut app, "knocking board", [0.0; 3]);
    assert_eq!(prompt(&app), offers("Knock", "Knocking board", None), "still again");

    face(&mut app, "wash stand");
    assert_eq!(prompt(&app), offers("Wash", "Wash stand", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You wash your hands and face.", Some("Item Potion Down")));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You have only just washed.", None));
}

fn gate_id() -> PlacementId {
    link_names::names(&shipped()).find(|(n, _)| n == "level:touch-lab/gate").expect("the gate has a name").1
}

/// Whether a ray of 2 m meets the gate's body.
fn meets_gate(app: &App, from: Vec3, dir: Vec3) -> bool {
    let ws = worldspace("touch-lab");
    let world = app.world().resource::<Physics>().world(&ws).expect("the level's bodies");
    let hit = world.probe(Layer::STATIC).cast(&ProbeQuery::ray(WorldPos::from_f64(from.as_dvec3()), dir, 2.0));
    hit.and_then(|(body, _)| app.world().resource::<FocusBodies>().get(&ws, body)).is_some_and(|b| b.placement == gate_id())
}

/// The gateway is blocked by the closed leaf; the open one stands along its west side.
fn shut_open(app: &App) -> (bool, bool) {
    (meets_gate(app, Vec3::new(8.0, 1.0, 1.0), Vec3::NEG_Z), meets_gate(app, Vec3::new(8.0, 1.0, -1.0), Vec3::NEG_X))
}

/// Where the gate's mesh is and how far it is turned, degrees.
fn gate(app: &App) -> (Vec3, f32) {
    let id = gate_id();
    let entity = app.world().resource::<DoorPivots>().get(id).expect("the gate's mesh follows its leaf");
    let (cell, t) = (app.world().get::<CellCoord>(entity).expect("a cell"), app.world().get::<Transform>(entity).expect("a pose"));
    let at = sf_world_bevy::from_grid(cell, t);
    (WorldPos::from_f64(bevy::math::DVec3::ZERO).delta_f32(at), t.rotation.to_euler(EulerRot::YXZ).0.to_degrees())
}

fn gate_open(app: &App) -> bool {
    app.world().resource::<Doors>().get(gate_id()).expect("a door").state.open
}

#[test]
fn the_lever_opens_the_gate_and_closes_it() {
    let mut app = lab();
    let (closed, turned) = gate(&app);
    assert!(closed.distance(Vec3::new(8.0, 0.0, 0.0)) < 1e-3 && turned.abs() < 0.1, "{closed} {turned}");
    assert_eq!(shut_open(&app), (true, false));
    face(&mut app, "lever");
    assert_eq!(prompt(&app), offers("Pull", "Lever", None));
    tap(&mut app, false);
    assert!(gate_open(&app));
    assert_eq!(prompt(&app), offers("Push back", "Lever", None));
    frames(&mut app, 3 * 60);
    let (open, turned) = gate(&app);
    assert!(open.distance(Vec3::new(7.0, 0.0, -1.0)) < 0.02, "turned about its west edge, away from the row: {open}");
    assert!((turned - 90.0).abs() < 1.0, "{turned}");
    assert_eq!(shut_open(&app), (false, true), "the way is free");

    tap(&mut app, false);
    assert!(!gate_open(&app));
    frames(&mut app, 3 * 60);
    let (shut, turned) = gate(&app);
    assert!(shut.distance(closed) < 0.02 && turned.abs() < 1.0, "{shut} {turned}");
    assert_eq!(shut_open(&app), (true, false));
    assert_eq!(prompt(&app), offers("Pull", "Lever", None));
    assert!(app.world().resource::<Messages<LinkReport>>().is_empty(), "every name is known");
}

/// The gate and its lever stand after a load as they were left.
#[test]
fn an_open_gate_is_in_the_save() {
    let mut app = lab();
    face(&mut app, "lever");
    tap(&mut app, false);
    let saved = app.world().resource::<WorldOverlay>().clone();
    assert!(saved.0.read().unwrap().state(gate_id(), DOOR_STATE_OWNER).is_some());
    let mut app = lab_with(saved);
    assert!(gate_open(&app));
    let (open, _) = gate(&app);
    assert!(open.distance(Vec3::new(7.0, 0.0, -1.0)) < 0.02, "{open}");
    assert_eq!(shut_open(&app), (false, true));
    face(&mut app, "lever");
    assert_eq!(prompt(&app), offers("Push back", "Lever", None));
}

/// Loads `saved` as the game does from its main menu: the world goes, stands again, and the save is in at the cut.
fn load_from_menu(app: &mut App, saved: &WorldOverlay) {
    app.world_mut().resource_mut::<NextState<AppPhase>>().set(AppPhase::Frontend);
    app.update();
    let ws = worldspace("touch-lab");
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
    app.world_mut().despawn(root);
    // `teardown.rs`, which needs the whole game's streaming.
    mw_interaction_bevy::forget_world(app.world_mut());
    app.insert_resource(WorldspaceRegistry::default()).insert_resource(WorldOverlay::default());
    frames(app, 6);
    assert!(app.world().resource::<Doors>().get(gate_id()).is_none(), "out of the index with the world");
    app.world_mut().resource_mut::<NextState<AppPhase>>().set(AppPhase::Loading);
    app.update();
    app.world_mut().run_system_once(spawn).expect("the level is built");
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
    app.world_mut().spawn((DoorUser, CellCoord::default(), Transform::default(), GlobalTransform::default(), ChildOf(root)));
    frames(app, 6);
    load_in_place(app, saved);
}

/// The cut of a load: the overlay is the save's, the travel says so.
fn load_in_place(app: &mut App, saved: &WorldOverlay) {
    *app.world().resource::<WorldOverlay>().0.write().unwrap() = saved.0.read().unwrap().clone();
    let to = Location::new(worldspace("touch-lab"), WorldPos::from_f64(bevy::math::DVec3::ZERO));
    mw_interaction_bevy::object_states::forget_restored(app.world_mut());
    app.world_mut().write_message(TravelArrived { traveler: Entity::PLACEHOLDER, to, rotation: Quat::IDENTITY, reload: true });
    frames(app, 6);
}

fn copy(app: &App) -> WorldOverlay {
    let live = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    WorldOverlay(Arc::new(std::sync::RwLock::new(live)))
}

/// A load in a running game shows the save's gate, lever and shrine, not the ones just left; the save itself is untouched.
#[test]
fn a_load_in_a_running_game_brings_the_saves_objects() {
    for load in [load_in_place, load_from_menu] {
        let mut app = lab();
        app.add_plugins(sf_app_bevy::AppPhasePlugin { after_boot: AppPhase::Loading }).add_message::<TravelArrived>();
        follow_world(&mut app);
        frames(&mut app, 3);
        let fresh = copy(&app);
        face(&mut app, "lever");
        tap(&mut app, false);
        frames(&mut app, 3 * 60);
        face(&mut app, "bell");
        tap(&mut app, false);
        assert_eq!((gate_open(&app), prompt(&app)), (true, None), "open, and it rings");
        let used = copy(&app);

        load(&mut app, &fresh);
        assert!(!gate_open(&app), "never opened in that save");
        frames(&mut app, 3 * 60);
        assert_eq!(shut_open(&app), (true, false), "its leaf stands closed");
        face(&mut app, "lever");
        assert_eq!(prompt(&app), offers("Pull", "Lever", None));
        face(&mut app, "bell");
        assert_eq!(prompt(&app), offers("Ring", "Bell", None), "not rung in that save");
        assert_eq!(*copy(&app).0.read().unwrap(), *fresh.0.read().unwrap(), "nothing of the world just left is in it");

        load(&mut app, &used);
        assert!(gate_open(&app));
        assert_eq!(shut_open(&app), (false, true));
        face(&mut app, "bell");
        assert_eq!(prompt(&app), None, "it still rings");
        face(&mut app, "lever");
        assert_eq!(prompt(&app), offers("Push back", "Lever", None));
    }
}

/// How far the drawn lever, button or bell is from its rest: degrees about x and z, metres up.
fn off(app: &mut App, name: &str) -> [f32; 3] {
    let level = shipped();
    let object = level.objects.iter().find(|o| o.name.as_deref() == Some(name)).expect("in the level");
    let mut drawn = app.world_mut().query_filtered::<(&Name, &CellCoord, &Transform), With<LevelObject>>();
    let (_, cell, t) = drawn.iter(app.world()).find(|(n, ..)| n.as_str() == name).expect("drawn");
    let turned = t.rotation.to_scaled_axis();
    let up = WorldPos::from_f64(object.at.as_dvec3()).delta_f32(sf_world_bevy::from_grid(cell, t)).y;
    [turned.x.to_degrees(), turned.z.to_degrees(), up]
}

/// Whether `off` of `name` is about this.
fn stands(app: &mut App, name: &str, want: [f32; 3]) {
    let is = off(app, name);
    assert!(is.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01), "{name}: {is:?}, not {want:?}");
}

#[test]
fn the_lever_tilts_stays_and_stands_so_after_a_load() {
    let mut app = lab();
    face(&mut app, "lever");
    stands(&mut app, "lever", [0.0; 3]);
    tap(&mut app, false);
    let [mid, ..] = off(&mut app, "lever");
    assert!(mid < -0.1 && mid > -39.0, "on its way: {mid}");
    frames(&mut app, 30);
    stands(&mut app, "lever", [-40.0, 0.0, 0.0]);
    let saved = copy(&app);
    // From the side its hit body is where it is seen.
    let top = shipped().objects.iter().find(|o| o.name.as_deref() == Some("lever")).expect("in the level").at + Vec3::new(0.0, 0.69, -0.58);
    look(&mut app, Vec3::new(top.x - 1.5, 1.7, top.z), top);
    frames(&mut app, 4);
    assert_eq!(prompt(&app), offers("Push back", "Lever", None));
    tap(&mut app, false);
    frames(&mut app, 30);
    stands(&mut app, "lever", [0.0; 3]);

    let mut app = lab_with(saved);
    stands(&mut app, "lever", [-40.0, 0.0, 0.0]);
}

#[test]
fn the_button_sinks_and_the_bell_swings_out() {
    let mut app = lab();
    face(&mut app, "button");
    tap(&mut app, false);
    frames(&mut app, 6);
    stands(&mut app, "button", [0.0, 0.0, -0.09]);
    let mut widest = 0.0_f32;
    for _ in 0..90 {
        app.update();
        widest = widest.max(off(&mut app, "bell")[1].abs());
    }
    assert!((10.0..25.0).contains(&widest), "{widest}");
    stands(&mut app, "button", [0.0; 3]);
    frames(&mut app, 5 * 60);
    stands(&mut app, "bell", [0.0; 3]);
}

#[test]
fn a_gate_moved_by_hand_takes_its_lever_along() {
    let mut app = lab();
    for (verb, open, tilt) in [("Open", true, -40.0), ("Close", false, 0.0)] {
        // The leaf stands open along the gateway's west side, away from the row.
        let at = if open { Vec3::new(8.0, 1.0, 0.0) } else { Vec3::new(7.0, 1.0, -1.0) };
        look(&mut app, at + Vec3::new(1.0, 0.7, if open { 1.5 } else { 0.0 }), at);
        frames(&mut app, 4);
        assert_eq!(prompt(&app).map(|p| p.0), Some(verb.to_owned()));
        tap(&mut app, false);
        frames(&mut app, 3 * 60);
        assert_eq!(gate_open(&app), open);
        stands(&mut app, "lever", [tilt, 0.0, 0.0]);
    }
    assert!(app.world().resource::<Messages<LinkReport>>().is_empty());
}

#[test]
fn the_button_rings_the_bell() {
    let mut app = lab();
    face(&mut app, "button");
    assert_eq!(prompt(&app), offers("Press", "Button", None));
    tap(&mut app, false);
    let (told, heard) = noticed(&mut app);
    assert_eq!(told, ["The bell rings out."]);
    assert_eq!(heard, ["Item Misc Up", "Item Armor Heavy Down"].map(|s| RecordId::new(s).as_str().to_owned()));
    assert_eq!(prompt(&app), None, "still in");
    frames(&mut app, 2 * 60);
    assert_eq!(prompt(&app), offers("Press", "Button", None), "out again");
    face(&mut app, "bell");
    assert_eq!(prompt(&app), None, "it still rings");
}

/// The hand goes to the button where the eye rests on it, never to the bell it rings.
#[test]
fn the_button_asks_for_one_gesture_and_its_bell_for_none() {
    use mw_player_bevy::use_gesture::UseGestureAsked;
    #[derive(Resource, Default)]
    struct Asked(Vec<UseGestureAsked>);
    let mut app = lab();
    app.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<UseGestureAsked>, mut asked: ResMut<Asked>| asked.0.extend(m.read().cloned()));
    let mut use_it = |name: &str| {
        face(&mut app, name);
        tap(&mut app, false);
        frames(&mut app, 30);
        std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0)
    };
    let button = use_it("button");
    assert_eq!(button.len(), 1, "{button:?}");
    assert_eq!(button[0].clip, None);
    let object = shipped().objects.into_iter().find(|o| o.name.as_deref() == Some("button")).expect("in the level");
    let off = WorldPos::from_f64(object.at.as_dvec3()).delta_f32(button[0].at);
    assert!(off.y > 0.05 && off.length() < 1.6, "on its face, not at its foot: {off}");
    frames(&mut app, 5 * 60);
    assert_eq!(app.world().resource::<Uses>().0, [RecordId::new("touch/button_press"), RecordId::new("touch/bell_ring")]);
    face(&mut app, "bell");
    tap(&mut app, false);
    assert_eq!(app.world().resource::<Asked>().0.len(), 1, "its own button");
}

/// The lab with the game's screens that its records open.
fn lab_with_screens() -> App {
    use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
    let mut app = lab();
    app.insert_resource(UiRegistryRes(sf_ui::UiRegistry::default())).init_resource::<ScreenStackRes>();
    app.add_message::<sf_ui_screens::RestScreenEvent>();
    mw_rpg_bevy::alchemy::add(&mut app);
    mw_rpg_bevy::alchemy_screen::add(&mut app);
    mw_rpg_bevy::rest::add(&mut app);
    app
}

fn screen_open(app: &App, screen: &str) -> bool {
    app.world().resource::<sf_ui_bevy::ScreenStackRes>().0.is_open(screen)
}

#[test]
fn the_mat_opens_the_rest_screen_as_a_bed() {
    let mut app = lab_with_screens();
    app.insert_resource(mw_rpg_bevy::rest::RestPlace { sleep_allowed: false });
    face(&mut app, "mat");
    assert_eq!(prompt(&app), offers("Rest", "Sleeping mat", None));
    tap(&mut app, false);
    assert!(screen_open(&app, mw_rpg_bevy::rest::REST));
    let screen = app.world_mut().query::<&sf_ui_screens::RestScreen>().single(app.world()).expect("one screen");
    assert!(screen.model.can_sleep && !screen.model.refused, "{:?}", screen.model);
}

/// Off, the table says so; on, the brewing screen opens, and the mortar is still asked for there.
#[test]
fn the_brewing_table_opens_the_brewing_screen_by_that_screens_rules() {
    use mw_rpg_bevy::alchemy::{AlchemyEvent, AlchemyRequest, AlchemySession, Refusal};
    use sf_ai_bevy::{AiActor, AiHostilities};
    use sf_tunables_bevy::{SetTunable, sf_tunables::SetBy};
    let mut app = lab_with_screens();
    face(&mut app, "brewing table");
    assert_eq!(prompt(&app), offers("Brew", "Brewing table", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You can't use this", None));
    assert!(!screen_open(&app, "alchemy"));

    app.world_mut().write_message(SetTunable::new("alchemy.enabled", "true", SetBy::Console));
    let (key, now) = (sf_rpg::ActorKey(7), sf_ai::PerceptClock { tick: 0, tick_s: 1.0 / 60.0 });
    let (mut foes, cfg) = (AiHostilities::default(), sf_ai_bevy::AiCombatConfig::default().0);
    let _ = foes.entry(key).add(sf_ai::PerceptTarget::Player(HOST_KEY), sf_ai::HostileReason::Script, now, &cfg);
    app.insert_resource(foes);
    let foe = app.world_mut().spawn(AiActor(key)).id();
    frames(&mut app, 2);
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("You can't brew while enemies are fighting you", None));
    app.world_mut().despawn(foe);
    tap(&mut app, false);
    assert!(screen_open(&app, "alchemy") && noticed(&mut app).0.is_empty());
    app.world_mut().write_message(AlchemyRequest::Brew);
    frames(&mut app, 2);
    let note = app.world().resource::<AlchemySession>().open.as_ref().and_then(|b| b.note.clone());
    assert_eq!(note, Some(AlchemyEvent::Refused(Refusal::NoMortar)));
}

/// Every `clip` of the lab is a slot of the shipped table, every `effect` a shipped file.
#[test]
fn the_labs_gestures_and_effects_exist() {
    let slots = mw_base::GAME.text("animation/sources.ron");
    let touch = mw_base::GAME.text("records/touch.ron");
    let named = |field: &str| -> Vec<String> {
        touch.split(&format!("{field}: Some(\"")).skip(1).map(|t| t.split('"').next().unwrap_or_default().to_owned()).collect()
    };
    let (clips, effects) = (named(" clip"), named(" effect"));
    assert!(clips.len() >= 3 && !effects.is_empty(), "{clips:?} {effects:?}");
    assert!(clips.iter().all(|c| slots.contains(&format!("\n    \"{c}\": ("))), "{clips:?}");
    let ladder = named(", clips");
    assert!(ladder.len() == 1 && ["up", "down", "idle"].iter().all(|c| slots.contains(&format!("\n    \"{}.{c}\": (", ladder[0]))), "{ladder:?}");
    for e in effects {
        assert!(mw_base::GAME.text(&format!("records/fx/{e}.ron")).contains(&format!("id: \"{e}\"")));
    }
}

#[test]
fn the_stuck_lever_says_why_it_does_not_move() {
    let mut app = lab();
    face(&mut app, "stuck lever");
    assert_eq!(prompt(&app), offers("Pull", "Rusty lever", None));
    tap(&mut app, false);
    assert_eq!(noticed(&mut app), notice("The lever has rusted in place. It does not move.", None));
    assert!(app.world().resource::<Uses>().0.is_empty());
    assert!(!gate_open(&app), "it works nothing");
}

/// The ids `touch.ron` names are the real game's. Only where there is an install.
#[test]
fn the_items_and_sounds_exist_in_the_install() {
    let Some(game) = mw_testkit::game() else { return };
    let items = ItemRecords(game.db.clone());
    for id in [BOTTLE, JELLY, BONEMEAL, FILLED, COOKED] {
        assert!(items.kind(&RecordId::new(id)).is_some(), "no item {id}");
    }
    for id in SOUNDS {
        assert!(game.db.get::<tes3::esp::Sound>(&RecordId::new(id)).is_some(), "no sound {id}");
    }
}

/// The lab's floor and its platform.
#[derive(Resource)]
struct Floor;

impl GroundProbe for Floor {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, out) in queries.iter().zip(out) {
            let at = q.origin.to_f64().as_vec3();
            let floor = if at.z < -4.0 && at.y > 3.19 { 3.2 } else { 0.0 };
            let gap = at.y - q.radius - q.half_height - floor;
            let point = WorldPos::from_f64(Vec3::new(at.x, floor, at.z).as_dvec3());
            *out = (q.dir.y < -0.99 && gap <= q.max).then(|| GroundHit::new(point, Vec3::Y, gap.max(0.0), SurfaceId::default()));
        }
    }
}

/// How far forward the stick is, and a press of jump.
#[derive(Resource, Default)]
struct Keys(f32, bool);

/// A body that stands at `at`.
fn standing(at: Vec3) -> ActionBody {
    ActionBody::new(Locomotion::new(WorldPos::from_f64(at.as_dvec3()), 0.0), MoverParams::default(), WorldPos::ORIGIN)
}

/// The lab's player gets a body that walks and jumps by [`Keys`], on the lab's ground at `at`.
fn on_foot(app: &mut App, at: Vec3) -> Entity {
    let slots = ["loco.move", "air.fall"].into_iter().fold(SlotTable::new(), |t, s| t.with(s, SlotInfo::looping()));
    let slots = ["air.jump", "air.land.normal", "air.land.hard", "hurt"].into_iter().fold(slots, |t, s| t.with(s, SlotInfo::once(0.3)));
    let mut rules = RuleSetBuilder::new();
    rules.add_ron(&Origin::Framework, &BASE_RULES);
    rules.add_ron(&Origin::Mod("test".into()), r#"[(id: "hurt", kind: Forced, category: Forced, slots: ["hurt"])]"#);
    app.add_plugins(SfActionPlugin::<Floor>::default())
        .insert_resource(ActionRules { rules: rules.build().expect("base rules"), slots: Box::new(slots) })
        .insert_resource(Floor)
        .init_resource::<Keys>()
        .add_systems(
            FixedUpdate,
            (|mut keys: ResMut<Keys>, mut bodies: Query<&mut ActionCharacter>| {
                for mut c in &mut bodies {
                    // The player looks north, at the ladder; the stick is in world axes.
                    c.command.view = ViewDir { yaw: std::f32::consts::PI, pitch: 0.0 };
                    c.command.stick = Vec2::new(0.0, -keys.0);
                    c.command.buttons = sf_action::ButtonEdges::default();
                    if std::mem::take(&mut keys.1) {
                        c.command.buttons.pressed.insert(ActionClass::Jump);
                    }
                }
            })
            .in_set(ActionSystems::Sample),
        );
    let me = app.world_mut().query_filtered::<Entity, With<PlayerBody>>().single(app.world()).expect("the player");
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    app.world_mut().entity_mut(me).insert((character, standing(at)));
    me
}

/// `IN43`: the ladder as the player climbs it: the prompt says Climb at its foot, a tap puts the body on it, forward goes
/// up onto the platform; from there down again; a jump halfway falls.
#[test]
fn the_ladder_is_climbed_up_and_down_and_let_go() {
    use sf_action_bevy::Carried;

    /// How often the weapon was asked away.
    #[derive(Resource, Default)]
    struct Away(usize);

    let mut app = lab();
    app.init_resource::<Away>()
        .add_systems(Last, |mut away: ResMut<Away>, mut asked: MessageReader<mw_player_bevy::combat::PutAway>| away.0 += asked.read().count());
    let me = on_foot(&mut app, Vec3::new(0.3, 0.0, -2.9));
    let feet = |app: &App| app.world().get::<ActionBody>(me).expect("a body").loco.position.to_f64().as_vec3();
    let hold = |app: &mut App, forward: f32, n: usize| {
        app.world_mut().resource_mut::<Keys>().0 = forward;
        frames(app, n);
        app.world_mut().resource_mut::<Keys>().0 = 0.0;
        frames(app, 5);
    };

    let foot = |app: &mut App| {
        look(app, Vec3::new(0.3, 1.7, -2.9), Vec3::new(0.0, 1.4, -3.9));
        frames(app, 6);
        assert_eq!(prompt(app), offers("Climb", "Ladder", None));
        tap(app, false);
        frames(app, 30);
        assert!(app.world().get::<Carried>(me).is_some(), "on the ladder");
        assert_eq!(std::mem::take(&mut app.world_mut().resource_mut::<Away>().0), 1, "the weapon goes away once");
    };
    foot(&mut app);
    hold(&mut app, 1.0, 200);
    let top = feet(&app);
    assert!((top.y - 3.2).abs() < 0.02 && top.z < -4.3, "on the platform: {top}");
    assert!(app.world().get::<Carried>(me).is_none(), "its own again");
    assert!(app.world().resource::<sf_interaction_bevy::LadderUses>().get(mw_interaction_bevy::PLAYER_USER).is_none());
    assert!(app.world().resource::<sf_interaction_bevy::InteractionClaims>().0.hold(mw_interaction_bevy::PLAYER_USER).is_none(), "and the ladder free");

    look(&mut app, top + Vec3::Y * 1.7, Vec3::new(0.0, 3.4, -3.98));
    frames(&mut app, 6);
    assert_eq!(prompt(&app), offers("Climb", "Ladder", None), "from the top as well");
    tap(&mut app, false);
    hold(&mut app, -1.0, 200);
    assert!(feet(&app).y.abs() < 0.02 && feet(&app).z > -3.3, "down again: {}", feet(&app));
    assert_eq!(std::mem::take(&mut app.world_mut().resource_mut::<Away>().0), 1, "and away once from the top");

    *app.world_mut().get_mut::<ActionBody>(me).expect("a body") = standing(Vec3::new(0.3, 0.0, -2.9));
    foot(&mut app);
    hold(&mut app, 1.0, 80);
    assert!(feet(&app).y > 1.3 && app.world().get::<Carried>(me).is_some());
    app.world_mut().resource_mut::<Keys>().1 = true;
    frames(&mut app, 60);
    assert!(feet(&app).y.abs() < 0.02 && app.world().get::<Carried>(me).is_none(), "it fell: {}", feet(&app));
}

/// Whether the drumble is played: the hold, its state, the loop at it. All of them or none.
fn plays(app: &mut App) -> bool {
    use sf_audio_bevy::LoopEmitter;
    let held = app.world().resource::<HeldUses>().of(sf_script_bevy::PLAYER).is_some();
    let state = app.world().resource::<InteractionStateTags>().tags(drumble_id()).contains(&TagId::of("played"));
    let mut loops = app.world_mut().query::<&LoopEmitter>();
    let loops: Vec<_> = loops.iter(app.world()).map(|l| l.cue.clone()).collect();
    let sound = held.then(|| RecordId::new("Item Apparatus Down"));
    assert_eq!((held, loops), (state, sound.into_iter().collect()));
    held
}

fn drumble_id() -> PlacementId {
    link_names::names(&shipped()).find(|(n, _)| n == "level:touch-lab/drumble").expect("it has a name").1
}

/// The player before the drumble with a body, playing it.
fn playing() -> (App, Entity) {
    playing_in(lab())
}

fn playing_in(mut app: App) -> (App, Entity) {
    let me = on_foot(&mut app, Vec3::new(4.0, 0.0, -3.5));
    play_it(&mut app);
    (app, me)
}

fn play_it(app: &mut App) {
    face(app, "drumble");
    assert_eq!(prompt(app), offers("Play", "Drumble", None));
    assert!(!plays(app));
    tap(app, false);
    assert!(plays(app));
}

/// `IN49` held: from the interact button to playing, for as long as the player stays; Stop, a step, a jump and a hit each
/// end it, and it can be played again.
#[test]
fn the_drumble_is_played_until_stop_a_step_a_jump_or_a_hit() {
    let (mut app, me) = playing();
    frames(&mut app, 5 * 60);
    assert!(plays(&mut app));
    assert_eq!(prompt(&app), offers("Stop", "Drumble", None));
    let ends: [fn(&mut App, Entity); 4] = [
        |app, _| tap(app, false),
        |app, _| app.world_mut().resource_mut::<Keys>().0 = -1.0,
        |app, _| app.world_mut().resource_mut::<Keys>().1 = true,
        |app, me| {
            let hurt = sf_action::Forced { rule: RuleKey::of("hurt"), side: 0 };
            app.world_mut().get_mut::<ActionCharacter>(me).expect("a body").state.forced = Some(hurt);
        },
    ];
    for (i, end) in ends.into_iter().enumerate() {
        end(&mut app, me);
        frames(&mut app, 4);
        assert!(!plays(&mut app), "{i}");
        app.world_mut().resource_mut::<Keys>().0 = 0.0;
        frames(&mut app, 60);
        assert!(!plays(&mut app), "{i}: and stays so");
        play_it(&mut app);
    }
    assert!(noticed(&mut app).1.is_empty(), "the loop is its only sound");
}

/// Saved while playing, it loads silent and free, in a new game, in place and from the menu.
#[test]
fn a_save_made_while_playing_loads_as_not_playing() {
    for load in [load_in_place, load_from_menu] {
        let mut app = lab();
        app.add_plugins(sf_app_bevy::AppPhasePlugin { after_boot: AppPhase::Loading }).add_message::<TravelArrived>();
        follow_world(&mut app);
        frames(&mut app, 3);
        let (mut app, _) = playing_in(app);
        let saved = copy(&app);
        mw_interaction_bevy::object_states::persist_object_states(app.world(), &mut saved.0.write().unwrap());
        assert!(saved.0.read().unwrap().state(drumble_id(), mw_interaction_bevy::object_states::OWNER).is_none());
        load(&mut app, &saved);
        assert!(!plays(&mut app));
        play_it(&mut app);
        play_it(&mut lab_with(saved));
    }
}

/// The way to the main menu ends it, loop and all.
#[test]
fn leaving_the_world_stops_the_drumble() {
    let (mut app, _) = playing();
    mw_interaction_bevy::forget_world(app.world_mut());
    frames(&mut app, 2);
    assert!(!plays(&mut app));
}
