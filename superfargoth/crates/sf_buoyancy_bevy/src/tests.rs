//! BY-4/BY-5: the floaters system in a headless app (`docs/specs/buoyancy.md` "Build rows"): a test
//! water everywhere at y 0 (calm or bobbing) or a real `sf_water` river ribbon (FL-5a), a fixed box bed
//! at y -3, 60 Hz fixed steps.

use std::f64::consts::TAU;
use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::{DVec2, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, PhysicsWorld, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsFocus, PhysicsPlugin};
use sf_records::RecordId;
use sf_water::buoyancy::{stability_radius, submerged_fraction};
use sf_water::{RiverPoint, WaterBody, WaterKind, WaterQuery, WaterSample, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::{BuoyancyPlugin, BuoyancySettings, BuoyancyStats, BuoyancySystems, EnteredWater, FloatBody, FloatWater, Floater};

const HZ: f64 = 60.0;
const DT: f32 = 1.0 / 60.0;
const BED_TOP: f64 = -3.0;
/// A 1 m crate: 8 pontoons.
const CRATE: ShapeRef = ShapeRef::Box(Vec3::splat(0.5));

/// Water everywhere: `level`, bobbing `bob` m at `period` s (vertical velocity only).
#[derive(Resource)]
struct TestWater {
    bob: f64,
    period: f64,
    t: f64,
}

impl TestWater {
    fn calm() -> Self {
        Self { bob: 0.0, period: 1.0, t: 0.0 }
    }

    fn level(&self) -> f64 {
        self.bob * (TAU * self.t / self.period).sin()
    }
}

impl WaterQuery for TestWater {
    fn sample(&self, _: &WorldspaceId, _: WorldPos) -> Option<WaterSample> {
        let w = TAU / self.period;
        #[allow(clippy::cast_possible_truncation)]
        let vy = (self.bob * w * (w * self.t).cos()) as f32;
        Some(WaterSample {
            body: RecordId::new("test_lake"),
            kind: WaterKind::Lake,
            height: self.level(),
            normal: Vec3::Y,
            velocity: Vec3::Y * vy,
            depth: f32::INFINITY,
        })
    }
}

impl FloatWater for TestWater {
    fn query(&self) -> &dyn WaterQuery {
        self
    }
}

/// The host's water step, before the forces.
fn advance(mut water: ResMut<TestWater>) {
    water.t += 1.0 / HZ;
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

/// A real water query (BY-5): one straight river ribbon along +X at y 0, 40 m wide, `flow` m/s downstream.
#[derive(Resource)]
struct RiverWater(WaterWorld);

impl RiverWater {
    fn new(flow: f32) -> Self {
        let point = |x: f64| RiverPoint { center: DVec2::new(x, 0.0), width: 40.0, height: 0.0, flow_speed: flow, river_ness: 1.0 };
        let river = WaterBody {
            id: RecordId::new("test_river"),
            worldspace: ws(),
            kind: WaterKind::River,
            shape: WaterShape::Ribbon { spline: vec![point(-50.0), point(250.0)] },
            level: 0.0,
            priority: 0,
            optics: None,
            waves: WaveTerms::for_kind(WaterKind::River),
            flow: None,
        };
        let mut world = WaterWorld::new();
        world.insert(ws(), WorldspaceWater::new(vec![river]));
        Self(world)
    }
}

impl FloatWater for RiverWater {
    fn query(&self) -> &dyn WaterQuery {
        &self.0
    }
}

fn app(water: TestWater) -> App {
    let mut app = app_on(water);
    app.add_systems(FixedUpdate, advance.before(BuoyancySystems::Apply));
    app
}

fn app_on<W: FloatWater>(water: W) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default(), BuoyancyPlugin::<W>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(ActiveWorldspace(Some(ws())))
        .insert_resource(PhysicsFocus(Some(WorldPos::ORIGIN)))
        .insert_resource(water);
    let bed = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::new(0.0, -3.5, 0.0)));
    app.world_mut().resource_mut::<Physics>().insert(&ws(), &BodyDesc::fixed(bed, ShapeRef::Box(Vec3::new(100.0, 0.5, 100.0)), Layer::STATIC));
    // The first frame binds the tunables (tests change settings after it).
    app.update();
    app
}

