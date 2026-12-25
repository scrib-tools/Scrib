//! Activities on the walker host ([`sf_people_bevy::activity`], activity model 2), headless on the lead-in harness (a flat navmesh room, the claim
//! table, two chairs, physics, the held host, the base mod's object uses) with the base mod's activities and, per test, a
//! record of its own. Nothing is driven by hand: a `Custom` directive goes on the stack and the game's schedule runs.
//! - Role filling: the slot nearest the actor that has the prop near it, one activity per slot and prop, no start without.
//! - A standing round (take, drink, put back) on the baked clips: its jobs in order, the cup and the chair back where they
//!   stood. The shipped record drinks seated, which waits for the seated takes.
//! - Every kind of end (cancel, time up, a directive above, a reaction, a fight, a death, a knockdown, tier 0, despawn) at
//!   every step leaves nothing held, running or claimed and no channel of the body; the directive's own end also puts the cup
//!   and the chair back.
//! - A role nobody fills yet: it looks again for the tunable's time. Ended on its way to a chair or a cup, it stops there.
//! - Hands at work from before: it waits for them for the tunable's time, and not at all for what only borrows them.
//! - What the host does not do yet is refused with a reason, and the activity still ends clean.
//!
//! The tests with a cup in the hand need the baked humanoid (its hand bones) and skip without an install or a bake.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemChangeTick;
use bevy_math::Vec3;
use bevy_time::{Time, Virtual};
use bevy_transform::components::Transform;
use mw_ai::MorrowindPolicy;
use sf_ai::{ActorKey, AwarenessBand, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, Limit};
use sf_ai_bevy::link_cross::LentBody;
use sf_ai_bevy::{AiSightPlugin, AiActor, AiAwareness, AiDirectives, AiLogicalBody};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_action_bevy::ActionBody;
use sf_character::OutfitKey;
use sf_character_bevy::{CharacterBody, OutfitCacheKey, SmoothBodies};
use sf_controller_bevy::{ControllerSettings, ControllerSystems, Dormant, LocomotionIntent, MoveIntent, Mover};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::GameInstant;
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::performer::{Ask as BodyAsk, Channel, Channels, Strength};
use sf_interaction_bevy::sf_interaction::{SlotRef, UserKey};
use sf_interaction_bevy::{
    ACTIVITY_FIND_WAIT_S, ACTIVITY_STEP_TIMEOUT_S, ActiveUse, InteractionClaims, InteractionSettings, KeepsHome, ObjectUseData, PICK_UP_USE, PUT_DOWN_USE, home as homes, rebuild_object_use_data,
};
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{CarryInput, Holder, ImpactOnCharacter, ItemPivot, Physics, PhysicsStreaming, RagdollSource, TickView};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::Tunables;
use sf_tunables_bevy::sf_tunables::{Def, Value};
use sf_world::{Location, PlacementId};
use sf_world_bevy::WorldOverlay;
use sf_world_bevy::big_space::prelude::CellCoord;

use super::drive_tests::{Floor, home, nav_ws, spawn_wanderer};
use super::held_real_tests::{SKELETON, baked_humanoid, spawn_item, spawn_table};
use super::lead_in_tests::{PULL, PUSH, asset as biped_asset, chair_at, setup};
use super::search_tests::{planar, raise};
use super::slot_use_tests::HZ;
use sf_people_bevy::activity::{ActivityBodiesRead, ActivityOver, Filled, LifeProps, Outcome, WalkerActivity};
use crate::directive_drive::DirectiveDrive;
use sf_people_bevy::held_host::HeldHost;
use sf_people_bevy::npc_hold::{PendingHeldUse, PendingHold, ReachRefused, UseAlign};
use sf_people_bevy::performer::{Part, WalkerBody};
use crate::physics::{KNOCKDOWN_IMPULSE, Kill, kills, knockdown};
use crate::reaction::Reaction;
use sf_people_bevy::slot_use::WalkerSlotUse;
use sf_people_bevy::stand_in::{InPlace, PERFORM_STAND_INS, StandIn};
use crate::walkers::Walker;

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
static INTERACTION: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/interaction.ron"));
static ACTIVITIES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/activities.ron"));
/// A standing round: take the cup, drink it empty, put it back (no base). The shipped `tavern.drink_and_sit` sits first
/// and drinks seated, which waits for the seated takes (a stand-in or a seated clip).
pub(super) const ROUND: &str = "t.drink";
/// The shipped round: sits, takes, drinks and puts back from the seat (the take and the put-back are stand-ins).
pub(super) const SHIPPED: &str = "tavern.drink_and_sit";
const STANDING: &str = r#"[define(kind: "sf.interact.activity", id: "t.drink", value: (
    roles: {"seat": slot(all: ["seat"]), "drink": prop(any: ["tankard", "cup"], near: "seat", within_m: 1.5)},
    start: {"drink": {"sips": 1.0}}, goal: ["prop.drink.sips <= 0"], moves: [(use: "drink", role: "drink")],
))]"#;
const CUP: &str = "misc_com_tankard_01";
const CUP_HALF: Vec3 = Vec3::new(0.04, 0.05, 0.04);
pub(super) const NPC: u128 = 1;
/// When a directive with an end is over, minutes of game time.
const OVER_MIN: u64 = 100_000;
/// The harness's chairs: A 2 m east of home, B 4 m west (`slot_use_tests`), both facing +Z.
const CHAIR_A: SlotRef = SlotRef { placement: PlacementId(1), slot: 0 };
const CHAIR_B: SlotRef = SlotRef { placement: PlacementId(2), slot: 0 };
/// A table in front of chair A, its top at the clips' 0.8 m, and the cup on it within the clips' reach over its west edge,
/// from home.
const TABLE: Vec3 = Vec3::new(2.0, 0.4, 1.25);
const TABLE_HALF: Vec3 = Vec3::new(0.5, 0.4, 0.35);
pub(super) const CUP_AT: Vec3 = Vec3::new(1.55, 0.8 + CUP_HALF.y + 0.002, 1.05);
/// The seated layout, as the lab's: the table's near edge 0.3 m ahead of the chair's place, so the chair pulled out 0.8 m
/// leaves the cup out of a seated arm's reach (1.2 m ahead of the seat point) until the seat base draws the chair back up
/// (then 0.4 m ahead). The standing round keeps [`TABLE`] and [`CUP_AT`].
const SEATED_TABLE: Vec3 = Vec3::new(2.0, 0.4, 0.65);
const SEATED_CUP_AT: Vec3 = Vec3::new(1.9, 0.8 + CUP_HALF.y + 0.002, 0.4);

#[derive(Resource, Default)]
struct Over(Vec<ActivityOver>);

fn gather(mut over: MessageReader<ActivityOver>, mut seen: ResMut<Over>) {
    seen.0.extend(over.read().cloned());
}

