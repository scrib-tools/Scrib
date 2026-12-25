//! `AI14d` the walker host of a `UseNear` ([`sf_people_bevy::slot_use`]), headless on the wander drive's
//! harness ([`super::drive_tests`]: the real systems on the fixed tick over a flat 40 m navmesh
//! room) with the interaction shell's claim table (`InteractionPlugin`) and two chairs indexed as
//! a cell load indexes them. The bodies carry a one-clip graph whose only seat clip is the chair's
//! loop on the full-body montage slot. Exact: each NPC takes its own chair, its feet within 5 cm
//! of the slot frame, the loop playing there; a schedule window's `until` ends the use and leaves
//! no claim; a taken chair sends the next NPC to the other; a demotion mid-use leaves no claim.
//! `AI14g`: demoted and promoted while seated, the stack and serving directive never change, no
//! claim stays behind, and the promoted NPC re-picks a chair.
//! `AI14e`: a bed's user (a base whose record `sleeps`, here the made-up `cot`) is asleep while lying there, its meter refusing
//! sight, and awake once it got up or was demoted; a chair's user never sleeps.
#![allow(clippy::default_trait_access, reason = "empty verb and disabled lists: this crate has no smallvec dependency")]

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_math::{Quat, Vec3};
use mw_ai::MorrowindPolicy;
use sf_ai::slot_use::SlotPhase;
use sf_ai::{
    AwarenessBand, AwarenessConfig, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, Limit, PerceptClock,
    PerceptTarget, SlotWant, Stimulus, StimulusOutcome,
};
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiLogicalBody};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, cook_clip};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller_bevy::{Dormant, Mover};
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::sf_interaction::{
    ClipFamily, Entrance, Frame, IkTargets, InteractableDef, Occupancy, Side, SlotDef, SlotKind, SlotRef, TagFilter,
    TagId, UserKey, VerbDef,
};
use sf_interaction_bevy::{IndexChange, InteractionClaims, InteractionPlugin};
use sf_records::RecordId;
use sf_sky_bevy::GameClock;
use sf_world::{Location, PlacementId};

use super::drive_tests::{app_with, home, nav_ws, spawn_wanderer};
use crate::directive_drive::DirectiveDrive;
use sf_people_bevy::slot_use::{SeatListsRead, WalkerSlotUse};

/// Fixed ticks per second (the harness's 60 Hz).
pub(super) const HZ: usize = 60;
/// The schedule window opens at 08:00 and ends at 09:00.
const OPEN_MIN: u64 = 8 * 60;
const UNTIL_MIN: u64 = 9 * 60;
/// The chairs: A 2 m east of the place, B 4 m west (A is everyone's first pick).
const CHAIR_A: Vec3 = Vec3::new(2.0, 0.0, 0.0);
pub(super) const CHAIR_B: Vec3 = Vec3::new(-4.0, 0.0, 0.0);
/// The chair's seat height and the loop clip its family and band name.
const BAND: f32 = 0.48;
pub(super) const LOOP: &str = "seat.chair.b48.loop";
/// The bed's top height and its lie loop (a made-up family `cot.doze`, band 74).
const BED_BAND: f32 = 0.74;
pub(super) const BED_LOOP: &str = "cot.doze.b74.loop";
/// The made-up bed's base: it sleeps, its parts the slot's own set.
const COT: &str = r#"[define(kind: "sf.interact.clip_family", id: "cot", value: (base: (at: slot, sleeps: true,
    parts: (enter: [(clip: "{slot}")], loop: [(clip: "{slot}")], exit: [(clip: "{slot}")]))))]"#;
/// The host player, as a sight target.
const PLAYER: PerceptTarget = PerceptTarget::Player(mw_game_core::player::HOST_KEY);

struct OneClip(sf_anim::Clip);