fn settings(app: &mut App) -> Mut<'_, BuoyancySettings> {
    app.world_mut().resource_mut::<BuoyancySettings>()
}

fn world(app: &App) -> &PhysicsWorld {
    app.world().resource::<Physics>().world(&ws()).unwrap()
}

/// Inserts a body and a floater for it at `density`.
fn floater(app: &mut App, kind: BodyKind, shape: ShapeRef, at: Vec3, density: f32) -> (Entity, BodyId) {
    let params = app.world().resource::<BuoyancySettings>().pontoon_params();
    let desc = BodyDesc::new(kind, WorldTransform::from_pos(WorldPos::ORIGIN.offset(at)), shape, Layer::PROP);
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let id = physics.insert(&ws(), &desc);
    let body = FloatBody::from_world(physics.world(&ws()).unwrap(), id, &params, Some(density)).expect("a box floats");
    let e = app.world_mut().spawn(Floater { worldspace: ws(), bodies: vec![body] }).id();
    (e, id)
}

fn y(app: &App, id: BodyId) -> f64 {
    world(app).pose(id).unwrap().pos.to_f64().y
}

fn body_state(app: &App, e: Entity) -> FloatBody {
    app.world().get::<Floater>(e).unwrap().bodies[0].clone()
}

/// The submerged share of the body's pontoon volume on still water at y 0.
fn submerged(app: &App, e: Entity, density: f32) -> f32 {
    let b = body_state(app, e);
    let pose = world(app).pose(b.id).unwrap();
    let r_stab = stability_radius(9.81, 1000.0, density, DT);
    let (wet, total) = b.pontoons.iter().fold((0.0, 0.0), |(wet, total), p| {
        #[allow(clippy::cast_possible_truncation)]
        let h = -pose.pos.offset(pose.rotation * p.center).to_f64().y as f32;
        (wet + p.volume * submerged_fraction(h, p.radius.max(r_stab)), total + p.volume)
    });
    wet / total
}

fn run(app: &mut App, seconds: f64, mut each: impl FnMut(&App)) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for _ in 0..(seconds * HZ).round() as usize {
        app.update();
        each(app);
    }
}

#[test]
fn light_crate_settles_at_its_draft_and_sleeps() {
    let mut app = app(TestWater::calm());
    let (e, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 0.5, 0.0), 400.0);
    assert_eq!(body_state(&app, e).pontoons.len(), 8);
    run(&mut app, 10.0, |_| {});
    let share = submerged(&app, e, 400.0);
    println!("submerged share after 10 s: {share:.4}");
    assert!((share - 0.4).abs() <= 0.4 * 0.02, "draft = rho_b / rho_w: {share}");
    let mut max_vy: f32 = 0.0;
    run(&mut app, 2.0, |app| max_vy = max_vy.max(world(app).velocity(id).unwrap().0.y.abs()));
    assert!(max_vy < 0.01, "no jitter: |vy| {max_vy}");
    let mut slept = false;
    run(&mut app, 4.0, |app| slept |= world(app).is_sleeping(id) == Some(true));
    assert!(slept, "calm water: it sleeps");
    assert!(body_state(&app, e).floated());
}

#[test]
fn heavy_box_rests_on_the_bed() {
    let mut app = app(TestWater::calm());
    let (_, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, ShapeRef::Box(Vec3::splat(0.15)), Vec3::new(0.0, 0.5, 0.0), 2000.0);
    run(&mut app, 10.0, |app| assert!(y(app, id).is_finite()));
    let rest = y(&app, id);
    assert!((rest - (BED_TOP + 0.15)).abs() < 0.05, "on the bed: {rest}");
}

