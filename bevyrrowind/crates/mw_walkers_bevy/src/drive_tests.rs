//! Headless App tests for the game's wander drive (`MA3`, [`add_drive`]): the real [`drive`]
//! system on the fixed tick with `sf_nav_bevy`'s queries and [`NavCorridor`] and the controller's
//! mover over a flat floor. A ground wanderer on a resident navmesh runs the HTN methods and walks
//! its `MoveTo` goals through the corridor; one in a worldspace without navmesh walks the
//! pathgrid fallback (its intent restored after the corridor's idle write).


use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_math::DVec3;
use mw_ai::{CellKey, PathGrids, Wander, WanderDriver, WanderPlanner};
use sf_controller::{GroundHit, GroundProbe, HeightSurface, ProbeQuery, TerrainProbe};
use sf_controller_bevy::{Avoider, MoveIntent, Mover, MoverParams, SfControllerPlugin};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{GridBackend, GridCell, GridConfig, NavBackend, PolyFlags, QueryFilter};
use sf_nav_bevy::{NavCorridor, NavCorridorPlugin, NavMeshes, NavPlugin, NavQueryPlugin};
use sf_world::WorldspaceId;

use super::{
    ActorSpace, GroundOnPhysics, MwGround, Pathgrids, Walker, WanderModes, add_drive,
};

/// The flat room: 40 m x 40 m of navmesh in `nav_room`, home in its middle.
const ROOM_CELLS: usize = 40;
pub(super) const HOME: [f64; 3] = [20.0, 0.0, 20.0];
/// Wander radius, m.
const RADIUS: f32 = 6.0;
/// Walk speed, m/s.
pub(super) const SPEED: f32 = 1.5;

struct FlatFloor;

impl HeightSurface for FlatFloor {
    fn height(&self, _p: WorldPos) -> Option<f32> {
        Some(0.0)
    }
    fn normal(&self, _p: WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        if dir.y.abs() < 1e-6 {
            return None;
        }
        let t = -WorldPos::ORIGIN.delta_f32(origin).y / dir.y;
        (0.0..=max).contains(&t).then_some((t, Vec3::Y))
    }
}

#[derive(Resource)]
pub(super) struct Floor(TerrainProbe<FlatFloor>);

impl GroundProbe for Floor {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

pub(super) fn nav_ws() -> WorldspaceId {
    WorldspaceId::new("nav_room")
}

pub(super) fn home() -> WorldPos {
    WorldPos::from_f64(DVec3::from_array(HOME))
}

fn app() -> App {
    app_with(|_| {})
}

/// [`app`] with `extra` plugins or resources added before the first update.
pub(super) fn app_with(extra: impl FnOnce(&mut App)) -> App {
    let mut backend = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 40 }).unwrap();
    let row = ".".repeat(ROOM_CELLS);
    let rows: Vec<&str> = (0..ROOM_CELLS).map(|_| row.as_str()).collect();
    backend
        .insert_rows(&nav_ws(), mw_bake::nav::HUMANOID, 0.5, &rows, |c| {
            (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK))
        })
        .unwrap();
    app_over::<Floor>(Box::new(backend), false, |app| {
        app.insert_resource(Floor(TerrainProbe(FlatFloor)));
        extra(app);
    })
}

/// The console's `ai.run on|off`: asked for here, turned by the next fixed tick.
pub(super) fn run_ai(app: &mut App, on: bool) {
    app.world_mut().write_message(sf_ai_bevy::RunAi(on));
}

