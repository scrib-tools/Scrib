//! `AI14f` a walker passes a closed swing door ([`crate::door_pass`]), headless on the wander
//! drive's harness ([`super::drive_tests`]: the real systems on the fixed tick over a flat 40 m
//! navmesh room) with the interaction shell (claims, activation, the door shell). One one-way door
//! (hinge at its origin, a 1 m leaf along +X, swinging toward -Z) stands across the straight path
//! of a script `GoTo` from 4 m on its swing side to 4 m beyond. No physics: the leaf blocks nothing,
//! so what the walker does is the host's alone. The test answers every `Activated` as the scripts
//! would ("not handled"). Exact: it claims the doorway, stops out of the leaf's arc, opens it once,
//! passes, releases, and the door closes behind it; a refused door is never activated, the use
//! fails `DoorRefused` and retries; a door a gate keeps shut fails the same way.
#![allow(clippy::default_trait_access, reason = "empty verb and disabled lists: this crate has no smallvec dependency")]

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use mw_ai::MorrowindPolicy;
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime};
use sf_ai_bevy::{AiActor, AiDirectives, AiSlotSettings};
use sf_character_bevy::Character;
use sf_controller_bevy::Mover;
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::sf_interaction::{
    ClipFamily, DoorDef, Frame, IkTargets, InteractableDef, Occupancy, SlotDef, SlotKind, SlotRef, TagFilter, TagId, UserKey,
    VERB_OPEN, VerbDef,
};
use sf_interaction_bevy::{ActivateCommand, ActivationSystems, ClaimAnswered, Doors, IndexChange, InteractionClaims, InteractionPlugin, PendingUses};
use sf_records::RecordId;
use sf_script::Handle;
use sf_script_bevy::{Activated, ActivationOutcome};
use sf_sky_bevy::GameClock;
use sf_world::{Location, PlacementId};

use super::drive_tests::{app_with, home, nav_ws, spawn_wanderer};
use crate::directive_drive::DirectiveDrive;
use crate::door_pass::{NpcRefusedDoors, PassPhase, WalkerDoorPass, WalkerDoorRefused};
use crate::walkers::WalkerContent;

const HZ: usize = 60;
const DOOR: PlacementId = PlacementId(9);
/// The leaf: hinge at the door's origin, 1 m long along +X (doorway = its centre, 1 m up).
const LEAF_M: f32 = 1.0;
const DOORWAY: Vec3 = Vec3::new(0.5, 1.0, 0.0);
/// The door's origin, from home; the walk starts 4 m on its swing side (-Z) and ends 4 m beyond.
const DOOR_AT: Vec3 = Vec3::new(-0.5, 0.0, 0.0);
const START: Vec3 = Vec3::new(0.0, 0.0, -4.0);
const GOAL: Vec3 = Vec3::new(0.0, 0.0, 4.0);
const KEY: u128 = 1;

/// What the test saw: activations, and refusals of the pass.
#[derive(Resource, Default)]
struct Seen {
    activated: Vec<Activated>,
    refused: Vec<WalkerDoorRefused>,
}

/// The scripts' answer: every activation "not handled".
fn answer(mut activated: MessageReader<Activated>, mut out: MessageWriter<ActivationOutcome>, mut seen: ResMut<Seen>) {
    for a in activated.read() {
        seen.activated.push(*a);
        out.write(ActivationOutcome { activation: *a, handled: false });
    }
}

fn gather(mut refused: MessageReader<WalkerDoorRefused>, mut seen: ResMut<Seen>) {
    seen.refused.extend(refused.read().copied());
}

/// The game clock at scale 1: one fixed tick of game milliseconds (the harness runs no sky).
fn tick_clock(mut clock: ResMut<GameClock>) {
    clock.now = GameInstant(clock.now.0 + 1000 / 60);
}

/// Refuses every pending use while on (a stand-in for crime's lock gate).
#[derive(Resource, Default)]
struct Locked(bool);

fn lock_gate(locked: Res<Locked>, mut pending: ResMut<PendingUses>) {
    if locked.0 {
        for u in pending.uses_mut() {
            u.refuse(TagId::of("locked"));
        }
    }
}