/// BY-7b: a body just denser than water sinks slower than rapier's sleep threshold; the sleep rule
/// keeps it awake until it reaches the bed, where it sleeps.
#[test]
fn slow_sinker_reaches_the_bed_and_sleeps() {
    let mut app = app(TestWater::calm());
    let (_, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, ShapeRef::Box(Vec3::splat(0.1)), Vec3::new(0.0, -0.5, 0.0), 1050.0);
    let mut fastest = 0.0_f32;
    run(&mut app, 150.0, |app| {
        assert!(y(app, id).is_finite());
        fastest = fastest.max(-world(app).velocity(id).unwrap().0.y);
    });
    let rest = y(&app, id);
    println!("slow sinker: rest y {rest:.3}, fastest sink {fastest:.3} m/s");
    assert!((rest - (BED_TOP + 0.1)).abs() < 0.05, "on the bed: {rest}");
    assert_eq!(world(&app).is_sleeping(id), Some(true), "asleep on the bed");
}

#[test]
fn switch_off_sinks() {
    let mut app = app(TestWater::calm());
    settings(&mut app).enabled = false;
    let (_, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 0.5, 0.0), 400.0);
    run(&mut app, 5.0, |_| {});
    assert!(y(&app, id) < BED_TOP + 0.6, "no forces: on the bed, {}", y(&app, id));
    assert_eq!(*app.world().resource::<BuoyancyStats>(), BuoyancyStats::default());
}

#[test]
fn floated_crate_never_sleeps_on_a_swell() {
    let mut app = app(TestWater { bob: 0.1, period: 6.0, t: 0.0 });
    let (e, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 0.2, 0.0), 400.0);
    let mut slept = 0;
    run(&mut app, 20.0, |app| slept += usize::from(world(app).is_sleeping(id) == Some(true)));
    assert_eq!(slept, 0, "asleep on {slept} ticks while the water moves");
    assert!(body_state(&app, e).floated());
    // It rides the swell: within its draft band of the moving surface.
    let level = app.world().resource::<TestWater>().level();
    assert!((y(&app, id) - level).abs() < 0.5, "y {} level {level}", y(&app, id));
}

#[test]
fn never_floated_sunk_item_stays_asleep() {
    let mut app = app(TestWater::calm());
    let (e, id) = floater(&mut app, BodyKind::Dynamic { asleep: true }, CRATE, Vec3::new(0.0, -1.5, 0.0), 400.0);
    let start = world(&app).pose(id).unwrap().pos;
    run(&mut app, 5.0, |app| assert_eq!(world(app).is_sleeping(id), Some(true)));
    assert!(world(&app).pose(id).unwrap().pos.delta(start).length() < 1e-6, "in place");
    assert!(!body_state(&app, e).floated());
}

#[test]
fn budget_freezes_the_farthest_in_water_only() {
    let mut app = app(TestWater::calm());
    settings(&mut app).pontoons_max = 8;
    let (near, near_id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 0.2, 0.0), 400.0);
    let (far, far_id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(20.0, 0.2, 0.0), 400.0);
    // Falls through the air for ~2.4 s, farther than the far crate.
    let (air, air_id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(-40.0, 30.0, 0.0), 400.0);
    let airborne = |app: &App| {
        if y(app, air_id) > 1.0 {
            assert!(!body_state(app, air).frozen(), "an airborne body is never frozen");
            assert_eq!(world(app).is_sleeping(air_id), Some(false));
        }
    };
    run(&mut app, 1.0, airborne);
    assert!(!body_state(&app, near).frozen() && body_state(&app, near).floated());
    assert!(body_state(&app, far).frozen(), "past the budget");
    assert_eq!(world(&app).is_sleeping(far_id), Some(true));
    let stats = *app.world().resource::<BuoyancyStats>();
    assert_eq!((stats.in_water, stats.active, stats.frozen, stats.samples), (2, 1, 1, 8), "{stats:?}");

    app.world_mut().despawn(near);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws()).unwrap().remove(near_id);
    run(&mut app, 0.5, airborne);
    assert!(!body_state(&app, far).frozen(), "the near one left: it wakes");
    assert!(body_state(&app, far).floated());
    assert_eq!(world(&app).is_sleeping(far_id), Some(false));
}