/// The base mod's records and `more` (a record file) into `app`.
fn load(app: &mut App, more: &str) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    for (name, text) in [("mw", OBJECT_USE.as_str()), ("mw-activities", &ACTIVITIES), ("mw-interaction", &INTERACTION), ("standing", STANDING), ("test", more)] {
        let src = db.add_source(name, &[]);
        let outcome = apply_record_file(&mut db, src, if text.is_empty() { "[]" } else { text }, RecordFormat::Ron).expect(name);
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let data = app.world().resource::<ObjectUseData>();
    let bad: Vec<_> = data.issues().iter().filter(|i| i.record_kind == "sf.interact.activity").collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// The harness with the records, and its chair A's body.
pub(super) fn room(more: &str) -> (App, BodyId) {
    let (mut app, chair) = setup();
    app.add_plugins(AiSightPlugin::<Floor>::default());
    app.init_resource::<Over>().add_systems(Update, gather);
    load(&mut app, more);
    (app, chair)
}

/// An actor at `at` (from home) drawn by `asset`, its routine a wander; a child of its cell as in the game.
pub(super) fn spawn_npc(app: &mut App, key: u128, at: Vec3, asset: Arc<AnimAsset>) -> Entity {
    let e = spawn_wanderer(app, &nav_ws(), home().offset(at), key, 8);
    let body = app.world_mut().spawn((Transform::default(), Animator::new(asset), AnimLod::forced(AnimTier::A0))).id();
    let cell = app.world_mut().spawn((CellCoord::default(), Transform::default())).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(body);
    routine(app, key, home(), 3.0);
    app.world_mut().entity_mut(e).insert((Transform::default(), ChildOf(cell), AiActor(ActorKey(key)), DirectiveDrive::default(), AiAwareness::default(), Reaction::new(1.4)));
    e
}

/// `key`'s one routine: about `home` within `radius` (0: a post).
fn routine(app: &mut App, key: u128, home: WorldPos, radius: f32) {
    let mut stack = DirectiveStack::new(ActorKey(key), now(app));
    let stay = DirectiveKind::StayNear { home: Location::new(nav_ws(), home), radius };
    stack.push(DirectiveSpec::new(stay, DirectiveSource::Record).repeating(), now(app), &MorrowindPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
}

fn now(app: &App) -> GameTime {
    GameTime::from(app.world().resource::<GameClock>().now)
}

pub(super) fn push_from(app: &mut App, key: u128, kind: DirectiveKind, source: DirectiveSource) -> DirectiveId {
    let at = now(app);
    let mut store = app.world_mut().resource_mut::<AiDirectives>();
    store.get_mut(ActorKey(key)).unwrap().push(DirectiveSpec::new(kind, source), at, &MorrowindPolicy, &mut Vec::new())
}

fn run_activity(app: &mut App, key: u128, id: &str) -> DirectiveId {
    push_from(app, key, DirectiveKind::Custom(RecordId::new(id)), DirectiveSource::Script)
}

fn cancel(app: &mut App, key: u128, id: DirectiveId) {
    let at = now(app);
    let mut store = app.world_mut().resource_mut::<AiDirectives>();
    assert_eq!(store.get_mut(ActorKey(key)).unwrap().cancel_where(at, &MorrowindPolicy, &mut Vec::new(), |d| d.id == id), 1);
}

fn on_stack(app: &App, key: u128, id: DirectiveId) -> bool {
    app.world().resource::<AiDirectives>().get(ActorKey(key)).is_some_and(|s| s.get(id).is_some())
}

fn activity(app: &App, e: Entity) -> Option<&WalkerActivity> {
    app.world().get::<WalkerActivity>(e)
}

/// What it does (the host's words); `None` before its base holds it, or with no activity.
pub(super) fn doing(app: &App, e: Entity) -> Option<String> {
    activity(app, e).map(WalkerActivity::doing).filter(|d| d != "seek")
}

pub(super) fn results(app: &App) -> Vec<Result<Outcome, String>> {
    app.world().resource::<Over>().0.iter().map(|o| o.result.clone()).collect()
}

/// What `key` still has of a use: empty when it has let go of everything. What took the body from it (a walk, a reaction)
/// has channels of its own.
fn left(app: &App, e: Entity, key: u128) -> Vec<&'static str> {
    let w = app.world();
    let mut left = Vec::new();
    let mut has = |what, yes: bool| {
        if yes {
            left.push(what);
        }
    };
    has("a claim", w.resource::<InteractionClaims>().0.hold(UserKey::Actor(ActorKey(key))).is_some());
    if let Ok(e) = w.get_entity(e) {
        has("a held prop", e.get::<Holder>().is_some_and(|h| h.carrier.held().is_some()));
        has("a running use", e.contains::<ActiveUse>());
        has("a pending hold", e.contains::<PendingHold>());
        has("a pending use", e.contains::<PendingHeldUse>());
        has("an align", e.contains::<UseAlign>());
        has("a slot use", e.contains::<WalkerSlotUse>());
        has("an activity", e.contains::<WalkerActivity>());
        let asks = |p: Part| e.get::<WalkerBody>().is_some_and(|b| b.asked(p).is_some());
        has("a channel of the body", [Part::Activity, Part::Slot, Part::Hands, Part::Errand].into_iter().any(asks));
    }
    left
}

/// Runs until `done` (at most `secs`), then says whether it came.
pub(super) fn until(app: &mut App, secs: usize, mut done: impl FnMut(&App) -> bool) -> bool {
    (0..secs * HZ).any(|_| {
        app.update();
        done(app)
    })
}

/// A record that sits and rests `s` seconds at a time, until its directive ends.
fn sit(id: &str, s: f32) -> String {
    format!(
        r#"[define(kind: "sf.interact.activity", id: "{id}", value: (bases: ["seat"], roles: {{"seat": slot(all: ["seat"])}}, moves: [(rest: ({s:.1}, {s:.1}))]))]"#
    )
}

/// A record that sits with a cup within `m` of the seat.
fn sit_by_a_cup(m: f32) -> String {
    format!(
        r#"[define(kind: "sf.interact.activity", id: "t.by_a_cup", value: (
            roles: {{"seat": slot(all: ["seat"]), "cup": prop(any: ["tankard"], near: "seat", within_m: {m:.1})}},
            bases: ["seat"], moves: [(rest: (60.0, 60.0))],
        ))]"#
    )
}

pub(super) fn tune(app: &mut App, def: &Def<f32>, to: f64) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.0.id_of(def).expect("registered").untyped();
    t.0.set(id, Value::Float(to)).expect("in range");
}

