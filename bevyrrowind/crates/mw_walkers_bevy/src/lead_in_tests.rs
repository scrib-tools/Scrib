//! `IN9b` chair pull-out on the walker host ([`sf_people_bevy::lead_in`]), headless on the slot-use harness
//! ([`super::slot_use_tests`]: the drive's flat navmesh room, the claim table, two chairs) with physics, the held host
//! and the base pack's object-use data. Chair A is a listed movable piece (class `chair`, a `Fixed` body); the
//! body's graph carries the seat loop and synthetic `use.pull_out.chair` / `use.push_in.chair` clips with marks.
//! Exact: the NPC pulls chair A back by the data's slide before it sits (one rest, its own claim kept), sits on
//! the moved slot frame, and after the window ends pushes it back to where it stood before releasing its claim;
//! a body without the pull clip sits on the unmoved chair (warned, never a silent jump). `IN9b2`: both uses start
//! from the pack's stand spot behind the backrest (read from the data), the NPC walks
//! from there to the moved chair's entrance, and a seat user is aligned onto the spot before its use starts.
#![allow(clippy::default_trait_access, reason = "empty verb and disabled lists: this crate has no smallvec dependency")]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::TimeUpdateStrategy;
use mw_ai::MorrowindPolicy;
use sf_ai::{AwarenessBand, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, Limit, SlotWant};
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiSightPlugin};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, Event, cook_clip};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller_bevy::Mover;
use sf_coords::WorldTransform;
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::object_use::PropMotion;
use sf_interaction_bevy::sf_interaction::{SlotRef, UserKey};
use sf_interaction_bevy::{
    ActiveUse, Furniture, FurnitureRested, HOME_NEAR_M, IndexChange, InteractionClaims, InteractionIndex, ObjectUseData, SeatLead, USE_ALIGN_MPS, USE_FOLLOW_GAIN, USE_ROUND_MPS, USE_TURN_IN_M, UseProblem, UseWarning,
    rebuild_interaction_data, rebuild_object_use_data,
};
use sf_tunables_bevy::Tunables;
use sf_tunables_bevy::sf_tunables::Value;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{Location, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef};
use sf_world::PlacementOverlay;
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};

use super::activity_tests::{mortal, slay, tune};
use super::drive_tests::{Floor, home, nav_ws, spawn_wanderer};
use super::search_tests::raise;
use super::slot_use_tests::{HZ, LOOP, chair, chairs_app, run_until_seated, using};
use crate::directive_drive::DirectiveDrive;
use crate::reaction::Reaction;
use sf_people_bevy::slot_use::WalkerSlotUse;

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
/// Chair A (placement 1) 2 m east of the place, as the slot-use harness puts it.
const CHAIR_A: Vec3 = Vec3::new(2.0, 0.0, 0.0);
pub(super) const PULL: &str = "use.pull_out.chair";
pub(super) const PUSH: &str = "use.push_in.chair";
pub(super) const OPEN_MIN: u64 = 8 * 60;
pub(super) const UNTIL_MIN: u64 = 9 * 60;

/// The walk for every reference; the use clips with their marks (contact at 0.2 s, release at 0.8 s).
struct Clips(sf_anim::Clip, bool);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        let mut clip = self.0.clone();
        if self.1 && (reference == PULL || reference == PUSH) {
            clip.events = vec![
                Event::point(0.1, "attach"),
                Event::point(0.2, "contact.left"),
                Event::point(0.2, "contact.right"),
                Event::point(0.8, "release"),
            ];
        }
        Ok((ProductKey::new("anim.cook", reference), clip))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// A walk under the full-body montage slot; slot clips: the seat loop and `uses`.
pub(super) fn asset(uses: &[&str]) -> Arc<AnimAsset> {
    asset_marked(uses, true)
}

