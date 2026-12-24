//! A game with no wander, no records and no scripts ([`Routines`] of `()`): made-up people walk over a flat made-up yard
//! under their directives alone.

use std::time::Duration;

use bevy_app::TaskPoolPlugin;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_ai::DirectiveSpec;
use sf_controller::{GroundHit, GroundProbe, HeightSurface, MoverParams, ProbeQuery, TerrainProbe};
use sf_controller_bevy::{Mover, SfControllerPlugin};
use sf_nav::{AgentClassId, AreaId, GridBackend, GridCell, GridConfig, PolyFlags};
use sf_nav_bevy::{NavCorridorPlugin, NavPlugin, NavQueryPlugin};

use super::*;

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
struct Floor(TerrainProbe<FlatFloor>);

impl GroundProbe for Floor {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

const PERSON: AgentClassId = AgentClassId(0);

fn yard() -> WorldspaceId {
    WorldspaceId::new("made-up yard")
}

fn at(x: f32, z: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, z))
}

fn place(x: f32, z: f32) -> Location {
    Location::new(yard(), at(x, z))
}

fn app() -> App {
    let mut grid = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 40 }).unwrap();
    let row = ".".repeat(40);
    grid.insert_rows(&yard(), PERSON, 0.5, &[row.as_str(); 40], |_| Some(GridCell::new(0.0, AreaId(0), PolyFlags::WALK))).unwrap();
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, SfControllerPlugin::<Floor>::default(), NavPlugin, NavQueryPlugin, NavCorridorPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(NavMeshes(Box::new(grid)))
        .insert_resource(Floor(TerrainProbe(FlatFloor)))
        .insert_resource(ActiveWorldspace(Some(yard())))
        .init_resource::<AiDirectives>();
    add::<()>(&mut app);
    app.add_systems(FixedUpdate, follow::face_leaders.in_set(ControllerSystems::Drive).after(NavSystems::Corridor));
    app
}

/// Somebody at `feet` who was told `orders`, the first one first.
fn person(app: &mut App, key: u128, feet: WorldPos, orders: impl IntoIterator<Item = DirectiveKind>) -> Entity {
    let key = ActorKey(key);
    let mut stack = DirectiveStack::new(key, GameTime::default());
    let orders: Vec<_> = orders.into_iter().collect();
    for kind in orders.into_iter().rev() {
        stack.push(DirectiveSpec::new(kind, DirectiveSource::Script), GameTime::default(), &sf_ai::ModernPolicy, &mut Vec::new());
    }
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut()
        .spawn((
            (crate::Person, AiActor(key), BodySpace(yard()), DirectiveDrive::default()),
            Mover::new(feet, 0.0, MoverParams::default(), WorldPos::ORIGIN),
            (MoveIntent::default(), Avoider::default(), NavCorridor::new(key, PERSON, yard(), 1.5)),
        ))
        .id()
}

fn feet(app: &App, who: Entity) -> WorldPos {
    app.world().get::<Mover>(who).unwrap().loco.position
}

fn run(app: &mut App, seconds: u32) {
    for _ in 0..seconds * 60 {
        app.update();
    }
}

#[test]
fn somebody_walks_to_one_place_then_the_next_and_stays_there() {
    let mut app = app();
    let who = person(&mut app, 1, at(5.0, 5.0), [DirectiveKind::GoTo(place(12.0, 5.0)), DirectiveKind::GoTo(place(12.0, 14.0))]);
    run(&mut app, 25);
    let drive = app.world().get::<DirectiveDrive>(who).unwrap();
    assert_eq!((drive.stats.goto_started, drive.stats.goto_finished), (2, 2), "{:?}", drive.stats);
    assert!(drive.stands(), "no order is left");
    let there = feet(&app, who);
    assert!(there.delta_f32(at(12.0, 14.0)).length() < 1.5, "{there:?}");
    run(&mut app, 3);
    assert!(feet(&app, who).delta_f32(there).length() < 0.3, "it stays");
}

#[test]
fn somebody_follows_a_made_up_leader_who_walks_off() {
    let mut app = app();
    let leader = person(&mut app, 1, at(5.0, 5.0), [DirectiveKind::GoTo(place(30.0, 5.0))]);
    let who = person(&mut app, 2, at(5.0, 8.0), [DirectiveKind::Follow(ActorKey(1))]);
    run(&mut app, 25);
    let apart = feet(&app, leader).delta_f32(feet(&app, who)).length();
    let drive = app.world().get::<DirectiveDrive>(who).unwrap();
    assert_eq!(drive.stats.follow_started, 1);
    assert!(feet(&app, leader).delta_f32(at(30.0, 5.0)).length() < 1.5, "the leader arrived");
    assert!(apart < 6.0, "{apart} m behind");
}