/// The wander drive over the navmesh `nav`, its movers on the ground `G` (the game's: `sf_physics_bevy::Physics`, then
/// `physics`); `extra` inserts `G` and adds plugins or resources before the first update.
pub(super) fn app_over<G: GroundProbe + Resource>(nav: Box<dyn NavBackend>, physics: bool, extra: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        TimePlugin,
        SfControllerPlugin::<G>::default(),
        NavPlugin,
        NavQueryPlugin,
        NavCorridorPlugin,
    ))
    .insert_resource(Time::<Fixed>::from_hz(60.0))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
    .insert_resource(NavMeshes(nav))
    .insert_resource(Pathgrids(std::sync::Arc::new(PathGrids::default())))
    .init_resource::<MwGround>()
    .insert_resource(GroundOnPhysics(physics));
    // The switch of `ai.run`, which `AiPlugin` brings in the game.
    sf_ai_bevy::think::add_switch(&mut app);
    add_drive(&mut app, mw_ai::wander_library());
    extra(&mut app);
    app.update();
    app
}

/// A ground wanderer as `attach` makes it (no pathgrid: walks go to points in the wander disc).
pub(super) fn spawn_wanderer(app: &mut App, ws: &WorldspaceId, home: WorldPos, key: u128, seed: u64) -> Entity {
    let wander = Wander {
        distance: RADIUS,
        duration_hours: 0.0,
        game_hour: 0,
        idle_chances: [20, 20, 0, 0, 0, 0, 0, 0],
        repeat: true,
    };
    let driver = WanderDriver::with_vocab(
        WanderPlanner::new(wander, home),
        SPEED,
        seed,
        ws.clone(),
        mw_ai::wander_library(),
    );
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    app.world_mut()
        .spawn((
            {
                let mut mover = Mover::new(home, 0.0, MoverParams::default(), WorldPos::ORIGIN);
                mover.settles = true;
                mover
            },
            MoveIntent::default(),
            ActorSpace(ws.clone()),
            Walker {
                driver,
                variant: None,
                key: CellKey::interior(ws.as_str()),
                held_intent: None,
                on_navmesh: None,
                mesh: super::MeshMemo::default(),
            },
            Avoider { max_speed: SPEED * 1.5, ..Avoider::default() },
            NavCorridor::new(ActorKey(key), mw_bake::nav::HUMANOID, ws.clone(), SPEED).with_filter(filter),
        ))
        .id()
}

#[derive(Default)]
struct Watch {
    modes: Vec<bool>,
    corridor_seen: bool,
    moved_max: f32,
    rested: bool,
    still_s: f32,
}

