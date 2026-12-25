//! One person at the stations of the made-up barge, headless: from an `ActivateCommand` and a stick to its controls.

#![allow(clippy::float_cmp)] // the ends of a range, and what must not have moved

use sf_action::{ActionState, BASE_RULES, CharacterId, CharacterParams, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotTable, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, SfActionPlugin};
use sf_controller::{Locomotion, MoverParams};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::{TagId, UserKey};
use sf_interaction_bevy::{ActivateCommand, HeldUses, InteractionDefs, InteractionFrames, InteractionPlugin, InteractionUser, rebuild_interaction_data};
use sf_physics_bevy::PhysicsSystems;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_ship::{Control, Part, Station, StickPush, Trim, Work};
use sf_tunables_bevy::TunablesPlugin;
use glam::{Quat, Vec2, Vec3};

use super::tests::{afloat, barge, pose, run, ws};
use super::*;
use crate::crew::{CrewPlugin, Stations};

const RECORDS: &str = r#"[
    define(kind: "sf.interact.verb", id: "grab", value: (label: "Grab")),
    define(kind: "sf.interact.verb", id: "drop", value: (label: "Drop")),
    define(kind: "sf.interact.def", id: "test/post", value: (verbs: {
        "grab": (requires: (none: ["held"])), "drop": (requires: (all: ["held"])),
    })),
    define(kind: "sf.interact.outcome", id: "grab", value: (verb: "grab", adds: { "held": UntilRemoved }, held: (until: [Jump, Hit]))),
    define(kind: "sf.interact.outcome", id: "drop", value: (verb: "drop", removes: ["held"])),
]"#;

/// The player's stick, for every tick until changed.
#[derive(Resource, Default)]
struct Stick(Vec2);

fn keys(stick: Res<Stick>, mut bodies: Query<&mut ActionCharacter>) {
    for mut c in &mut bodies {
        c.command.stick = stick.0;
        // They look over the bow, -z: ahead is -z, right is +x.
        c.command.view = ViewDir { yaw: std::f32::consts::PI, pitch: 0.0 };
    }
}

/// The barge with a wheel aft and a rope that both sets and turns the sail, and someone who stands behind the wheel.
fn crewed() -> (App, Entity, Entity) {
    let station = |name: &str, z: f32, works: Vec<Work>| Station { name: name.into(), place: Part { size: Vec3::new(1.0, 1.0, 0.2), at: Vec3::new(0.0, 0.3, z) }, interact: "test/post".into(), works };
    let work = |what, by, per_s| Work { what, by, per_s };
    let def = ShipDef {
        stations: vec![
            station("wheel", 3.0, vec![work(Control::Wheel, StickPush::Right, 1.0)]),
            station("rope", -3.0, vec![work(Control::Set(0), StickPush::Ahead, 0.5), work(Control::Yard(0), StickPush::Right, 0.5)]),
        ],
        ..barge()
    };
    let (mut app, ship) = afloat(&def, -1.25, Quat::IDENTITY);
    let mut rules = RuleSetBuilder::new();
    rules.add_ron(&Origin::Framework, &BASE_RULES);
    let slots = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    app.add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, SfActionPlugin::<Physics>::default(), CrewPlugin))
        .insert_resource(ActionRules { rules: rules.build().expect("base rules"), slots: Box::new(slots) })
        .init_resource::<Stick>()
        .configure_sets(FixedUpdate, PhysicsSystems::Step.before(ActionSystems::Sample))
        .add_systems(FixedUpdate, keys.in_set(ActionSystems::Sample));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod", &[]);
    assert!(apply_record_file(&mut db, source, RECORDS, RecordFormat::Ron).expect("parses").errors.is_empty());
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    app.world_mut().entity_mut(ship).insert(Stations::of(&def, "barge"));
    let feet = pose(&app, ship).pos.offset(Vec3::new(0.0, 0.35, 4.0));
    let user = InteractionUser { user: UserKey::Player(sf_ids::PlayerKey(1)), actor: PLAYER, priority: 200, tags: std::iter::empty().collect() };
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(feet, std::f32::consts::PI), MoverParams::default(), WorldPos::ORIGIN);
    let person = app.world_mut().spawn((user, character, body)).id();
    run(&mut app, 1);
    (app, ship, person)
}

fn activate(app: &mut App, ship: Entity, station: usize, verb: &str) {
    let target = app.world().get::<Stations>(ship).expect("stations").placements[station];
    let user = UserKey::Player(sf_ids::PlayerKey(1));
    app.world_mut().write_message(ActivateCommand { user, actor: PLAYER, target, verb: Some(TagId::of(verb)), slot: None, priority: 200, tags: std::iter::empty().collect() });
    (0..3).for_each(|_| app.update());
}

fn push(app: &mut App, stick: Vec2, seconds: u32) {
    app.world_mut().resource_mut::<Stick>().0 = stick;
    run(app, seconds);
    app.world_mut().resource_mut::<Stick>().0 = Vec2::ZERO;
    app.update();
}

fn controls(app: &App, ship: Entity) -> Controls {
    app.world().get::<Helm>(ship).expect("its helm").controls.clone()
}

/// Where someone stands, as the ship sees it.
fn aboard(app: &App, ship: Entity, person: Entity) -> Vec3 {
    let at = pose(app, ship);
    at.rotation.inverse() * at.pos.delta_f32(app.world().get::<ActionBody>(person).expect("a body").loco.position)
}

