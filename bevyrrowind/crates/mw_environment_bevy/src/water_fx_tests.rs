//! What a fall into water asks to be drawn, headless, with a made-up `sf.fx.water` record: how often, how large, where. Things and the
//! corpse fall through the real physics and buoyancy ([`crate::float::tests`]), people through the real mover. Nothing is drawn here.

use std::time::Duration;

use bevy_app::Last;
use bevy_time::{Fixed, TimePlugin, TimeUpdateStrategy};
use glam::{DVec3, Vec3};
use sf_controller_bevy::{LocomotionIntent, MoveIntent, SfControllerPlugin};
use sf_coords::WorldTransform;
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_records::{RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, TunablesPlugin};

use super::*;
use crate::float::tests as things;
use crate::shadow_tunables::set_layer;

const HZ: f64 = 60.0;
const RECORDS: &str = r#"[define(kind: "sf.fx.water", id: "default", value: (splash: [(from_j: 1.0, effect: "a_splash")], max_size: 100.0))]"#;

/// Everything asked for so far, and how many bodies went in.
#[derive(Resource, Default)]
struct Seen(Vec<PlayFx>, usize);

fn records(text: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
    Arc::new(db)
}

/// `app` with splashes, `fx.enabled` and `fx.water.enabled` on.
fn asking(app: &mut App) {
    app.add_plugins(WaterFxPlugin(Some(records(RECORDS)))).init_resource::<Seen>().add_systems(Last, |mut asked: MessageReader<FxRequest>, mut entered: MessageReader<EnteredWater>, mut seen: ResMut<Seen>| {
        seen.0.extend(asked.read().map(|r| if let FxRequest::Play(p) = r { p.clone() } else { panic!("a splash ends by itself") }));
        seen.1 += entered.read().count();
    });
    let _on = app.add_tunable(&FX_ENABLED);
    tune(app, &FX_ENABLED, true);
    tune(app, &FX_WATER, true);
}

fn tune<T: sf_tunables_bevy::sf_tunables::Type + Sync>(app: &mut App, def: &Def<T>, value: T) {
    set_layer(&mut app.world_mut().resource_mut::<Tunables>(), def, value, SetBy::User, "test");
}

fn asked(app: &mut App) -> Vec<PlayFx> {
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
}

fn y_of(p: &PlayFx) -> f64 {
    let FxPlace::World(at) = p.at else { panic!("a splash is at a place") };
    at.to_f64().y
}

/// The lake (surface at 0) with a 0.6 m crate (weightless: 400 kg/m3) whose bottom is `over` m above it, awake.
fn dropped(over: f32) -> App {
    let mut app = things::app(&things::exterior());
    app.add_plugins(TunablesPlugin);
    asking(&mut app);
    let (_, id) = things::item(&mut app, 1, "test_crate", &things::cooked_box(0.6), Vec3::Y * (over + 0.3));
    things::wake(&mut app, id);
    app
}

/// Dropped, it bobs until it lies: one splash, upward, at the surface.
#[test]
fn one_splash_per_entry() {
    let mut app = dropped(2.0);
    things::run(&mut app, 10.0);
    let seen = asked(&mut app);
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].effect.as_str() == "a_splash" && y_of(&seen[0]).abs() < 1e-3 && seen[0].dir == Vec3::Y, "{seen:?}");
}

#[test]
fn harder_is_bigger() {
    let size = |over: f32| {
        let mut app = dropped(over);
        things::run(&mut app, 3.0);
        asked(&mut app)[0].size
    };
    let (low, high) = (size(0.25), size(4.0));
    assert!((high / low - 2.0).abs() < 0.1, "16 times the drop, twice the size: {low} {high}");
    // 400 kg/m3 x 0.216 m3 x 9.81 x 4 m = 3390 J, over 1 J.
    assert!((high / 3390.0_f32.powf(0.25) - 1.0).abs() < 0.05, "{high}");
}

/// The bones go in over several ticks, each with its own message.
#[test]
fn a_ragdoll_splashes_once() {
    let (mut app, _) = things::corpse_app(2.5);
    app.add_plugins(TunablesPlugin);
    asking(&mut app);
    things::run(&mut app, 8.0);
    let (seen, bones) = (asked(&mut app), app.world().resource::<Seen>().1);
    assert!(bones > 5, "{bones} bones went in");
    assert_eq!(seen.len(), 1, "{seen:?}");
    // 75 kg from about 2.5 m: the whole body, not the bone that touched first (a hand would be under half that size).
    assert!((5.0..8.0).contains(&seen[0].size), "{}", seen[0].size);
}