#[test]
fn wanderers_run_htn_over_the_navmesh_and_the_pathgrid_fallback_off_it() {
    let mut app = app();
    // Far apart: avoidance (ORCA) has no worldspaces, and two walkers sharing a home would
    // dodge each other (in the game only the active worldspace is awake).
    let homes = [home(), home().offset(Vec3::new(200.0, 0.0, 200.0))];
    let on_mesh = spawn_wanderer(&mut app, &nav_ws(), homes[0], 1, 11);
    let off_mesh = spawn_wanderer(&mut app, &WorldspaceId::new("no_navmesh"), homes[1], 2, 12);
    let dt = 1.0 / 60.0;
    let mut watch = [Watch::default(), Watch::default()];
    let mut last = homes;
    // 90 s of fixed ticks.
    for _ in 0..(90 * 60) {
        app.update();
        for (i, e) in [on_mesh, off_mesh].into_iter().enumerate() {
            let w = &mut watch[i];
            let world = app.world();
            let pos = world.get::<Mover>(e).unwrap().loco.position;
            let walker = world.get::<Walker>(e).unwrap();
            if let Some(m) = walker.on_navmesh {
                w.modes.push(m);
            }
            w.corridor_seen |= world.get::<NavCorridor>(e).unwrap().corridor().is_some();
            let off = homes[i].delta_f32(pos);
            assert!(off.is_finite(), "walker {i}: NaN position");
            assert!(off.y.abs() < 0.5, "walker {i}: left the floor ({off:?})");
            w.moved_max = w.moved_max.max(off.with_y(0.0).length());
            // Comes to rest: standing still for a second between walks.
            let speed = last[i].delta_f32(pos).with_y(0.0).length() / dt;
            w.still_s = if speed < 0.05 && !walker.driver.is_walking() { w.still_s + dt } else { 0.0 };
            w.rested |= w.still_s >= 1.0;
            last[i] = pos;
        }
    }
    let world = app.world();
    let walker = |e| world.get::<Walker>(e).unwrap();
    let (nav, fb) = (walker(on_mesh), walker(off_mesh));
    let modes = world.resource::<WanderModes>();

    // On the navmesh every tick: HTN + `NavCorridor`, whose path replies arrived.
    assert!(watch[0].modes.iter().all(|&m| m), "navmesh walker left HTN mode");
    assert!(watch[0].corridor_seen, "no corridor was ever loaded");
    assert!(nav.driver.arrival_count() >= 3, "{} navmesh arrivals", nav.driver.arrival_count());
    assert_eq!(nav.driver.stuck_count(), 0, "open room: no navmesh walk given up");
    // Off the navmesh every tick: the pathgrid fallback walks too (intent survives the corridor).
    assert!(watch[1].modes.iter().all(|&m| !m), "fallback walker took the navmesh path");
    assert!(!watch[1].corridor_seen);
    assert!(fb.driver.arrival_count() >= 3, "{} fallback arrivals", fb.driver.arrival_count());
    assert_eq!(modes.navmesh_arrivals, u64::from(nav.driver.arrival_count()));
    assert_eq!(modes.fallback_arrivals, u64::from(fb.driver.arrival_count()));
    for (i, w) in watch.iter().enumerate() {
        assert!(w.moved_max > 1.0, "walker {i} never walked");
        assert!(w.moved_max <= RADIUS + 1.0, "walker {i} went {} m from home (radius {RADIUS})", w.moved_max);
        assert!(w.rested, "walker {i} never came to rest");
    }
    // The 5 s report saw the split (one of each).
    assert_eq!((modes.navmesh, modes.fallback), (1, 1));
}

/// A navmesh wanderer asked to turn in place (`Face`) keeps the executor's facing past
/// [`NavCorridor`]'s idle reset: it turns to the target and the operator succeeds (before the fix
/// the drive wrote `IDLE`, dropping the facing, and the turn never finished).
#[test]
fn a_face_step_turns_the_navmesh_walker_and_succeeds() {
    use sf_ai::{ExecConfig, FaceTarget};

    let mut app = app();
    let e = spawn_wanderer(&mut app, &nav_ws(), home(), 1, 11);
    for _ in 0..30 {
        app.update();
    }
    let yaw0 = app.world().get::<Mover>(e).unwrap().loco.motion.yaw;
    let target = wrap(yaw0 + 2.0);
    app.world_mut().get_mut::<Walker>(e).unwrap().driver.face(FaceTarget::Yaw(target), 0.0);
    let tol = ExecConfig::default().face_tolerance_rad;
    let mut done_at = None;
    // At most 10 s of fixed ticks.
    for tick in 0..(10 * 60) {
        app.update();
        let world = app.world();
        let mover = world.get::<Mover>(e).unwrap();
        let walker = world.get::<Walker>(e).unwrap();
        assert!(mover.loco.motion.yaw.is_finite(), "tick {tick}: NaN yaw");
        assert!(home().delta_f32(mover.loco.position).is_finite(), "tick {tick}: NaN position");
        assert_eq!(walker.on_navmesh, Some(true), "tick {tick}: left the navmesh");
        if walker.driver.face_count() == 1 {
            done_at = Some(tick);
            let off = wrap(mover.loco.motion.yaw - target).abs();
            assert!(off <= tol + 1e-3, "succeeded {off} rad off the target (tolerance {tol})");
            break;
        }
    }
    let tick = done_at.expect("the Face operator never succeeded");
    assert!(tick > 0, "a 2 rad turn took no time");
}