/// The game's death and knockdown systems on `npc`, dressed over its animator.
pub(super) fn mortal(app: &mut App, npc: Entity) {
    let body = app.world().get::<Mover>(npc).unwrap().animator.expect("drawn");
    let key = OutfitCacheKey { skeleton: "human".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let dressed = CharacterBody { body, skeleton: "human".into(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
    app.world_mut().entity_mut(npc).insert(dressed);
    if app.world().get::<Transform>(body).is_none() {
        app.world_mut().entity_mut(body).insert(Transform::default());
    }
    app.add_message::<Kill>()
        .add_message::<ImpactOnCharacter>()
        .insert_resource(RagdollSource(Arc::new(|_| None)))
        .add_systems(Update, (kills, knockdown));
}

/// A killing blow.
pub(super) fn slay(app: &mut App, npc: Entity) {
    let point = app.world().get::<Mover>(npc).unwrap().loco.position;
    app.world_mut().write_message(Kill { root: npc, point, impulse: Vec3::ZERO });
}

fn seats(app: &App, e: Entity) -> Option<Vec<Filled>> {
    activity(app, e).map(|a| a.filled().to_vec())
}

/// A body that can sit and pull a chair (no hands).
pub(super) fn sitter(app: &mut App, key: u128, at: Vec3) -> Entity {
    spawn_npc(app, key, at, biped_asset(&[PULL, PUSH]))
}

#[test]
fn one_activity_per_slot_and_none_without_a_free_one() {
    let (mut app, _) = room(&sit("t.sit", 60.0));
    let near_a = Vec3::new(1.0, 0.0, 1.0);
    let npcs = [1, 2, 3].map(|key| sitter(&mut app, key, near_a + Vec3::Z * f32::from(u8::try_from(key).unwrap())));
    let ids = [1, 2, 3].map(|key| run_activity(&mut app, key, "t.sit"));
    app.update();
    app.update();
    // All start on the same tick: the first two take a chair each, though neither has claimed one yet.
    let mut got: Vec<Filled> = npcs.iter().filter_map(|e| seats(&app, *e)).flatten().collect();
    got.sort_by_key(|f| format!("{f:?}"));
    assert_eq!(got, [Filled::Slot(CHAIR_A), Filled::Slot(CHAIR_B)]);
    let third = npcs.iter().position(|e| activity(&app, *e).is_none()).expect("one is left out");
    // It goes on looking for the tunable's time, then gives up.
    let wait = app.world().resource::<InteractionSettings>().0.activity_find_wait_s;
    let began = app.world().resource::<Time<Virtual>>().elapsed_secs();
    while app.world().resource::<Time<Virtual>>().elapsed_secs() - began < wait - 1.0 {
        app.update();
    }
    assert!(results(&app).is_empty() && on_stack(&app, 1 + third as u128, ids[third]), "still looking: {:?}", results(&app));
    assert!(until(&mut app, 3, |app| !results(app).is_empty()), "gives up after {wait} s");
    assert!(!on_stack(&app, 1 + third as u128, ids[third]), "its directive is cancelled: the caller picks something else");
    assert!(matches!(results(&app).as_slice(), [Err(why)] if why.contains("seat")), "{:?}", results(&app));
}

/// A cup that is there only after the directive: the activity starts then; with `interact.activity.find_wait_s` at 0 it is
/// over at the first look.
#[test]
fn it_waits_for_a_late_cup_as_long_as_the_tunable_says() {
    for wait in [None, Some(0.0)] {
        let (mut app, _) = room(&sit_by_a_cup(1.5));
        let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
        if let Some(s) = wait {
            tune(&mut app, &ACTIVITY_FIND_WAIT_S, s);
            app.update();
        }
        let id = run_activity(&mut app, NPC, "t.by_a_cup");
        for _ in 0..2 * HZ {
            app.update();
        }
        assert!(activity(&app, npc).is_none(), "no cup yet");
        assert_eq!(on_stack(&app, NPC, id), wait.is_none(), "{wait:?}");
        let cup = spawn_item(&mut app, &nav_ws(), 0x77, CUP, home().offset(app_chair_b() + Vec3::new(0.0, 0.5, 0.8)), CUP_HALF);
        let started = until(&mut app, 2, |app| activity(app, npc).is_some());
        assert_eq!(started, wait.is_none(), "{wait:?}: {:?}", results(&app));
        if started {
            assert_eq!(seats(&app, npc), Some(vec![Filled::Prop(cup), Filled::Slot(CHAIR_B)]));
            assert!(results(&app).is_empty());
        }
    }
}

/// Hands that are at work when the directive comes: the activity holds the pose and waits for them, as long as
/// `interact.activity.step_timeout_s` says, then its directive is cancelled.
#[test]
fn it_waits_for_busy_hands_as_long_as_the_tunable_says() {
    let busy = BodyAsk { strength: Strength::Displace, needs: Channels::HANDS, keeps: Channels::HANDS };
    for ends in [true, false] {
        let (mut app, _) = room(&sit("t.sit", 60.0));
        let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
        tune(&mut app, &ACTIVITY_STEP_TIMEOUT_S, 3.0);
        app.update();
        // No errand runs, so nothing but the test ends the ask.
        let hands = |app: &mut App, ask| app.world_mut().get_mut::<WalkerBody>(npc).unwrap().set(Part::Errand, ask);
        hands(&mut app, Some(busy));
        let id = run_activity(&mut app, NPC, "t.sit");
        for tick in 0..2 * HZ {
            app.update();
            let body = app.world().get::<WalkerBody>(npc).unwrap();
            assert!(tick < 2 || body.driver(Channel::Pose) == Some(Part::Activity), "tick {tick}: the wander has the body");
        }
        assert!(activity(&app, npc).is_none() && on_stack(&app, NPC, id) && results(&app).is_empty(), "it waits");
        if ends {
            hands(&mut app, None);
            assert!(until(&mut app, 1, |app| activity(app, npc).is_some()), "its hands are free: {:?}", results(&app));
            continue;
        }
        assert!(until(&mut app, 2, |app| !results(app).is_empty()), "it waits for ever");
        assert!(matches!(results(&app).as_slice(), [Err(why)] if why.contains("hands")), "{:?}", results(&app));
        app.update();
        assert!(!on_stack(&app, NPC, id), "its directive is cancelled");
        assert_eq!(app.world().get::<WalkerBody>(npc).unwrap().asked(Part::Activity), None);
    }
}

/// A part that only borrows the hands (a gesture) never holds an activity up, and loses them to it.
#[test]
fn it_does_not_wait_for_borrowed_hands() {
    let (mut app, _) = room(&sit("t.sit", 60.0));
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    app.update();
    let gesture = BodyAsk { strength: Strength::Borrow, needs: Channels::HANDS, keeps: Channels::NONE };
    app.world_mut().get_mut::<WalkerBody>(npc).unwrap().set(Part::Errand, Some(gesture));
    run_activity(&mut app, NPC, "t.sit");
    app.update();
    app.update();
    assert!(activity(&app, npc).is_some(), "{:?}", results(&app));
    let body = app.world().get::<WalkerBody>(npc).unwrap();
    assert_eq!(body.taken(Part::Errand, Channel::HandR), Some(Strength::Displace));
}

/// Cancelled on its way to the chair: it stops there, and the chair is never touched.
#[test]
fn cancelled_on_the_way_to_the_chair_it_never_pulls_it_out() {
    let (mut app, chair) = room(&sit("t.sit", 2.0));
    let npc = sitter(&mut app, NPC, Vec3::new(2.0, 0.0, 6.0));
    let before = chair_at(&app, chair);
    let id = run_activity(&mut app, NPC, "t.sit");
    assert!(until(&mut app, 2, |app| app.world().get::<WalkerSlotUse>(npc).is_some_and(|u| !u.has_body()) && left(app, npc, NPC).contains(&"a claim")));
    for _ in 0..HZ / 3 {
        app.update();
    }
    cancel(&mut app, NPC, id);
    assert!(until(&mut app, 1, |app| !results(app).is_empty()), "still {:?}", doing(&app, npc));
    assert_eq!(results(&app), [Ok(Outcome::Ended)]);
    let mut moved = 0.0_f32;
    until(&mut app, 8, |app| {
        moved = moved.max(chair_at(app, chair).pos.delta_f32(before.pos).length());
        false
    });
    assert!(moved < 1e-3, "the chair moved {moved} m");
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

#[test]
fn a_prop_role_decides_the_slot_and_is_free_near_it_and_at_rest() {
    let start = |cup: Option<Vec3>, prepare: &dyn Fn(&mut App, Entity)| {
        let (mut app, _) = room(&sit_by_a_cup(1.5));
        let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
        let cup = cup.map(|at| {
            let cup = spawn_item(&mut app, &nav_ws(), 0x77, CUP, home().offset(at), CUP_HALF);
            prepare(&mut app, cup);
            cup
        });
        run_activity(&mut app, NPC, "t.by_a_cup");
        app.update();
        app.update();
        (seats(&app, npc), cup)
    };
    let as_is = |_: &mut App, _: Entity| {};
    let b = app_chair_b();
    let (filled, cup) = start(Some(b + Vec3::new(0.0, 0.5, 0.8)), &as_is);
    // Roles come in the record's (name) order: the cup, the seat. Chair A is nearer, but has no cup.
    assert_eq!(filled, Some(vec![Filled::Prop(cup.unwrap()), Filled::Slot(CHAIR_B)]));
    assert_eq!(start(None, &as_is).0, None, "no cup");
    assert_eq!(start(Some(b + Vec3::new(0.0, 0.5, 1.6)), &as_is).0, None, "past the record's distance");
    let thrown = |app: &mut App, cup: Entity| {
        let body = body_of(app, cup);
        let mut physics = app.world_mut().resource_mut::<Physics>();
        let w = physics.world_mut(&nav_ws()).unwrap();
        w.wake(body);
        w.set_velocity(body, Vec3::Y * 3.0, Vec3::ZERO);
    };
    assert_eq!(start(Some(b + Vec3::new(0.0, 0.5, 0.8)), &thrown).0, None, "in the air");
}

/// Chair B's place, from home.
fn app_chair_b() -> Vec3 {
    super::slot_use_tests::CHAIR_B
}

fn body_of(app: &App, prop: Entity) -> BodyId {
    let id = app.world().get::<ItemPivot>(prop).unwrap().id;
    app.world().resource::<PhysicsStreaming>().body(&nav_ws(), id).expect("a body")
}

fn pose_of(app: &App, prop: Entity) -> WorldTransform {
    app.world().resource::<Physics>().world(&nav_ws()).unwrap().pose(body_of(app, prop)).unwrap()
}

/// The activity uses the chair through the slot use: pulled out, sat on for the record's time, pushed back.
#[test]
fn it_sits_on_the_slot_it_picked_and_leaves_it_as_it_was() {
    let (mut app, chair) = room(&sit("t.sit", 2.0));
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    let before = chair_at(&app, chair);
    let id = run_activity(&mut app, NPC, "t.sit");
    let mut most_out = 0.0_f32;
    let sat = until(&mut app, 30, |app| {
        most_out = most_out.max(chair_at(app, chair).pos.delta_f32(before.pos).length());
        doing(app, npc).as_deref() == Some("wait")
    });
    assert!(sat, "never sat: {:?}", doing(&app, npc));
    // Pulled out, then drawn back up with its sitter in it (the seat base's settle).
    assert!(most_out > 0.1, "the chair is pulled out");
    // Sitting has no goal of its own: its directive's end is the end.
    until(&mut app, 2, |_| false);
    cancel(&mut app, NPC, id);
    assert!(until(&mut app, 30, |app| !results(app).is_empty()), "never over: {:?}", doing(&app, npc));
    assert_eq!(results(&app), [Ok(Outcome::Ended)]);
    app.update();
    assert_eq!(left(&app, npc, NPC), [""; 0]);
    assert!(!on_stack(&app, NPC, id), "the directive is finished");
    assert!(chair_at(&app, chair).pos.delta_f32(before.pos).length() < 0.02, "the chair is back");
}

/// `interact.activity.step_timeout_s` from the store ends a step that does not get on: pulling the chair out and walking
/// round it takes longer than a second without coming nearer to the seat.
#[test]
fn the_step_timeout_is_the_tunable() {
    let (mut app, _) = room(&sit("t.sit", 2.0));
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    tune(&mut app, &ACTIVITY_STEP_TIMEOUT_S, 1.0);
    run_activity(&mut app, NPC, "t.sit");
    assert!(until(&mut app, 30, |app| !results(app).is_empty()));
    assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
    app.update();
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// A reload changes the next start; the one under way keeps the record it began with.
#[test]
fn a_reload_applies_to_the_next_start() {
    let (mut app, _) = room(&sit("t.sit", 2.0));
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    run_activity(&mut app, NPC, "t.sit");
    app.update();
    app.update();
    let running = activity(&app, npc).expect("started").activity().clone();
    let generation = app.world().resource::<ObjectUseData>().generation();
    load(&mut app, &sit("t.sit", 3.0));
    let data = app.world().resource::<ObjectUseData>();
    assert_eq!(data.generation(), generation + 1, "an edited activity alone is a change");
    assert_ne!(data.life().activities.get(&RecordId::new("t.sit")), Some(&running));
    app.update();
    assert!(Arc::ptr_eq(activity(&app, npc).expect("runs on").activity(), &running));
}

fn humanoid() -> Option<Arc<AnimAsset>> {
    static ASSET: OnceLock<Option<Arc<AnimAsset>>> = OnceLock::new();
    ASSET.get_or_init(baked_humanoid).clone()
}

/// The tavern: a floor, the table in front of chair A with the cup on it, and a drawn NPC beside it.
pub(super) fn tavern(more: &str) -> Option<(App, BodyId, Entity, Entity)> {
    Some(tavern_with(more, humanoid()?, Vec3::new(-0.5, 0.0, 1.5)))
}

pub(super) fn tavern_with(more: &str, asset: Arc<AnimAsset>, at: Vec3) -> (App, BodyId, Entity, Entity) {
    tavern_laid(more, asset, at, false)
}

/// [`tavern`] with the seated layout ([`SEATED_TABLE`]): the cup within a seated arm's reach of the chair.
pub(super) fn tavern_seated(more: &str) -> Option<(App, BodyId, Entity, Entity)> {
    Some(tavern_laid(more, humanoid()?, Vec3::new(-0.5, 0.0, 1.5), true))
}

/// [`tavern_with`], its table and cup laid out for a seated round (`seated`) or a standing one.
pub(super) fn tavern_laid(more: &str, asset: Arc<AnimAsset>, at: Vec3, seated: bool) -> (App, BodyId, Entity, Entity) {
    let (table, cup_at) = if seated { (SEATED_TABLE, SEATED_CUP_AT) } else { (TABLE, CUP_AT) };
    let (mut app, chair) = room(more);
    app.add_plugins(SfAnimPlugin);
    let origin = home().to_f64().as_vec3();
    spawn_table(&mut app, &nav_ws(), origin + Vec3::new(0.0, -0.5, 0.0), Vec3::new(20.0, 0.5, 20.0));
    spawn_table(&mut app, &nav_ws(), origin + table, TABLE_HALF);
    let cup = spawn_item(&mut app, &nav_ws(), 0x77, CUP, home().offset(cup_at), CUP_HALF);
    let npc = spawn_npc(&mut app, NPC, at, asset);
    app.update();
    (app, chair, npc, cup)
}

/// The jobs of the standing round in order: one sip empties the cup.
fn expected(app: &App) -> Vec<String> {
    let a = app.world().resource::<ObjectUseData>().life().activities.get(&RecordId::new(ROUND)).expect("loaded").clone();
    assert_eq!(a.roles.len(), 2, "a seat and a cup");
    ["take drink", "use drink drink", "put back drink"].map(str::to_owned).to_vec()
}

/// The standing round, whole, twice (the second starts from where the first ended).
#[test]
fn a_standing_round_runs_every_job_and_puts_everything_back() {
    let Some((mut app, chair, npc, cup)) = tavern("") else { return };
    let (chair_was, cup_was) = (chair_at(&app, chair), pose_of(&app, cup));
    let want = expected(&app);
    for round in 1..=2 {
        // The cup is full again (state lives on things: the first round left it empty).
        app.world_mut().resource_scope(|w, mut life: Mut<LifeProps>| life.forget(w.get_resource::<WorldOverlay>(), PlacementId(0x77)));
        let id = run_activity(&mut app, NPC, ROUND);
        let (mut asks, mut uses): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let (mut refused, mut cup_off) = (BTreeSet::new(), f32::INFINITY);
        let over = until(&mut app, 90, |app| {
            if let Some(a) = doing(app, npc)
                && asks.last() != Some(&a)
            {
                if asks.last().is_some_and(|last| last.starts_with("put back")) {
                    let belongs = homes::stored(app.world().resource::<WorldOverlay>(), PlacementId(0x77)).expect("stored when it was taken");
                    cup_off = pose_of(app, cup).pos.delta_f32(belongs.pos).length();
                }
                asks.push(a);
            }
            if let Some(r) = app.world().get::<ReachRefused>(npc) {
                refused.insert(r.reason.clone());
            }
            if let Some(u) = app.world().get::<ActiveUse>(npc).map(|a| a.use_id.as_str().to_owned())
                && uses.last() != Some(&u)
            {
                uses.push(u);
            }
            results(app).len() == round
        });
        println!("round {round}: asks {asks:?}, uses {uses:?}");
        assert!(over, "never over: at {asks:?}");
        assert_eq!(results(&app).last(), Some(&Ok(Outcome::Done)));
        assert_eq!(asks.iter().filter(|a| *a != "wait").cloned().collect::<Vec<_>>(), want);
        assert!(refused.is_empty(), "every use reaches: {refused:?}");
        for name in [PICK_UP_USE, PUT_DOWN_USE] {
            assert!(uses.iter().any(|u| u == &format!("tankard.{name}")), "the class's {name} ran: {uses:?}");
        }
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0]);
        assert!(!on_stack(&app, NPC, id));
        let chair_off = chair_at(&app, chair).pos.delta_f32(chair_was.pos).length();
        println!("measurement: cup {cup_off:.3} m, chair {chair_off:.3} m from where they stood");
        assert!(cup_off < 0.02 && chair_off < 0.02, "cup {cup_off} m, chair {chair_off} m off");
        // The room's navmesh is flat: a walk to or from the chair brushes the table and may push the cup, so it is set back
        // for the next round, and "back" is where it stood when a hand first took it.
        let body = body_of(&app, cup);
        app.world_mut().resource_mut::<Physics>().world_mut(&nav_ws()).unwrap().set_pose(body, cup_was);
    }
}

/// One round: what ran, and how the drawn body stood behind the mover.
#[derive(Debug, Default)]
struct Round {
    asks: Vec<String>,
    uses: Vec<String>,
    /// Per use and per clip on the whole body: how far the drawn body was from facing as the mover, degrees.
    starts: Vec<(String, f32)>,
    /// Frames a turn clip ran.
    clip_frames: usize,
    /// The most the drawn body turned in one frame, degrees.
    fastest_deg: f32,
    frames: usize,
}

/// Where the NPC is when a [`round`] is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    /// Standing across the room.
    Far,
    /// Within reach of the cup, its back to it.
    CupBehind,
    /// The same, in the middle of the turn to there.
    MidTurn,
}

/// An order over the drive's to face that way, while set.
#[derive(Resource)]
struct Face(Option<f32>);

/// The shipped round on the game's graph parameters with the turn clips as `on` says.
fn round(asset: &Arc<AnimAsset>, on: bool, from: From) -> Round {
    let at = if from == From::Far { Vec3::new(-0.5, 0.0, 1.5) } else { Vec3::new(1.0, 0.0, CUP_AT.z) };
    let (mut app, _, npc, _) = tavern_with("", asset.clone(), at);
    let mut settings = app.world_mut().resource_mut::<ControllerSettings>();
    settings.params = crate::walkers::anim_params();
    settings.turns.on = on;
    // It stands, so the turn is the test's own.
    routine(&mut app, NPC, home().offset(at), 0.0);
    until(&mut app, 4, |_| false);
    let order = |face: Res<Face>, mut intents: Query<&mut MoveIntent>| {
        for mut i in &mut intents {
            if let Some(yaw) = face.0 {
                i.0 = LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE };
            }
        }
    };
    app.insert_resource(Face(None)).add_systems(FixedUpdate, order.after(ControllerSystems::Drive).before(ControllerSystems::Step));
    if from != From::Far {
        let away = -std::f32::consts::FRAC_PI_2;
        let mut face = |yaw, frames| {
            app.insert_resource(Face(Some(yaw)));
            for _ in 0..frames {
                app.update();
            }
        };
        if from == From::MidTurn {
            face(away + 2.9, 4 * HZ);
            face(away, 40);
        } else {
            face(away, 4 * HZ);
        }
        let turn = app.world().get::<Mover>(npc).unwrap().body_turn();
        assert_eq!(turn.clip().is_some() && turn.offset().abs() > 1.0, on && from == From::MidTurn, "{from:?}: {turn:?}");
        app.insert_resource(Face(None));
    }
    let (animator, full) = (app.world().get::<Mover>(npc).unwrap().animator.unwrap(), asset.graph.slot(mw_graphs::names::slots::FULL).unwrap());
    push_from(&mut app, NPC, DirectiveKind::Custom(RecordId::new(ROUND)), DirectiveSource::Schedule);
    let mut r = Round::default();
    let (mut playing, mut drawn, mut began) = (None, None::<f32>, false);
    let over = until(&mut app, 120, |app| {
        let w = app.world();
        let mover = w.get::<Mover>(npc).unwrap();
        let off = mover.body_turn().offset().to_degrees().abs();
        began |= activity(app, npc).is_some();
        r.frames += 1;
        r.clip_frames += usize::from(began && mover.body_turn().clip().is_some());
        let yaw = Mover::yaw_of(mover.drawn().rotation);
        r.fastest_deg = r.fastest_deg.max(drawn.map_or(0.0, |d| sf_controller::wrap_angle(yaw - d).to_degrees().abs()));
        drawn = Some(yaw);
        if let Some(a) = doing(app, npc).filter(|a| r.asks.last() != Some(a)) {
            r.asks.push(a);
        }
        let used = w.get::<ActiveUse>(npc).map(|a| a.use_id.as_str().to_owned());
        if let Some(u) = used.filter(|u| r.uses.last() != Some(u)) {
            r.starts.push((u.clone(), off));
            r.uses.push(u);
        }
        let montage = w.get::<Animator>(animator).unwrap().instance.montage(full).map(|m| m.id);
        if montage.is_some() && montage != playing {
            r.starts.push(("a clip on the whole body".to_owned(), off));
        }
        playing = montage;
        !results(app).is_empty()
    });
    assert!(over && results(&app) == [Ok(Outcome::Done)], "clips {on}: {:?} at {:?}", results(&app), r.asks);
    r
}

/// The round the owner approved ran before the turn clips: with them it has the same steps at the same pace, and no use, chair
/// or seat starts from a body still turned away, also with the cup behind its
/// back and in the middle of a turn.
#[test]
fn the_turn_clips_change_nothing_in_the_round() {
    let Some(asset) = super::turn_clips_real_tests::turning_body(SKELETON) else { return };
    for from in [From::Far, From::CupBehind, From::MidTurn] {
        let (off, on) = (round(&asset, false, from), round(&asset, true, from));
        println!("{from:?}: off {off:?}\n{from:?}: on {on:?}");
        assert_eq!((&on.asks, &on.uses), (&off.asks, &off.uses), "the same steps");
        assert!(!on.starts.is_empty());
        for (what, deg) in &on.starts {
            assert!(*deg < 1.0, "{what} starts with the drawn body {deg} degrees behind");
        }
        // One frame: the mark of what the walker is at is set on the next tick.
        assert!(on.clip_frames <= 1, "no turn clip in the round: {} frames", on.clip_frames);
        assert!(on.frames.abs_diff(off.frames) < HZ, "{} frames with the clips, {} without", on.frames, off.frames);
    }
}

/// Somebody who keeps a post (a wander of distance 0, where it stands) is given the shipped round: it runs whole, away from
/// the post, and the NPC walks back and stays there.
#[test]
fn an_npc_on_post_runs_the_round_and_goes_back_to_its_post() {
    let Some((mut app, _, npc, _)) = tavern("") else { return };
    routine(&mut app, NPC, home(), 0.0);
    until(&mut app, 2, |_| false);
    let planner = &app.world().get::<Walker>(npc).unwrap().driver.planner;
    assert!(planner.keeps_post());
    let post = planner.home;
    let off = |app: &App| planar(app.world().get::<Mover>(npc).unwrap().loco.position, post);
    assert!(off(&app) <= 0.5, "not at its post: {} m", off(&app));
    // A schedule's: a script's would cancel the routine (`MorrowindPolicy`), and the NPC stays where the round ends.
    let id = push_from(&mut app, NPC, DirectiveKind::Custom(RecordId::new(ROUND)), DirectiveSource::Schedule);
    let mut far = 0.0_f32;
    let over = until(&mut app, 120, |app| {
        far = far.max(off(app));
        !results(app).is_empty()
    });
    assert!(over && results(&app) == [Ok(Outcome::Done)], "{:?} at {:?}", results(&app), doing(&app, npc));
    assert!(far > 1.0 && !on_stack(&app, NPC, id), "it went there: {far} m");
    assert!(until(&mut app, 30, |app| off(app) <= 0.5), "never back: {} m", off(&app));
    until(&mut app, 2, |_| false);
    let mut strays = 0.0_f32;
    until(&mut app, 20, |app| {
        strays = strays.max(off(app));
        false
    });
    println!("measurement: {far:.2} m away for the round, then within {strays:.2} m of its post");
    assert!(strays <= 0.5 && left(&app, npc, NPC).is_empty(), "{strays} m off");
}

/// Ways an activity is ended from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Cancel,
    /// Its time is up.
    Until,
    Above,
    Reaction,
    Fight,
    Death,
    Knockdown,
    TierZero,
    Despawn,
}