/// A Morrowind-shaped swing door: one-way, closes behind, a `pass` doorway slot for NPCs.
fn door() -> Arc<InteractableDef> {
    let pass = SlotDef {
        kind: SlotKind::Door(DoorDef { hinge: Vec3::ZERO, axis: Vec3::Y, open_deg: 90.0, both_ways: false, close_behind: true }),
        local: Frame { translation: DOORWAY, rotation: Quat::IDENTITY },
        band: 0.0,
        verb: VerbDef { verb: TagId::of("pass"), priority: 0, requires: TagFilter::default() },
        entrances: Default::default(),
        clips: ClipFamily::default(),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter { all: std::iter::once(TagId::of("npc")).collect(), ..TagFilter::default() },
        group: None,
        queue: None,
    };
    let open = VerbDef { verb: VERB_OPEN, priority: 1, requires: TagFilter::default() };
    Arc::new(InteractableDef {
        id: RecordId::new("test_door"),
        slots: vec![pass],
        verbs: std::iter::once(open).collect(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    })
}

/// The harness with the shell, the activation answer, the lock gate, a 5 s retry and the door.
fn app() -> App {
    let mut app = app_with(|app| {
        app.add_plugins(InteractionPlugin)
            .insert_resource(GameClock::new(GameInstant::from_minutes(8 * 60), 1.0))
            .init_resource::<Seen>()
            .init_resource::<Locked>()
            .add_systems(Update, (answer.before(ActivationSystems::Collect), gather))
            .add_systems(Update, lock_gate.in_set(ActivationSystems::Gates))
            .add_systems(FixedUpdate, tick_clock);
    });
    app.world_mut().resource_mut::<AiSlotSettings>().repick_s = 5.0;
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert {
        placement: DOOR,
        def: door(),
        object: Frame { translation: home().offset(DOOR_AT).to_f64().as_vec3(), rotation: Quat::IDENTITY },
        owner,
        disabled: Default::default(),
    });
    app.update();
    assert!(app.world().resource::<Doors>().get(DOOR).is_some(), "the door did not register");
    app
}

/// A walker at the start with a script `GoTo` to the goal above its record wander.
fn spawn_walker(app: &mut App) -> Entity {
    let e = spawn_wanderer(app, &nav_ws(), home().offset(START), KEY, 11);
    let now = GameTime::from(GameInstant::from_minutes(8 * 60));
    let mut stack = DirectiveStack::new(ActorKey(KEY), now);
    let mut events = Vec::new();
    let here = Location::new(nav_ws(), home().offset(START));
    stack.push(DirectiveSpec::new(DirectiveKind::StayNear { home: here, radius: 3.0 }, DirectiveSource::Record).repeating(), now, &MorrowindPolicy, &mut events);
    let to = DirectiveKind::GoTo(Location::new(nav_ws(), home().offset(GOAL)));
    stack.push(DirectiveSpec::new(to, DirectiveSource::Script), now, &MorrowindPolicy, &mut events);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(KEY)), DirectiveDrive::default()));
    e
}

/// The feet's distance from the closed leaf's plane, + on the swing side (-Z).
fn side(app: &App, e: Entity) -> f32 {
    let feet = app.world().get::<Mover>(e).unwrap().loco.position;
    -home().offset(DOOR_AT).delta_f32(feet).z
}

fn radius(app: &App, e: Entity) -> f32 {
    app.world().get::<Mover>(e).unwrap().params.radius
}

fn phase(app: &App, e: Entity) -> Option<PassPhase> {
    app.world().get::<WalkerDoorPass>(e).map(WalkerDoorPass::phase)
}

fn door_state(app: &App) -> sf_interaction_bevy::sf_interaction::DoorState {
    app.world().resource::<Doors>().get(DOOR).unwrap().state
}

fn holds(app: &App) -> bool {
    app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(ActorKey(KEY))).is_some()
}

#[test]
fn a_walker_claims_waits_clear_opens_passes_and_the_door_closes_behind_it() {
    let mut app = app();
    let e = spawn_walker(&mut app);
    let slot = SlotRef { placement: DOOR, slot: 0 };
    let mut claimed = false;
    let mut nearest_shut = f32::INFINITY;
    let mut passed_at = None;
    for tick in 0..20 * HZ {
        app.update();
        let s = side(&app, e);
        let state = door_state(&app);
        if state.is_moving() || !state.open {
            // While the leaf is shut or swinging the walker is never on it or past it.
            if passed_at.is_none() {
                nearest_shut = nearest_shut.min(s);
            }
        }
        let claims = &app.world().resource::<InteractionClaims>().0;
        claimed |= claims.claim_on(slot).is_some_and(|c| c.user == UserKey::Actor(ActorKey(KEY)));
        if passed_at.is_none() && s < -radius(&app, e) && phase(&app, e).is_none() {
            passed_at = Some(tick);
        }
        if passed_at.is_some() && !state.open && !state.is_moving() {
            break;
        }
    }
    let seen = app.world().resource::<Seen>();
    assert!(claimed, "the walker never claimed the doorway");
    assert_eq!(seen.activated.len(), 1, "the door was not opened exactly once: {:?}", seen.activated);
    assert!(seen.refused.is_empty());
    assert!(passed_at.is_some(), "the walker never passed (side {} m, phase {:?})", side(&app, e), phase(&app, e));
    assert!(nearest_shut >= LEAF_M, "the walker came {nearest_shut} m from the shut or swinging leaf (inside its 1 m arc)");
    let state = door_state(&app);
    // The close-behind arms only on the opener's release.
    assert!(!state.open && !state.is_moving(), "the door did not close behind the walker");
    assert!(!holds(&app), "the doorway is still held after the pass");
    assert!(side(&app, e) < 0.0, "the walker went back");
}