/// BY-5: the river (1 m/s along +X) carries a floating crate downstream through drag alone (heave damping
/// is vertical); it keeps its line across the flow.
#[test]
fn river_carries_a_floating_crate_downstream() {
    const FLOW: f32 = 1.0;
    let mut app = app_on(RiverWater::new(FLOW));
    // At its draft (400 kg/m3, 1 m: centre 0.1 m above the surface), at rest.
    let (e, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 0.1, 0.0), 400.0);
    let start = world(&app).pose(id).unwrap().pos;
    let mut max_cross: f64 = 0.0;
    run(&mut app, 10.0, |app| {
        let d = start.delta(world(app).pose(id).unwrap().pos);
        assert!(d.is_finite(), "no NaN");
        max_cross = max_cross.max(d.z.abs());
    });
    let v = world(&app).velocity(id).unwrap().0;
    let d = start.delta(world(&app).pose(id).unwrap().pos);
    println!("after 10 s: vx {:.4} m/s (flow {FLOW}), drift {:.3} m, max cross-flow {max_cross:.4} m, y {:.3}", v.x, d.x, d.y);
    assert!((v.x - FLOW).abs() <= 0.1 * FLOW, "at the river speed: vx {}", v.x);
    assert!(d.x > 0.5 * f64::from(FLOW) * 10.0, "downstream: {} m", d.x);
    assert!(max_cross < 0.05, "cross-flow {max_cross}");
    assert!(d.y.abs() < 0.5, "still afloat: dy {}", d.y);
    assert!(body_state(&app, e).floated());
    assert_eq!(world(&app).is_sleeping(id), Some(false), "moving water keeps it awake");
}

/// BY-5: the same river with no flow: the crate stays where it was put.
#[test]
fn still_water_holds_a_floating_crate_in_place() {
    let mut app = app_on(RiverWater::new(0.0));
    let (_, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 0.1, 0.0), 400.0);
    let start = world(&app).pose(id).unwrap().pos;
    let mut max_drift: f64 = 0.0;
    run(&mut app, 10.0, |app| {
        let d = start.delta(world(app).pose(id).unwrap().pos);
        max_drift = max_drift.max(d.x.hypot(d.z));
    });
    println!("still water: max horizontal drift {max_drift:.5} m over 10 s");
    assert!(max_drift < 0.01, "drift {max_drift}");
}

/// The `EnteredWater` messages written so far.
#[derive(Resource, Default)]
struct Entered(Vec<EnteredWater>);

fn collect_entered(mut reader: MessageReader<EnteredWater>, mut seen: ResMut<Entered>) {
    seen.0.extend(reader.read().copied());
}

