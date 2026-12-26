//! The rules of [`crate::performer`] on the walker host: what the hands ask for at each thing they do, the hosts' order on
//! the fixed tick, and a greeting of a body that a seat or a use has (on the activities' harness, [`super::activity_tests`]).

use std::f32::consts::FRAC_PI_2;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{IntoSystemSet, Schedules};
use bevy_math::Vec3;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action_bevy::ActionBody;
use sf_ai::{DirectiveKind, DirectiveSource, PerceptTarget, SlotWant, Stimulus};
use sf_ai_bevy::{AiAwareness, AiPerceptClock, AiPerceptionSettings};
use sf_controller::Locomotion;
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::WorldPos;
use sf_interaction_bevy::ActiveUse;
use sf_interaction_bevy::sf_interaction::object_use::Hands;
use sf_interaction_bevy::sf_interaction::performer::{Channel, Channels, Strength};
use sf_records::RecordId;
use sf_world::Location;

use super::activity_tests::{CUP_AT, NPC, push_from, room, sitter, tavern, until};
use super::drive_tests::{app_with, home, nav_ws};
use super::greeting_tests::{hello_sheet, hello_table_and_voice};
use super::slot_use_tests::{HZ, using};
use crate::greeting::{GreetSystems, Greeting};
use sf_people_bevy::npc_hold::{HoldProp, UseHeld};
use sf_people_bevy::performer::{HandsAt, HostSystems, Part, UseStage, WalkerBody, displace, hands_ask};
use crate::performer::ask_hands;
use sf_people_bevy::slot_use::ask_slots;
use crate::reaction::ReactionSystems;

/// The player beside or behind the NPC, within its Hello's reach and past the 60 degrees that make a free body turn.
const BESIDE_M: f32 = 1.5;

#[test]
fn what_the_hands_ask_for() {
    const L: Channels = Channels::HAND_L;
    const R: Channels = Channels::HAND_R;
    const BOTH: Channels = Channels::HANDS;
    const POSE: Channels = Channels::POSE;
    const GAZE: Channels = Channels::GAZE;
    const NONE: Channels = Channels::NONE;
    let free = HandsAt::default();
    let held = HandsAt { holds: true, ..free };
    let at = |run, hands, in_hand| HandsAt { run: Some(run), record: Some((hands, in_hand)), ..held };
    let works = UseStage::Works;
    let table = [
        ("nothing", free, None),
        ("a held prop", held, Some((NONE, R))),
        ("a held prop, left-handed", HandsAt { left_handed: true, ..held }, Some((NONE, L))),
        ("a plain carry", at(UseStage::Carry, Hands::Either, true), Some((NONE, R))),
        ("a carry in both hands", at(UseStage::Carry, Hands::Both, true), Some((NONE, BOTH))),
        ("a carry of what is gone", HandsAt { holds: false, ..at(UseStage::Carry, Hands::Either, true) }, Some((R, R))),
        ("the align before a use", HandsAt { aligning: true, ..free }, Some((NONE, R.and(POSE)))),
        ("a carry that aligns", HandsAt { aligning: true, ..at(UseStage::Carry, Hands::Either, true) }, Some((NONE, R.and(POSE)))),
        ("a drink", at(works, Hands::Either, true), Some((R.and(GAZE), R.and(POSE).and(GAZE)))),
        ("a left-handed drink", HandsAt { left_handed: true, ..at(works, Hands::Either, true) }, Some((L.and(GAZE), L.and(POSE).and(GAZE)))),
        ("a use of the left hand", at(works, Hands::Left, true), Some((L.and(GAZE), L.and(POSE).and(GAZE)))),
        ("a use of the right hand, left-handed", HandsAt { left_handed: true, ..at(works, Hands::Right, true) }, Some((R.and(GAZE), R.and(POSE).and(GAZE)))),
        ("a chair pulled out", HandsAt { holds: false, ..at(works, Hands::Both, false) }, Some((BOTH.and(GAZE), BOTH.and(POSE)))),
        ("a use whose record is gone", HandsAt { record: None, ..at(works, Hands::Both, true) }, Some((R, R.and(POSE)))),
        ("a put-down that plays on", HandsAt { holds: false, ..at(UseStage::PlaysOn, Hands::Either, true) }, Some((R, R.and(POSE)))),
        ("one of both hands", HandsAt { holds: false, ..at(UseStage::PlaysOn, Hands::Both, true) }, Some((BOTH, BOTH.and(POSE)))),
    ];
    for (name, at, want) in table {
        assert_eq!(hands_ask(at), want.map(|(needs, keeps)| displace(needs, keeps)), "{name}");
    }
}

/// Whether the game's fixed tick always runs `first` before `then`: a system between them the other way round closes a
/// circle, which no schedule builds.
fn before<A, B>(first: impl IntoSystemSet<A>, then: impl IntoSystemSet<B>) -> bool {
    let mut app = app_with(|_| {});
    let mut tick = app.world_mut().resource_mut::<Schedules>().remove(FixedUpdate).expect("the game's fixed tick");
    tick.add_systems((|| {}).after(then).before(first));
    tick.initialize(app.world_mut()).is_err()
}

