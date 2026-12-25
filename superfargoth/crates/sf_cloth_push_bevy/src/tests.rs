//! Each kind of thing against a flag near the camera, without a renderer: it pushes, and only while it should.

use std::time::Duration;

use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy::time::TimeUpdateStrategy;
use sf_action::{CharacterId, RuleKey, TagId, Tick};
use sf_cloth_bevy::{Cloth, ClothLibrary, ClothPlugin};
use sf_combat::projectile::{Impacts, Launch, ProjectileSpec, WorldHit};
use sf_controller::MoverParams;
use sf_physics::{BodyDesc, BodyKind, CharacterShape, Layer, ShapeRef};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_wind_bevy::{WindField, WindPlugin};
use sf_world::WorldspaceId;

use super::*;

const PENNON: &str = r#"[define(kind: "sf.cloth.kind", id: "pennon", value: (size_m: (1.5, 1.0), held: (edges: [Left]), weight_kg_m2: 0.12,
    air_grip: 0.2, flutter_deg: 30, light_through: 0.3, touch: true, wind_height_m: 5))]"#;
/// The flag's middle hangs this far before the camera, in a wind along its sheet.
const AWAY_M: f32 = 4.0;

fn tune(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
    app.update();
}

/// The plugin, a flag that swings, and frames of `frame_ms`.
fn flag(frame_ms: u64) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(frame_ms)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .init_asset::<ShaderBuffer>()
        .add_plugins((WindPlugin::default(), ClothPlugin, ClothPushPlugin));
    let mut db = RecordDb::new();
    sf_cloth::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    assert!(apply_record_file(&mut db, source, PENNON, RecordFormat::Ron).unwrap().errors.is_empty());
    assert!(app.world_mut().resource_mut::<ClothLibrary>().0.refill(&db).is_empty());
    app.world_mut().resource_mut::<WindField>().state.wind.velocity = Vec2::new(12.0, 0.0);
    app.world_mut().spawn((Camera3d::default(), Transform::default()));
    let flag = app.world_mut().spawn((Cloth::new(RecordId::new("pennon")), Transform::from_xyz(-0.75, 0.5, -AWAY_M))).id();
    tune(&mut app, "cloth.enabled", "true");
    for _ in 0..960 / frame_ms {
        app.update();
    }
    (app, flag)
}

fn points(app: &App, flag: Entity) -> Vec<Vec3> {
    app.world().resource::<NearCloths>().of(flag).expect("it swings").0.positions().to_vec()
}

/// The farthest a point gets from where it is without what `with` puts there, in half a second.
fn moved(frame_ms: u64, with: impl FnOnce(&mut App)) -> f32 {
    moved_at(frame_ms, None, with)
}

/// So, with a tunable set.
fn moved_at(frame_ms: u64, tuned: Option<(&str, &str)>, with: impl FnOnce(&mut App)) -> f32 {
    let ((mut app, one), (mut calm, still)) = (flag(frame_ms), flag(frame_ms));
    if let Some((name, value)) = tuned {
        tune(&mut app, name, value);
        tune(&mut calm, name, value);
    }
    with(&mut app);
    let mut farthest = 0.0_f32;
    for _ in 0..500 / frame_ms {
        app.update();
        calm.update();
        farthest = points(&app, one).iter().zip(&points(&calm, still)).map(|(a, b)| a.distance(*b)).fold(farthest, f32::max);
    }
    farthest
}

fn at(x: f32, y: f32, z: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::new(x, y, z))
}

/// Flights as the combat layer steps them, with a wall this far behind the flag.
#[derive(Resource)]
struct Wall(f32);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn fly(time: Res<Time>, wall: Res<Wall>, mut flying: ResMut<Projectiles>, mut ended: MessageWriter<ProjectileEnded>) {
    let mut out = Vec::new();
    let wall = -AWAY_M - wall.0;
    let hit = |from: WorldPos, dir: Vec3, len: f32, _: f32| {
        let distance = (wall - WorldPos::ORIGIN.delta_f32(from).z) / dir.z;
        (0.0..=len).contains(&distance).then_some(WorldHit { distance, normal: Vec3::Z, surface: 0, on_mover: false, body: None })
    };
    flying.0.step(time.delta_secs(), &[], hit, &mut out);
    ended.write_batch(out.into_iter().map(|ended| ProjectileEnded { ended, hit: None, reached: Vec::new() }));
}