/// A body the fight takes, as `mw_player_bevy`'s `promote` does (its own test runs that system on a sitter): the `Mover`
/// becomes an action body.
pub(super) fn promote(app: &mut App, npc: Entity) {
    let m = app.world().get::<Mover>(npc).unwrap();
    let mut loco = m.loco.clone();
    if let Some(beside) = app.world().get::<WalkerSlotUse>(npc).and_then(WalkerSlotUse::beside) {
        loco.position = beside;
    }
    let body = ActionBody::new(loco, m.params, m.frame_origin);
    app.world_mut().entity_mut(npc).remove::<Mover>().insert((body, crate::walkers::ActionDriven));
}

/// A body lent for a navmesh link, as `mw_player_bevy`'s `promote` lends it.
pub(super) fn lend(app: &mut App, npc: Entity) {
    let own = app.world().get::<Mover>(npc).unwrap().clone();
    app.world_mut().entity_mut(npc).insert(LentBody(own));
    promote(app, npc);
}

/// The loan is over, as `mw_player_bevy`'s `settle` ends it.
pub(super) fn give_back(app: &mut App, npc: Entity) {
    let mut e = app.world_mut().entity_mut(npc);
    let body = e.take::<ActionBody>().expect("a lent body");
    let mut own = e.get::<LentBody>().expect("a loan").0.clone();
    own.loco = body.loco;
    own.snap();
    e.insert(own).remove::<(crate::walkers::ActionDriven, LentBody)>();
}