impl CompileSource for OneClip {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// A walk under the full-body montage slot, with `seat_loop` as its one slot clip.
pub(super) fn asset(seat_loop: &str) -> Arc<AnimAsset> {
    asset_of(&[seat_loop], |_| {})
}

/// [`asset`] with these slot clips, every clip changed by `edit`.
pub(super) fn asset_of(slots: &[&str], edit: impl Fn(&mut sf_anim::Clip)) -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let mut clip = cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap();
    edit(&mut clip);
    // Plain quotes: a caller may put several names in one (`a", "b`).
    let slots = slots.join("\", \"");
    let ron = format!(
        r#"(nodes: {{"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "{}", input: "walk")}}, layers: [(node: "full_slot")], slot_clips: ["{slots}"])"#,
        mw_graphs::names::slots::FULL
    );
    let graph = compile_str("npc", &ron, &skeleton, &mut OneClip(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// A chair: one pose slot (`seat` / `sit`, clips `seat.chair`, band 0.48 m) at the object's
/// origin facing +Z, its front entrance 0.6 m ahead.
pub(super) fn chair() -> Arc<InteractableDef> {
    pose_def("test_chair", "seat", "sit", "seat.chair", BAND, Entrance { side: Side::Front, approach: Vec3::new(0.0, 0.0, 0.6) })
}

/// A bed: one pose slot (`cot` / `lie`, clips `cot.doze`, top 0.74 m), entered from its left side 0.8 m out.
fn bed() -> Arc<InteractableDef> {
    pose_def("test_bed", "cot", "lie", "cot.doze", BED_BAND, Entrance { side: Side::Left, approach: Vec3::new(-0.8, 0.0, 0.0) })
}

/// The harness with two beds and the [`COT`] base loaded.
fn bed_app() -> App {
    let mut app = app_of(&bed());
    app.insert_resource(test_bases(COT));
    app
}

/// One pose slot at the object's origin facing +Z, with one entrance.
pub(super) fn pose_def(id: &str, family: &str, verb: &str, clips: &str, band: f32, entrance: Entrance) -> Arc<InteractableDef> {
    let slot = SlotDef {
        kind: SlotKind::Pose { family: TagId::of(family) },
        local: Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY },
        band,
        verb: VerbDef { verb: TagId::of(verb), priority: 10, requires: TagFilter::default() },
        entrances: std::iter::once(entrance).collect(),
        clips: ClipFamily(clips.to_owned()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    };
    Arc::new(InteractableDef {
        id: RecordId::new(id),
        slots: vec![slot],
        verbs: Default::default(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    })
}

fn chair_at(offset: Vec3) -> Vec3 {
    home().offset(offset).to_f64().as_vec3()
}

fn slot(placement: u128) -> SlotRef {
    SlotRef { placement: PlacementId(placement), slot: 0 }
}

/// The harness with the claim table, the clock at 08:00 and chairs A (placement 1) and B (2).
fn app() -> App {
    app_of(&chair())
}

/// The harness with the claim table, the clock at 08:00 and `def` placed at A (placement 1) and
/// B (2).
fn app_of(def: &Arc<InteractableDef>) -> App {
    chairs_app(def, |_| {})
}

/// [`app_of`] with `extra` run on the app before its plugins build (`AI14h`: the console).
pub(super) fn chairs_app(def: &Arc<InteractableDef>, extra: impl FnOnce(&mut App)) -> App {
    let mut app = app_with(|app| {
        app.add_plugins(InteractionPlugin).insert_resource(GameClock::new(GameInstant::from_minutes(OPEN_MIN), 1.0));
        extra(app);
    });
    for (placement, offset) in [(1, CHAIR_A), (2, CHAIR_B)] {
        let owner = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(IndexChange::Insert {
            placement: PlacementId(placement),
            def: def.clone(),
            object: Frame { translation: chair_at(offset), rotation: Quat::IDENTITY },
            owner,
            disabled: Default::default(),
        });
    }
    app.update();
    app
}

/// A wanderer at `at` with a body, its stack: the record wander, then a schedule `UseNear` of the
/// chairs (10 m around home) until 09:00.
fn spawn_user(app: &mut App, key: u128, at: Vec3) -> Entity {
    spawn_user_of(app, key, at, "seat", LOOP)
}

/// [`spawn_user`] wanting slots tagged `want`, its body's one slot clip `seat_loop`; every user
/// carries an awareness meter.
fn spawn_user_of(app: &mut App, key: u128, at: Vec3, want: &str, seat_loop: &str) -> Entity {
    let e = spawn_wanderer(app, &nav_ws(), home().offset(at), key, 7 + u64::try_from(key).unwrap());
    let body = app.world_mut().spawn(Animator::new(asset(seat_loop))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(body);
    let now = GameTime::from(GameInstant::from_minutes(OPEN_MIN));
    let mut stack = DirectiveStack::new(ActorKey(key), now);
    let mut events = Vec::new();
    let here = Location::new(nav_ws(), home());
    let wander = DirectiveKind::StayNear { home: here.clone(), radius: 3.0 };
    stack.push(DirectiveSpec::new(wander, DirectiveSource::Record).repeating(), now, &MorrowindPolicy, &mut events);
    let use_near = DirectiveKind::UseNear { place: here, radius: 10.0, want: SlotWant { all: vec![want.to_owned()] } };
    let until = Limit::Until(GameTime::from(GameInstant::from_minutes(UNTIL_MIN)));
    stack.push(DirectiveSpec::new(use_near, DirectiveSource::Schedule).limit(until), now, &MorrowindPolicy, &mut events);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(key)), DirectiveDrive::default(), AiAwareness::default()));
    e
}

fn asleep(app: &App, e: Entity) -> bool {
    app.world().get::<AiAwareness>(e).unwrap().0.asleep()
}

/// Shows the player to `e` at full gain, 2 m away: what its meter did with the sight.
fn show_player(app: &mut App, e: Entity) -> StimulusOutcome {
    let cfg = AwarenessConfig::default();
    let sight = Stimulus::Sight { target: PLAYER, gain: 1.0e3, pos: home().offset(Vec3::new(0.0, 0.0, 2.0)), velocity: Vec3::ZERO, concerned: true };
    let mut meter = app.world_mut().get_mut::<AiAwareness>(e).unwrap();
    meter.0.apply(&cfg, &sight, PerceptClock::new(1, 1.0 / 60.0))
}

fn phase(app: &App, e: Entity) -> Option<SlotPhase<SlotRef>> {
    app.world().get::<WalkerSlotUse>(e).map(WalkerSlotUse::phase)
}

pub(super) fn using(app: &App, e: Entity) -> Option<SlotRef> {
    match phase(app, e) {
        Some(SlotPhase::Using(s)) => Some(s),
        _ => None,
    }
}

pub(super) fn held(app: &App, key: u128) -> bool {
    app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(ActorKey(key))).is_some()
}

/// Planar distance from the feet to the slot frame of `s`.
fn off_frame(app: &App, e: Entity, s: SlotRef) -> f32 {
    let at = if s == slot(1) { CHAIR_A } else { CHAIR_B };
    let feet = app.world().get::<Mover>(e).unwrap().loco.position;
    feet.delta_f32(home().offset(at)).with_y(0.0).length()
}

/// Whether the body's full-body montage slot plays the chair's loop.
fn loop_plays(app: &App, e: Entity) -> bool {
    let body = app.world().get::<Mover>(e).unwrap().animator.unwrap();
    let a = app.world().get::<Animator>(body).unwrap();
    let Some(full) = a.asset.graph.slot(mw_graphs::names::slots::FULL) else { return false };
    a.instance.montage(full).is_some()
}

/// Runs until every one of `es` is using a slot (or `secs` pass); the tick it happened.
pub(super) fn run_until_seated(app: &mut App, es: &[Entity], secs: usize) -> Option<usize> {
    for tick in 0..secs * HZ {
        app.update();
        for &e in es {
            let feet = app.world().get::<Mover>(e).unwrap().loco.position;
            assert!(home().delta_f32(feet).is_finite(), "tick {tick}: NaN feet");
            assert!(home().delta_f32(feet).y.abs() < 0.5, "tick {tick}: left the floor");
        }
        if es.iter().all(|&e| using(app, e).is_some()) {
            return Some(tick);
        }
    }
    None
}

#[test]
fn two_npcs_take_the_two_chairs_hold_the_loop_and_release_at_until() {
    let mut app = app();
    let one = spawn_user(&mut app, 1, Vec3::new(0.0, 0.0, 1.0));
    let two = spawn_user(&mut app, 2, Vec3::new(0.0, 0.0, -1.0));
    run_until_seated(&mut app, &[one, two], 30).expect("both NPCs never sat");
    let (a, b) = (using(&app, one).unwrap(), using(&app, two).unwrap());
    assert_ne!(a, b, "two NPCs on one chair");
    for (e, s) in [(one, a), (two, b)] {
        // Hold a second: pinned on the frame, the loop playing, the wander paused.
        for _ in 0..HZ {
            app.update();
        }
        assert_eq!(using(&app, e), Some(s));
        assert!(off_frame(&app, e, s) <= 0.05, "{} m off the slot frame", off_frame(&app, e, s));
        assert!(loop_plays(&app, e), "the seated loop is not playing");
        assert!(app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved(), "the wander is not paused while seated");
        assert!(!asleep(&app, e), "a chair's user fell asleep");
    }
    assert!(held(&app, 1) && held(&app, 2));

    // 09:01: the window ended; both get up, release and run the wander again.
    app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
    for _ in 0..3 * HZ {
        app.update();
    }
    for (key, e, s) in [(1, one, a), (2, two, b)] {
        assert_eq!(phase(&app, e), None, "the use is still there");
        assert!(!held(&app, key), "a claim is left behind");
        assert!(off_frame(&app, e, s) > 0.3, "still on the chair");
        assert!(!loop_plays(&app, e), "the loop still plays");
        assert!(!app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved());
    }
    let claims = &app.world().resource::<InteractionClaims>().0;
    assert!(claims.claim_on(a).is_none() && claims.claim_on(b).is_none());
}

/// Who sits looks nothing up of what seats its body has clips for: that is asked at a pick and on the way in.
#[test]
fn who_sits_looks_up_no_seats() {
    let mut app = app();
    let read = |app: &App| app.world().resource::<SeatListsRead>().0;
    spawn_wanderer(&mut app, &nav_ws(), home(), 3, 10);
    let sitters = [spawn_user(&mut app, 1, Vec3::new(0.0, 0.0, 1.0)), spawn_user(&mut app, 2, Vec3::new(0.0, 0.0, -1.0))];
    run_until_seated(&mut app, &sitters, 30).expect("both NPCs never sat");
    let picked = read(&app);
    assert!((4..20).contains(&picked), "a pick and a way in each, not every tick of the walk: {picked}");
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(read(&app) - picked, 0, "looked up while they sit");
    assert!(sitters.iter().all(|e| using(&app, *e).is_some() && loop_plays(&app, *e)), "they sit on");
}

#[test]
fn a_taken_chair_sends_the_next_npc_to_the_other() {
    let mut app = app();
    let first = spawn_user(&mut app, 1, Vec3::new(0.0, 0.0, 1.0));
    run_until_seated(&mut app, &[first], 30).expect("the first NPC never sat");
    assert_eq!(using(&app, first), Some(slot(1)), "chair A is the nearer one");
    let second = spawn_user(&mut app, 2, Vec3::new(0.0, 0.0, -1.0));
    run_until_seated(&mut app, &[second], 30).expect("the second NPC never sat");
    assert_eq!(using(&app, second), Some(slot(2)), "the second NPC went to the free chair");
    assert_eq!(using(&app, first), Some(slot(1)), "the first NPC kept its chair");
}

#[test]
fn a_demotion_mid_use_leaves_no_claim() {
    let mut app = app();
    let e = spawn_user(&mut app, 1, Vec3::new(0.0, 0.0, 1.0));
    run_until_seated(&mut app, &[e], 30).expect("the NPC never sat");
    assert!(held(&app, 1));
    // Out of the processing range (`Dormant`): the tier-0 Enter demotes it (`AiLogicalBody`).
    app.world_mut().entity_mut(e).insert(Dormant);
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().entity(e).contains::<AiLogicalBody>(), "the dormant body was not demoted");
    assert_eq!(phase(&app, e), None, "a tier-0 body keeps its use");
    assert!(!held(&app, 1), "the demoted NPC still holds its chair");
    assert!(app.world().resource::<InteractionClaims>().0.claim_on(slot(1)).is_none());
    assert!(!app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved());
}