/// Somebody who stands still asks the navmesh once where it stands, not every tick; a tile that came or went asks again.
#[test]
fn a_standing_walker_asks_the_navmesh_once() {
    let mut app = app();
    let e = spawn_wanderer(&mut app, &nav_ws(), home(), 1, 11);
    let asked = |app: &App| app.world().resource::<WanderModes>().navmesh_asked;
    let at = |app: &App| app.world().get::<Mover>(e).unwrap().loco.position;
    // 60 s of fixed ticks, walks and stands: each question comes from another spot than the last one.
    let (mut spot, mut still) = (None::<WorldPos>, 0);
    for tick in 0..(60 * 60) {
        let (before, stood) = (asked(&app), at(&app));
        app.update();
        if asked(&app) == before {
            still += 1;
        } else if let Some(last) = spot.replace(stood) {
            assert_eq!(asked(&app), before + 1);
            assert!(last.delta_f32(stood).length() > sf_people_bevy::mesh_memo::SAME_PLACE_M, "tick {tick}: asked twice from one spot");
        }
    }
    assert!(still > 1000 && asked(&app) > 100, "{still} ticks asked nothing, {} asked", asked(&app));
    let before = asked(&app);
    app.world_mut().resource_mut::<NavMeshes>().set_changed();
    app.update();
    assert_eq!(asked(&app), before + 1, "the tiles changed");
    assert_eq!(app.world().get::<Walker>(e).unwrap().on_navmesh, Some(true));
}

/// Who stands out an idle takes no step of the planner, on the navmesh or off it: its idle's clock runs down, and at its end
/// the planner chooses again. A mesh that changes under it is still asked, and its trace still gets an entry a tick.
#[test]
fn who_stands_out_an_idle_steps_no_planner() {
    use sf_ai::OperatorStatus;
    use sf_ai_bevy::{AiActor, AiExecTick, AiTraces};

    let mut app = app();
    let homes = [home(), home().offset(Vec3::new(200.0, 0.0, 200.0))];
    let on_mesh = spawn_wanderer(&mut app, &nav_ws(), homes[0], 1, 11);
    let off_mesh = spawn_wanderer(&mut app, &WorldspaceId::new("no_navmesh"), homes[1], 2, 12);
    app.world_mut().entity_mut(on_mesh).insert(AiActor(ActorKey(1)));
    for e in [on_mesh, off_mesh] {
        let mut walker = app.world_mut().get_mut::<Walker>(e).unwrap();
        let planner = &mut walker.driver.planner;
        (planner.wander.distance, planner.wander.idle_chances) = (0.0, [100; 8]);
        (planner.idle_mult, planner.idle_seconds) = (1.0, [10.0; 8]);
    }
    let steps = |app: &App| [on_mesh, off_mesh].map(|e| app.world().get::<Walker>(e).unwrap().driver.planner_steps());
    let mode = |app: &App, e| app.world().get::<Walker>(e).unwrap().on_navmesh;
    for _ in 0..120 {
        app.update();
    }
    assert_eq!([mode(&app, on_mesh), mode(&app, off_mesh)], [Some(true), Some(false)]);
    let before = steps(&app);
    assert!(before.iter().all(|s| *s > 0), "each chose its idle: {before:?}");
    for tick in 0..100 {
        // Whatever the last tick left, a standing body has no goal and no speed.
        app.world_mut().resource_mut::<NavMeshes>().set_changed();
        let asked = app.world().resource::<WanderModes>().navmesh_asked;
        app.update();
        assert_eq!(app.world().resource::<WanderModes>().navmesh_asked, asked + 2, "tick {tick}: the tiles changed, both ask");
        let trace = app.world().resource::<AiTraces>().get(ActorKey(1)).unwrap().last().unwrap();
        assert_eq!(trace.tick, app.world().resource::<AiExecTick>().0, "tick {tick}: traced");
        assert!(trace.operator.is_some_and(|o| o.status == OperatorStatus::Running) && trace.plan.steps.len() == 1, "tick {tick}");
        for e in [on_mesh, off_mesh] {
            let e = app.world().entity(e);
            assert!(e.get::<NavCorridor>().unwrap().goal.is_none() && e.get::<Avoider>().unwrap().travel == Vec3::ZERO);
            assert_eq!(e.get::<MoveIntent>().unwrap().0.desired_velocity, Vec3::ZERO, "tick {tick}");
        }
    }
    assert_eq!(steps(&app), before, "steps of the planner in a hundred ticks of an idle");

    for _ in 0..(12 * 60) {
        app.update();
    }
    let after = steps(&app);
    assert!(after[0] > before[0] && after[1] > before[1], "the idles ended: {before:?} {after:?}");
}