/// The fight is over, as `demote` and the walkers' mover attach: a new `Mover` where the action body stood.
pub(super) fn demote(app: &mut App, npc: Entity, animator: Entity) {
    let body = app.world_mut().entity_mut(npc).take::<ActionBody>().expect("a fighter");
    let mut mover = Mover::new(body.loco.position, body.loco.motion.yaw, body.params, body.frame_origin);
    mover.animator = Some(animator);
    app.world_mut().entity_mut(npc).remove::<crate::walkers::ActionDriven>().insert(mover);
}

/// The directive is still on the stack after a fight: once the body is the walker's again the whole round runs, and the
/// chair and the cup end where they belong, whatever the fight left: the cup on its home (stored when it was taken), on the
/// table. Printed: how far the hand (and so the cup in it) was from that home the frame before it let go (the stand-in's
/// reach: the arm, and the trunk the full-body IK bends past `interact.use.body_reach_share` of it), and how far the cup
/// lies from where it was laid out at the end (the body's capsule may shove it on the table on its way into or out of the
/// seat: not the put-back's).
#[test]
fn a_round_cut_short_by_a_fight_runs_whole_after_it() {
    round_cut_short(true);
}

/// [`a_round_cut_short_by_a_fight_runs_whole_after_it`] with the fight while it drinks: the cup falls to the floor.
#[test]
fn a_round_cut_short_while_it_drinks_runs_whole_after_it() {
    round_cut_short(false);
}

/// The round, cut short by a fight once seated (`seated`) or once drinking, then run whole.
fn round_cut_short(seated: bool) {
    let Some((mut app, chair, npc, cup)) = tavern_seated("") else { return };
    let (chair_was, cup_was) = (chair_at(&app, chair), pose_of(&app, cup));
    let chair_off = |app: &App| chair_at(app, chair).pos.delta_f32(chair_was.pos).length();
    let cup_off = |app: &App| pose_of(app, cup).pos.delta_f32(cup_was.pos).length();
    let animator = app.world().get::<Mover>(npc).unwrap().animator.unwrap();
    let id = run_activity(&mut app, NPC, SHIPPED);
    let there = until(&mut app, 90, |app| {
        let in_seat = activity(app, npc).is_some_and(WalkerActivity::in_slot);
        if seated { in_seat && chair_off(app) > 0.5 } else { doing(app, npc).as_deref() == Some("use drink drink") }
    });
    assert!(there, "seated {seated}: never there");
    until(&mut app, 1, |_| false);
    promote(&mut app, npc);
    until(&mut app, 3, |_| false);
    println!("seated {seated}: the fight left the chair {:.2} m, the cup {:.2} m off", chair_off(&app), cup_off(&app));
    if seated {
        assert!(chair_off(&app) > 0.5, "the chair is out");
    } else {
        // Dropped from the hand: on the table the chair was drawn up to, or on the floor.
        assert!(app.world().get::<Holder>(npc).is_none_or(|h| h.carrier.held().is_none()) && cup_off(&app) > 0.1, "the cup is dropped");
    }
    assert_eq!((results(&app), on_stack(&app, NPC, id)), (vec![Ok(Outcome::Preempted)], true));

    demote(&mut app, npc, animator);
    // The put-back: the cup in the hand the frame before it lets go, and where it rests until the body gets up.
    let (mut in_hand, mut put) = (None, None);
    let over = until(&mut app, 120, |app| {
        let held = app.world().get::<ActiveUse>(npc).is_some_and(|a| a.use_id.as_str().ends_with("put_down"));
        if held {
            in_hand = Some(pose_of(app, cup));
        } else if in_hand.is_some() && doing(app, npc).is_some_and(|d| !d.starts_with("leave")) {
            // Where it rests once let go, before the body gets up.
            put = Some(pose_of(app, cup));
        }
        results(app).len() == 2
    });
    assert!(over, "seated {seated}: the round never ended: {:?}", doing(&app, npc));
    assert_eq!(results(&app)[1], Ok(Outcome::Done), "seated {seated}");
    app.update();
    let (in_hand, put) = (in_hand.expect("put back by hand"), put.expect("let go"));
    let belongs = homes::stored(app.world().resource::<WorldOverlay>(), PlacementId(0x77)).expect("stored when it was taken");
    let (gap, on_home) = (in_hand.pos.delta_f32(belongs.pos).length(), put.pos.delta_f32(belongs.pos).length());
    println!(
        "measurement: seated {seated}: the hand let go {gap:.3} m from the cup's home; the cup {on_home:.3} m from it; at the end chair {:.3} m, cup {:.3} m from where they were laid out",
        chair_off(&app),
        cup_off(&app)
    );
    assert!(chair_off(&app) < 0.02, "seated {seated}: the chair is home");
    assert!(on_home < 0.02, "seated {seated}: the cup is put on its home, {on_home} m off");
    let height = cup_was.pos.delta_f32(pose_of(&app, cup).pos).y;
    assert!(height.abs() < 0.02, "seated {seated}: the cup is on its table, {height} m");
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// Another thing stands where the cup belongs: it goes back where it was taken, and its home stays what it was.
#[test]
fn a_cup_whose_place_is_taken_goes_back_where_it_lay() {
    let Some((mut app, _, _, cup)) = tavern("") else { return };
    let cup_was = pose_of(&app, cup);
    let lies = WorldTransform { pos: cup_was.pos.offset(Vec3::new(0.35, 0.0, 0.0)), ..cup_was };
    let body = body_of(&app, cup);
    homes::store(app.world().resource::<WorldOverlay>(), PlacementId(0x77), &cup_was);
    app.world_mut().resource_mut::<Physics>().world_mut(&nav_ws()).unwrap().set_pose(body, lies);
    spawn_item(&mut app, &nav_ws(), 0x78, "misc_com_wood_fork", cup_was.pos, CUP_HALF);
    run_activity(&mut app, NPC, ROUND);
    let mut put = None;
    let over = until(&mut app, 90, |app| {
        let over = !results(app).is_empty();
        if put.is_none() && over {
            put = Some(pose_of(app, cup));
        }
        over
    });
    assert!(over && results(&app) == [Ok(Outcome::Done)], "{:?}", results(&app));
    let off = put.expect("put down").pos.delta_f32(lies.pos).length();
    assert!(off < 0.02, "back where it lay, {off} m off");
    let kept = homes::stored(app.world().resource::<WorldOverlay>(), PlacementId(0x77)).expect("a home");
    assert_eq!((kept.pos, kept.rotation), (cup_was.pos, cup_was.rotation));
}

/// Its home is out of an arm's reach (a shelf 2.3 m up): no hand can put it there, so it goes back where it was taken and is
/// never out of the hand on the way; its home stays.
#[test]
fn a_cup_whose_home_is_out_of_reach_goes_back_by_hand() {
    let record = r#"[define(kind: "sf.interact.activity", id: "t.take_and_put_back", value: (
        roles: {"seat": slot(all: ["seat"]), "cup": prop(any: ["tankard"], near: "seat", within_m: 4.0)},
        start: {"cup": {"sips": 1.0}}, goal: ["prop.cup.sips <= 0"], moves: [(use: "drink", role: "cup")],
    ))]"#;
    let Some((mut app, _, npc, cup)) = tavern(record) else { return };
    let lay = pose_of(&app, cup);
    // Where it is drawn (the harness does not draw): the hand takes it from there.
    app.world_mut().get_mut::<Transform>(cup).unwrap().translation = WorldPos::ORIGIN.delta_f32(lay.pos);
    let shelf = Vec3::new(1.55, 2.25, 2.2);
    spawn_table(&mut app, &nav_ws(), home().to_f64().as_vec3() + shelf, Vec3::new(0.3, 0.05, 0.3));
    let belongs = WorldTransform { pos: home().offset(shelf + Vec3::Y * (0.052 + CUP_HALF.y)), ..lay };
    homes::store(app.world().resource::<WorldOverlay>(), PlacementId(0x77), &belongs);
    run_activity(&mut app, NPC, "t.take_and_put_back");
    let (mut last, mut jump, mut highest, mut refused) = (lay.pos, 0.0_f32, 0.0_f32, None);
    let over = until(&mut app, 90, |app| {
        let at = pose_of(app, cup).pos;
        jump = jump.max(last.delta_f32(at).length());
        highest = highest.max(lay.pos.delta_f32(at).y);
        last = at;
        refused = refused.take().or_else(|| app.world().get::<ReachRefused>(npc).map(|r| r.reason.clone()));
        !results(app).is_empty()
    });
    assert!(over && results(&app) == [Ok(Outcome::Done)], "{:?}", results(&app));
    let off = pose_of(&app, cup).pos.delta_f32(lay.pos).length();
    println!("measurement: {off:.3} m from where it lay, at most {jump:.3} m a tick, {highest:.2} m up");
    assert!(off < 0.02 && refused.is_none(), "{off} m off, {refused:?}");
    assert!(jump < 0.15 && highest < 1.0, "moved without a hand: {jump} m in a tick, {highest} m up");
    let kept = homes::stored(app.world().resource::<WorldOverlay>(), PlacementId(0x77)).expect("a home");
    assert_eq!(kept.pos, belongs.pos);
}