/// [`asset`], its use clips with their marks or (`marked` false) with none, as a stale bake left them (BG-213).
fn asset_marked(uses: &[&str], marked: bool) -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let walk = cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap();
    let names: Vec<String> = std::iter::once(LOOP).chain(uses.iter().copied()).map(|n| format!("{n:?}")).collect();
    let ron = format!(
        r#"(nodes: {{"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "{}", input: "walk")}}, layers: [(node: "full_slot")], slot_clips: [{}])"#,
        mw_graphs::names::slots::FULL,
        names.join(", ")
    );
    let mut source = Clips(walk, marked);
    let graph = compile_str("npc", &ron, &skeleton, &mut source).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(source.clip(&c.reference).unwrap().1)).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

#[derive(Resource, Default)]
struct Rested(Vec<FurnitureRested>);

fn gather(mut rested: MessageReader<FurnitureRested>, mut seen: ResMut<Rested>) {
    seen.0.extend(rested.read().copied());
}

/// Every object-use warning of the run (BG-219: a use whose clip the host did not bind warns `NoClip`).
#[derive(Resource, Default)]
struct Warned(Vec<UseWarning>);

fn gather_warnings(mut warnings: MessageReader<UseWarning>, mut seen: ResMut<Warned>) {
    seen.0.extend(warnings.read().cloned());
}

/// The uses that ran without their clip's clock.
fn no_clip(app: &App) -> Vec<String> {
    let warned = &app.world().resource::<Warned>().0;
    warned.iter().filter(|w| matches!(w.problem, UseProblem::NoClip(_))).map(|w| w.use_id.as_str().to_owned()).collect()
}

fn chair_pose() -> WorldTransform {
    WorldTransform { pos: home().offset(CHAIR_A), ..WorldTransform::IDENTITY }
}

/// The harness with physics and the pack's object uses; chair A listed as a movable `chair` with its body.
pub(super) fn setup() -> (App, BodyId) {
    let mut app = chairs_app(&chair(), |app| {
        if !app.is_plugin_added::<TunablesPlugin>() {
            app.add_plugins(TunablesPlugin);
        }
        app.add_plugins(PhysicsPlugin::default())
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .init_resource::<Rested>()
            .init_resource::<Warned>()
            .add_systems(Update, (gather, gather_warnings));
        crate::walkers::add_held(app);
    });
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, &OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let ws = nav_ws();
    let desc = BodyDesc::new(BodyKind::Fixed, chair_pose(), ShapeRef::Box(Vec3::new(0.22, 0.45, 0.22)), Layer::STATIC);
    let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(1), body);
    let placement = Placement {
        id: PlacementId(1),
        base: RecordRef::new("STAT", "furn_com_r_chair_01"),
        model: None,
        transform: chair_pose(),
        class: PlacementClass::Static,
        flags: PlacementFlags::empty(),
    };
    app.world_mut().resource_mut::<Furniture>().list(&ws, bevy_math::IVec3::ZERO, placement, Some(RecordId::new("chair")));
    (app, body)
}

/// A wanderer 1 m south of home whose body plays `uses`, its stack: the wander, then a schedule `UseNear` of the
/// chairs until 09:00.
pub(super) fn spawn_user(app: &mut App, uses: &[&str]) -> Entity {
    spawn_user_with(app, Animator::new(asset(uses)))
}

/// [`spawn_user`] drawn by `animator`.
pub(super) fn spawn_user_with(app: &mut App, animator: impl Bundle) -> Entity {
    let e = spawn_wanderer(app, &nav_ws(), home().offset(Vec3::new(1.0, 0.0, 1.0)), 1, 8);
    let body = app.world_mut().spawn(animator).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(body);
    let now = GameTime::from(GameInstant::from_minutes(OPEN_MIN));
    let mut stack = DirectiveStack::new(ActorKey(1), now);
    let mut events = Vec::new();
    let here = Location::new(nav_ws(), home());
    let wander = DirectiveKind::StayNear { home: here.clone(), radius: 3.0 };
    stack.push(DirectiveSpec::new(wander, DirectiveSource::Record).repeating(), now, &MorrowindPolicy, &mut events);
    let use_near = DirectiveKind::UseNear { place: here, radius: 10.0, want: SlotWant { all: vec!["seat".to_owned()] } };
    let until = Limit::Until(GameTime::from(GameInstant::from_minutes(UNTIL_MIN)));
    stack.push(DirectiveSpec::new(use_near, DirectiveSource::Schedule).limit(until), now, &MorrowindPolicy, &mut events);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(1)), DirectiveDrive::default(), AiAwareness::default()));
    e
}