/// `key`'s directives (id and spec, top first) and the one it serves.
fn stack_of(app: &App, key: u128) -> (Vec<(DirectiveId, DirectiveSpec)>, Option<DirectiveId>) {
    let stack = app.world().resource::<AiDirectives>().get(ActorKey(key)).expect("a stack");
    (stack.iter().map(|d| (d.id, d.spec.clone())).collect(), stack.serving().map(|d| d.id))
}

/// `AI14g` tier invariance (ai-slots.md section 6): demoted while seated and promoted again, the
/// NPC keeps the same stack and serving directive (the schedule's `UseNear`) at every step, holds
/// no claim while it has no body, and re-picks a chair once promoted.
#[test]
fn demoted_and_promoted_while_seated_keeps_its_stack_and_re_picks() {
    let mut app = app();
    let e = spawn_user(&mut app, 1, Vec3::new(0.0, 0.0, 1.0));
    run_until_seated(&mut app, &[e], 30).expect("the NPC never sat");
    let before = stack_of(&app, 1);
    let serving = before.1.expect("a serving directive");
    assert!(matches!(before.0.iter().find(|(id, _)| *id == serving).map(|(_, s)| &s.kind), Some(DirectiveKind::UseNear { .. })));
    assert!(held(&app, 1));

    // Demoted (out of the processing range): no claim, no use, the same stack, for a second at tier 0.
    app.world_mut().entity_mut(e).insert(Dormant);
    for tick in 0..HZ {
        app.update();
        if tick < 2 {
            continue;
        }
        assert!(app.world().entity(e).contains::<AiLogicalBody>(), "tick {tick}: not demoted");
        assert_eq!(phase(&app, e), None, "tick {tick}: a tier-0 body keeps its use");
        assert!(!held(&app, 1), "tick {tick}: a claim is left behind");
        assert_eq!(stack_of(&app, 1), before, "tick {tick}: the stack changed at tier 0");
    }
    assert!(app.world().resource::<InteractionClaims>().0.claim_on(slot(1)).is_none());

    // Promoted (back in range, unseen): the same stack, and the first serve re-picks a chair.
    app.world_mut().entity_mut(e).remove::<Dormant>();
    for _ in 0..10 {
        app.update();
        if !app.world().entity(e).contains::<AiLogicalBody>() {
            break;
        }
    }
    assert!(!app.world().entity(e).contains::<AiLogicalBody>(), "never promoted");
    assert_eq!(stack_of(&app, 1), before, "the stack changed on promotion");
    run_until_seated(&mut app, &[e], 30).expect("the promoted NPC never sat again");
    let s = using(&app, e).unwrap();
    assert!(held(&app, 1), "seated without a claim");
    assert!(off_frame(&app, e, s) <= 0.05, "{} m off the slot frame", off_frame(&app, e, s));
    assert_eq!(stack_of(&app, 1), before, "the stack changed by the re-pick");
}