/// What a hand other than an NPC's moves belongs where it comes to lie; an NPC's does not change that.
#[test]
fn what_the_player_moves_belongs_where_it_is_put() {
    let (mut app, _) = room("");
    let origin = home().to_f64().as_vec3();
    spawn_table(&mut app, &nav_ws(), origin + Vec3::new(0.0, -0.5, 0.0), Vec3::new(20.0, 0.5, 20.0));
    let at = Vec3::new(1.0, CUP_HALF.y + 0.002, 1.0);
    let cup = spawn_item(&mut app, &nav_ws(), 0x77, CUP, home().offset(at), CUP_HALF);
    let body = body_of(&app, cup);
    let stored = |app: &App| homes::stored(app.world().resource::<WorldOverlay>(), PlacementId(0x77));
    homes::store(app.world().resource::<WorldOverlay>(), PlacementId(0x77), &pose_of(&app, cup));
    let hand = |app: &mut App, to: Vec3, keeps: bool| {
        let view = WorldTransform { pos: home().offset(to + Vec3::Y), ..WorldTransform::IDENTITY };
        let e = app.world_mut().spawn((Holder::new(crate::walkers::walker_limits()), TickView(Some(view)))).id();
        if keeps {
            app.world_mut().entity_mut(e).insert(KeepsHome);
        }
        until(app, 1, |_| false);
        app.world_mut().write_message(CarryInput::GrabBody { holder: e, body });
        until(app, 1, |app| app.world().get::<Holder>(e).unwrap().carrier.held().is_some());
        assert_eq!(app.world().get::<Holder>(e).unwrap().carrier.held(), Some(body), "taken");
        app.update();
        app.update();
        let in_hand = stored(app);
        app.world_mut().write_message(CarryInput::Drop(e));
        app.update();
        let there = WorldTransform { pos: home().offset(to), ..WorldTransform::IDENTITY };
        app.world_mut().resource_mut::<Physics>().world_mut(&nav_ws()).unwrap().set_pose(body, there);
        until(app, 5, |_| false);
        in_hand
    };
    let in_hand = hand(&mut app, Vec3::new(-2.0, CUP_HALF.y + 0.002, 2.0), false);
    assert!(in_hand.is_none(), "in the player's hand it has no home");
    let put = pose_of(&app, cup);
    let now = stored(&app).expect("it lies still").pos.delta_f32(put.pos).length();
    assert!(now < 0.01, "its home is where it was put, {now} m off");
    hand(&mut app, Vec3::new(3.0, CUP_HALF.y + 0.002, -2.0), true);
    let (moved, kept) = (pose_of(&app, cup).pos.delta_f32(put.pos).length(), stored(&app).expect("a home").pos.delta_f32(put.pos).length());
    assert!(moved > 3.0 && kept < 0.01, "an NPC's hand moved it {moved} m and left its home ({kept} m)");
}

/// Every kind of end at every step of the round leaves nothing held, running or claimed, no channel of the body, and the cup
/// loose.
#[test]
fn every_end_at_every_step_leaves_nothing_held_or_claimed() {
    let Some((app, ..)) = tavern("") else { return };
    let steps = expected(&app);
    for end in [End::Cancel, End::Until, End::Above, End::Reaction, End::Fight, End::Death, End::Knockdown, End::TierZero, End::Despawn] {
        for (at, step) in steps.iter().enumerate() {
            let (mut app, chair, npc, cup) = tavern("").expect("loaded above");
            if matches!(end, End::Death | End::Knockdown) {
                mortal(&mut app, npc);
            }
            let (chair_was, cup_was) = (chair_at(&app, chair), pose_of(&app, cup));
            // As a schedule's: a free-time directive goes above it and does not cancel it (`MorrowindPolicy`).
            let mut spec = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new(ROUND)), DirectiveSource::Schedule);
            if end == End::Until {
                spec.limit = Some(Limit::Until(GameTime::from(GameInstant::from_minutes(OVER_MIN))));
            }
            let at_start = now(&app);
            let id = app.world_mut().resource_mut::<AiDirectives>().get_mut(ActorKey(NPC)).unwrap().push(spec, at_start, &MorrowindPolicy, &mut Vec::new());
            // Into the step: a third of a second (a walk, a clip under way).
            let (mut n, mut last, mut ticks) = (0, None, 0);
            let there = until(&mut app, 90, |app| {
                let now = doing(app, npc);
                if now != last {
                    n += usize::from(now.is_some());
                    last = now;
                }
                ticks += usize::from(n == at + 1);
                n == at + 1 && ticks > HZ / 3
            });
            assert!(there, "{end:?}: never at {step}");
            match end {
                End::Cancel => cancel(&mut app, NPC, id),
                End::Until => app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(OVER_MIN + 1),
                End::Above => {
                    let to = Location::new(nav_ws(), home().offset(Vec3::new(-3.0, 0.0, 4.0)));
                    push_from(&mut app, NPC, DirectiveKind::GoTo(to), DirectiveSource::Ambient);
                }
                End::Reaction => raise(&mut app, npc, AwarenessBand::Suspicious),
                End::Fight => promote(&mut app, npc),
                End::Death => slay(&mut app, npc),
                End::Knockdown => {
                    let point = app.world().get::<Mover>(npc).unwrap().loco.position;
                    app.world_mut().write_message(ImpactOnCharacter { entity: npc, by: None, impulse: KNOCKDOWN_IMPULSE + 5.0, point, direction: Vec3::X, shape: None });
                }
                End::TierZero => {
                    app.world_mut().entity_mut(npc).insert(Dormant);
                }
                End::Despawn => app.world_mut().entity_mut(npc).despawn(),
            }
            let mut clean = None;
            let over = until(&mut app, 40, |app| {
                clean = Some(left(app, npc, NPC));
                clean.as_ref().is_some_and(Vec::is_empty)
            });
            assert!(over, "{end:?} at {step}: still has {clean:?} ({:?})", doing(&app, npc));
            // A blow is dealt in `Update`, in no order with the reader of the results.
            app.update();
            let held = app.world_mut().query::<&Holder>().iter(app.world()).any(|h| h.carrier.held() == Some(body_of(&app, cup)));
            assert!(!held, "{end:?} at {step}: the cup is free");
            match end {
                // The ordinary end: what it began is put back.
                End::Cancel | End::Until => {
                    assert_eq!(results(&app), [Ok(Outcome::Ended)], "{end:?} at {step}");
                    assert!(!on_stack(&app, NPC, id));
                    let chair_off = chair_at(&app, chair).pos.delta_f32(chair_was.pos).length();
                    let fell = cup_was.pos.delta_f32(pose_of(&app, cup).pos).y;
                    assert!(chair_off < 0.02, "{end:?} at {step}: the chair is {chair_off} m off");
                    assert!(fell.abs() < 0.02, "{end:?} at {step}: the cup is on the table, {fell} m");
                }
                End::Above | End::Reaction | End::Fight | End::Death | End::Knockdown | End::TierZero => {
                    assert_eq!(results(&app), [Ok(Outcome::Preempted)], "{end:?} at {step}");
                    assert!(on_stack(&app, NPC, id), "{end:?} at {step}: still wanted");
                }
                End::Despawn => {}
            }
            if end == End::TierZero {
                assert!(app.world().entity(npc).contains::<AiLogicalBody>(), "demoted");
            }
        }
    }
}