pub(super) fn chair_at(app: &App, body: BodyId) -> WorldTransform {
    app.world().resource::<Physics>().world(&nav_ws()).and_then(|w| w.pose(body)).expect("chair body")
}

fn seat_frame(app: &App) -> Vec3 {
    app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: PlacementId(1), slot: 0 }).unwrap().world.translation
}

fn feet(app: &App, e: Entity) -> Vec3 {
    app.world().get::<Mover>(e).unwrap().loco.position.to_f64().as_vec3()
}

/// How far `chair.pull_out` slides the chair (the data's `prop_motion`; the test chair's seat frame is the world's).
fn pull(app: &App) -> Vec3 {
    let data = app.world().resource::<ObjectUseData>();
    match data.table().get(&RecordId::new("chair.pull_out")).expect("the pull-out").prop_motion {
        PropMotion::Slide { axis, distance } => axis * distance,
        ref other => panic!("the pull-out slides: {other:?}"),
    }
}

/// Where `use_id`'s stand spot is in slot A's current frame (the data's `approach`).
fn spot(app: &App, use_id: &str) -> (Vec3, f32) {
    let a = app.world().resource::<ObjectUseData>().table().get(&RecordId::new(use_id)).and_then(|u| u.approach).expect("an approach in the data");
    let world = app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: PlacementId(1), slot: 0 }).unwrap().world;
    a.in_frame(&world)
}

/// The feet on the tick `use_id` starts on `e` (ticks while waiting run `app`), or `None`.
fn feet_at_start(app: &mut App, e: Entity, use_id: &str, ticks: usize, mut each: impl FnMut(&App)) -> Option<Vec3> {
    for _ in 0..ticks {
        app.update();
        each(app);
        if app.world().get::<ActiveUse>(e).is_some_and(|a| a.use_id.as_str() == use_id) {
            return Some(feet(app, e));
        }
    }
    None
}

pub(super) fn holds_claim(app: &App) -> bool {
    app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(ActorKey(1))).is_some()
}

#[test]
fn an_npc_pulls_the_chair_out_sits_and_pushes_it_back() {
    let (mut app, body) = setup();
    let npc = spawn_user(&mut app, &[PULL, PUSH]);
    let start = chair_at(&app, body);
    // `IN9b2`: the pull starts from the stand spot behind the backrest (walked to, within the arrive distance).
    let (behind, _) = spot(&app, "chair.pull_out");
    let at = feet_at_start(&mut app, npc, "chair.pull_out", 30 * HZ, |_| {}).expect("the pull never started");
    assert!((at - behind).with_y(0.0).length() < 0.2, "pulled from behind the backrest: {at} vs {behind}");
    run_until_seated(&mut app, &[npc], 30).expect("never sat");
    assert_eq!(using(&app, npc), Some(SlotRef { placement: PlacementId(1), slot: 0 }), "chair A");
    let pulled = chair_at(&app, body);
    let moved = start.pos.delta_f32(pulled.pos);
    assert!((moved - pull(&app)).length() < 1e-3, "pulled as the data says ({}): {moved}", pull(&app));
    assert_eq!(app.world().resource::<Rested>().0.len(), 1, "one rest");
    assert!(holds_claim(&app), "its own pull kept its claim");
    let seat = seat_frame(&app);
    assert!((seat - start.pos.to_f64().as_vec3() - pull(&app)).length() < 1e-3, "the slot followed");
    for _ in 0..HZ {
        app.update();
    }
    assert!((feet(&app, npc) - seat).with_y(0.0).length() < 0.05, "seated on the moved frame");

    // 09:01: up, the chair pushed back where it stood, then the claim released.
    app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
    // The push starts from the same spot of the moved seat (walked back to from the exit).
    let (behind, _) = spot(&app, "chair.push_in");
    let at = feet_at_start(&mut app, npc, "chair.push_in", 10 * HZ, |_| {}).expect("the push never started");
    assert!((at - behind).with_y(0.0).length() < 0.2, "pushed from behind the backrest: {at} vs {behind}");
    let mut released_with_chair_back = None;
    for _ in 0..5 * HZ {
        app.update();
        if released_with_chair_back.is_none() && !holds_claim(&app) {
            released_with_chair_back = Some(chair_at(&app, body).pos.delta_f32(start.pos).length());
        }
    }
    let back = released_with_chair_back.expect("the claim was never released");
    assert!(back < 1e-3, "released before the chair was back ({back} m off)");
    assert_eq!(app.world().resource::<Rested>().0.len(), 2, "pulled, pushed");
    assert_eq!(no_clip(&app), Vec::<String>::new(), "BG-219: both uses ran on their clip's clock");
}