#[test]
fn a_bed_user_sleeps_refusing_sight_and_wakes_when_it_gets_up() {
    let mut app = bed_app();
    let e = spawn_user_of(&mut app, 1, Vec3::new(0.0, 0.0, 1.0), "cot", BED_LOOP);
    assert!(!asleep(&app, e), "asleep before the bed");
    run_until_seated(&mut app, &[e], 30).expect("the NPC never lay down");
    let s = using(&app, e).unwrap();
    assert!(asleep(&app, e), "lying in the bed but awake");
    // A second later: still lying there, asleep, the loop playing.
    for _ in 0..HZ {
        app.update();
    }
    assert_eq!(using(&app, e), Some(s));
    assert!(asleep(&app, e), "woke while lying there");
    assert!(loop_plays(&app, e), "the lie loop is not playing");
    // Asleep: the player in plain sight raises nothing.
    assert_eq!(show_player(&mut app, e), StimulusOutcome::Asleep);
    assert_eq!(app.world().get::<AiAwareness>(e).unwrap().0.band(PLAYER), AwarenessBand::Unaware);

    // 09:01: the window ended; it gets up awake and releases the bed.
    app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
    for _ in 0..3 * HZ {
        app.update();
    }
    assert_eq!(phase(&app, e), None, "the use is still there");
    assert!(!held(&app, 1), "a claim is left behind");
    assert!(!asleep(&app, e), "got up asleep");
    assert_ne!(show_player(&mut app, e), StimulusOutcome::Asleep, "awake but still refusing sight");
}

