//! Reachability over the real path (`bevyrrowind/docs/specs/delirium-reactions.md` D3): a landed blow with the rules'
//! push on a fighter's body becomes one `Stagger` through combat's trigger (`mw_player_bevy::hit_tint`), the framework's seam
//! (`sf_anim_bevy::tint`) and this crate's provider on the real `base_anim.nif` skeleton: the body is marked capable,
//! the pool builds off the frame, the tint takes a pooled agent (none built at the start), the partial ragdoll steps
//! (`Ready`), its parts are shown as the body's physics pose (the upper body gives along the blow, legs and pelvis on
//! the clip), the envelope ends and the body is the clip again. At scale 0 nothing is asked (the A/B arm). A push past
//! Delirium's hard hit (`partial::HARD_HIT`, 50 N s) never takes a fighter over: combat's gauge knocks down.
//!
//! What is not real: the hit is written by the test (combat's sweeps land real ones: `mw_player_bevy`
//! `tests_sparring`), and the animation is the skeleton's rest pose (no install clips). Skips without an install.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Last, TaskPoolPlugin};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::TransformPlugin;
use bevy_transform::components::Transform;
use mw_delirium_bevy::DeliriumPlugin;
use mw_delirium_bevy::tint::{LiveTints, TintPool};
use mw_install::MorrowindInstall;
use mw_player_bevy::combat::CombatTuning;
use sf_action::TagId;
use sf_action_bevy::ActionBody;
use sf_anim::{Clip, ClipRules, CookSettings, Skeleton, SourceClip, cook_clip};
use sf_anim_bevy::tint::{ActiveTint, TintCapable, TintEnded, TintFeedback, TintRequested, TintTarget};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, PhysicsPose, SfAnimPlugin};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_character::OutfitKey;
use sf_character_bevy::{CharacterBody, OutfitCacheKey, SmoothBodies};
use sf_combat::{Dealt, GuardResult, Side, Tier};
use sf_combat_bevy::HitLanded;
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_vfs::{Vfs, VfsPath};
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRoot, to_grid};

const SKELETON: &str = "meshes/base_anim.nif";

struct Idle(Clip);