#[test]
fn without_the_pull_clip_the_npc_sits_on_the_unmoved_chair() {
    let (mut app, body) = setup();
    let npc = spawn_user(&mut app, &[]);
    let start = chair_at(&app, body);
    run_until_seated(&mut app, &[npc], 30).expect("never sat");
    assert_eq!(chair_at(&app, body).pos, start.pos);
    assert!(app.world().resource::<Rested>().0.is_empty());
    assert!((feet(&app, npc) - seat_frame(&app)).with_y(0.0).length() < 0.25);
}

/// Runs until the NPC walks from the pulled-out chair's back to its entrance, `n` ticks into it.
fn until_walking_round(app: &mut App, npc: Entity, n: usize) {
    let mut on = 0;
    for _ in 0..30 * HZ {
        app.update();
        let rounds = app.world().get::<WalkerSlotUse>(npc).is_some_and(|u| u.round_intent().is_some());
        on += usize::from(rounds && app.world().get::<ActiveUse>(npc).is_none() && app.world().resource::<Rested>().0.len() == 1);
        if on > n {
            return;
        }
    }
    panic!("never walked round the chair");
}

/// The window ends while it walks round the chair it pulled out: it goes back behind it and pushes it in from there.
#[test]
fn ended_while_it_walks_round_the_chair_it_pushes_it_in_from_behind() {
    let (mut app, body) = setup();
    let npc = spawn_user(&mut app, &[PULL, PUSH]);
    let start = chair_at(&app, body);
    until_walking_round(&mut app, npc, HZ / 3);
    app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
    let (behind, _) = spot(&app, "chair.push_in");
    let at = feet_at_start(&mut app, npc, "chair.push_in", 10 * HZ, |_| {}).expect("the push never started");
    assert!((at - behind).with_y(0.0).length() < 0.2, "pushed from behind the backrest: {at} vs {behind}");
    for _ in 0..5 * HZ {
        app.update();
    }
    assert!(chair_at(&app, body).pos.delta_f32(start.pos).length() < 1e-3 && !holds_claim(&app), "back, and free");
}

/// A reaction while it walks round the chair has the body at once: the use is over, the chair stays out.
#[test]
fn a_reaction_while_it_walks_round_the_chair_has_the_body() {
    let (mut app, body) = setup();
    app.add_plugins(AiSightPlugin::<Floor>::default());
    let npc = spawn_user(&mut app, &[PULL, PUSH]);
    app.world_mut().entity_mut(npc).insert(Reaction::new(1.4));
    let start = chair_at(&app, body);
    until_walking_round(&mut app, npc, HZ / 3);
    raise(&mut app, npc, AwarenessBand::Suspicious);
    let owns = |app: &App| app.world().get::<Reaction>(npc).is_some_and(Reaction::owns);
    assert!((0..HZ).any(|_| {
        app.update();
        owns(&app)
    }));
    for _ in 0..4 {
        app.update();
    }
    assert!(owns(&app), "still reacting");
    assert!(app.world().get::<WalkerSlotUse>(npc).is_none() && !holds_claim(&app), "the chair has it still");
    let mut pushed = false;
    for _ in 0..2 * HZ {
        app.update();
        pushed |= app.world().get::<ActiveUse>(npc).is_some() && owns(&app);
    }
    let out = start.pos.delta_f32(chair_at(&app, body).pos);
    assert!(!pushed && (out - pull(&app)).length() < 1e-3, "the chair stays out: {out}");
}