fn holds(app: &App) -> bool {
    app.world().resource::<HeldUses>().of(PLAYER).is_some()
}

#[test]
fn the_stick_works_a_station_only_while_one_holds_it_and_what_was_set_stays() {
    let (mut app, ship, person) = crewed();
    let stood = aboard(&app, ship, person);
    activate(&mut app, ship, 0, "grab");
    assert!(holds(&app));
    push(&mut app, Vec2::new(0.5, 0.0), 1);
    let wheel = controls(&app, ship).wheel;
    assert!((wheel - 0.5).abs() < 0.03, "half a push to the right for a second: {wheel}");
    push(&mut app, Vec2::NEG_Y, 1);
    assert_eq!(controls(&app, ship), Controls { wheel, ..Controls::moored(&barge()) }, "a wheel is not pushed ahead, and nothing else moved");
    let slid = aboard(&app, ship, person).distance(stood);
    assert!(slid < 0.05, "they stand while they work: {slid} m");

    activate(&mut app, ship, 0, "drop");
    assert!(!holds(&app));
    push(&mut app, Vec2::X, 1);
    assert!(aboard(&app, ship, person).x > 0.5, "the feet are theirs again: {}", aboard(&app, ship, person));
    assert_eq!(controls(&app, ship).wheel, wheel, "the wheel stays where it was left");
}

#[test]
fn one_station_can_set_and_turn_a_sail_and_a_ship_adrift_with_it() {
    let (mut app, ship, person) = crewed();
    // They walk round to the rope.
    let to = pose(&app, ship).pos.offset(Vec3::new(0.0, 0.35, -2.0));
    app.world_mut().get_mut::<ActionBody>(person).expect("a body").teleport(to, std::f32::consts::PI);
    activate(&mut app, ship, 1, "grab");
    push(&mut app, Vec2::new(0.0, -1.0), 3);
    push(&mut app, Vec2::new(-1.0, 0.0), 1);
    let [Trim { set, yard }] = controls(&app, ship).sails[..] else { panic!("one sail") };
    assert!(set == 1.0 && (yard + 0.5).abs() < 0.03, "{set} {yard}");
}

#[test]
fn its_stations_go_where_the_hull_goes_come_back_after_the_world_was_left_and_end_with_the_ship() {
    let (mut app, ship, _) = crewed();
    let wheel = app.world().get::<Stations>(ship).expect("stations").placements[0];
    let place = |app: &App| app.world().resource::<InteractionFrames>().current(wheel).expect("indexed").translation;
    let body = app.world().get::<PhysicsBody>(ship).expect("its body").id;
    app.world_mut().resource_mut::<Physics>().world_mut(&ws()).expect("the world").set_velocity(body, Vec3::NEG_Z * 10.0, Vec3::Y * 0.3);
    run(&mut app, 2);
    let at = pose(&app, ship);
    let wanted = WorldPos::ORIGIN.delta_f32(at.pos) + at.rotation * Vec3::new(0.0, 0.3, 3.0);
    assert!(wanted.z < -2.0 && place(&app).distance(wanted) < 0.2, "{} is not {wanted}", place(&app));
    sf_interaction_bevy::forget_world(app.world_mut());
    (0..3).for_each(|_| app.update());
    assert!(place(&app).distance(wanted) < 1.0);
    app.world_mut().despawn(ship);
    (0..3).for_each(|_| app.update());
    assert!(app.world().resource::<InteractionDefs>().get(wheel).is_none());
}

#[test]
fn whoever_is_carried_off_lets_go() {
    let (mut app, ship, person) = crewed();
    activate(&mut app, ship, 0, "grab");
    let to = pose(&app, ship).pos.offset(Vec3::new(0.0, 0.35, -2.0));
    app.world_mut().get_mut::<ActionBody>(person).expect("a body").teleport(to, 0.0);
    (0..3).for_each(|_| app.update());
    assert!(!holds(&app));
    push(&mut app, Vec2::X, 1);
    assert_eq!(controls(&app, ship).wheel, 0.0);
}

/// `ship.wheel_only`: ahead at the wheel is go, back is stop; left alone the ship stops by itself.
#[test]
fn with_the_wheel_only_one_goes_steers_and_stops_from_one_place() {
    use sf_tunables_bevy::{SetBy, SetTunable};
    let (mut app, ship, _) = crewed();
    app.world_mut().write_message(SetTunable::new("ship.wheel_only", "true".into(), SetBy::Console));
    app.update();
    // The wind blows from the side.
    app.world_mut().resource_mut::<ShipWind>().0 = Vec3::X * 8.0;
    activate(&mut app, ship, 0, "grab");
    push(&mut app, Vec2::new(0.5, -1.0), 5);
    let set = controls(&app, ship);
    assert!(set.sails[0].set > 0.99 && set.anchor == 0.0 && set.wheel > 0.3, "{set:?}");
    assert!(set.sails[0].yard.abs() > 0.2, "the yard is turned to the wind: {set:?}");
    run(&mut app, 2);
    let on = controls(&app, ship);
    assert!(on.wheel == 0.0 && on.sails[0].set > 0.99, "let go of the keys it sails on straight: {on:?}");
    activate(&mut app, ship, 0, "drop");
    run(&mut app, 8);
    let left = controls(&app, ship);
    assert!(left.sails[0].set == 0.0, "nobody at the wheel: {left:?}");
}
