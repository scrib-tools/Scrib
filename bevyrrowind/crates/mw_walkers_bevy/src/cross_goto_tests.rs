//! `AI12d`: a `GoTo` into another worldspace walks its route's first leg (`sf_ai::leg_operators`:
//! `MoveTo(depart)`, `Traverse`) and holds at the door while a player sees it (`AI12e2`: crosses
//! the first tick it is unseen), on the directive drive's harness ([`super::directive_drive_tests`]:
//! a flat 40 m navmesh room in `nav_room`) with one fade door from the room to an interior
//! `inside`. No `Streaming` here: the host ([`crate::link_cross`]) moves nothing and counts each
//! crossing as unmoved.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::App;
use bevy_math::{DVec3, Quat, Vec2, Vec3};
use sf_ai::{DirectiveKind, DirectiveStatus, ExecGait, OperatorKind, leg_operators};
use sf_ai_bevy::AiLinkStats;
use sf_character::CharacterState;
use sf_character_bevy::Character;
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_nav::{DoorState, LinkFlags, LinkSide, WorldGraph};
use sf_nav_bevy::{NavDoorStates, NavWorldGraph};
use sf_records::{RecordDb, RecordId};
use sf_world::{DoorLink, LinkEnd, LinkId, Location, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;
use tes3::esp::Creature;

use super::directive_drive_tests::{HZ, spawn, stack};
use super::drive_tests::{SPEED, home, nav_ws};
use crate::directive_drive::DirectiveDrive;
use sf_people_bevy::in_view::{AiViewer, View};
use crate::link_cross::LinkCrossStats;
use crate::walkers::WalkerContent;

/// The door's front in the room: 6 m east of home.
const DOOR_X_M: f32 = 6.0;
const CRAB: &str = "test_mudcrab";

pub(super) fn inside() -> WorldspaceId {
    WorldspaceId::new("inside")
}

fn end(l: &Location) -> LinkEnd {
    let frame = WorldTransform::from_pos(l.pos);
    LinkEnd { worldspace: l.worldspace.clone(), frame, arrival: frame, door: None, extent: Vec2::ZERO }
}

fn door_front() -> Location {
    Location::new(nav_ws(), home().offset(Vec3::new(DOOR_X_M, 0.0, 0.0)))
}

/// The interior goal, 5 m past the interior end of the door.
fn goal() -> Location {
    Location::new(inside(), WorldPos::from_f64(DVec3::new(5.0, 0.0, 0.0)))
}

/// One two-way fade door: the room's `door_front` <-> `inside` (0, 0, 0).
pub(super) fn graph() -> (WorldGraph, LinkId) {
    let link = DoorLink { a: end(&door_front()), b: end(&Location::new(inside(), WorldPos::ORIGIN)), two_way: true };
    let id = link.id();
    let approach = |e: &LinkEnd| Some(Location::new(e.worldspace.clone(), e.frame.pos));
    (WorldGraph::build(&[link], approach, |_: &DoorLink| LinkFlags::empty()), id)
}

/// The harness with the door graph, its link in `state`; the player's worldspace is the room.
fn app(state: DoorState) -> (App, LinkId) {
    let (graph, id) = graph();
    let app = super::drive_tests::app_with(|app| {
        app.insert_resource(NavWorldGraph(graph))
            .insert_resource(NavDoorStates(HashMap::from([(id, state)])))
            .insert_resource(ActiveWorldspace(Some(nav_ws())));
    });
    (app, id)
}

/// A player 10 m south of the door front, looking north at it.
fn watch_the_door(app: &mut App) -> bevy_ecs::entity::Entity {
    let eye = door_front().pos.offset(Vec3::new(0.0, 1.6, 10.0));
    app.world_mut().spawn(AiViewer(View { eye, rotation: Quat::IDENTITY, fov_y: 1.0, aspect: 1.5 })).id()
}

fn drive(app: &App, e: bevy_ecs::entity::Entity) -> &DirectiveDrive {
    app.world().get::<DirectiveDrive>(e).unwrap()
}

/// Whether a part has its pose (the wander is paused).
fn moved(app: &App, e: bevy_ecs::entity::Entity) -> bool {
    app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved()
}

/// An NPC (no creature record) with an `AI_T` into the interior walks to the door and, the door
/// seen, holds there: its walk is exactly `[MoveTo(depart), Traverse]`, the Traverse runs at the
/// door, and the `GoTo` keeps serving (never done, nothing crossed).
#[test]
fn a_go_to_into_another_worldspace_walks_to_the_door_and_holds() {
    let (mut app, link) = app(DoorState::Closed);
    watch_the_door(&mut app);
    let (e, ids) = spawn(&mut app, 1, vec![DirectiveKind::GoTo(goal())]);
    app.update();
    let leg = drive(&app, e).go_to_leg().cloned().expect("the go_to routed a leg");
    assert_eq!((leg.link, leg.side), (link, LinkSide::A));
    assert!(leg.depart.worldspace == nav_ws() && leg.depart.pos.delta(door_front().pos).length() < 1e-4);
    assert_eq!(leg.arrive.worldspace, inside());
    let ops = leg_operators(&leg, ExecGait::Walk, SPEED);
    assert!(matches!(&ops[0], OperatorKind::MoveTo { goal, .. } if *goal == leg.depart));
    assert!(matches!(&ops[1], OperatorKind::Traverse { link: l, side: LinkSide::A, .. } if *l == link));

    let mut traversing_from = None;
    for tick in 0..(12 * HZ) {
        app.update();
        let d = drive(&app, e);
        assert!(moved(&app, e), "tick {tick}: the go_to let go");
        if traversing_from.is_none() && d.go_to_traversing().is_some() {
            traversing_from = Some(tick);
        }
    }
    let tick = traversing_from.expect("the traverse never ran");
    assert!(tick > 2 * HZ, "6 m at {SPEED} m/s took {tick} ticks");
    let d = drive(&app, e);
    assert_eq!(d.go_to_traversing(), Some((link, LinkSide::A)), "holds in the traverse");
    assert_eq!((d.stats.goto_started, d.stats.goto_finished, d.stats.goto_crossings), (1, 0, 0));
    let pos = app.world().get::<Mover>(e).unwrap().loco.position;
    let off = pos.delta_f32(door_front().pos).with_y(0.0).length();
    assert!(off <= 1.5, "holds {off} m from the door front");
    assert_eq!(stack(&app, 1).status(ids[0]), DirectiveStatus::Serving, "the stack keeps the go_to");
}

/// `AI12e2`: a seen door end holds the crossing however long it lasts; the first tick nobody
/// sees either end, it crosses (one `AiLinkCrossed` per crossing reaches the host), and the
/// `GoTo` keeps serving.
#[test]
fn a_seen_door_holds_the_crossing_until_it_is_unseen() {
    let (mut app, link) = app(DoorState::Open);
    let viewer = watch_the_door(&mut app);
    let (e, ids) = spawn(&mut app, 4, vec![DirectiveKind::GoTo(goal())]);
    for tick in 0..(12 * HZ) {
        app.update();
        assert_eq!(drive(&app, e).stats.goto_crossings, 0, "tick {tick}: crossed in view");
    }
    assert_eq!(drive(&app, e).go_to_traversing(), Some((link, LinkSide::A)), "holds at the door");

    app.world_mut().despawn(viewer);
    let mut crossed_after = None;
    for tick in 1..=3 {
        app.update();
        if drive(&app, e).stats.goto_crossings > 0 {
            crossed_after = Some(tick);
            break;
        }
    }
    // One fixed tick per frame, give or take the accumulator's rounding.
    assert!(crossed_after.is_some_and(|t| t <= 2), "crosses on the first unseen tick: {crossed_after:?}");
    let d = drive(&app, e);
    assert_eq!((d.stats.goto_crossings, d.stats.goto_finished), (1, 0));
    let host = *app.world().resource::<LinkCrossStats>();
    assert_eq!(host, LinkCrossStats { moved: 0, unmoved: 1 }, "the host got the one crossing (no streaming: unmoved)");
    assert_eq!(stack(&app, 4).status(ids[0]), DirectiveStatus::Serving, "a crossing does not finish the go_to");
}

/// A mudcrab (a creature without the Biped or Weapon flag: `OpenMW`'s `canOpenDoors`) takes no
/// link: the same goal gives it no leg and the routine keeps it.
#[test]
fn a_mudcrab_takes_no_door_link() {
    let (mut app, _) = app(DoorState::Closed);
    let mut db = RecordDb::new();
    db.register::<Creature>(mw_actors::CREATURE_KIND).expect("crea kind");
    let src = db.add_source("test", &[]);
    db.define(src, RecordId::new(CRAB), Creature { id: CRAB.into(), name: CRAB.into(), ..Creature::default() }).expect("crab");
    app.insert_resource(WalkerContent { db: Arc::new(db), min_walk: 1.0, max_walk: 2.0, idle_mult: 1.0 });
    let (e, ids) = spawn(&mut app, 2, vec![DirectiveKind::GoTo(goal())]);
    let character =
        Character::Record { kind: mw_actors::CREATURE_KIND.into(), id: RecordId::new(CRAB), state: CharacterState::default() };
    app.world_mut().entity_mut(e).insert(character);
    for _ in 0..(2 * HZ) {
        app.update();
        let d = drive(&app, e);
        assert!(d.go_to_leg().is_none() && !moved(&app, e), "the mudcrab took the door");
    }
    assert_eq!(drive(&app, e).stats.goto_started, 0);
    assert_eq!(stack(&app, 2).status(ids[0]), DirectiveStatus::Serving, "the stack keeps the go_to");
}

/// A route whose only door is locked: no lock is opened (`unlock` never), so no leg; the stack
/// keeps the `GoTo`.
#[test]
fn a_locked_only_route_gives_no_leg() {
    let (mut app, _) = app(DoorState::Locked);
    let (e, ids) = spawn(&mut app, 3, vec![DirectiveKind::GoTo(goal())]);
    for _ in 0..(3 * HZ) {
        app.update();
        let d = drive(&app, e);
        assert!(d.go_to_leg().is_none() && !moved(&app, e), "walked a locked door");
    }
    assert_eq!(drive(&app, e).stats.goto_started, 0);
    assert_eq!(stack(&app, 3).status(ids[0]), DirectiveStatus::Serving, "the stack keeps the go_to");
}

fn links(app: &App) -> AiLinkStats {
    *app.world().resource::<AiLinkStats>()
}

/// Runs up to `ticks` updates until `done` holds; the ticks it took.
fn until(app: &mut App, ticks: usize, done: impl Fn(&App) -> bool) -> Option<usize> {
    (1..=ticks).find(|_| {
        app.update();
        done(app)
    })
}

/// `AI12g`: the counters behind `ai.links` on the `AI12e2` scenario. A seen door holds the
/// crossing once however long it lasts; the door locked under the held Traverse refuses it
/// once; reopened, a new walk holds again (a second hold); unseen, it crosses once. The proof
/// line prints the totals.
#[test]
fn link_counters_count_each_hold_refusal_and_crossing_once() {
    let (mut app, link) = app(DoorState::Open);
    let viewer = watch_the_door(&mut app);
    let (e, _) = spawn(&mut app, 5, vec![DirectiveKind::GoTo(goal())]);
    for _ in 0..(12 * HZ) {
        app.update();
    }
    assert_eq!(drive(&app, e).go_to_traversing(), Some((link, LinkSide::A)), "holds at the door");
    assert_eq!(links(&app), AiLinkStats { crossed: 0, held_seen: 1, refused: 0 }, "one hold over 12 s");

    let set_door = |app: &mut App, state| {
        app.world_mut().resource_mut::<NavDoorStates>().0.insert(link, state);
    };
    set_door(&mut app, DoorState::Locked);
    assert!(until(&mut app, 3, |a| links(a).refused > 0).is_some(), "the locked door never refused the traverse");
    for _ in 0..(4 * HZ) {
        app.update();
    }
    assert_eq!(links(&app), AiLinkStats { crossed: 0, held_seen: 1, refused: 1 }, "one refusal, no route since");

    set_door(&mut app, DoorState::Open);
    assert!(until(&mut app, 12 * HZ, |a| links(a).held_seen == 2).is_some(), "the reopened door never held again");
    assert_eq!(links(&app).crossed, 0, "crossed in view");

    app.world_mut().despawn(viewer);
    assert!(until(&mut app, 3, |a| links(a).crossed > 0).is_some(), "never crossed unseen");
    let total = links(&app);
    assert_eq!(total, AiLinkStats { crossed: 1, held_seen: 2, refused: 1 });
    assert_eq!(crate::link_cross::proof_line(total), "ai.links: 1 crossed, 2 held seen, 1 refused");
}

/// `MA8g1`: the harness with its door locked and owned by `owner` (`DoorOpeners`), and an NPC record
/// `walker` given to a spawned actor going into the interior.
fn owned_door_walker(owner: &str, walker: &str, key: u128) -> (App, bevy_ecs::entity::Entity) {
    use crate::door_openers::{DoorOpeners, LockOpeners};
    use tes3::esp::Npc;
    let (mut app, link) = app(DoorState::Locked);
    app.insert_resource(DoorOpeners(HashMap::from([(link, vec![LockOpeners::new(Some(owner), None, None, None)])])));
    let mut db = RecordDb::new();
    db.register::<Npc>(mw_actors::NPC_KIND).expect("npc kind");
    let src = db.add_source("test", &[]);
    db.define(src, RecordId::new(walker), Npc { id: walker.into(), name: walker.into(), ..Npc::default() }).expect("npc");
    app.insert_resource(WalkerContent { db: Arc::new(db), min_walk: 1.0, max_walk: 2.0, idle_mult: 1.0 });
    let (e, _) = spawn(&mut app, key, vec![DirectiveKind::GoTo(goal())]);
    let character = Character::Record { kind: mw_actors::NPC_KIND.into(), id: RecordId::new(walker), state: CharacterState::default() };
    app.world_mut().entity_mut(e).insert(character);
    (app, e)
}

/// `MA8g1`: a locked door its owner passes (vanilla's own house doors: lock 30, owner = the NPC, no
/// key). The owner routes through it, walks the Traverse and, unseen, crosses once; nothing is
/// refused. Another NPC with the same `GoTo` gets no leg, as any NPC did before.
#[test]
fn an_owner_crosses_its_own_locked_door_and_a_stranger_does_not() {
    let (mut app, e) = owned_door_walker("Dralosa Athren", "dralosa athren", 6);
    let crossed = until(&mut app, 12 * HZ, |a| drive(a, e).stats.goto_crossings > 0);
    assert!(crossed.is_some(), "the owner never crossed its door: leg {:?}", drive(&app, e).go_to_leg());
    let d = drive(&app, e);
    assert_eq!((d.stats.goto_started, d.stats.goto_crossings), (1, 1));
    assert_eq!(links(&app).refused, 0, "the owner's door never refused its traverse");

    let (mut app, e) = owned_door_walker("Dralosa Athren", "dralcea arethi", 7);
    for _ in 0..(3 * HZ) {
        app.update();
        let d = drive(&app, e);
        assert!(d.go_to_leg().is_none() && !moved(&app, e), "a stranger walked into the house");
    }
    assert_eq!(drive(&app, e).stats.goto_started, 0);
}
