//! Headless tests for the `Traverse` shell of [`AiExecPlugin`] (`docs/specs/ai.md` "Traverse
//! (AI12)", slice `AI12b`): a fake host writes [`AiTraversing::seen`]; the plugin feeds the running
//! operator from it and [`NavDoorStates`], writes [`AiLinkCrossed`] once, and removes the component
//! when the operator ends.

use bevy::time::{Fixed, Time};
use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use glam::DVec3;
use sf_ai::{
    ActorKey, ExecGait, OperatorKind, Operators, PathFailure, PathState, leg_operators, register_move_operators,
};
use sf_controller::MoverParams;
use sf_controller_bevy::{MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_nav::{DoorState, LinkKind, LinkSide, RouteLeg};
use sf_nav_bevy::NavDoorStates;
use sf_world::{LinkId, Location, WorldspaceId};

use crate::{AiActor, AiExecPlugin, AiExecutor, AiLinkCrossed, AiSystems, AiTraversing};

const LINK: LinkId = LinkId(7);
const KEY: ActorKey = ActorKey(5);

fn at(ws: &str, x: f64) -> Location {
    Location::new(WorldspaceId::new(ws), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

fn leg() -> RouteLeg {
    RouteLeg {
        link: LINK,
        side: LinkSide::B,
        kind: LinkKind::Fade,
        depart: at("outside", 12.0),
        arrive: at("inside", 1.0),
        walk_s: 4.0,
        traverse_s: 1.5,
    }
}

/// What the fake host says it sees this tick.
#[derive(Resource)]
struct HostSeen(bool);

fn fake_host(seen: Res<HostSeen>, mut q: Query<&mut AiTraversing>) {
    for mut t in &mut q {
        t.seen = seen.0;
    }
}

fn app(seen: bool) -> App {
    let mut app = App::new();
    app.insert_resource(Time::<Fixed>::from_hz(60.0));
    app.init_resource::<Time>();
    app.add_plugins(AiExecPlugin);
    app.insert_resource(HostSeen(seen));
    app.add_systems(FixedUpdate, fake_host.before(AiSystems::Execute));
    app
}

fn spawn(app: &mut App, kind: OperatorKind) -> Entity {
    let ids = register_move_operators(&mut Operators::new());
    let p = WorldPos::from_f64(DVec3::new(12.0, 0.0, 0.0));
    app.world_mut()
        .spawn((
            AiActor(KEY),
            Mover::new(p, 0.0, MoverParams::default(), WorldPos::ORIGIN),
            MoveIntent::default(),
            AiExecutor::with_operators(WorldspaceId::new("outside"), [(ids.of(&kind), kind)]),
        ))
        .id()
}

fn traverse(app: &mut App) -> Entity {
    let [_, kind] = leg_operators(&leg(), ExecGait::Walk, 1.4);
    spawn(app, kind)
}

fn step(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn crossed(app: &App) -> Vec<AiLinkCrossed> {
    app.world().resource::<Messages<AiLinkCrossed>>().iter_current_update_messages().cloned().collect()
}

fn traversing(app: &App, e: Entity) -> Option<AiTraversing> {
    app.world().get::<AiTraversing>(e).copied()
}

#[test]
fn crosses_once_on_the_first_unseen_tick() {
    let mut app = app(true);
    app.insert_resource(NavDoorStates([(LINK, DoorState::Open)].into_iter().collect()));
    let e = traverse(&mut app);
    let waiter = spawn(&mut app, OperatorKind::Wait { duration_s: 10.0, facing: None, idle_variant: None });

    step(&mut app);
    assert_eq!(
        traversing(&app, e),
        Some(AiTraversing { link: LINK, side: LinkSide::B, seen: true }),
        "inserted when the Traverse starts, seen until the host looks"
    );
    for _ in 0..5 {
        step(&mut app);
    }
    assert!(crossed(&app).is_empty(), "a seen end holds");
    assert!(!app.world().get::<AiExecutor>(e).unwrap().is_complete());
    assert_eq!(traversing(&app, waiter), None, "only a running Traverse gets the component");

    app.world_mut().resource_mut::<HostSeen>().0 = false;
    step(&mut app);
    assert_eq!(
        crossed(&app),
        vec![AiLinkCrossed { entity: e, key: Some(KEY), link: LINK, side: LinkSide::B, arrive: at("inside", 1.0) }],
        "exactly one message, on the unseen tick"
    );
    assert!(app.world().get::<AiExecutor>(e).unwrap().is_complete());
    assert_eq!(traversing(&app, e), None, "removed after the operator ends");

    for _ in 0..5 {
        step(&mut app);
    }
    assert_eq!(crossed(&app).len(), 1, "crossed once");
    assert_eq!(traversing(&app, e), None);
}

#[test]
fn unseen_from_the_start_still_waits_for_the_host() {
    let mut app = app(false);
    let e = traverse(&mut app);
    step(&mut app);
    assert!(crossed(&app).is_empty(), "the first step has no feed yet: it holds");
    step(&mut app);
    assert_eq!(crossed(&app).len(), 1, "the host's first unseen feed crosses (Closed passes)");
    assert_eq!(traversing(&app, e), None);
}

#[test]
fn a_locked_link_fails_without_a_message() {
    let mut app = app(false);
    app.insert_resource(NavDoorStates([(LINK, DoorState::Locked)].into_iter().collect()));
    let e = traverse(&mut app);
    step(&mut app);
    assert!(traversing(&app, e).is_some());
    step(&mut app);
    let exec = app.world().get::<AiExecutor>(e).unwrap();
    assert!(exec.is_failed());
    assert_eq!(exec.last_path(), PathState::Failed(PathFailure::LinkRefused));
    assert_eq!(traversing(&app, e), None, "removed after the operator fails");
    for _ in 0..5 {
        step(&mut app);
    }
    assert!(crossed(&app).is_empty(), "a refused link never crosses");
}