/// Cancelled on its way to the cup: it never takes it.
#[test]
fn cancelled_on_the_way_to_the_cup_it_never_takes_it() {
    let Some((mut app, _, npc, _)) = tavern("") else { return };
    let id = run_activity(&mut app, NPC, ROUND);
    assert!(until(&mut app, 30, |app| doing(app, npc).as_deref() == Some("take drink")));
    for _ in 0..HZ / 4 {
        app.update();
    }
    cancel(&mut app, NPC, id);
    let mut held = false;
    until(&mut app, 8, |app| {
        held |= app.world().get::<Holder>(npc).is_some_and(|h| h.carrier.held().is_some());
        false
    });
    assert_eq!((held, results(&app)), (false, vec![Ok(Outcome::Ended)]));
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// While the put-down's clip plays on after its use ended, the hand and the pose are still its own; a reaction cuts it: the
/// reaction walks the body, not the follow-through.
#[test]
fn a_reaction_cuts_the_put_down_that_plays_on() {
    let Some((mut app, _, npc, _)) = tavern("") else { return };
    run_activity(&mut app, NPC, ROUND);
    let follows = |app: &App| app.world().get::<HeldHost>(npc).is_some_and(HeldHost::following);
    let hands = |app: &App| app.world().get::<WalkerBody>(npc).unwrap().asked(Part::Hands);
    let after = |app: &App| follows(app) && !app.world().entity(npc).contains::<ActiveUse>();
    assert!(until(&mut app, 60, after), "never put the cup down");
    let ask = hands(&app).expect("the hand is on its way back");
    assert!(ask.needs.meets(Channels::HANDS) && ask.keeps.meets(Channels::HANDS) && ask.keeps.has(Channel::Pose), "{ask:?}");
    raise(&mut app, npc, AwarenessBand::Suspicious);
    let owns = |app: &App| app.world().get::<Reaction>(npc).is_some_and(Reaction::owns);
    assert!(until(&mut app, 1, owns), "no reaction");
    app.update();
    app.update();
    assert!(owns(&app) && !follows(&app), "the clip holds the body under the reaction");
    assert_eq!(hands(&app), None);
}

/// `perform.stand_ins` from the Tunables store.
fn set_stand_ins(app: &mut App, on: bool) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.0.id_of(&PERFORM_STAND_INS).expect("registered").untyped();
    t.0.set(id, Value::Bool(on)).expect("a bool");
}

/// From the seat the cup is taken and put back by stand-ins (no clip plays over the seat) and drunk from on its clip; with
/// `perform.stand_ins` off the seated take is not playable: the round fails with the reason and never touches the cup.
/// Either way the seat is left as at any end.
#[test]
fn a_seated_take_is_a_stand_in_and_the_switch_turns_it_off() {
    let record = r#"[define(kind: "sf.interact.activity", id: "t.seated", value: (
        roles: {"seat": slot(all: ["seat"]), "cup": prop(any: ["tankard"], near: "seat", within_m: 1.5)},
        bases: ["seat"], start: {"cup": {"sips": 1.0}}, goal: ["prop.cup.sips <= 0"], moves: [(use: "drink", role: "cup")],
    ))]"#;
    for on in [true, false] {
        let Some((mut app, _, npc, _)) = tavern_seated(record) else { return };
        set_stand_ins(&mut app, on);
        run_activity(&mut app, NPC, "t.seated");
        let (mut held, mut stood_in, mut asks) = (false, Vec::new(), Vec::new());
        assert!(until(&mut app, 90, |app| {
            held |= app.world().get::<Holder>(npc).is_some_and(|h| h.carrier.held().is_some());
            if let Some(s) = app.world().get::<StandIn>(npc).filter(|s| stood_in.last() != Some(&s.label)) {
                stood_in.push(s.label.clone());
            }
            if let Some(a) = doing(app, npc).filter(|a| asks.last() != Some(a)) {
                asks.push(a);
            }
            !results(app).is_empty()
        }), "on {on}: never over, at {asks:?}");
        println!("on {on}: asks {asks:?}, stand-ins {stood_in:?}, {:?}", results(&app));
        if on {
            assert_eq!(results(&app), [Ok(Outcome::Done)]);
            assert_eq!(stood_in, ["scoot_in", "take cup", "put back cup", "scoot_out"], "the chair drawn up and out again around the cup");
            assert!(held, "it took the cup");
        } else {
            // No stand-ins: the chair stays where it was pulled out to, the cup out of reach and its take not playable.
            assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(why))] if why.contains("NoMove")), "{:?}", results(&app));
            assert!(!held && stood_in.is_empty(), "it never touched the cup");
        }
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0]);
        assert!(!app.world().entity(npc).contains::<StandIn>() && !app.world().entity(npc).contains::<InPlace>());
    }
}

/// The shipped seated round (`tavern.drink_and_sit`) whole: the chair pulled out, sat on, drawn back up to the table with its
/// sitter in it (the seat base's settle; no clip, so a stand-in), which brings the cup within the seated arm's reach (out of
/// it from where the chair was pulled out to); after the put-back the chair goes out again by as much, the body gets up and
/// pushes it home. Printed: how far the chair went and where it was at the take.
#[test]
fn the_shipped_seated_round_settles_in_drinks_and_settles_out() {
    let Some((mut app, chair, npc, cup)) = tavern_seated("") else { return };
    let (chair_was, cup_was) = (chair_at(&app, chair), pose_of(&app, cup));
    let chair_off = |app: &App| chair_at(app, chair).pos.delta_f32(chair_was.pos).length();
    run_activity(&mut app, NPC, SHIPPED);
    let (mut stood_in, mut most_out, mut at_take, mut asks) = (Vec::new(), 0.0_f32, None, Vec::new());
    let over = until(&mut app, 150, |app| {
        most_out = most_out.max(chair_off(app));
        if let Some(s) = app.world().get::<StandIn>(npc).filter(|s| stood_in.last() != Some(&s.label)) {
            stood_in.push(s.label.clone());
            if s.label == "take drink" {
                at_take = Some(chair_off(app));
            }
        }
        if let Some(a) = doing(app, npc).filter(|a| asks.last() != Some(a)) {
            asks.push(a);
        }
        !results(app).is_empty()
    });
    println!("asks {asks:?}; stand-ins {stood_in:?}; the chair went {most_out:.2} m out, {at_take:?} m at the take; {:?}", results(&app));
    assert!(over, "never over, at {asks:?}");
    assert_eq!(results(&app), [Ok(Outcome::Done)]);
    assert_eq!(stood_in, ["scoot_in", "take drink", "put back drink", "scoot_out"]);
    assert!(most_out > 0.7, "pulled out first: {most_out}");
    assert!(at_take.is_some_and(|m| m < 0.05), "drawn up to its home before the take: {at_take:?}");
    app.update();
    assert!(chair_off(&app) < 0.02, "pushed home: {}", chair_off(&app));
    let cup_off = pose_of(&app, cup).pos.delta_f32(cup_was.pos).length();
    assert!(cup_off < 0.03, "the cup back where it stood: {cup_off}");
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// An interruption while the chair settles in or out (a reaction, a fight, a death, a despawn) leaves at once as from any
/// seat: the settle stops where it is, nothing is left held, claimed or stood in for, and the chair rests where it got to.
#[test]
fn an_interruption_while_the_chair_settles_leaves_at_once() {
    for end in [End::Reaction, End::Fight, End::Death, End::Despawn] {
        for at in ["scoot_in", "scoot_out"] {
            let Some((mut app, chair, npc, _)) = tavern_seated("") else { return };
            if end == End::Death {
                mortal(&mut app, npc);
            }
            run_activity(&mut app, NPC, SHIPPED);
            let there = until(&mut app, 150, |app| app.world().get::<StandIn>(npc).is_some_and(|s| s.label == at));
            assert!(there, "{end:?}: never at {at}");
            until(&mut app, 1, |_| false);
            match end {
                End::Reaction => raise(&mut app, npc, AwarenessBand::Suspicious),
                End::Fight => promote(&mut app, npc),
                End::Death => slay(&mut app, npc),
                _ => app.world_mut().entity_mut(npc).despawn(),
            }
            let mut clean = None;
            let over = until(&mut app, 3, |app| {
                let stood_in = app.world().get_entity(npc).is_ok_and(|e| e.contains::<StandIn>());
                clean = Some(left(app, npc, NPC));
                clean.as_ref().is_some_and(Vec::is_empty) && !stood_in
            });
            assert!(over, "{end:?} at {at}: still has {clean:?}");
            let rests = chair_at(&app, chair).pos;
            until(&mut app, 1, |_| false);
            assert!(chair_at(&app, chair).pos.delta_f32(rests).length() < 1e-3, "{end:?} at {at}: the chair rests");
        }
    }
}

/// The settle is the base record's: under made-up use names the chair is drawn up by them; a seat base with no settle
/// leaves the chair where it was pulled out to and the cup out of the seated arm's reach: the round fails, the cup untouched.
#[test]
fn a_seat_settles_by_whatever_its_base_record_names() {
    const GRIPS: &str = r#"hands: both, grips: {
        "left": (at: "seat", palm: (t: (0.2, 0.0, 0.0), r: (0.0, 0.0, 90.0)), pose: "hook_handle", curl: 0.8),
        "right": (at: "seat", palm: (t: (-0.2, 0.0, 0.0), r: (0.0, 0.0, -90.0)), pose: "hook_handle", curl: 0.8)}"#;
    let base = |settle: &str| {
        format!(
            r#"[define(kind: "sf.interact.clip_family", id: "seat", value: (
                settle: (enter: false, hold: true, exit: true, leave: true),
                base: (at: slot, hips_on_top: true, parts: (enter: [(clip: "{{slot}}")], loop: [(clip: "{{slot}}")], exit: [(clip: "{{slot}}")]){settle}),
                measured: {{"Chair": "seat.chair"}},
            )),
            define(kind: "sf.interact.use", id: "chair.t_hunker", value: ({GRIPS}, prop_motion: slide(axis: "z", distance: 0.8), clips: "t.no_such_clip", length_s: 1.0)),
            define(kind: "sf.interact.use", id: "chair.t_unhunker", value: ({GRIPS}, prop_motion: slide(axis: "-z", distance: 0.8), clips: "t.no_such_clip", length_s: 1.0)),
            ]"#
        )
    };
    for (settle, done) in [(r#", settle_in: [(use: "t_hunker")], settle_out: [(use: "t_unhunker")]"#, true), ("", false)] {
        let Some((mut app, chair, npc, _)) = tavern_seated(&base(settle)) else { return };
        let chair_was = chair_at(&app, chair);
        run_activity(&mut app, NPC, SHIPPED);
        let (mut stood_in, mut held) = (Vec::new(), false);
        assert!(until(&mut app, 150, |app| {
            held |= app.world().get::<Holder>(npc).is_some_and(|h| h.carrier.held().is_some());
            if let Some(s) = app.world().get::<StandIn>(npc).filter(|s| stood_in.last() != Some(&s.label)) {
                stood_in.push(s.label.clone());
            }
            !results(app).is_empty()
        }), "done {done}: never over");
        println!("done {done}: stand-ins {stood_in:?}, {:?}", results(&app));
        if done {
            assert_eq!(results(&app), [Ok(Outcome::Done)]);
            assert_eq!(stood_in, ["t_hunker", "take drink", "put back drink", "t_unhunker"]);
        } else {
            assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
            assert!(!held && stood_in.is_empty(), "out of reach: never touched the cup, {stood_in:?}");
        }
        until(&mut app, 10, |_| false);
        assert!(chair_at(&app, chair).pos.delta_f32(chair_was.pos).length() < 0.02, "done {done}: the chair is home");
        assert_eq!(left(&app, npc, NPC), [""; 0]);
    }
}