/// What waits for a cause runs for one, not every tick: a hundred ticks with two people about and nothing asked of them.
#[test]
fn what_waits_for_a_cause_does_not_run() {
    use std::any::TypeId;
    use std::collections::HashMap;

    fn id<M>(system: impl IntoSystem<(), (), M>) -> TypeId {
        IntoSystem::into_system(system).system_type()
    }
    let waits = [
        ("errand::start_errands", id(sf_people_bevy::errand::start_errands)),
        ("errand::drive_errands", id(sf_people_bevy::errand::drive_errands::<Walker, crate::reaction::Reaction>)),
        ("script_ai::apply_script_pushes", id(crate::script_ai::apply_script_pushes)),
        ("script_ai::clear_dead_runs", id(crate::script_ai::clear_dead_runs)),
        ("link_cross::cross_bodies", id(crate::link_cross::cross_bodies)),
        ("mannerism::hold", id(crate::mannerism::hold)),
        ("greeting::attach", id(crate::greeting::attach)),
    ];
    let mut app = app_with(super::add_errands);
    spawn_wanderer(&mut app, &nav_ws(), home(), 1, 11);
    spawn_wanderer(&mut app, &nav_ws(), home().offset(Vec3::new(5.0, 0.0, 5.0)), 2, 12);
    for _ in 0..10 {
        app.update();
    }
    let last_runs = |app: &App| -> HashMap<TypeId, u32> {
        let fixed = app.world().resource::<Schedules>().get(bevy_app::FixedUpdate).unwrap();
        fixed.systems().unwrap().map(|(_, s)| (s.system_type(), s.get_last_run().get())).collect()
    };
    let before = last_runs(&app);
    for _ in 0..100 {
        app.update();
    }
    let after = last_runs(&app);
    for (name, id) in waits {
        assert!(after.contains_key(&id), "{name} is not in the fixed step");
        assert_eq!(before[&id], after[&id], "{name} ran with nothing to do");
    }
    let drive = id(super::drive);
    assert_ne!(before[&drive], after[&drive], "the wander runs");
}

/// `a` wrapped to (-PI, PI].
pub(super) fn wrap(a: f32) -> f32 {
    let t = a.rem_euclid(std::f32::consts::TAU);
    if t > std::f32::consts::PI { t - std::f32::consts::TAU } else { t }
}

