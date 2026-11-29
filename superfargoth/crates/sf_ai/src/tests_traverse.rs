//! Unit tests for the `Traverse` operator and `leg_operators` (`docs/specs/ai.md` "Traverse (AI12)",
//! slice `AI12a`).

use glam::DVec3;
use sf_coords::WorldPos;
use sf_nav::{DoorState, LinkKind, LinkSide, RouteLeg};
use sf_world::{LinkId, Location, WorldspaceId};

use crate::*;

fn at(ws: &str, x: f64) -> Location {
    Location::new(WorldspaceId::new(ws), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

fn leg() -> RouteLeg {
    RouteLeg {
        link: LinkId(7),
        side: LinkSide::B,
        kind: LinkKind::Fade,
        depart: at("outside", 12.0),
        arrive: at("inside", 1.0),
        walk_s: 4.0,
        traverse_s: 1.5,
    }
}

fn ctx() -> ExecContext {
    ExecContext { location: at("outside", 12.0), yaw: 0.0, dt: 0.1, nav: NavMoveState::Idle, decide: true }
}

fn traverse() -> (OperatorExec, OperatorId) {
    let mut ops = Operators::new();
    let ids = register_move_operators(&mut ops);
    let [_, kind] = leg_operators(&leg(), ExecGait::Walk, 1.4);
    assert_eq!(ids.of(&kind), ids.traverse);
    (OperatorExec::new(ids.traverse, kind), ids.traverse)
}

fn status(out: &ExecOutput) -> OperatorStatus {
    out.operator.expect("an operator step reports its state").status
}

fn feed(state: DoorState, seen: bool) -> LinkInput {
    LinkInput { state, seen }
}

#[test]
fn leg_gives_move_to_depart_then_traverse() {
    let l = leg();
    let ops = leg_operators(&l, ExecGait::Run, 3.0);
    assert_eq!(
        ops,
        [
            OperatorKind::MoveTo { goal: l.depart.clone(), gait: ExecGait::Run, speed: 3.0 },
            OperatorKind::Traverse {
                link: LinkId(7),
                side: LinkSide::B,
                kind: LinkKind::Fade,
                depart: l.depart.clone(),
                arrive: l.arrive.clone(),
            },
        ]
    );
    let mut reg = Operators::new();
    let ids = register_move_operators(&mut reg);
    assert_eq!(reg.get(OP_TRAVERSE), Some(ids.traverse));
    assert_eq!(ids.of(&ops[0]), ids.move_to);
}

#[test]
fn locked_link_is_refused_without_a_cross() {
    let (mut op, id) = traverse();
    assert_eq!(op.link(), Some((LinkId(7), LinkSide::B)));
    op.feed_link(feed(DoorState::Locked, false));
    let out = op.step(&ctx(), &ExecConfig::default());
    assert_eq!(status(&out), OperatorStatus::Failed);
    assert_eq!(out.path, PathState::Failed(PathFailure::LinkRefused));
    assert_eq!(out.operator.map(|o| o.operator), Some(id));
    assert_eq!(out.cross, None);
    assert_eq!(out.nav, NavCommand::Stop);
}

#[test]
fn seen_holds_then_crosses_once_on_the_first_unseen_tick() {
    let (mut op, _) = traverse();
    let cfg = ExecConfig::default();
    for _ in 0..5 {
        op.feed_link(feed(DoorState::Closed, true));
        let out = op.step(&ctx(), &cfg);
        assert_eq!(status(&out), OperatorStatus::Running);
        assert_eq!(out.nav, NavCommand::Stop);
        assert_eq!(out.facing, None);
        assert_eq!(out.cross, None);
    }
    op.feed_link(feed(DoorState::Closed, false));
    let out = op.step(&ctx(), &cfg);
    assert_eq!(status(&out), OperatorStatus::Succeeded);
    assert_eq!(out.cross, Some(LinkCross { link: LinkId(7), side: LinkSide::B, arrive: at("inside", 1.0) }));
}

#[test]
fn no_feed_holds_and_never_crosses_blind() {
    let (mut op, _) = traverse();
    let cfg = ExecConfig::default();
    for _ in 0..3 {
        let out = op.step(&ctx(), &cfg);
        assert_eq!(status(&out), OperatorStatus::Running);
        assert_eq!(out.cross, None);
    }
    // A feed counts for one step only: the step after it holds again.
    op.feed_link(feed(DoorState::Closed, true));
    assert_eq!(status(&op.step(&ctx(), &cfg)), OperatorStatus::Running);
    let out = op.step(&ctx(), &cfg);
    assert_eq!((status(&out), out.cross), (OperatorStatus::Running, None));
}

#[test]
fn open_and_closed_links_pass() {
    for state in [DoorState::Open, DoorState::Closed] {
        let (mut op, _) = traverse();
        op.feed_link(feed(state, false));
        let out = op.step(&ctx(), &ExecConfig::default());
        assert_eq!(status(&out), OperatorStatus::Succeeded, "{state:?}");
        assert!(out.cross.is_some(), "{state:?}");
    }
}

#[test]
fn other_operators_take_no_link_feed() {
    let mut ops = Operators::new();
    let ids = register_move_operators(&mut ops);
    let [move_to, _] = leg_operators(&leg(), ExecGait::Walk, 1.4);
    let mut op = OperatorExec::new(ids.move_to, move_to);
    assert_eq!(op.link(), None);
    op.feed_link(feed(DoorState::Open, false));
    assert_eq!(op.step(&ctx(), &ExecConfig::default()).cross, None);
}