/// A `UseNear` sitter killed as the pull starts, during it, on the walk round or seated leaves no claim and no use.
/// The world as a save has it, loaded: the overlay through its bytes, the chair listed where the overlay has it.
fn reload(app: &mut App) {
    let overlay = app.world().resource::<WorldOverlay>().0.clone();
    let bytes = overlay.read().unwrap().to_bytes();
    let loaded = PlacementOverlay::from_bytes(&bytes).expect("the overlay loads");
    let chair = loaded.placed(PlacementId(1)).expect("the moved chair is saved").1.clone();
    *overlay.write().unwrap() = loaded;
    app.world_mut().resource_mut::<Furniture>().list(&nav_ws(), bevy_math::IVec3::ZERO, chair, Some(RecordId::new("chair")));
}

/// A chair an earlier sitter left out, all the way or half-way: the next one pulls only what is missing, and pushes it
/// where it belongs, also after a save and load. `interact.home.near_m` says what is out enough.
#[test]
fn the_next_sitter_brings_home_a_chair_left_out() {
    for (half_way, near) in [(false, None), (true, None), (true, Some(0.5))] {
        let (mut app, body) = setup();
        if let Some(near) = near {
            tune(&mut app, &HOME_NEAR_M, near);
        }
        // Chair A only.
        app.world_mut().write_message(IndexChange::unload(PlacementId(2)));
        let start = chair_at(&app, body);
        let npc = spawn_user(&mut app, &[PULL, PUSH]);
        mortal(&mut app, npc);
        let out = |app: &App| start.pos.delta_f32(chair_at(app, body).pos);
        let all = pull(&app).length();
        let there = (0..40 * HZ).any(|_| {
            app.update();
            if half_way { out(&app).length() > all * 0.4 } else { using(&app, npc).is_some() }
        });
        assert!(there, "half way {half_way}: never there");
        slay(&mut app, npc);
        for _ in 0..HZ {
            app.update();
        }
        let left = out(&app);
        println!("half way {half_way}: left out {left:.3}");
        assert!(if half_way { left.length() > 0.2 && left.length() < all - 0.1 } else { (left - pull(&app)).length() < 1e-3 }, "{left}");
        app.world_mut().entity_mut(npc).despawn();
        app.update();
        reload(&mut app);

        let next = spawn_user(&mut app, &[PULL, PUSH]);
        let (mut pulled, mut furthest) = (false, 0.0_f32);
        let sat = (0..40 * HZ).any(|_| {
            app.update();
            pulled |= app.world().get::<ActiveUse>(next).is_some_and(|a| a.use_id.as_str() == "chair.pull_out");
            furthest = furthest.max(out(&app).length());
            using(&app, next).is_some()
        });
        assert!(sat, "half way {half_way}: the next one never sat");
        assert_eq!(pulled, half_way && near.is_none(), "pulled only a chair that was not out");
        if near.is_some() {
            assert!((out(&app) - left).length() < 1e-3, "near enough to all the way out: not moved");
            continue;
        }
        assert!((out(&app) - pull(&app)).length() < 1e-3 && furthest < all + 1e-3, "as far out as the data says: {} ({furthest})", out(&app));
        app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
        let gone = (0..30 * HZ).any(|_| {
            app.update();
            !holds_claim(&app)
        });
        assert!(gone && out(&app).length() < 1e-3, "half way {half_way}: pushed home, {} off", out(&app));
    }
}

#[test]
fn a_sitter_killed_at_any_moment_leaves_no_claim_and_no_use() {
    for after in [0, 1, 2, 3, HZ / 2, HZ, 2 * HZ, 20 * HZ] {
        let (mut app, _) = setup();
        let npc = spawn_user(&mut app, &[PULL, PUSH]);
        mortal(&mut app, npc);
        let began = (0..30 * HZ).any(|_| {
            app.update();
            app.world().get::<WalkerSlotUse>(npc).is_some_and(WalkerSlotUse::has_body)
        });
        assert!(began, "never at the chair");
        for _ in 0..after {
            app.update();
        }
        assert!(holds_claim(&app), "{after}: at the chair");
        slay(&mut app, npc);
        for _ in 0..6 {
            app.update();
        }
        let w = app.world();
        assert!(w.get::<crate::physics::Dead>(npc).is_some());
        assert!(w.get::<WalkerSlotUse>(npc).is_none() && w.get::<ActiveUse>(npc).is_none(), "{after}: still uses the chair");
        assert!(!holds_claim(&app), "{after}: the claim stays");
    }
}