#[test]
fn the_hosts_run_in_the_documented_order() {
    use crate::{directive_drive, lamp_round};
    use sf_people_bevy::activity::{self, WalkerActivity};
    use sf_people_bevy::errand;
    use sf_people_bevy::slot_use;
    use crate::walkers::Walker;
    assert!(before(ReactionSystems::React, ask_hands));
    assert!(before(ask_hands, GreetSystems::Decide));
    assert!(before(GreetSystems::Apply, sf_people_bevy::directive_drive::drive_directives::<directive_drive::MwRoutines>));
    assert!(before(sf_people_bevy::directive_drive::drive_directives::<directive_drive::MwRoutines>, activity::drive_activities::<Walker, directive_drive::PackageEnds>));
    assert!(before(activity::drive_activities::<Walker, directive_drive::PackageEnds>, slot_use::drive_slot_uses::<Walker, WalkerActivity>));
    assert!(before(slot_use::drive_slot_uses::<Walker, WalkerActivity>, ask_slots));
    assert!(before(ask_slots, lamp_round::drive_lamp_uses));
    assert!(before(lamp_round::drive_lamp_uses, errand::start_errands));
    assert!(before(errand::start_errands, errand::drive_errands::<Walker, crate::reaction::Reaction>));
    assert!(before(errand::drive_errands::<Walker, crate::reaction::Reaction>, HostSystems::Gesture));
    assert!(before(HostSystems::Gesture, super::drive));
    assert!(!before(super::drive, ask_slots), "the check tells an order from none");
}

fn body(app: &App, npc: Entity) -> &WalkerBody {
    app.world().get::<WalkerBody>(npc).expect("a body")
}

fn greeting(app: &App, npc: Entity) -> &Greeting {
    app.world().get::<Greeting>(npc).expect("every AI actor with a mover greets")
}

/// `npc` has a Hello and a voice to say it; the player's body, far away.
fn player_for(app: &mut App, npc: Entity) -> Entity {
    hello_table_and_voice(app, true);
    let sheet = hello_sheet(app, NPC, 30.0);
    app.world_mut().entity_mut(npc).insert(sheet);
    let far = home().offset(Vec3::new(0.0, 0.0, 25.0));
    app.world_mut().spawn((PlayerBody, ActionBody::new(Locomotion::new(far, 0.0), MoverParams::default(), WorldPos::ORIGIN))).id()
}

/// One tick with the player at `offset` from `npc`, in its plain view.
pub(super) fn meet(app: &mut App, player: Entity, npc: Entity, offset: Vec3) {
    let at = app.world().get::<Mover>(npc).unwrap().loco.position.offset(offset);
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.position = at;
    let now = app.world().resource::<AiPerceptClock>().clock();
    let cfg = app.world().resource::<AiPerceptionSettings>().awareness;
    let sight = Stimulus::Sight { target: PerceptTarget::Player(HOST_KEY), gain: 0.01, pos: at, velocity: Vec3::ZERO, concerned: false };
    let _ = app.world_mut().get_mut::<AiAwareness>(npc).unwrap().0.apply(&cfg, &sight, now);
    app.update();
}

/// A sitter greets with its voice and its head; the seat keeps the body.
#[test]
fn a_greeting_of_a_sitter_leaves_it_in_its_seat() {
    let (mut app, _) = room("");
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    let player = player_for(&mut app, npc);
    let seat = DirectiveKind::UseNear { place: Location::new(nav_ws(), home()), radius: 10.0, want: SlotWant { all: vec!["seat".to_owned()] } };
    push_from(&mut app, NPC, seat, DirectiveSource::Schedule);
    assert!(until(&mut app, 30, |app| using(app, npc).is_some()), "never sat");
    for _ in 0..HZ {
        app.update();
    }
    let feet = |app: &App| app.world().get::<Mover>(npc).map(|m| (m.loco.position, m.loco.motion.yaw)).unwrap();
    let (slot, (at, yaw)) = (using(&app, npc), feet(&app));
    let beside = Vec3::X * BESIDE_M;
    let greets = (0..2 * HZ).any(|_| {
        meet(&mut app, player, npc, beside);
        greeting(&app, npc).in_progress()
    });
    assert!(greets, "{:?}", greeting(&app, npc));
    for tick in 0..HZ {
        meet(&mut app, player, npc, beside);
        let (g, b) = (greeting(&app, npc), body(&app, npc));
        assert!(g.in_progress() && !g.holds() && g.action().turn_to.is_none(), "tick {tick}: {g:?}");
        assert_eq!([Channel::Mouth, Channel::Gaze, Channel::Pose].map(|c| b.driver(c)), [Some(Part::Greeting), Some(Part::Greeting), Some(Part::Slot)]);
        assert_eq!(using(&app, npc), slot, "tick {tick}");
        let (now, turned) = feet(&app);
        assert!(at.delta_f32(now).length() < 1e-3 && (turned - yaw).abs() < 1e-3, "tick {tick}: it moved in its seat");
    }
}