#[test]
fn a_refused_door_is_never_activated_and_the_pass_retries() {
    let mut app = app();
    app.world_mut().insert_resource(NpcRefusedDoors(std::iter::once(DOOR).collect()));
    let e = spawn_walker(&mut app);
    let mut nearest = f32::INFINITY;
    for _ in 0..12 * HZ {
        app.update();
        nearest = nearest.min(side(&app, e));
    }
    let seen = app.world().resource::<Seen>();
    assert!(seen.activated.is_empty(), "a refused door was activated");
    // Refused, then retried after the 5 s `repick_s`: at least two refusals in 12 s.
    assert!(seen.refused.len() >= 2, "refusals {:?}", seen.refused);
    assert!(seen.refused.iter().all(|r| r.actor == ActorKey(KEY) && r.door == DOOR));
    assert!(!door_state(&app).open);
    assert!(!holds(&app), "a refused pass holds the doorway");
    assert!(nearest >= LEAF_M, "the walker came {nearest} m from the refused door");
}

#[test]
fn a_door_a_gate_keeps_shut_fails_as_refused() {
    let mut app = app();
    app.world_mut().resource_mut::<Locked>().0 = true;
    let e = spawn_walker(&mut app);
    for _ in 0..10 * HZ {
        app.update();
    }
    let seen = app.world().resource::<Seen>();
    assert!(!seen.activated.is_empty(), "the walker never tried the door");
    assert!(!seen.refused.is_empty(), "a door that stayed shut did not fail the pass");
    assert!(!door_state(&app).open);
    assert!(side(&app, e) >= LEAF_M, "the walker stands {} m from the shut door", side(&app, e));
}

/// Whether the umbrella of `ai.run` runs (the harness has no `AiPlugin`).
#[derive(Resource)]
struct Thinks(bool);

/// `ai.run off` on the tick a walker asks for the door: the claim's answer is said to nobody and is gone when the thinking goes on.
/// It goes through all the same, with the claim it was granted.
#[test]
fn an_answer_said_while_nobody_thinks_does_not_leave_it_at_the_door() {
    let mut app = app();
    app.insert_resource(Thinks(true)).configure_sets(FixedUpdate, sf_ai_bevy::AiThinkSystems.run_if(|t: Res<Thinks>| t.0));
    let e = spawn_walker(&mut app);
    assert!((0..10 * HZ).any(|_| {
        app.update();
        phase(&app, e) == Some(PassPhase::Asking)
    }), "it never asked");
    app.world_mut().resource_mut::<Thinks>().0 = false;
    for _ in 0..10 {
        app.update();
    }
    assert!(app.world().resource::<Messages<ClaimAnswered>>().is_empty(), "the answer is still there to read");
    app.world_mut().resource_mut::<Thinks>().0 = true;
    assert_eq!(phase(&app, e), Some(PassPhase::Asking));
    let passed = (0..25 * HZ).any(|_| {
        app.update();
        side(&app, e) < -radius(&app, e) && phase(&app, e).is_none()
    });
    assert!(passed, "it waits at the door (phase {:?})", phase(&app, e));
    app.update();
    app.update();
    assert!(!holds(&app), "the doorway is still held");
}