impl CompileSource for Idle {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// The real skeleton standing in its rest pose (a track-less idle clip), or `None` without an install.
fn asset() -> Option<Arc<AnimAsset>> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs: Vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let bytes = vfs.read(&VfsPath::new(SKELETON).unwrap()).unwrap();
    let skeleton: Skeleton = mw_anim::rig::skeleton(&mw_nif::load(&bytes).unwrap()).unwrap();
    let idle = SourceClip { name: "idle".into(), duration: 1.0, ..SourceClip::default() };
    let clip = cook_clip(&skeleton, &idle, &ClipRules::default(), &CookSettings::default()).unwrap();
    let ron = r#"(nodes: {"i": Clip(clip: "idle")}, layers: [(node: "i")])"#;
    let graph = compile_str("idle", ron, &skeleton, &mut Idle(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Some(Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap()))
}

#[derive(Resource, Default)]
struct Log {
    requests: usize,
    ready: usize,
    failed: usize,
    ended: Vec<TintEnded>,
}

struct Scene {
    app: App,
    root: Entity,
    body: Entity,
    attacker: Entity,
    at: WorldPos,
}

/// A fighter (an action body with its own dressed body, as a promoted NPC fighter) 1 m from an attacker, under the
/// tint seam, the provider and combat's trigger.
fn scene(asset: &Arc<AnimAsset>) -> Scene {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TransformPlugin, TunablesPlugin, SfAnimPlugin, DeliriumPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<CombatTuning>()
        .init_resource::<Log>()
        .add_message::<HitLanded>()
        .add_systems(
            Last,
            |mut r: MessageReader<TintRequested>, mut f: MessageReader<TintFeedback>, mut e: MessageReader<TintEnded>, mut log: ResMut<Log>| {
                log.requests += r.read().count();
                for f in f.read() {
                    match f {
                        TintFeedback::Ready(_) => log.ready += 1,
                        TintFeedback::Failed(_) => log.failed += 1,
                    }
                }
                log.ended.extend(e.read().copied());
            },
        );
    mw_player_bevy::hit_tint::add(&mut app);
    let world = app.world_mut();
    let grid = world.spawn((WorldspaceRoot { id: WorldspaceId::new("test"), layer: 0 }, Transform::IDENTITY)).id();
    let at = WorldPos::ORIGIN.offset(Vec3::new(10.0, 0.0, 5.0));
    let (cell, t) = to_grid(at);
    let root = world.spawn((cell, t, ChildOf(grid), ActionBody::new(Locomotion::new(at, 0.5), MoverParams::default(), WorldPos::ORIGIN))).id();
    let body = world.spawn((Transform::IDENTITY, Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0), ChildOf(root))).id();
    let key = OutfitCacheKey { skeleton: SKELETON.into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    world.entity_mut(root).insert(CharacterBody { body, skeleton: SKELETON.into(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() });
    let from = at.offset(Vec3::new(0.0, 0.0, 1.0));
    let attacker = world.spawn(ActionBody::new(Locomotion::new(from, 0.5), MoverParams::default(), WorldPos::ORIGIN)).id();
    // The game's base mod applies a blow's push whole (`mw_mods` `records/tunables.ron`: `anim.tint.stagger.impulse_gain`
    // 1 over the framework's 0.5; delirium-reactions.md D3).
    let gain = app.world().resource::<Tunables>().id_of(&sf_anim::tint::KIND_DEFS[0].impulse_gain).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(gain, 1.0, SetBy::Mod).expect("the base mod's value");
    Scene { app, root, body, attacker, at }
}

fn large_hit(s: &mut Scene, push: f32) {
    let hit = HitLanded {
        attacker: s.attacker,
        defender: s.root,
        hit: 0,
        // The chest, on the attacker's side (+Z).
        point: s.at.offset(Vec3::new(0.0, 1.3, 0.2)),
        kind: TagId::of("slash"),
        tier: Tier::Large,
        side: Side::default(),
        guard: GuardResult::Unguarded,
        feel: TagId::of("medium"),
        credit: Some(s.attacker),
        damage: Dealt::default(),
        buildup: Dealt::default(),
        push,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    };
    s.app.world_mut().write_message(hit);
}

/// The largest angle (deg) between the shown physics pose and the clip's target over the upper body's joints.
fn give_deg(s: &Scene) -> f32 {
    let w = s.app.world();
    let (Some(p), Some(t)) = (w.get::<PhysicsPose>(s.body), w.get::<TintTarget>(s.body)) else { return 0.0 };
    if p.weight <= 0.0 {
        return 0.0;
    }
    p.pose.iter().zip(&t.0).zip(&p.weights).filter(|(_, w)| **w >= 1.0).map(|((a, b), _)| a.rotation.angle_between(b.rotation).to_degrees()).fold(0.0, f32::max)
}

#[test]
fn a_large_hit_staggers_a_fighter_through_the_real_provider() {
    let Some(asset) = asset() else { return };
    let mut s = scene(&asset);
    // Marked capable, the pool fills off the frame.
    let mut frames = 0;
    while s.app.world().resource::<TintPool>().ready(SKELETON) == 0 {
        s.app.update();
        frames += 1;
        assert!(frames < 2000, "the pool never filled");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(s.app.world().get::<TintCapable>(s.body).is_some(), "a human fighter's body is tint-capable");
    large_hit(&mut s, 35.0);
    let (mut peak_weight, mut peak_give, mut tinted, mut back) = (0.0f32, 0.0f32, 0, 0.0f32);
    for _ in 0..120 {
        s.app.update();
        let w = s.app.world();
        if w.get::<ActiveTint>(s.body).is_some() {
            tinted += 1;
        }
        if let Some(p) = w.get::<PhysicsPose>(s.body) {
            peak_weight = peak_weight.max(p.weight);
            assert!(p.pose.iter().all(|t| t.translation.is_finite() && t.rotation.is_finite()), "finite pose");
        }
        let g = give_deg(&s);
        peak_give = peak_give.max(g);
        back = g;
    }
    let w = s.app.world();
    let log = w.resource::<Log>();
    eprintln!("tinted {tinted} ticks, peak weight {peak_weight:.2}, peak upper-body give {peak_give:.1} deg, at the end {back:.1} deg");
    assert_eq!(log.requests, 1, "one request for one Large hit");
    assert_eq!((log.ready, log.failed), (1, 0), "the agent stepped, never failed");
    assert_eq!(w.resource::<LiveTints>().taken, 1, "the start took a pooled agent (the provider never builds one: an empty pool fails)");
    assert!(tinted > 20, "the stagger ran ({tinted} ticks)");
    assert!(peak_weight > 0.5, "shown at the envelope's weight (0.8 x intensity 1): {peak_weight}");
    assert!(peak_give > 1.0, "the upper body gives along the blow: {peak_give} deg");
    assert!(w.get::<ActiveTint>(s.body).is_none() && w.get::<PhysicsPose>(s.body).is_none(), "ended: the body is the clip again");
    assert_eq!(log.ended.iter().map(|e| (e.root, e.why)).collect::<Vec<_>>(), vec![(s.body, sf_anim::tint::TintEnd::Time)]);

    // Scale 0 (the A/B arm): the same hit asks for nothing.
    s.app.world_mut().resource_mut::<CombatTuning>().tint.scale = 0.0;
    for _ in 0..90 {
        s.app.update(); // past the root's cooldown
    }
    large_hit(&mut s, 35.0);
    for _ in 0..10 {
        s.app.update();
    }
    assert_eq!(s.app.world().resource::<Log>().requests, 1, "scale 0: no request");
    assert!(s.app.world().get::<ActiveTint>(s.body).is_none());
}

/// A blow past Delirium's hard hit (70 N s >= `HARD_HIT` 50) pushes a fighter but never takes it over: only combat, which knows
/// its gauge, knocks it down (BG-645: it lay elsewhere while combat had it standing).
#[test]
fn a_hard_hit_never_takes_a_fighter_over() {
    let Some(asset) = asset() else { return };
    let mut s = scene(&asset);
    let mut frames = 0;
    while s.app.world().resource::<TintPool>().ready(SKELETON) == 0 {
        s.app.update();
        frames += 1;
        assert!(frames < 2000, "the pool never filled");
        std::thread::sleep(Duration::from_millis(1));
    }
    large_hit(&mut s, 70.0);
    let mut held = None;
    for i in 0..60 {
        s.app.update();
        if s.app.world().get::<sf_action_bevy::PhysicsHeld>(s.root).is_some() {
            held = Some(i);
            break;
        }
    }
    let log = s.app.world().resource::<Log>();
    assert_eq!(log.requests, 1, "one request");
    assert!(log.ready == 1 && log.failed == 0, "the push itself ran");
    assert!(held.is_none(), "no takeover without combat, frame {held:?}");
}

/// D4 (spec `delirium-reactions.md`): the real world under the takeover. The fighter stands 0.3 m from the edge of a
/// 0.5 m step (fixed boxes in the active physics world, as a level's or a cell's statics); a knockdown blow along -Z
/// takes it over on its flat floor, the host asks the physics world for the static triangles around it, builds its
/// collision world off the frame and the takeover adopts it; the body goes over the edge, lies on the lower ground
/// (not through it, not hovering at the upper level's height) and is handed back there: the action body is placed on
/// the lower ground.
#[test]
fn a_knocked_down_fighter_lands_on_the_lower_step_of_the_real_world() {
    use mw_delirium_bevy::{DeliriumHandedBack, DeliriumHit, DeliriumReaction, DeliriumStats};

    let Some(asset) = asset() else { return };
    let mut s = scene(&asset);
    step_world(&mut s);
    s.app.init_resource::<Handed>().add_systems(Last, |mut m: MessageReader<DeliriumHandedBack>, mut h: ResMut<Handed>| h.0.extend(m.read().map(|m| m.how)));
    // A knockdown with the push: the takeover's own path (combat's knockdown blow asks it so).
    let hit = DeliriumHit { point: s.at.offset(Vec3::new(0.0, 1.3, 0.0)), impulse: Vec3::NEG_Z * 80.0, part: None, joint: None };
    s.app.world_mut().entity_mut(s.root).insert(DeliriumReaction { hit: Some(hit), knock_down: true, ..DeliriumReaction::default() });
    let mut frames = 0;
    while s.app.world().resource::<Handed>().0.is_empty() {
        s.app.update();
        frames += 1;
        assert!(frames < 1800, "never handed back (30 s)");
    }
    let w = s.app.world();
    let stats = *w.resource::<DeliriumStats>();
    let feet = w.get::<ActionBody>(s.root).unwrap().loco.position;
    let y = WorldPos::ORIGIN.delta_f32(feet).y;
    eprintln!(
        "handed back {:?} after {frames} frames; {} patches, last {} triangles ({:.0} us query); action body placed at y {y:+.2}, z {:+.2}",
        w.resource::<Handed>().0,
        stats.ground_patches,
        stats.ground_triangles,
        stats.ground_query_us,
        WorldPos::ORIGIN.delta_f32(feet).z
    );
    assert!(stats.ground_patches >= 1 && stats.ground_triangles >= 12, "the real world was asked for: {stats:?}");
    assert_eq!(stats.ground_adopted, stats.ground_patches, "and adopted: {stats:?}");
    assert_eq!(w.resource::<Handed>().0, vec![mw_delirium::HandBack::Fallen], "down, then the get-up");
    assert!((y + 0.5).abs() < 0.1, "placed on the lower ground (y {y:+.2})");
}

#[derive(Resource, Default)]
struct Handed(Vec<mw_delirium::HandBack>);

/// The step of the D4 tests as fixed boxes in the active physics world: the upper level (top at y 0) for z > 4.7, the
/// lower one (top at -0.5) for z < 4.7; the fighter at z 5 faces the attacker at z 6, a blow pushes it along -Z.
fn step_world(s: &mut Scene) {
    use sf_physics_bevy::Physics;
    use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
    let ws = WorldspaceId::new("test");
    let mut physics = Physics::default();
    let block = |centre: Vec3, half: Vec3| BodyDesc::fixed(sf_coords::WorldTransform::from_pos(WorldPos::ORIGIN.offset(centre)), ShapeRef::Box(half), Layer::STATIC);
    physics.insert(&ws, &block(Vec3::new(10.0, -0.5, 9.7), Vec3::new(5.0, 0.5, 5.0)));
    physics.insert(&ws, &block(Vec3::new(10.0, -1.0, -0.3), Vec3::new(5.0, 0.5, 5.0)));
    physics.worlds.set_active(Some(ws));
    physics.worlds.active_world_mut().unwrap().refresh_queries();
    s.app.insert_resource(physics);
}

/// D4 on the partial ragdoll: a stagger on the real world asks for its patch, adopts it and runs to its end without
/// failing the agent's check (a part under the patch's bottom would).
#[test]
fn a_stagger_on_the_real_world_takes_its_patch() {
    let Some(asset) = asset() else { return };
    let mut s = scene(&asset);
    step_world(&mut s);
    let mut frames = 0;
    while s.app.world().resource::<TintPool>().ready(SKELETON) == 0 {
        s.app.update();
        frames += 1;
        assert!(frames < 2000, "the pool never filled");
        std::thread::sleep(Duration::from_millis(1));
    }
    large_hit(&mut s, 35.0);
    for _ in 0..120 {
        s.app.update();
    }
    let w = s.app.world();
    let stats = w.resource::<mw_delirium_bevy::DeliriumStats>();
    let log = w.resource::<Log>();
    assert_eq!((log.requests, log.ready, log.failed), (1, 1, 0), "one stagger, stepped, never failed");
    assert!(stats.ground_patches >= 1 && stats.ground_triangles >= 12, "the stagger asked for its patch: {stats:?}");
    assert_eq!(stats.ground_adopted, stats.ground_patches, "and stood on it: {stats:?}");
    assert!(w.get::<ActiveTint>(s.body).is_none(), "ended");
}
