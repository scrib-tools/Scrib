//! BG-209 / OU5: an NPC's held prop ends on its hand joint on the game's own schedule: the real animation plugin
//! (Evaluate, Apply) posing the last bake's humanoid graph on the stock skeleton, the walkers' held host as the
//! game registers it (`walkers::add_held`: sample, clip, place, the walkers' drawn frame), physics and the
//! interaction runtime with the base mod's `object_use.ron`. No hand-fed bones: the host samples the drawn
//! skeleton. Before the fix the runtime stepped the new use before the host's first sample, ended it with
//! `NoBone("Bip01 R Hand")` and the carrier dropped the prop in the same second (the grip lab's log, BG-210).
//! Skips without an install or a bake (run `bevyrrowind bake`).

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::{ActiveUse, InteractionPlugin, ObjectUseData, PropPlacement, UseProp, rebuild_interaction_data, rebuild_object_use_data};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::sf_tunables::Value;
use sf_tunables_bevy::{Tunables, TunablesPlugin};
use sf_world::{PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;
use sf_world_bevy::big_space::prelude::CellCoord;

use crate::held_host::{HUMANOID_FAMILY, HeldDrawn, joint_world};
use crate::npc_hold::HoldProp;
use crate::walkers::test_harness::spawn_wanderer;

const OBJECT_USE: &str = include_str!("../../mw_mods/data/records/object_use.ron");
/// The stock third-person skeleton the humanoid graph is baked on.
pub(crate) const SKELETON: &str = "meshes/base_anim.nif";

/// The last bake's humanoid graph on the stock skeleton, with every clip (`None`: no install or no bake).
pub(crate) fn baked_humanoid() -> Option<Arc<AnimAsset>> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let store = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok());
    let Some(manifest) = store.as_ref().and_then(|s| s.load_manifest(&mw_bake::profile_name(&install)).ok()) else {
        eprintln!("no bake for this install (run `bevyrrowind bake`); skipping");
        return None;
    };
    let library = mw_bake::anim::AnimLibrary::new(store.expect("opened"), manifest);
    let a = library.load(SKELETON, mw_graphs::Template::Humanoid.path()).expect("the humanoid graph is baked");
    Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset")))
}

/// The game's held-prop schedule over `ws` with the base mod's object uses.
pub(crate) fn real_app(ws: &WorldspaceId) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin, SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    crate::walkers::add_held(&mut app);
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    app
}