/// BG-408: a walker that stands in the leaf's arc when its way leads through the shut door walks out of it before it opens
/// (a leaf waits for whoever stands in its path, so it would wait for its own opener for good).
#[test]
fn a_walker_inside_the_arc_steps_out_before_it_opens() {
    let mut app = app();
    let e = spawn_walker(&mut app);
    let near = home().offset(Vec3::new(0.0, 0.0, -0.6));
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = near;
    let mut nearest_swinging = f32::INFINITY;
    for _ in 0..20 * HZ {
        app.update();
        let s = side(&app, e);
        if s < 0.0 {
            break;
        }
        if door_state(&app).is_moving() {
            nearest_swinging = nearest_swinging.min(s);
        }
    }
    assert!(side(&app, e) < 0.0, "never passed (side {} m, phase {:?})", side(&app, e), phase(&app, e));
    assert!(nearest_swinging.is_finite() && nearest_swinging >= LEAF_M, "{nearest_swinging} m from the swinging leaf");
    assert_eq!(app.world().resource::<Seen>().activated.len(), 1);
}

/// BG-408: a door somebody else opens toward a walker sends it out of the arc.
#[test]
fn a_walker_makes_way_for_a_door_somebody_else_opens() {
    let mut app = app();
    let e = spawn_wanderer(&mut app, &nav_ws(), home().offset(Vec3::new(0.0, 0.0, -0.6)), KEY, 11);
    app.world_mut().entity_mut(e).insert(AiActor(ActorKey(KEY)));
    app.world_mut().write_message(ActivateCommand {
        user: UserKey::Actor(ActorKey(77)),
        actor: Handle(77),
        target: DOOR,
        verb: Some(VERB_OPEN),
        slot: None,
        priority: 1,
        tags: Default::default(),
    });
    for _ in 0..2 * HZ {
        app.update();
    }
    assert!(door_state(&app).open);
    assert!(side(&app, e) >= LEAF_M, "still {} m from the plane", side(&app, e));
}

/// BG-408, BG-428: a fighter (no `Mover`, combat moves it) in the arc is steered out of it, and let go once the leaf rests.
#[test]
fn a_fighter_is_steered_out_of_a_swinging_leafs_arc_and_let_go() {
    use sf_combat_bevy::npc::{NpcEngage, NpcSteer};
    let mut app = app();
    let e = spawn_wanderer(&mut app, &nav_ws(), home().offset(Vec3::new(0.0, 0.0, -0.6)), KEY, 11);
    let m = app.world().get::<Mover>(e).unwrap();
    let body = sf_action_bevy::ActionBody::new(m.loco.clone(), m.params, m.frame_origin);
    let idle = sf_action::ActionState::new(sf_action::RuleKey::of("loco"));
    let fighter = sf_action_bevy::ActionCharacter::new(sf_action::CharacterId(1), idle, sf_action::CharacterParams::default());
    app.world_mut().entity_mut(e).remove::<Mover>().insert((AiActor(ActorKey(KEY)), body, fighter));
    app.world_mut().write_message(ActivateCommand {
        user: UserKey::Actor(ActorKey(77)),
        actor: Handle(77),
        target: DOOR,
        verb: Some(VERB_OPEN),
        slot: None,
        priority: 1,
        tags: Default::default(),
    });
    let mut steered = None;
    for _ in 0..2 * HZ {
        app.update();
        steered = steered.or(app.world().get::<NpcSteer>(e).copied());
    }
    let to = steered.expect("never steered out").to;
    assert!(-home().offset(DOOR_AT).delta_f32(to).z >= LEAF_M, "steered to {to:?}, inside the arc");
    assert!(!door_state(&app).is_moving(), "no body here holds the leaf");
    assert!(app.world().get::<NpcSteer>(e).is_none() && app.world().get::<NpcEngage>(e).is_none(), "let go");
}

/// A creature without hands or weapons opens no doors.
#[test]
fn an_animal_never_opens_a_door() {
    let mut app = app();
    let id = RecordId::new("made_up_rat");
    let mut db = sf_records::RecordDb::new();
    db.register::<tes3::esp::Npc>(mw_actors::NPC_KIND).expect("npc kind");
    db.register::<tes3::esp::Creature>(mw_actors::CREATURE_KIND).expect("creature kind");
    let esm = db.add_source("made_up.esm", &[]);
    db.define(esm, id.clone(), tes3::esp::Creature { id: id.as_str().to_owned(), ..Default::default() }).expect("creature");
    app.insert_resource(WalkerContent { db: Arc::new(db), min_walk: 1.0, max_walk: 2.0, idle_mult: 1.0 });
    let e = spawn_walker(&mut app);
    app.world_mut().entity_mut(e).insert(Character::record("CREA", id));
    for _ in 0..10 * HZ {
        app.update();
    }
    assert!(app.world().resource::<Seen>().activated.is_empty(), "it opened the door");
    assert!(!door_state(&app).open);
}