/// Through the message: at rest under a wave, first seen in the water, and again too soon.
#[test]
fn only_a_fall_from_outside_splashes() {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ))).insert_resource(Time::<Fixed>::from_hz(HZ));
    let ws = things::exterior();
    app.insert_resource(ActiveWorldspace(Some(ws.clone()))).insert_resource(Water { world: things::lake(&ws), time: 0.0 });
    asking(&mut app);
    let mut physics = Physics::default();
    let body = physics.insert(&ws, &BodyDesc::item(WorldTransform::from_pos(WorldPos::ORIGIN), ShapeRef::Sphere(0.2), Layer::PROP, Some(4.0)));
    app.insert_resource(physics);
    let floater = |app: &mut App| app.world_mut().spawn(Floater { worldspace: things::exterior(), bodies: vec![FloatBody::new(body, Vec::new(), None)] }).id();
    let goes_in = |app: &mut App, entity: Entity, speed: f32, fall: f32| {
        app.world_mut().write_message(EnteredWater { entity, body, point: WorldPos::ORIGIN, speed, fall, mass: 4.0 });
        app.update();
        app.update();
        asked(app).len()
    };
    app.update();
    let e = floater(&mut app);
    app.update();
    app.update();
    assert_eq!(goes_in(&mut app, e, 5.0, 0.05), 0, "a wave over something at rest");
    assert_eq!(goes_in(&mut app, e, 5.0, 5.0), 1);
    assert_eq!(goes_in(&mut app, e, 5.0, 5.0), 0, "the same fall");
    things::run(&mut app, 1.1);
    assert_eq!(goes_in(&mut app, e, 5.0, 5.0), 1, "out of the water for a second");
    tune(&mut app, &AGAIN_AFTER_S, 0.0);
    app.update();
    assert_eq!(goes_in(&mut app, e, 5.0, 5.0), 1, "the tunable reaches it");
    let seen_wet = floater(&mut app);
    assert_eq!(goes_in(&mut app, seen_wet, 5.0, 5.0), 0, "first seen in the water");
    tune(&mut app, &FX_ENABLED, false);
    things::run(&mut app, 1.1);
    assert_eq!(goes_in(&mut app, e, 5.0, 5.0), 0, "effects are off");
}

/// The pool's level, m.
const LEVEL: f64 = 2.0;

/// The mover over `floors` (z from, z to, top) in a pool, the swim rule, splashes.
fn pool(floors: &[(f64, f64, f64)]) -> App {
    #[allow(clippy::cast_possible_truncation)]
    let (room, world) = crate::water::flooded_interior("a pool", LEVEL as f32);
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .add_plugins(SfControllerPlugin::<Physics>::default())
        .init_resource::<Physics>()
        .insert_resource(ActiveWorldspace(Some(room.clone())))
        .insert_resource(Water { world, time: 0.0 });
    crate::swim::add(&mut app, None);
    asking(&mut app);
    let mut physics = app.world_mut().resource_mut::<Physics>();
    for (from, to, top) in floors {
        let at = WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(0.0, top - 0.5, 0.5 * (from + to))));
        #[allow(clippy::cast_possible_truncation)]
        let half = Vec3::new(20.0, 0.5, (0.5 * (to - from)) as f32);
        physics.insert(&room, &BodyDesc::fixed(at, ShapeRef::Box(half), Layer::STATIC));
    }
    physics.worlds.set_active(Some(room.clone()));
    if let Some(world) = physics.world_mut(&room) {
        world.refresh_queries();
    }
    app
}

/// Somebody with their feet `over` m above the surface, at z 0, who walks along +Z.
fn person(app: &mut App, over: f64, speed: f32) -> Entity {
    let mover = Mover::new(WorldPos::from_f64(DVec3::new(0.0, LEVEL + over, 0.0)), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let intent = MoveIntent(LocomotionIntent { desired_velocity: Vec3::Z * speed, ..LocomotionIntent::IDLE });
    app.world_mut().spawn((mover, intent)).id()
}

fn mover(app: &mut App, e: Entity) -> Mut<'_, Mover> {
    app.world_mut().get_mut::<Mover>(e).unwrap()
}