/// `interact.use.round_mps`, `turn_in_m` and `follow_gain` from the store change how the body goes with and round the chair.
#[test]
fn the_way_round_the_chair_follows_its_tunables() {
    let way = |set: Option<(&sf_tunables_bevy::sf_tunables::Def<f32>, f64)>| {
        let (mut app, _) = setup();
        let npc = spawn_user(&mut app, &[PULL, PUSH]);
        if let Some((def, to)) = set {
            tune(&mut app, def, to);
        }
        let mut way = Vec::new();
        for _ in 0..30 * HZ {
            app.update();
            let m = app.world().get::<Mover>(npc).unwrap();
            way.push((m.loco.position, m.loco.motion.yaw));
            if using(&app, npc).is_some() {
                return way;
            }
        }
        panic!("never sat with {:?}", set.map(|s| s.1));
    };
    let shipped = way(None);
    assert_eq!(shipped, way(None), "the same run twice");
    assert!(way(Some((&USE_ROUND_MPS, 0.4))).len() > shipped.len() + HZ / 2, "a slower pace takes longer");
    assert_ne!(shipped, way(Some((&USE_TURN_IN_M, 0.0))));
    assert_ne!(shipped, way(Some((&USE_FOLLOW_GAIN, 0.0))));
}

// --- Seat users (`IN9b` player side): the framework's `SeatLead` run by a host body -------------------------------

const SLOT_A: SlotRef = SlotRef { placement: PlacementId(1), slot: 0 };

/// The harness with [`sf_people_bevy::lead_in::seat_leads`] over walker bodies (the player's host is the same system over its
/// avatar feed), and a body that plays `uses` with chair A's pull-out asked of it.
fn seat_lead_setup(uses: &[&str]) -> (App, BodyId, Entity) {
    seat_lead_setup_with(asset(uses))
}

fn seat_lead_setup_with(asset: Arc<AnimAsset>) -> (App, BodyId, Entity) {
    let (mut app, body) = setup();
    app.add_systems(bevy_app::FixedUpdate, sf_people_bevy::lead_in::seat_leads::<Mover>);
    let e = spawn_wanderer(&mut app, &nav_ws(), home().offset(Vec3::new(1.0, 0.0, 1.0)), 1, 8);
    let anim = app.world_mut().spawn(Animator::new(asset)).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
    let seat = app.world().resource::<InteractionIndex>().0.get(SLOT_A).unwrap().world.rotation;
    let lead = SeatLead { slot: SLOT_A, use_id: RecordId::new("chair.pull_out"), seat, leave: false, done: None };
    app.world_mut().entity_mut(e).insert(lead);
    (app, body, e)
}

fn lead_done(app: &App, e: Entity) -> Option<bool> {
    app.world().get::<SeatLead>(e).and_then(|l| l.done)
}

#[test]
fn a_seat_lead_runs_the_pull_out_on_the_host_body_and_is_done_once_the_chair_rested() {
    let (mut app, body, e) = seat_lead_setup(&[PULL, PUSH]);
    let start = chair_at(&app, body);
    let mut ticks = 0;
    while lead_done(&app, e).is_none() && ticks < 5 * HZ {
        app.update();
        ticks += 1;
    }
    assert_eq!(lead_done(&app, e), Some(true), "ran, then done");
    let moved = start.pos.delta_f32(chair_at(&app, body).pos);
    assert!((moved - pull(&app)).length() < 1e-3, "pulled as the data says ({}): {moved}", pull(&app));
    assert_eq!(app.world().resource::<Rested>().0.len(), 1, "one rest");
    assert!((seat_frame(&app) - start.pos.to_f64().as_vec3() - pull(&app)).length() < 1e-3, "the slot followed");
    assert!(app.world().get::<sf_people_bevy::lead_in::SeatLeadRun>(e).is_none(), "the host's run is over");
}