/// `AI9g`: the wander's HTN plans on its tier's cadence. Two navmesh wanderers, one pinned Full,
/// one Reduced (caps 1/1). Phase 1, 0.05 s fidgets only (each step ends long before the next
/// decide tick, so the cadence alone sets the rate): over 10 s the Reduced one plans about once a
/// second, the Full one at most every 0.15 s (9 ticks). Phase 2, 1 m walks only: both walk.
#[test]
fn the_wander_plans_on_its_tier_cadence() {
    use sf_ai::{Pin, Tier, TierCaps};
    use sf_ai_bevy::{AiActor, AiAllocSettings, AiAllocStats, AiDecideStats, AiPin, AiTier};

    /// `ticks` updates: plans (full, reduced, events) summed over the closed one-second windows,
    /// and each walker's farthest distance from its home.
    fn run(app: &mut App, walkers: [Entity; 2], homes: [WorldPos; 2], ticks: u32) -> ([u32; 3], [f32; 2]) {
        let (mut sums, mut moved) = ([0u32; 3], [0.0f32; 2]);
        for _ in 0..ticks {
            app.update();
            let world = app.world();
            for (i, e) in walkers.into_iter().enumerate() {
                let off = homes[i].delta_f32(world.get::<Mover>(e).unwrap().loco.position);
                assert!(off.is_finite(), "walker {i}: NaN position");
                moved[i] = moved[i].max(off.with_y(0.0).length());
            }
            if world.resource::<AiAllocStats>().tick.is_multiple_of(60) {
                let d = world.resource::<AiDecideStats>().last_second();
                sums[0] += d.full;
                sums[1] += d.reduced;
                sums[2] += d.events;
            }
        }
        (sums, moved)
    }
    fn set_steps(app: &mut App, e: Entity, idle_chances: [u8; 8]) {
        let mut walker = app.world_mut().get_mut::<Walker>(e).unwrap();
        let planner = &mut walker.driver.planner;
        planner.wander.distance = 1.0;
        planner.wander.idle_chances = idle_chances;
        planner.idle_mult = 1.0;
        planner.idle_seconds = [0.05; 8];
    }

    let mut app = app();
    app.world_mut().resource_mut::<AiAllocSettings>().set_caps(TierCaps { full: 1, reduced: 1 });
    let homes = [home().offset(Vec3::new(-10.0, 0.0, -10.0)), home().offset(Vec3::new(10.0, 0.0, 10.0))];
    let full = spawn_wanderer(&mut app, &nav_ws(), homes[0], 1, 11);
    let reduced = spawn_wanderer(&mut app, &nav_ws(), homes[1], 2, 12);
    for (e, key) in [(full, 1u128), (reduced, 2)] {
        app.world_mut().entity_mut(e).insert(AiActor(ActorKey(key)));
        // Fidgets 2 and 3 alternate (no group twice in a row): every step a fidget.
        set_steps(&mut app, e, [100, 100, 0, 0, 0, 0, 0, 0]);
    }
    app.world_mut().entity_mut(full).insert(AiPin(Pin::Scripted));
    // Settle: the first allocation, then start counting on a window boundary.
    loop {
        app.update();
        let tick = app.world().resource::<AiAllocStats>().tick;
        if tick > 0 && tick.is_multiple_of(60) {
            break;
        }
    }
    let tier = |app: &App, e: Entity| app.world().get::<AiTier>(e).map(|t| t.tier);
    assert_eq!((tier(&app, full), tier(&app, reduced)), (Some(Tier::Full), Some(Tier::Reduced)));

    let ([full_plans, reduced_plans, events], _) = run(&mut app, [full, reduced], homes, 600);
    for e in [full, reduced] {
        set_steps(&mut app, e, [0; 8]);
    }
    let (walk_plans, moved) = run(&mut app, [full, reduced], homes, 600);
    println!(
        "AI9g 600 ticks at 60 Hz, fidgets: full {full_plans} plans, reduced {reduced_plans} ({events} on events); then walks: full {} plans, reduced {}, moved full {:.2} m, reduced {:.2} m",
        walk_plans[0], walk_plans[1], moved[0], moved[1]
    );
    assert!((9..=11).contains(&reduced_plans), "Reduced: about 1 Hz, got {reduced_plans} plans in 10 s");
    assert!(full_plans <= 600 / 9 + 1 + events, "Full: at most one periodic plan per 0.15 s, got {full_plans}");
    assert!(full_plans >= 30, "Full: the cadence, not the steps, sets the rate ({full_plans} plans)");
    assert!(moved[0] > 0.0 && moved[1] > 0.0, "a walker never moved ({moved:?})");
}