/// 75 kg from 3 m, also when an action body leads the mover (a fighting NPC): one person, one splash.
#[test]
fn a_person_who_falls_in_splashes_once() {
    let mut app = pool(&[(-5.0, 5.0, LEVEL - 3.0)]);
    app.add_systems(FixedUpdate, (|mut both: Query<(&Mover, &mut ActionBody)>| both.iter_mut().for_each(|(m, mut b)| b.loco = m.loco.clone())).after(ControllerSystems::Step).before(ActionSystems::Move));
    for led in [false, true] {
        let e = person(&mut app, 3.0, 0.0);
        if led {
            let m = mover(&mut app, e).clone();
            app.world_mut().entity_mut(e).insert(ActionBody::new(m.loco, m.params, WorldPos::ORIGIN));
        }
        things::run(&mut app, 6.0);
        let seen = asked(&mut app);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!((y_of(&seen[0]) - LEVEL).abs() < 1e-3);
        assert!((seen[0].size / (75.0_f32 * 9.81 * 3.0).powf(0.25) - 1.0).abs() < 0.05, "{}", seen[0].size);
        assert!(matches!(mover(&mut app, e).loco.mode, MoverMode::Swim { .. }), "it went in and swims");
        app.world_mut().despawn(e);
    }
}

/// Down steps of 0.3 m from dry ground to where one swims, at a run.
#[test]
fn wading_in_is_silent() {
    let steps: Vec<_> = (0..12).map(|i| (f64::from(i) * 1.0 - 1.0, f64::from(i) * 1.0, LEVEL + 0.5 - 0.3 * f64::from(i))).collect();
    let mut app = pool(&steps);
    let e = person(&mut app, 0.5, 4.0);
    let mut deepest = 0.0_f64;
    for _ in 0..240 {
        app.update();
        deepest = deepest.max(LEVEL - mover(&mut app, e).loco.position.to_f64().y);
    }
    assert!(deepest > 1.0, "it got in: {deepest}");
    assert!(asked(&mut app).is_empty());
}

/// Put into the water, by a door or a script, falling before or not; and one who flies in.
#[test]
fn first_seen_wet_is_silent() {
    let mut app = pool(&[(-5.0, 5.0, LEVEL - 3.0)]);
    let (_there, falls, flies) = (person(&mut app, -1.0, 0.0), person(&mut app, 8.0, 0.0), person(&mut app, 0.1, 0.0));
    mover(&mut app, flies).loco.mode = MoverMode::Fly { hover: None };
    things::run(&mut app, 0.5);
    assert!(mover(&mut app, falls).loco.vertical_speed < -3.0, "it falls");
    for e in [falls, flies] {
        mover(&mut app, e).loco.position = WorldPos::from_f64(DVec3::new(0.0, LEVEL - 1.0, 0.0));
    }
    things::run(&mut app, 1.0);
    mover(&mut app, flies).loco.mode = MoverMode::Ground;
    things::run(&mut app, 2.0);
    assert!(asked(&mut app).is_empty());
}

/// A swell of half a metre under a swimmer, over the feet of somebody on the shore.
#[test]
fn a_swimmer_bobbing_is_silent() {
    let mut app = pool(&[(-5.0, 1.0, LEVEL + 0.2), (20.0, 30.0, LEVEL - 3.0)]);
    app.add_systems(FixedUpdate, (|mut water: ResMut<Water>, time: Res<Time>| {
        let level = LEVEL + 0.5 * (std::f64::consts::TAU * time.elapsed_secs_f64() / 4.0).sin();
        #[allow(clippy::cast_possible_truncation)]
        let world = crate::water::flooded_interior("a pool", level as f32).1;
        water.world = world;
    }).before(ControllerSystems::Drive).before(ActionSystems::Move));
    let shore = person(&mut app, 0.2, 0.0);
    let swims = person(&mut app, -1.35, 0.0);
    mover(&mut app, swims).loco.position = WorldPos::from_f64(DVec3::new(0.0, LEVEL - 1.35, 25.0));
    let (mut washed, mut swam) = (0, 0);
    for _ in 0..600 {
        app.update();
        washed += usize::from(mover(&mut app, shore).loco.water_drag > 0.0);
        swam += usize::from(matches!(mover(&mut app, swims).loco.mode, MoverMode::Swim { .. }));
    }
    assert!(washed > 50 && swam > 550, "{washed} {swam}");
    assert!(asked(&mut app).is_empty());
}