/// A walker at `at` drawn by an animator of `asset`, in the game's hierarchy (`walkers::attach`, the placement
/// spawners): its mover names the animator, and it is a child of its streaming cell with a `Transform` only. The
/// cell carries the `CellCoord`, the walker none (BG-216: with one of its own, as these tests gave it, its carrier
/// took the camera's view source, which never sees a walker in the game).
pub(crate) fn spawn_drawn_walker(app: &mut App, ws: &WorldspaceId, at: WorldPos, asset: &Arc<AnimAsset>) -> Entity {
    let walker = spawn_wanderer(app, ws, at, 9, 1);
    let animator = app.world_mut().spawn((Transform::default(), Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
    let cell = app.world_mut().spawn((CellCoord::default(), Transform::default())).id();
    let mut e = app.world_mut().entity_mut(walker);
    e.insert((Transform::default(), ChildOf(cell)));
    e.get_mut::<Mover>().expect("a mover").animator = Some(animator);
    walker
}

/// A loose item of `record` at `at` (a small dynamic box, asleep): its pivot.
pub(crate) fn spawn_item(app: &mut App, ws: &WorldspaceId, id: u128, record: &str, at: WorldPos, half: Vec3) -> Entity {
    let pose = WorldTransform { pos: at, ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, pose, ShapeRef::Box(half), Layer::DEBRIS);
    desc.mass = Some(0.3);
    let body = app.world_mut().resource_mut::<Physics>().insert(ws, &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(ws, PlacementId(id), body);
    app.world_mut()
        .spawn((
            ItemPivot { worldspace: ws.clone(), id: PlacementId(id), origin: WorldPos::ORIGIN },
            ItemBase { base: RecordRef::new("MISC", record), model: None },
            Transform::default(),
        ))
        .id()
}

/// Where the prop of `walker`'s use should be drawn this frame: its hand joint (drawn skeleton) times the
/// runtime's grip offset; and where it is: the physics body's pose. `None` before the prop is in the hand.
pub(crate) fn hand_and_prop(app: &App, ws: &WorldspaceId, walker: Entity, prop: Entity) -> Option<(WorldTransform, WorldTransform)> {
    let w = app.world();
    let PropPlacement::InHand { side, offset } = w.get::<UseProp>(prop)?.placement else { return None };
    let drawn = w.get::<HeldDrawn>(walker)?;
    let animator = w.get::<Animator>(drawn.animator)?;
    let hands = w.resource::<ObjectUseData>().table().frames.get(HUMANOID_FAMILY)?.clone();
    let joint = animator.asset.skeleton.find(&hands.bones[side])?;
    let hand = joint_world(animator, joint, &drawn.frame, drawn.scale)?;
    let want = WorldTransform {
        pos: hand.pos.offset(hand.rotation * offset.translation),
        rotation: (hand.rotation * offset.rotation).normalize(),
        scale: Vec3::ONE,
    };
    let pivot = w.get::<ItemPivot>(prop)?;
    let body = w.resource::<PhysicsStreaming>().body(ws, pivot.id)?;
    let is = w.resource::<Physics>().world(ws)?.pose(body)?;
    Some((want, is))
}

/// The cup held for 1 s by a walker on the game's schedule (`bones_wait_s`: an override of
/// `interact.use.bones_wait_s`): (app, worldspace, walker, cup).
fn hold_cup(asset: &Arc<AnimAsset>, bones_wait_s: Option<f64>) -> (App, WorldspaceId, Entity, Entity) {
    let ws = WorldspaceId::new("held_real");
    let mut app = real_app(&ws);
    if let Some(v) = bones_wait_s {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.0.id_of(&sf_interaction_bevy::USE_BONES_WAIT_S).expect("registered").untyped();
        t.0.set(id, Value::Float(v)).expect("in range");
    }
    let walker = spawn_drawn_walker(&mut app, &ws, WorldPos::ORIGIN, asset);
    let cup = spawn_item(&mut app, &ws, 81, "misc_com_redware_cup_01", WorldPos::ORIGIN.offset(Vec3::new(0.2, 0.8, 0.4)), Vec3::new(0.04, 0.05, 0.04));
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    // The carry clip attaches at 0; the present blend (`interact.carry.present_blend_s`, 0.2 s) has run out by 1 s.
    for _ in 0..60 {
        app.update();
    }
    (app, ws, walker, cup)
}

#[test]
fn an_npc_holds_a_cup_on_its_hand_joint_on_the_game_schedule() {
    let Some(asset) = baked_humanoid() else { return };
    let (app, ws, walker, cup) = hold_cup(&asset, None);
    assert!(app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some()), "still held (BG-210: dropped at once)");
    assert_eq!(app.world().get::<ActiveUse>(walker).map(|a| a.use_id.as_str().to_owned()).as_deref(), Some("cup.carry"));
    assert!(app.world().get::<HeldAttach>(walker).is_some_and(|a| a.0.is_some()), "the carrier rides the hand pose");
    let (want, is) = hand_and_prop(&app, &ws, walker, cup).expect("the cup is in the hand");
    let attach = app.world().get::<HeldAttach>(walker).and_then(|a| a.0).expect("attached");
    let gap = |a: &WorldTransform, b: &WorldTransform| (a.pos.delta(b.pos).as_vec3().length(), a.rotation.angle_between(b.rotation).to_degrees());
    let (off, turn) = gap(&want, &attach);
    let (body_off, body_turn) = gap(&want, &is);
    println!("cup on the hand grip: attach {off:.4} m {turn:.2} deg, body {body_off:.4} m {body_turn:.2} deg");
    assert!(off < 0.002 && turn < 0.5, "the drawn cup sits on the hand's grip: {off} m, {turn} deg");
    assert!(body_off < 0.05 && body_turn < 5.0, "the carried body follows it: {body_off} m, {body_turn} deg");
}

/// `interact.use.bones_wait_s` is wired: with no wait the use steps before the host's first bone sample, ends with
/// `NoBone` and the walker drops the cup at once (the grip lab's BG-209/210 in game).
#[test]
fn with_no_bones_wait_the_cup_drops_at_once() {
    let Some(asset) = baked_humanoid() else { return };
    let (app, _, walker, _) = hold_cup(&asset, Some(0.0));
    assert!(app.world().get::<Holder>(walker).is_none_or(|h| h.carrier.held().is_none()), "dropped on the first step");
}

/// BG-211: every hand pose of the base mod lays on the stock skeleton's finger joints (both hands; the left
/// through the family's mirror map): a pose naming a joint the skeleton lacks is not laid at all in the game.
#[test]
fn every_hand_pose_resolves_on_the_stock_skeleton() {
    let Some(asset) = baked_humanoid() else { return };
    let app = real_app(&WorldspaceId::new("poses"));
    let table = app.world().resource::<ObjectUseData>().table().clone();
    let fingers: Vec<&str> = asset.skeleton.names().iter().map(String::as_str).filter(|n| n.contains("Finger")).collect();
    println!("finger joints: {fingers:?}");
    let mut misses = Vec::new();
    for name in table.poses.keys() {
        for side in [sf_interaction_bevy::object_use::LEFT, sf_interaction_bevy::object_use::RIGHT] {
            if let Err(e) = sf_interaction_bevy::hand_pose_rotations(&table, HUMANOID_FAMILY, name, side, &asset.skeleton) {
                misses.push(format!("{name} side {side}: {e:?}"));
            }
        }
    }
    assert!(misses.is_empty(), "hand poses not laid on the stock skeleton: {misses:?}");
}

/// A fixed greybox table in `ws`: a box of half extents `half` centred at `centre` from the origin.
pub(crate) fn spawn_table(app: &mut App, ws: &WorldspaceId, centre: Vec3, half: Vec3) {
    let pose = WorldTransform { pos: WorldPos::ORIGIN.offset(centre), ..WorldTransform::IDENTITY };
    let desc = BodyDesc::new(BodyKind::Fixed, pose, ShapeRef::Box(half), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(ws, &desc);
}

/// The id of `walker`'s running use, if any.
pub(crate) fn running(app: &App, walker: Entity) -> Option<String> {
    app.world().get::<ActiveUse>(walker).map(|a| a.use_id.as_str().to_owned())
}

/// OU5: one held cup through a sequence of uses on the game's schedule and the last bake's clips: pick up (the cup
/// rests on the table until the clip's `attach`), carry, drink, carry, put down (its `release` lets go at rest).
/// Exact: every use runs in turn on the walker, the cup sits on the hand grip whenever it is in the hand, the
/// put-down lets go and nothing keeps running. Where the clips bring the hand (and so where the cup lands) is the
/// clips' feel: printed, with sanity only (the cup comes to rest on a surface). The walker stands where its
/// capsule (0.3 m) leaves it, 0.35 m from the table's edge.
#[test]
fn an_npc_picks_up_carries_drinks_and_puts_down_a_cup_on_the_baked_clips() {
    use crate::npc_hold::UseHeld;
    use sf_records::RecordId;
    let Some(asset) = baked_humanoid() else { return };
    let ws = WorldspaceId::new("held_seq");
    let mut app = real_app(&ws);
    spawn_table(&mut app, &ws, Vec3::new(0.0, -0.05, 0.0), Vec3::new(3.0, 0.05, 3.0));
    // The clips assume a table top at 0.80 m (AN27).
    let (table_c, table_h) = (Vec3::new(0.0, 0.4, 0.7), Vec3::new(0.5, 0.4, 0.35));
    spawn_table(&mut app, &ws, table_c, table_h);
    let walker = spawn_drawn_walker(&mut app, &ws, WorldPos::ORIGIN, &asset);
    let cup_half = Vec3::new(0.04, 0.05, 0.04);
    let cup = spawn_item(&mut app, &ws, 82, "misc_com_redware_cup_01", WorldPos::ORIGIN.offset(Vec3::new(-0.18, 0.8 + cup_half.y + 0.005, 0.42)), cup_half);
    for _ in 0..3 {
        app.update();
    }
    let cup_at = |app: &App| {
        let id = app.world().get::<ItemPivot>(cup).expect("pivot").id;
        let body = app.world().resource::<PhysicsStreaming>().body(&ws, id).expect("body");
        let pose = app.world().resource::<Physics>().world(&ws).and_then(|w| w.pose(body)).expect("pose");
        WorldPos::ORIGIN.delta(pose.pos).as_vec3()
    };
    let rest = cup_at(&app);
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    app.world_mut().write_message(UseHeld { holder: walker, use_id: RecordId::new("cup.pick_up") });
    // Runs up to `frames` until `until`; every frame with the cup in the hand, how far its drawn pose is off the grip.
    let mut seen: Vec<String> = Vec::new();
    let mut worst = 0.0_f32;
    let mut attached_at = None;
    let mut run = |app: &mut App, frames: usize, until: &dyn Fn(&App) -> bool| -> bool {
        for _ in 0..frames {
            app.update();
            if let Some(u) = running(app, walker)
                && seen.last() != Some(&u)
            {
                seen.push(u);
            }
            if let Some((want, _)) = hand_and_prop(app, &ws, walker, cup)
                && let Some(attach) = app.world().get::<HeldAttach>(walker).and_then(|a| a.0)
            {
                attached_at.get_or_insert_with(|| WorldPos::ORIGIN.delta(want.pos).as_vec3());
                worst = worst.max(want.pos.delta(attach.pos).as_vec3().length());
            }
            if until(app) {
                return true;
            }
        }
        false
    };
    let is = |id: &'static str| move |a: &App| running(a, walker).as_deref() == Some(id);
    assert!(run(&mut app, 60, &is("cup.pick_up")), "the pick-up never started");
    run(&mut app, 30, &|_| false);
    assert!((cup_at(&app) - rest).length() < 0.01, "the cup rests on the table before the clip's attach: {}", cup_at(&app));
    assert!(run(&mut app, 360, &is("cup.carry")), "the carry never followed the pick-up");
    app.world_mut().write_message(UseHeld { holder: walker, use_id: RecordId::new("cup.drink") });
    assert!(run(&mut app, 60, &is("cup.drink")), "the drink never started");
    assert!(run(&mut app, 480, &is("cup.carry")), "the carry never followed the drink");
    assert!(app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some()), "still held after the drink");
    app.world_mut().write_message(UseHeld { holder: walker, use_id: RecordId::new("cup.put_down") });
    let let_go = |a: &App| a.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_none());
    assert!(run(&mut app, 360, &let_go), "the put-down never let go");
    let released = cup_at(&app);
    run(&mut app, 180, &|_| false);
    let put = cup_at(&app);
    println!("uses {seen:?}; cup off the hand grip at most {worst:.4} m");
    println!("measurement: cup rested at {rest}, in the hand from {attached_at:?}, released at {released}, came to rest at {put} (table top 0.80, edge z 0.35)");
    assert_eq!(seen, ["cup.pick_up", "cup.carry", "cup.drink", "cup.carry", "cup.put_down"]);
    assert!(worst < 0.01, "the cup sat on the hand grip whenever in the hand: {worst} m");
    assert!(running(&app, walker).is_none(), "no use left running");
    let on_table = (put.y - cup_half.y - 0.8).abs() < 0.03 && (put - table_c).x.abs() < table_h.x && (put - table_c).z.abs() < table_h.z;
    let on_floor = (put.y - cup_half.y).abs() < 0.03;
    assert!(on_table || on_floor, "the cup came to rest on a surface: {put}");
    println!("measurement: put down on the {}", if on_table { "table" } else { "floor" });
}