/// Shoots an arrow at 60 m/s from `before` metres before the flag through it, into a wall `behind` it.
fn shoot(app: &mut App, before: f32, behind: f32) {
    app.insert_resource(Wall(behind)).init_resource::<Projectiles>().add_systems(FixedUpdate, fly.in_set(CombatSystems::Delivery));
    let spec = ProjectileSpec { radius: 0.02, speed: (60.0, 60.0), gravity_scale: 0.0, drag: 0.0, life_s: 1.0, owner_grace_s: 0.0, impact: Impacts::default() };
    let launch = Launch { token: 7, owner: CharacterId(1), spec, from: at(0.0, 0.0, before - AWAY_M), vel: Vec3::NEG_Z * 60.0, burst_m: 0.0 };
    let id = app.world_mut().resource_mut::<Projectiles>().0.launch(launch.clone(), 8, &mut Vec::new());
    app.world_mut().write_message(ProjectileSpawned { id, launch });
}

#[test]
fn an_arrow_pushes_at_any_frame_rate_and_in_its_last_piece_of_way() {
    for frame_ms in [4, 16, 40] {
        let through = moved(frame_ms, |app| shoot(app, 2.2, 10.0));
        // Its second tick would end a metre on; it strikes half a metre behind the flag.
        let last = moved(frame_ms, |app| shoot(app, 1.4, 0.5));
        // Never in the air after a tick.
        let only = moved(frame_ms, |app| shoot(app, 0.4, 0.3));
        let short = moved(frame_ms, |app| shoot(app, 2.2, -0.6));
        println!("frames of {frame_ms} ms: an arrow moves the flag {through:.3} m, its last piece {last:.3}, one tick's flight {only:.3}, one that stops before it {short:.4}");
        assert!(through > 0.02 && last > 0.02 && only > 0.01 && short < 1e-4, "{frame_ms}");
    }
    let passes = moved_at(16, Some(("cloth.push.flying", "0")), |app| shoot(app, 2.2, 10.0));
    assert!(passes < 1e-4, "{passes}");
}

/// A sweep across the flag from left to right, over six ticks.
#[derive(Resource)]
struct Sweep(u8);

fn strike(mut sweep: ResMut<Sweep>, mut out: MessageWriter<BladeSwept>) {
    let n = sweep.0;
    if n >= 6 {
        return;
    }
    sweep.0 += 1;
    // Stands before the flag, a little to the left, and reaches through it.
    let ray = |k: u8| {
        let turn = Quat::from_rotation_y(0.7 - 0.14 * f32::from(6 * n + k) / 6.0);
        (at(0.0, 0.1, 1.0 - AWAY_M), turn * (Vec3::NEG_Z * 1.6))
    };
    out.write(BladeSwept {
        attacker: Entity::PLACEHOLDER,
        swing: Tick(1),
        mov: RuleKey::default(),
        hit: 0,
        kind: TagId::default(),
        mv: 1.0,
        strength: 1.0,
        rays: (0..=6).map(ray).collect(),
        radius: 0.03,
    });
}

#[test]
fn a_blow_pushes() {
    let swing = |app: &mut App| _ = app.insert_resource(Sweep(0)).add_systems(FixedUpdate, strike.in_set(SwingPathSystems).in_set(CombatSystems::Apply));
    let blow = moved(16, swing);
    let passes = moved_at(16, Some(("cloth.push.blades", "0")), swing);
    println!("a blow moves the flag {blow:.3} m");
    assert!(blow > 0.05 && passes < 1e-4, "{passes}");
}