/// BG-625: somebody on the way to a seat is held by a talk where they are, and sits down after it.
#[test]
fn a_talk_holds_somebody_on_the_way_to_a_seat() {
    let (mut app, _) = room("");
    let npc = sitter(&mut app, NPC, Vec3::new(4.0, 0.0, 4.0));
    let player = player_for(&mut app, npc);
    let seat = DirectiveKind::UseNear { place: Location::new(nav_ws(), home()), radius: 10.0, want: SlotWant { all: vec!["seat".to_owned()] } };
    push_from(&mut app, NPC, seat, DirectiveSource::Schedule);
    let walks = |app: &App| app.world().get::<Mover>(npc).unwrap().loco.motion.velocity.with_y(0.0).length() > 0.5;
    assert!(until(&mut app, 30, |app| walks(app) && body(app, npc).asked(Part::Slot).is_some()), "never on the way");
    app.world_mut().entity_mut(npc).insert(sf_ai_bevy::AiPin(sf_ai::Pin::Dialogue));
    let feet = |app: &App| app.world().get::<Mover>(npc).unwrap().loco.position;
    let beside = feet(&app).offset(Vec3::X * BESIDE_M);
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.position = beside;
    for _ in 0..2 * HZ {
        app.update();
    }
    let at = feet(&app);
    for tick in 0..10 * HZ {
        app.update();
        let moved = at.delta_f32(feet(&app)).length();
        assert!(moved < 0.05, "tick {tick}: walked {moved} m in a talk");
    }
    app.world_mut().entity_mut(npc).remove::<sf_ai_bevy::AiPin>();
    assert!(until(&mut app, 30, |app| using(app, npc).is_some() && !body(app, npc).lends(Channels::POSE)), "never sat after the talk");
}

/// An NPC that drinks greets with its voice only: the clip has the head, and the body stays as it is under the hand.
#[test]
fn a_greeting_of_a_drinker_leaves_it_to_its_cup() {
    let Some((mut app, _, npc, cup)) = tavern("") else { return };
    let player = player_for(&mut app, npc);
    {
        // In front of the cup, the table's edge at arm's length.
        let mut mover = app.world_mut().get_mut::<Mover>(npc).unwrap();
        mover.loco.position = home().offset(Vec3::new(CUP_AT.x - 0.5, 0.0, CUP_AT.z));
        mover.loco.motion.yaw = FRAC_PI_2;
    }
    app.world_mut().write_message(HoldProp { holder: npc, prop: cup });
    let runs = |app: &App, id: &str| app.world().get::<ActiveUse>(npc).is_some_and(|a| a.use_id.as_str() == id);
    assert!(until(&mut app, 20, |app| runs(app, "tankard.carry")), "never took the cup");
    let drink = "tankard.drink";
    app.world_mut().write_message(UseHeld { holder: npc, use_id: RecordId::new(drink) });
    assert!(until(&mut app, 2, |app| runs(app, drink)), "never drank");
    let mut greeted = 0;
    for tick in 0..20 * HZ {
        let behind = app.world().get::<Mover>(npc).unwrap().loco.motion.yaw;
        meet(&mut app, player, npc, Vec3::new(-behind.sin(), 0.0, -behind.cos()) * BESIDE_M);
        if !runs(&app, drink) {
            break;
        }
        let (g, b) = (greeting(&app, npc), body(&app, npc));
        if !g.in_progress() {
            continue;
        }
        greeted += 1;
        assert!(!g.holds() && g.action().turn_to.is_none(), "tick {tick}: {g:?}");
        assert_eq!([Channel::Mouth, Channel::Gaze].map(|c| b.driver(c)), [Some(Part::Greeting), Some(Part::Hands)], "tick {tick}");
        assert_eq!(b.taken(Part::Greeting, Channel::Gaze), Some(Strength::Displace), "tick {tick}");
        assert!(!b.lends(Channels::POSE), "tick {tick}");
    }
    assert!(greeted > 0, "it never greeted while it drank: {:?}", greeting(&app, npc));
}

/// The engine's hosts find the slots, parameters and targets of our graphs by their own names.
#[test]
fn the_engines_names_are_our_graphs_names() {
    use mw_graphs::names as ours;
    use sf_people_bevy::names as engine;
    assert_eq!((engine::slots::UPPER, engine::slots::FULL), (ours::slots::UPPER, ours::slots::FULL));
    assert_eq!((engine::ik::HAND_L, engine::ik::HAND_R), (ours::ik::HAND_L, ours::ik::HAND_R));
    assert_eq!((engine::params::HAND_IK_L, engine::params::HAND_IK_R), (ours::params::HAND_IK_L, ours::params::HAND_IK_R));
    assert_eq!((engine::params::HAND_BODY_L, engine::params::HAND_BODY_R), (ours::params::HAND_BODY_L, ours::params::HAND_BODY_R));
}