/// BY-8: a crate dropped 2 m into calm water writes exactly one `EnteredWater`, at its impact speed
/// (`sqrt(2 g h)` over the drop until the tick it touched), and none while it bobs and settles.
#[test]
fn dropped_crate_enters_the_water_once() {
    let mut app = app(TestWater::calm());
    app.init_resource::<Entered>().add_systems(FixedUpdate, collect_entered.after(BuoyancySystems::Apply));
    // Its bottom 2 m over the surface.
    let start = 2.5;
    let (e, id) = floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(0.0, 2.5, 0.0), 400.0);
    let g = -world(&app).params().gravity.y;
    let (mut prev_y, mut drop) = (start, None);
    run(&mut app, 10.0, |app| {
        let seen = &app.world().resource::<Entered>().0;
        if drop.is_none() && !seen.is_empty() {
            // The speed is read before the tick's step: from the pose the tick before left.
            drop = Some(start - prev_y);
        }
        prev_y = y(app, id);
    });
    let seen = &app.world().resource::<Entered>().0;
    assert_eq!(seen.len(), 1, "one entry, none while it bobs: {seen:?}");
    let m = seen[0];
    let drop = drop.unwrap();
    #[allow(clippy::cast_possible_truncation)]
    let expected = (2.0 * f64::from(g) * drop).sqrt() as f32;
    println!("entry: speed {:.3} m/s, expected {expected:.3} (COM drop {drop:.3} m; nominal 2 m: {:.3}), point {:?}, mass {:.1}", m.speed, (2.0 * g * 2.0).sqrt(), m.point.to_f64(), m.mass);
    assert!((m.speed - expected).abs() <= 0.05 * expected, "impact speed {} vs {expected}", m.speed);
    assert!((m.fall - m.speed).abs() < 1e-6, "calm water: its own speed is the speed against it");
    assert_eq!((m.entity, m.body), (e, id));
    let p = m.point.to_f64();
    assert!(p.y.abs() < 1e-4 && p.x.hypot(p.z) < 0.01, "on the surface under the crate: {p:?}");
    // The real mass (density x pontoon volume), not the clamped simulated one.
    let volume: f32 = body_state(&app, e).pontoons.iter().map(|p| p.volume).sum();
    assert!((m.mass - 400.0 * volume).abs() < 1e-2, "mass {} vs {}", m.mass, 400.0 * volume);
    assert!(body_state(&app, e).wet(), "still floating");
}

// --- BY-9 measurement ---------------------------------------------------------------------------

/// The ocean as the game builds it (`mw_environment_bevy` `water.rs`: one cascade, 64² CPU twin) at a
/// 12 m/s wind, sea level 0; the host's twin step timed per tick.
#[derive(Resource)]
struct OceanWater {
    world: WaterWorld,
    t: f64,
    step_us: Vec<f64>,
}

impl OceanWater {
    fn new(wind: f32) -> Self {
        let mut w = sf_world::Worldspace::new("test");
        w.has_terrain = true;
        w.sea_level = Some(0.0);
        let params = sf_water::SpectrumParams { wind: sf_water::WindInput { speed: wind, toward: glam::Vec2::new(0.6, 0.8) }, ..sf_water::SpectrumParams::default() };
        let mut water = WorldspaceWater::new(vec![WaterBody::from_worldspace(&ws(), &w).expect("a sea level")]);
        water.set_waves(Some(sf_water::WaveTwin::new(&params, &sf_water::Cascades::default(), 1, 1, sf_water::TWIN_RESOLUTION)));
        let mut world = WaterWorld::new();
        world.insert(ws(), water);
        world.step(0.0);
        Self { world, t: 0.0, step_us: Vec::new() }
    }
}

impl FloatWater for OceanWater {
    fn query(&self) -> &dyn WaterQuery {
        &self.world
    }
}

fn step_ocean(mut ocean: ResMut<OceanWater>) {
    ocean.t += 1.0 / HZ;
    let t = ocean.t;
    let start = std::time::Instant::now();
    ocean.world.step(t);
    let us = start.elapsed().as_secs_f64() * 1e6;
    ocean.step_us.push(us);
}

/// Per tick: the whole floaters tick (`tick::run`: probes, ranking, samples, maths, pushes), then the
/// same tick's pontoon samples alone and the maths alone, microseconds.
#[derive(Resource, Default)]
struct Timings {
    run: Vec<f64>,
    samples: Vec<f64>,
    maths: Vec<f64>,
    stats: Vec<BuoyancyStats>,
}

type Probe = (Vec<WorldPos>, Vec<Option<WaterSample>>, Vec<sf_water::buoyancy::PontoonInput>);