/// BG-219 (the player's second Sit, an NPC's pull-out after its cup), on the baked humanoid (its hand bones are
/// sampled: the synthetic biped has none, so its runs always waited out `interact.use.bones_wait_s` and hid this):
/// a body that hosted a use before runs its next lead-ins on their clip's clock too, the same use again included.
/// The asks come from `FixedUpdate`, as the game's.
#[test]
fn on_the_baked_clips_a_body_that_hosted_before_runs_its_next_leads_on_their_clip_clock() {
    let Some(asset) = super::held_real_tests::baked_humanoid() else { return };
    let (mut app, body) = setup();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin).add_systems(bevy_app::FixedUpdate, sf_people_bevy::lead_in::seat_leads::<Mover>);
    let e = spawn_wanderer(&mut app, &nav_ws(), home().offset(Vec3::new(1.0, 0.0, 1.0)), 1, 8);
    let anim = app.world_mut().spawn((Animator::new(asset), sf_anim_bevy::AnimLod::forced(sf_anim_bevy::AnimTier::A0))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
    let start = chair_at(&app, body);
    let seat = app.world().resource::<InteractionIndex>().0.get(SLOT_A).unwrap().world.rotation;
    for (n, use_id) in ["chair.pull_out", "chair.push_in", "chair.pull_out"].into_iter().enumerate() {
        let lead = SeatLead { slot: SLOT_A, use_id: RecordId::new(use_id), seat, leave: use_id == "chair.push_in", done: None };
        app.world_mut().entity_mut(e).insert(lead);
        let mut ticks = 0;
        while lead_done(&app, e).is_none() && ticks < 10 * HZ {
            app.update();
            ticks += 1;
        }
        assert_eq!(lead_done(&app, e), Some(true), "lead {n} ({use_id}) ran, then done");
        assert_eq!(no_clip(&app), Vec::<String>::new(), "lead {n} ({use_id}) ran without its clip's clock");
    }
    let moved = start.pos.delta_f32(chair_at(&app, body).pos);
    assert!((moved - pull(&app)).length() < 0.01, "out, in, out again: {moved}");
}

/// `IN9b2`: the host aligns the seat user onto the stand spot (feet and facing) before the use starts; a slower
/// `interact.use.align_mps` (the tunables store) takes longer to get there.
#[test]
fn a_seat_lead_aligns_the_body_onto_the_stand_spot_first_at_the_tunable_speed() {
    let ticks_to_start = |mps: Option<f64>| {
        let (mut app, _, e) = seat_lead_setup(&[PULL, PUSH]);
        if let Some(v) = mps {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.0.id_of(&USE_ALIGN_MPS).expect("registered").untyped();
            t.0.set(id, Value::Float(v)).expect("in range");
        }
        let (to, yaw) = spot(&app, "chair.pull_out");
        let mut ticks = 0;
        let at = feet_at_start(&mut app, e, "chair.pull_out", 10 * HZ, |_| ticks += 1).expect("the pull never started");
        assert!((at - to).with_y(0.0).length() < 1e-3, "on the spot: {at} vs {to}");
        let facing = app.world().get::<Mover>(e).unwrap().loco.motion.yaw;
        assert!((facing - yaw).abs() < 1e-3, "facing the spot's way: {facing} vs {yaw}");
        ticks
    };
    let (fast, slow) = (ticks_to_start(None), ticks_to_start(Some(0.3)));
    assert!(slow > fast + HZ, "a slower align takes longer: {slow} vs {fast} ticks");
}

#[test]
fn a_seat_lead_without_the_clip_is_done_at_once_and_the_chair_stays() {
    let (mut app, body, e) = seat_lead_setup(&[]);
    let start = chair_at(&app, body);
    for _ in 0..HZ {
        app.update();
    }
    assert_eq!(lead_done(&app, e), Some(false), "never ran (warned, never a silent jump)");
    assert_eq!(chair_at(&app, body).pos, start.pos);
    assert!(app.world().resource::<Rested>().0.is_empty());
}