#[test]
fn a_demoted_sleeper_wakes() {
    let mut app = bed_app();
    let e = spawn_user_of(&mut app, 1, Vec3::new(0.0, 0.0, 1.0), "cot", BED_LOOP);
    run_until_seated(&mut app, &[e], 30).expect("the NPC never lay down");
    assert!(asleep(&app, e));
    app.world_mut().entity_mut(e).insert(Dormant);
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().entity(e).contains::<AiLogicalBody>(), "the dormant body was not demoted");
    assert_eq!(phase(&app, e), None, "a tier-0 body keeps its use");
    assert!(!asleep(&app, e), "the demoted NPC is still asleep");
}

/// A made-up kind of base (`kneel` at a shrine) is one record and its clip: the record's loop names a clip outside the
/// slot's own clip set, and that is what the body holds. Without the record the body has no clip for the slot.
#[test]
fn a_new_base_is_a_record_and_its_clip() {
    const KNEEL: &str = r#"[define(kind: "sf.interact.clip_family", id: "kneel", value: (base: (at: slot,
        parts: (loop: [(clip: "kneel.shrine.hold"), (clip: "kneel.shrine.other", weight: 3.0)]))))]"#;
    let shrine = pose_def("test_shrine", "kneel", "kneel", "kneel.shrine", 0.0, Entrance { side: Side::Front, approach: Vec3::new(0.0, 0.0, 0.6) });
    let mut app = app_of(&shrine);
    app.insert_resource(test_bases(KNEEL));
    let e = spawn_user_of(&mut app, 1, Vec3::new(0.0, 0.0, 1.0), "kneel", "kneel.shrine.hold");
    run_until_seated(&mut app, &[e], 30).expect("never knelt");
    for _ in 0..HZ {
        app.update();
    }
    assert!(loop_plays(&app, e), "the record's loop is not playing");
    assert!(!asleep(&app, e), "a base that does not sleep slept");

    let mut bare = app_of(&shrine);
    let e = spawn_user_of(&mut bare, 1, Vec3::new(0.0, 0.0, 1.0), "kneel", "kneel.shrine.hold");
    assert_eq!(run_until_seated(&mut bare, &[e], 5), None, "knelt with no base record naming the clip");
}

/// Test data: the bases (`sf.interact.clip_family` records) of `text` as the shell loads them.
pub(crate) fn test_bases(text: &str) -> sf_interaction_bevy::ObjectUseData {
    let mut db = sf_records::RecordDb::new();
    sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let out = sf_records::apply_record_file(&mut db, source, text, sf_records::RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let mut data = sf_interaction_bevy::ObjectUseData::default();
    data.rebuild(&db, &sf_interaction_bevy::sf_interaction::data::Vocabulary::default());
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    data
}