/// The plugin's `apply` (switched off) with clocks around `tick::run`; after it (poses only change in
/// the step), the tick's pontoon points sampled again on their own and their impulses computed again.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn timed_apply(
    mut physics: ResMut<Physics>,
    water: Res<OceanWater>,
    focus: Res<PhysicsFocus>,
    settings: Res<BuoyancySettings>,
    mut floaters: Query<&mut Floater>,
    mut timings: ResMut<Timings>,
    mut scratch: Local<crate::tick::Scratch>,
    mut probe: Local<Probe>,
) {
    use std::hint::black_box;
    use std::time::Instant;
    let ws = ws();
    let world = physics.world_mut(&ws).unwrap();
    let settings = BuoyancySettings { enabled: true, ..*settings };
    let cx = crate::tick::Cx { water: water.query(), ws: &ws, settings: &settings, focus: focus.0 };
    let mut list: Vec<Mut<Floater>> = floaters.iter_mut().collect();
    let start = Instant::now();
    let stats = crate::tick::run(world, &cx, &mut list, &mut scratch);
    timings.run.push(start.elapsed().as_secs_f64() * 1e6);
    timings.stats.push(stats);

    let (points, samples, inputs) = &mut *probe;
    points.clear();
    for f in &list {
        for b in &f.bodies {
            let pose = world.pose(b.id).unwrap();
            points.extend(b.pontoons.iter().map(|p| pose.pos.offset(pose.rotation * p.center)));
        }
    }
    samples.clear();
    samples.resize(points.len(), None);
    let start = Instant::now();
    water.world.sample_many(&ws, black_box(points), samples);
    timings.samples.push(start.elapsed().as_secs_f64() * 1e6);

    inputs.clear();
    for (at, s) in points.iter().zip(samples.iter()) {
        let s = s.as_ref().unwrap();
        #[allow(clippy::cast_possible_truncation)]
        let depth = (s.height - at.to_f64().y) as f32;
        inputs.push(sf_water::buoyancy::PontoonInput { volume: 0.125, radius: 0.25, mass: 50.0, body_density: 400.0, depth, v_rel: -s.velocity, hull: None });
    }
    let g = -world.params().gravity.y;
    let start = Instant::now();
    for input in inputs.iter() {
        black_box(sf_water::buoyancy::pontoon_impulse(&settings.maths, black_box(input), g, DT));
    }
    timings.maths.push(start.elapsed().as_secs_f64() * 1e6);
}

/// Median, p99 and max of `v`.
fn spread(v: &[f64]) -> (f64, f64, f64) {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    (s[s.len() / 2], s[s.len() * 99 / 100], s[s.len() - 1])
}

/// Microseconds per call of `FloatBody::from_world` for one body of `shape` (its pontoon count too).
fn pontoon_build_us(app: &mut App, shape: ShapeRef) -> (usize, f64) {
    const ROUNDS: u32 = 200;
    let params = app.world().resource::<BuoyancySettings>().pontoon_params();
    let desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::new(0.0, 50.0, 0.0))), shape, Layer::PROP);
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws(), &desc);
    let w = world(app);
    let count = FloatBody::from_world(w, id, &params, None).expect("it floats").pontoons.len();
    let start = std::time::Instant::now();
    for _ in 0..ROUNDS {
        std::hint::black_box(FloatBody::from_world(w, std::hint::black_box(id), &params, None));
    }
    let us = start.elapsed().as_secs_f64() * 1e6 / f64::from(ROUNDS);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws()).unwrap().remove(id);
    (count, us)
}