#[test]
fn a_seat_lead_removed_mid_use_stops_the_pull_where_it_is() {
    let (mut app, body, e) = seat_lead_setup(&[PULL, PUSH]);
    let start = chair_at(&app, body);
    let mut ticks = 0;
    while start.pos.delta_f32(chair_at(&app, body).pos).length() < 0.05 && ticks < 5 * HZ {
        app.update();
        ticks += 1;
    }
    app.world_mut().entity_mut(e).remove::<SeatLead>();
    for _ in 0..HZ {
        app.update();
    }
    let off = start.pos.delta_f32(chair_at(&app, body).pos).length();
    assert!(off > 0.05 && off < pull(&app).length() - 1e-3, "stopped part way: {off} m");
    assert_eq!(app.world().resource::<Rested>().0.len(), 1, "rested where it stopped");
    assert!(app.world().get::<sf_people_bevy::lead_in::SeatLeadRun>(e).is_none());
}

// --- BG-213: the chain on the last bake's clips (the game's graph and marks, posed by the animation plugin) --------

/// The harness with the animation plugin; the walker drawn by the baked humanoid (`None`: no install or bake).
fn real_setup() -> Option<(App, BodyId, Entity)> {
    let asset = super::held_real_tests::baked_humanoid()?;
    let (mut app, body) = setup();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    let npc = spawn_user_with(&mut app, (Animator::new(asset), sf_anim_bevy::AnimLod::forced(sf_anim_bevy::AnimTier::A0)));
    Some((app, body, npc))
}

/// BG-213, NPC side on the real clips: walk to the stand spot, pull the chair out (the clip's own marks end the
/// use), walk round to the moved entrance, sit; at the window's end stand, push it back, release the claim.
#[test]
fn on_the_baked_clips_an_npc_pulls_out_sits_stands_and_pushes_in() {
    let Some((mut app, body, npc)) = real_setup() else { return };
    let start = chair_at(&app, body);
    feet_at_start(&mut app, npc, "chair.pull_out", 30 * HZ, |_| {}).expect("the pull never started");
    let pulled_in = run_until_seated(&mut app, &[npc], 30).expect("never sat after the pull");
    let moved = start.pos.delta_f32(chair_at(&app, body).pos);
    println!("seated {pulled_in} ticks ({HZ} Hz) after the pull started; chair moved {moved}");
    assert!(moved.length() > 0.1, "the clip pulled the chair out: {moved}");
    assert_eq!(app.world().resource::<Rested>().0.len(), 1, "one rest");
    app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
    feet_at_start(&mut app, npc, "chair.push_in", 10 * HZ, |_| {}).expect("the push never started");
    let mut released = None;
    for tick in 0..8 * HZ {
        app.update();
        if !holds_claim(&app) {
            released = Some(tick);
            break;
        }
    }
    let tick = released.expect("the claim was never released: the push-in never ended");
    let back = chair_at(&app, body).pos.delta_f32(start.pos).length();
    println!("push-in over in {tick} ticks, chair {back:.3} m from where it stood");
    assert!(back < 0.02, "pushed back where it stood: {back} m off");
    assert!(app.world().get::<ActiveUse>(npc).is_none(), "no use left running");
    assert_eq!(no_clip(&app), Vec::<String>::new(), "BG-219: both uses ran on their clip's clock");
}

/// BG-213: a pull-out clip with no `release` mark (a stale bake) is stopped at its clip's end by the host: the lead is
/// done and nothing keeps running (it used to run forever, the body stuck reaching for the chair).
#[test]
fn a_seat_lead_whose_clip_has_no_release_mark_ends_at_the_clip_end() {
    let (mut app, _, e) = seat_lead_setup_with(asset_marked(&[PULL, PUSH], false));
    let mut ticks = 0;
    while lead_done(&app, e).is_none() && ticks < 10 * HZ {
        app.update();
        ticks += 1;
    }
    assert!(lead_done(&app, e).is_some(), "the lead never ended");
    assert!(app.world().get::<ActiveUse>(e).is_none(), "no use left running");
}