/// A made-up move whose clip family no body has runs as a stand-in on the record's timing: its mark fires (its effect
/// empties the made-up quantity, which is the goal), and the round ends done.
#[test]
fn a_move_with_no_clip_is_a_stand_in_that_fires_its_mark() {
    let records = r#"[
        define(kind: "sf.interact.use", id: "tankard.t_tap", value: (
            grips: { "main": (at: "body", palm: (t: (0.087, 0.0, -0.055), r: (0.0, -60.0, 90.0)), pose: "wrap_cyl", curl: 1.0) },
            clips: "t.no_such_clip",
            channels: [hand_r], held: true, length_s: 1.0,
            marks: { "t.tap": (at_s: 0.4) },
            effects: [add(at: "t.tap", quantity: "taps", by: -1.0)],
        )),
        define(kind: "sf.interact.activity", id: "t.tap", value: (
            roles: {"seat": slot(all: ["seat"]), "cup": prop(any: ["tankard"], near: "seat", within_m: 1.5)},
            start: {"cup": {"taps": 1.0}}, goal: ["prop.cup.taps <= 0"], moves: [(use: "t_tap", role: "cup")],
        )),
    ]"#;
    let Some((mut app, _, npc, _)) = tavern(records) else { return };
    run_activity(&mut app, NPC, "t.tap");
    let mut stood_in = Vec::new();
    assert!(until(&mut app, 90, |app| {
        if let Some(s) = app.world().get::<StandIn>(npc).filter(|s| stood_in.last() != Some(&s.use_id)) {
            stood_in.push(s.use_id.clone());
        }
        !results(app).is_empty()
    }));
    assert_eq!(results(&app), [Ok(Outcome::Done)], "the mark fired its effect");
    assert_eq!(stood_in, [RecordId::new("tankard.t_tap")]);
    app.update();
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// Someone takes the cup while the NPC walks to it: what is left unwinds; once it sits, a cup that goes changes nothing.
#[test]
fn a_cup_that_goes_ends_the_round_only_while_it_is_needed() {
    for (at, over) in [("take drink", true), ("leave seat", false)] {
        let Some((mut app, _, npc, cup)) = tavern_seated("") else { return };
        run_activity(&mut app, NPC, SHIPPED);
        assert!(until(&mut app, 90, |app| doing(app, npc).as_deref() == Some(at)), "never at {at}");
        app.world_mut().entity_mut(cup).despawn();
        assert!(until(&mut app, 60, |app| !results(app).is_empty()));
        let result = results(&app);
        assert_eq!(matches!(result.as_slice(), [Ok(Outcome::Failed(_))]), over, "{result:?}");
        assert_eq!(result == [Ok(Outcome::Done)], !over, "{result:?}");
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0]);
    }
}

/// A `Custom` directive whose record is no activity is left to whoever serves it.
#[test]
fn an_unknown_custom_directive_is_not_ours() {
    let (mut app, _) = room("");
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    let id = run_activity(&mut app, NPC, "t.no_such_activity");
    for _ in 0..HZ {
        app.update();
    }
    assert!(activity(&app, npc).is_none() && on_stack(&app, NPC, id), "another host's");
}

/// The tick before the activities run, and how many bodies they wrote since the start ([`BodyWrites`]).
#[derive(Resource, Default)]
struct BeforeActivities(Tick);
#[derive(Resource, Default)]
struct BodyWrites(usize);

/// Who runs no activity and is asked for none is not looked at beyond that and keeps an unwritten body, a hundred ticks long;
/// somebody who sits in one is read each tick, and its body is written for a change only.
#[test]
fn who_is_asked_for_nothing_costs_no_body() {
    let (mut app, _) = room(&sit("t.sit", 60.0));
    app.init_resource::<BeforeActivities>().init_resource::<BodyWrites>().add_systems(
        FixedUpdate,
        (
            (|now: SystemChangeTick, mut before: ResMut<BeforeActivities>| before.0 = now.this_run())
                .after(sf_people_bevy::directive_drive::DirectiveSystems)
                .before(sf_people_bevy::performer::HostSystems::Activity),
            (|now: SystemChangeTick, before: Res<BeforeActivities>, bodies: Query<Ref<WalkerBody>>, mut writes: ResMut<BodyWrites>| {
                writes.0 += bodies.iter().filter(|b| b.last_changed().is_newer_than(before.0, now.this_run())).count();
            })
                .after(sf_people_bevy::performer::HostSystems::Activity)
                .before(sf_people_bevy::performer::HostSystems::Slot),
        ),
    );
    // One wanders, one is on post, one is asleep, one serves what no record of ours names; the last sits down.
    let idle = [(2, 2.0), (3, 3.0), (4, 4.0), (5, 5.0)].map(|(key, z)| sitter(&mut app, key, Vec3::new(-1.0, 0.0, z)));
    routine(&mut app, 3, home().offset(Vec3::new(-1.0, 0.0, 3.0)), 0.0);
    app.world_mut().entity_mut(idle[2]).insert(Dormant);
    run_activity(&mut app, 5, "t.no_such_activity");
    let read = |app: &App| app.world().resource::<ActivityBodiesRead>().0;
    let writes = |app: &App| app.world().resource::<BodyWrites>().0;
    let (read_0, writes_0) = (read(&app), writes(&app));
    for _ in 0..100 {
        app.update();
    }
    assert_eq!((read(&app) - read_0, writes(&app) - writes_0), (0, 0), "bodies read and written with nothing asked");

    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    let id = run_activity(&mut app, NPC, "t.sit");
    assert!(until(&mut app, 30, |app| doing(app, npc).as_deref() == Some("wait")), "it sits: {:?}", doing(&app, npc));
    assert!(writes(&app) > writes_0, "its start is a write");
    let (read_0, writes_0) = (read(&app), writes(&app));
    for _ in 0..100 {
        app.update();
    }
    assert_eq!((read(&app) - read_0, writes(&app) - writes_0), (100, 0), "one body read a tick, none written while it sits");
    cancel(&mut app, NPC, id);
    assert!(until(&mut app, 30, |app| activity(app, npc).is_none()) && writes(&app) > writes_0, "its end is a write");
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

#[path = "activity_base_tests.rs"]
mod bases;

#[path = "spot_clip_tests.rs"]
mod spot_clips;

#[path = "doing_tests.rs"]
mod windows;

#[path = "seat_at_table_tests.rs"]
mod at_table;

#[path = "spot_reach_tests.rs"]
mod spot_reach;