fn physics(kind: BodyKind, from: WorldPos, speed: Vec3) -> impl FnOnce(&mut App) {
    move |app| {
        let ws = WorldspaceId::new("made_up");
        let mut physics = Physics::default();
        let params = physics.params.clone();
        let world = physics.worlds.get_or_create(&ws, WorldPos::ORIGIN, &params);
        let id = world.insert(&BodyDesc::new(kind, sf_coords::WorldTransform::from_pos(from), ShapeRef::Sphere(0.15), Layer::PROP));
        world.set_velocity(id, speed, Vec3::ZERO);
        physics.worlds.set_active(Some(ws));
        app.insert_resource(physics).add_systems(FixedUpdate, (|mut p: ResMut<Physics>| p.worlds.step()).in_set(PhysicsSystems::Step));
    }
}

#[test]
fn a_thrown_ball_pushes_and_a_resting_one_does_not() {
    let awake = BodyKind::Dynamic { asleep: false };
    let thrown = moved(16, physics(awake, at(0.0, 0.0, 1.5 - AWAY_M), Vec3::new(0.0, 1.0, -9.0)));
    let far = moved(16, physics(awake, at(20.0, 0.0, 1.5 - AWAY_M), Vec3::new(0.0, 1.0, -9.0)));
    println!("a thrown ball moves the flag {thrown:.3} m");
    assert!(thrown > 0.1 && far < 1e-4, "{far}");
}

/// Walks through the flag.
fn walker(app: &mut App, body: impl Bundle) -> Entity {
    app.add_systems(Update, |mut walkers: Query<&mut Transform, With<Walks>>| walkers.iter_mut().for_each(|mut t| t.translation.z -= 0.05));
    app.world_mut().spawn((Walks, body, Transform::from_xyz(0.0, -1.0, 1.0 - AWAY_M))).id()
}

#[derive(Component)]
struct Walks;

fn capsule() -> CharacterCapsule {
    CharacterCapsule { feet: WorldPos::ORIGIN, lead: Vec3::ZERO, shape: CharacterShape { radius: 0.3, height: 1.8 }, intent: Vec3::ZERO }
}

fn mover() -> Mover {
    Mover::new(WorldPos::ORIGIN, 0.0, MoverParams { radius: 0.3, height: 1.8, ..MoverParams::default() }, WorldPos::ORIGIN)
}

#[test]
fn people_push_while_they_have_a_capsule() {
    let by_capsule = moved(16, |app| _ = walker(app, capsule()));
    let by_mover = moved(16, |app| _ = walker(app, mover()));
    let dormant = moved(16, |app| _ = walker(app, (mover(), Dormant)));
    println!("a body moves the flag {by_capsule:.3} m, a walker {by_mover:.3}");
    assert!(by_capsule > 0.1 && by_mover > 0.1 && dormant < 1e-4, "{dormant}");

    let (mut app, _) = flag(16);
    let has = |app: &App, body| app.world().get::<ClothPusher>(body).copied();
    let body = walker(&mut app, capsule());
    let own = ClothPusher::ball(0.7);
    let hosts = walker(&mut app, (capsule(), own));
    app.update();
    let pusher = has(&app, body).expect("it pushes");
    assert!((pusher.ends[0].y - 0.3).abs() < 1e-6 && (pusher.ends[1].y - 1.5).abs() < 1e-6 && (pusher.radius - 0.3).abs() < 1e-6);
    // Crouched, then a ghost.
    app.world_mut().get_mut::<CharacterCapsule>(body).unwrap().shape.height = 1.0;
    app.update();
    assert!((has(&app, body).unwrap().ends[1].y - 0.7).abs() < 1e-6);
    app.world_mut().entity_mut(body).remove::<CharacterCapsule>();
    app.update();
    assert!(has(&app, body).is_none() && has(&app, hosts) == Some(own), "the host's own stays");
    app.world_mut().entity_mut(body).insert(capsule());
    tune(&mut app, "cloth.push.bodies", "0");
    assert!(has(&app, body).is_none());
}

/// With no cloth near nobody is asked where he is, and nothing is kept.
#[test]
fn nothing_runs_with_no_cloth_near() {
    let (mut app, flag) = flag(16);
    app.world_mut().despawn(flag);
    app.update();
    app.update();
    let body = walker(&mut app, capsule());
    shoot(&mut app, 2.2, 10.0);
    for _ in 0..3 {
        app.update();
        assert!(app.world().resource::<Ways>().0.is_empty() && app.world().get::<ClothPusher>(body).is_none());
    }
}