/// BY-9: 32 one-metre crates (8 pontoons each: the 256-sample budget exactly) floating on the ocean at
/// a 12 m/s wind, all within 25 m of the focus; 2 s to settle, then 600 ticks timed. Prints the
/// floaters' tick, the samples and the maths alone, the host's twin step, and the pontoon build cost
/// per body by shape. Sanity only: nothing frozen, nothing lost or NaN.
#[test]
#[ignore = "measurement: floaters' CPU per tick on the ocean (cargo test --release -p sf_buoyancy_bevy floaters_cost -- --ignored --nocapture)"]
#[allow(clippy::cast_precision_loss)]
fn floaters_cost_on_the_ocean() {
    use sf_physics::cook::{FitSettings, fit_render};
    use std::sync::Arc;

    let mut app = app_on(OceanWater::new(12.0));
    settings(&mut app).enabled = false;
    app.init_resource::<Timings>().add_systems(
        FixedUpdate,
        (step_ocean.before(BuoyancySystems::Apply), timed_apply.in_set(BuoyancySystems::Apply).after(crate::apply::<OceanWater>)),
    );

    // Pontoon build cost per body (once, at attach), before the floaters go in.
    let cone = {
        let mut pts: Vec<Vec3> = (0..48_u16).map(|i| (f32::from(i) / 48.0 * std::f32::consts::TAU).sin_cos()).map(|(s, c)| Vec3::new(0.4 * c, 0.0, 0.4 * s)).collect();
        pts.push(Vec3::Y);
        let tris: Vec<[u32; 3]> = (0..48).map(|i| [48, i, (i + 1) % 48]).collect();
        ShapeRef::Body(Arc::new(fit_render(&pts, &tris, &FitSettings::default()).unwrap()))
    };
    let shapes = [("1 m crate (box)", CRATE), ("capsule bone r 0.1 half 0.4", ShapeRef::Capsule { r: 0.1, half: 0.4 }), ("0.8 x 1 m cone hull", cone), ("0.2 m box", ShapeRef::Box(Vec3::splat(0.1)))];
    for (name, shape) in shapes {
        let (count, us) = pontoon_build_us(&mut app, shape);
        println!("pontoon build, {name}: {count} pontoons, {us:.2} us per body");
    }

    let ids: Vec<BodyId> = (0..32_u8)
        .map(|i| floater(&mut app, BodyKind::Dynamic { asleep: false }, CRATE, Vec3::new(f32::from(i % 8) * 6.0 - 21.0, 0.1, f32::from(i / 8) * 6.0 - 9.0), 400.0).1)
        .collect();
    run(&mut app, 2.0, |_| {});
    *app.world_mut().resource_mut::<Timings>() = Timings::default();
    app.world_mut().resource_mut::<OceanWater>().step_us.clear();
    run(&mut app, 10.0, |app| {
        for &id in &ids {
            let y = y(app, id);
            assert!(y.is_finite() && y.abs() < 5.0, "afloat: y {y}");
        }
    });

    let t = app.world().resource::<Timings>();
    assert_eq!(t.run.len(), 600);
    assert!(t.stats.iter().all(|s| s.frozen == 0 && s.samples <= 256), "never over the budget");
    let active = t.stats.iter().map(|s| s.active).min().unwrap();
    let (samples_lo, samples_hi) = t.stats.iter().fold((u32::MAX, 0), |(lo, hi), s| (lo.min(s.samples), hi.max(s.samples)));
    let pushes = t.stats.iter().map(|s| f64::from(s.pushes)).sum::<f64>() / t.stats.len() as f64;
    let awake = ids.iter().filter(|&&id| world(&app).is_sleeping(id) == Some(false)).count();
    let (run_med, run_p99, run_max) = spread(&t.run);
    let (smp_med, smp_p99, _) = spread(&t.samples);
    let (mth_med, mth_p99, _) = spread(&t.maths);
    let (twin_med, twin_p99, _) = spread(&app.world().resource::<OceanWater>().step_us);
    println!("32 floaters x 8 pontoons, ocean 12 m/s, 600 ticks: active >= {active}, samples {samples_lo}..{samples_hi}, pushes {pushes:.1}/tick, awake at the end {awake}/32");
    println!("floaters tick (tick::run): median {run_med:.1} us, p99 {run_p99:.1}, max {run_max:.1}");
    println!("  samples alone (sample_many, 256): median {smp_med:.1} us ({:.3} us each), p99 {smp_p99:.1}", smp_med / 256.0);
    println!("  maths alone (pontoon_impulse x 256): median {mth_med:.1} us, p99 {mth_p99:.1}");
    println!("  rest (probes, ranking, wake, pushes, damping): median {:.1} us", run_med - smp_med - mth_med);
    println!("host twin step (WaterWorld::step): median {twin_med:.1} us, p99 {twin_p99:.1}");
}
