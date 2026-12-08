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

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
/// The stock third-person skeleton the humanoid graph is baked on.
pub(crate) const SKELETON: &str = "meshes/base_anim.nif";

/// The last bake's humanoid graph on the stock skeleton, with every clip (`None`: no install or no bake).
pub(crate) fn baked_humanoid() -> Option<Arc<AnimAsset>> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        println!("SKIPPED: no Morrowind install detected");
        return None;
    };
    let store = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok());
    let Some(manifest) = store.as_ref().and_then(|s| s.load_manifest(&mw_bake::profile_name(&install)).ok()) else {
        println!("SKIPPED: no bake for this install (run `bevyrrowind bake`)");
        return None;
    };
    let library = mw_bake::anim::AnimLibrary::new(store.expect("opened"), manifest);
    let a = library.load(SKELETON, mw_graphs::Template::Humanoid.path()).expect("the humanoid graph is baked");
    Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset")))
}

/// The game's held-prop schedule over `ws` with the base mod's object uses.
pub(crate) fn real_app(ws: &WorldspaceId) -> App {
    real_app_with(ws, "")
}

/// [`real_app`] with `patches` (a record file, empty: none) applied over the base mod's object uses.
pub(crate) fn real_app_with(ws: &WorldspaceId, patches: &str) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin, SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    crate::walkers::add_held(&mut app);
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, &OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    if !patches.is_empty() {
        let test = db.add_source("test", &[]);
        let outcome = apply_record_file(&mut db, test, patches, RecordFormat::Ron).expect("the test's patches");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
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

/// The cup held by a walker on the game's schedule until its carry runs (or it dropped), then 1 s more
/// (`bones_wait_s`: an override of `interact.use.bones_wait_s`): (app, worldspace, walker, cup).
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
    // A plain hold picks the cup up first (aligns onto its stand pose, plays the class's pick-up: npc_hold "Pick-up"),
    // then carries it; or it drops.
    let holds = |app: &App| app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some());
    let mut held = false;
    for _ in 0..600 {
        app.update();
        held |= holds(&app);
        if running(&app, walker).as_deref() == Some("cup.carry") || (held && !holds(&app)) {
            break;
        }
    }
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

/// This build's humanoid graph on the stock skeleton with every clip, baked warm (`mw_bake::anim::bake_animation`)
/// into the shared bake store: products are content-addressed, so only what this build changed cooks (the graph),
/// and no profile manifest is saved (the game keeps reading its last bake). `None` without an install or the
/// clip library.
pub(crate) fn current_humanoid() -> Option<Arc<AnimAsset>> {
    current_body(SKELETON)
}

/// [`current_humanoid`] on another skeleton: one of `HUMANOID_SETS`, or a biped creature's model.
pub(crate) fn current_body(skeleton: &str) -> Option<Arc<AnimAsset>> {
    use mw_bake::anim::{ActorAnimSet, ActorSets, AnimLibrary, bake_animation};
    use mw_bake::sources::AnimSources;
    use mw_graphs::{HUMANOID_SETS, Template};
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        println!("SKIPPED: no Morrowind install detected");
        return None;
    };
    let Some(store) = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok()) else {
        println!("SKIPPED: no bake store (mw_bake::default_cache_root)");
        return None;
    };
    let sources = Arc::new(AnimSources::local());
    // No library folder (a worktree without its `animation packs`; point `BEVYRROWIND_ANIM_SOURCES` at one): the use
    // clips would bake as missing and every use run untimed, so skip rather than prove nothing.
    if !sources.dir.is_dir() {
        println!("SKIPPED: no animation library at {} (set {})", sources.dir.display(), mw_bake::sources::LIBRARY_ENV);
        return None;
    }
    let vfs = Arc::new(mw_vfs::mount_install(&install, sf_vfs::Vfs::builder().mount(mw_graphs::builtin_source())).ok()?.vfs);
    let files = match HUMANOID_SETS.iter().find(|s| s.skeleton == skeleton) {
        Some(set) => set.animations.iter().map(|f| (*f).to_owned()).collect(),
        None => mw_graphs::creature_animations(skeleton.trim_start_matches("meshes/"), true, |p| sf_vfs::VfsPath::new(p).is_ok_and(|p| vfs.contains(&p))).1,
    };
    let mut sets = ActorSets::default();
    let s = ActorAnimSet {
        skeleton: skeleton.to_owned(),
        files,
        humanoid: true,
        graphs: std::collections::BTreeSet::from([Template::Humanoid.path().to_owned()]),
        actors: 1,
        ..ActorAnimSet::default()
    };
    sets.sets.insert(s.skeleton.clone(), s);
    let memo = std::env::temp_dir().join("scrib-held-real-filehash.memo");
    let inputs = Arc::new(mw_bake::VfsInputs::new(vfs, &install, memo).with_anim_sources(sources.clone()));
    let mut baker = sf_bake::Baker::new(store.clone(), inputs);
    let report = bake_animation(&mut baker, &sets, &sources);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let a = AnimLibrary::new(store, baker.manifest()).load(skeleton, Template::Humanoid.path()).expect("the humanoid graph is baked");
    Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset")))
}

/// The clip library the real-install tests bake from loads whenever `BEVYRROWIND_ANIM_SOURCES` names it (always runs,
/// no install needed): the folder exists, holds library files, and the cup's pick-up and put-down slots resolve to
/// one of them. A typo in the path fails here, where the real-install tests would only print SKIPPED.
#[test]
fn the_clip_library_loads_when_its_folder_is_named() {
    use mw_bake::sources::{AnimSources, LIBRARY_ENV};
    let Some(named) = std::env::var_os(LIBRARY_ENV) else {
        println!("{LIBRARY_ENV} not set: the real-install reach tests use the default folder (and print SKIPPED without it)");
        return;
    };
    let sources = AnimSources::local();
    assert!(sources.dir.is_dir(), "{LIBRARY_ENV}={} is not a folder", std::path::Path::new(&named).display());
    let check = sources.check();
    let present = check.files.iter().filter(|f| f.path.is_some()).count();
    assert!(present > 0, "no library file found under {}", sources.dir.display());
    for slot in ["use.pick_up.cup", "use.put_down.cup"] {
        let s = check.slots.iter().find(|s| s.slot == slot).unwrap_or_else(|| panic!("no slot {slot} in the sources manifest"));
        assert!(s.from.is_some(), "{slot} resolves to no file under {}", sources.dir.display());
    }
    println!("library {}: {present} of {} files present", sources.dir.display(), check.files.len());
}

/// What one reach-and-place round measured.
#[derive(Debug, Default)]
struct ReachPlace {
    /// How far the walker aligned onto its stand pose before the pick-up, m.
    aligned_m: f32,
    /// The hand bone off its grip target the frame the cup attached, m.
    hand_at_attach: f32,
    /// The right elbow's angle the frame the cup attached, degrees (180: locked straight).
    elbow_deg: f32,
    /// The drawn cup's move across the attach frame, m.
    jump_at_attach: f32,
    /// The drawn cup's largest move relative to the drawn hand from the attach frame until the carry runs, m (a
    /// slide onto the grip after attach).
    slide_after_attach: f32,
    /// On the put-down's last tick before `release`: the drawn hand's grip (hand joint times the grip offset) off the
    /// destination (where the cup was taken from), m: the hand brought it there.
    hand_to_dest: f32,
    /// ... and the drawn cup off the destination, m.
    cup_to_dest: f32,
    /// The cup at rest after the put-down, off its destination, m.
    put_off: f32,
    /// ... its up axis off the world's, degrees.
    tilt_deg: f32,
    /// The trunk's full-body weight on the right hand at attach (0: the arm alone).
    trunk_at_attach: f32,
    /// ... its largest over the pick-up and the put-down.
    trunk_max: f32,
    /// The pick-up refused (out of reach), with the runtime's reason.
    refused: Option<String>,
    /// After a refusal: the cup off where it rested, m, and whether the walker still holds anything.
    refused_cup_off: f32,
    refused_holds: bool,
}

/// `walker`'s drawn hand joint on `side` (its drawn skeleton, world).
fn drawn_hand(app: &App, walker: Entity, side: usize) -> Option<WorldTransform> {
    let w = app.world();
    let drawn = w.get::<HeldDrawn>(walker)?;
    let animator = w.get::<Animator>(drawn.animator)?;
    let hands = w.resource::<ObjectUseData>().table().frames.get(HUMANOID_FAMILY)?.clone();
    joint_world(animator, animator.asset.skeleton.find(&hands.bones[side])?, &drawn.frame, drawn.scale)
}

/// `walker`'s right-hand full-body (trunk) weight this frame.
fn trunk_weight(app: &App, walker: Entity) -> f32 {
    let w = app.world();
    let Some(animator) = w.get::<HeldDrawn>(walker).and_then(|d| w.get::<Animator>(d.animator)) else { return 0.0 };
    animator.param(mw_graphs::names::params::HAND_BODY_R).map_or(0.0, |id| animator.instance.params.get(id)[0])
}

/// Picks up a cup from a table top `top` m high, carries it and puts it down where it was, on a walker of body
/// scale `scale` standing at `from` (m from the origin), on the game's schedule (`asset`'s graph); `set`: tunable
/// overrides.
#[allow(clippy::too_many_lines)] // one round, measured tick by tick
fn reach_and_place(asset: &Arc<AnimAsset>, top: f32, scale: f32, from: Vec3, set: &[(&sf_tunables_bevy::sf_tunables::Def<f32>, f64)]) -> ReachPlace {
    use crate::npc_hold::{ReachRefused, TakenFrom, UseHeld};
    use sf_interaction_bevy::{UseClock, UseHands};
    use sf_interaction_bevy::sf_interaction::use_run::limb_angle_deg;
    use sf_records::RecordId;
    let ws = WorldspaceId::new("reach_place");
    let mut app = real_app(&ws);
    for (def, v) in set {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.0.id_of(*def).expect("registered").untyped();
        t.0.set(id, Value::Float(*v)).expect("in range");
    }
    spawn_table(&mut app, &ws, Vec3::new(0.0, -0.05, 0.0), Vec3::new(3.0, 0.05, 3.0));
    spawn_table(&mut app, &ws, Vec3::new(0.0, top / 2.0, 0.7), Vec3::new(0.5, top / 2.0, 0.35));
    let walker = spawn_drawn_walker(&mut app, &ws, WorldPos::ORIGIN.offset(from), asset);
    app.world_mut().get_mut::<Mover>(walker).expect("a mover").body_scale = Vec3::splat(scale);
    let half = Vec3::new(0.04, 0.05, 0.04);
    let cup = spawn_item(&mut app, &ws, 83, "misc_com_redware_cup_01", WorldPos::ORIGIN.offset(Vec3::new(-0.18, top + half.y + 0.005, 0.42)), half);
    for _ in 0..3 {
        app.update();
    }
    let feet = |app: &App| app.world().get::<Mover>(walker).expect("a mover").loco.position;
    let start = feet(&app);
    let rest = body_pose_of(&app, &ws, cup).expect("the cup rests");
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    app.world_mut().write_message(UseHeld { holder: walker, use_id: RecordId::new("cup.pick_up") });
    let mut out = ReachPlace::default();
    let mut drawn_before: Option<WorldTransform> = None;
    // The hand's grip on the resting cup (its IK target while reaching; fixed, the cup rests).
    let mut grip: Option<WorldTransform> = None;
    let mut attached = false;
    for _ in 0..900 {
        app.update();
        out.trunk_max = out.trunk_max.max(trunk_weight(&app, walker));
        let w = app.world();
        if let Some(r) = w.get::<ReachRefused>(walker) {
            out.refused = Some(r.reason.clone());
            for _ in 0..60 {
                app.update();
            }
            out.refused_cup_off = body_pose_of(&app, &ws, cup).map_or(f32::MAX, |p| p.pos.delta(rest.pos).as_vec3().length());
            out.refused_holds = app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some());
            return out;
        }
        let drawn = w.get::<HeldAttach>(walker).and_then(|a| a.0);
        let in_hand = matches!(w.get::<UseProp>(cup).map(|p| p.placement), Some(PropPlacement::InHand { .. }));
        if in_hand && running(&app, walker).as_deref() == Some("cup.pick_up") {
            let clock = w.get::<UseClock>(walker).map(|c| (c.timeline.as_ref().map(|t| t.marks.clone()), c.now));
            let (Some(before), Some(now)) = (drawn_before, drawn) else { panic!("the cup is drawn before and at attach; clock {clock:?}") };
            out.jump_at_attach = before.pos.delta(now.pos).as_vec3().length();
            let target = grip.unwrap_or_else(|| panic!("the hand reached for its grip before attach; clock {clock:?}"));
            let drawn_body = w.get::<HeldDrawn>(walker).expect("drawn");
            let animator = w.get::<Animator>(drawn_body.animator).expect("animator");
            let joint = |name: &str| {
                let j = animator.asset.skeleton.find(name).unwrap_or_else(|| panic!("no joint {name}"));
                joint_world(animator, j, &drawn_body.frame, drawn_body.scale).expect("posed")
            };
            let (upper, fore, hand) = (joint("Bip01 R UpperArm"), joint("Bip01 R Forearm"), joint("Bip01 R Hand"));
            out.hand_at_attach = hand.pos.delta(target.pos).as_vec3().length();
            let at = |t: WorldTransform| WorldPos::ORIGIN.delta(t.pos).as_vec3();
            out.elbow_deg = limb_angle_deg(at(upper), at(fore), at(hand));
            out.trunk_at_attach = trunk_weight(&app, walker);
            out.aligned_m = start.delta(feet(&app)).as_vec3().with_y(0.0).length();
            attached = true;
            break;
        }
        drawn_before = drawn;
        if let (Some(space), Some((target, _))) =
            (w.get::<crate::held_host::UseSpace>(walker), w.get::<UseHands>(walker).and_then(|h| h.ik[sf_interaction_bevy::object_use::RIGHT]))
        {
            grip = Some(space.to_world(&target));
        }
    }
    assert!(attached, "the pick-up attached (top {top}, scale {scale})");
    let taken = app.world().get::<TakenFrom>(walker).expect("taken from").0;
    // The cup in the drawn hand's frame (position only), from the attach frame on: its largest move there until the
    // carry runs is the slide after attach.
    let in_hand = |app: &App| {
        let Some(PropPlacement::InHand { side, .. }) = app.world().get::<UseProp>(cup).map(|p| p.placement) else { return None };
        let hand = drawn_hand(app, walker, side)?;
        let cup = app.world().get::<HeldAttach>(walker).and_then(|a| a.0)?;
        Some(hand.rotation.inverse() * hand.pos.delta(cup.pos).as_vec3())
    };
    let first = in_hand(&app).expect("the cup is drawn in the hand at attach");
    let carrying = (0..600).any(|_| {
        app.update();
        out.trunk_max = out.trunk_max.max(trunk_weight(&app, walker));
        if running(&app, walker).as_deref() == Some("cup.carry") {
            return true;
        }
        if let Some(local) = in_hand(&app) {
            out.slide_after_attach = out.slide_after_attach.max(local.distance(first));
        }
        false
    });
    assert!(carrying, "the carry followed the pick-up (top {top}, scale {scale})");
    app.world_mut().write_message(UseHeld { holder: walker, use_id: RecordId::new("cup.put_down") });
    let holds = |a: &App| a.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some());
    // The last tick of the put-down before `release` let go: the drawn hand's grip and the drawn cup.
    let mut last: Option<(f32, f32)> = None;
    let let_go = (0..900).any(|_| {
        app.update();
        out.trunk_max = out.trunk_max.max(trunk_weight(&app, walker));
        if !holds(&app) {
            return true;
        }
        if running(&app, walker).as_deref() == Some("cup.put_down")
            && let Some((want, _)) = hand_and_prop(&app, &ws, walker, cup)
            && let Some(drawn) = app.world().get::<HeldAttach>(walker).and_then(|a| a.0)
        {
            last = Some((want.pos.delta(taken.pos).as_vec3().length(), drawn.pos.delta(taken.pos).as_vec3().length()));
        }
        false
    });
    assert!(let_go, "the put-down let go (top {top}, scale {scale})");
    (out.hand_to_dest, out.cup_to_dest) = last.expect("the put-down ran with the cup in the hand before it let go");
    for _ in 0..120 {
        app.update();
    }
    let put = body_pose_of(&app, &ws, cup).expect("the cup is still a body (not broken)");
    out.put_off = taken.pos.delta(put.pos).as_vec3().length();
    out.tilt_deg = (put.rotation * Vec3::Y).angle_between(Vec3::Y).to_degrees();
    out
}

/// The physics pose of item `prop`'s body in `ws`, if it has one.
fn body_pose_of(app: &App, ws: &WorldspaceId, prop: Entity) -> Option<WorldTransform> {
    let id = app.world().get::<ItemPivot>(prop)?.id;
    let body = app.world().resource::<PhysicsStreaming>().body(ws, id)?;
    app.world().resource::<Physics>().world(ws)?.pose(body)
}

/// The reach matrix's combinations that must pick up and put down: (table top m, body scale).
const MUST_REACH: &[(f32, f32)] = &[(0.8, 0.9), (0.8, 1.0), (1.0, 0.9), (1.0, 1.0), (1.0, 1.25)];
/// ... and those expected to refuse, with why: (table top m, body scale, reason).
const EXPECT_REFUSE: &[(f32, f32, &str)] = &[
    (0.6, 0.9, "no crouch (BG-247): the grip is below the stand share plus the trunk's give"),
    (0.6, 1.0, "no crouch (BG-247): the grip is below the stand share plus the trunk's give"),
    (0.6, 1.25, "no crouch (BG-247): the grip is below the stand share plus the trunk's give"),
    (0.8, 1.25, "no crouch (BG-247): a tall body's shoulder is too far above a 0.80 m top"),
];

/// Reach and place over table tops of 0.60, 0.80 and 1.00 m and bodies of scale 0.9, 1.0 and 1.25 on this build's
/// graph and the baked clips, the walker starting 0.35 m off the table's edge (where an errand's navmesh point leaves
/// it). Every combination is either in [`MUST_REACH`] or in [`EXPECT_REFUSE`]: a refusal of the first fails, and so
/// does a pick-up of the second (move it to the first). A must-reach round aligns onto its stand pose, the hand is on
/// its grip when the cup attaches (under 2 cm) with the elbow bent (under 170 degrees, from the drawn upper arm,
/// forearm and hand joints), the cup does not jump across the attach frame nor slide in the hand after it (under 2
/// cm, the cup in the drawn hand's frame until the carry runs), on the put-down's last tick before `release` the
/// drawn hand's grip is within 3 cm of the destination (the hand brought it there), and the cup rests within 2 cm of
/// where it was taken from, upright, unbroken (positions: logic, not look). An expected refusal leaves the cup on the
/// table, unheld. The trunk's full-body weight (at attach and its largest) is printed per combination.
#[test]
fn any_body_reaches_and_places_a_cup_on_any_table_top() {
    let Some(asset) = current_humanoid() else { return };
    let mut fails = Vec::new();
    let mut trunk_gave = Vec::new();
    for top in [0.6, 0.8, 1.0] {
        for scale in [0.9, 1.0, 1.25] {
            let must = MUST_REACH.contains(&(top, scale));
            let refuse = EXPECT_REFUSE.iter().find(|(t, s, _)| (*t, *s) == (top, scale)).map(|(_, _, why)| *why);
            assert!(must != refuse.is_some(), "top {top} scale {scale} is listed exactly once (must reach or expected to refuse)");
            let m = reach_and_place(&asset, top, scale, Vec3::ZERO, &[]);
            if let Some(why) = &m.refused {
                println!("measurement: top {top:.2} scale {scale:.2}: refused: {why}");
                match refuse {
                    Some(expected) => println!("  expected: {expected}"),
                    None => fails.push(format!("top {top} scale {scale} must reach, refused: {why}")),
                }
                if m.refused_holds || m.refused_cup_off >= 0.01 {
                    fails.push(format!("top {top} scale {scale}: refused but not clean: {m:?}"));
                }
                continue;
            }
            println!(
                "measurement: top {top:.2} scale {scale:.2}: aligned {:.3} m, hand off grip {:.4} m, elbow {:.0} deg, trunk {:.3} at attach ({:.3} max), cup jump {:.4} m, slide {:.4} m, before release hand {:.4} m / cup {:.4} m off the destination, rest {:.4} m off, tilt {:.1} deg",
                m.aligned_m,
                m.hand_at_attach,
                m.elbow_deg,
                m.trunk_at_attach,
                m.trunk_max,
                m.jump_at_attach,
                m.slide_after_attach,
                m.hand_to_dest,
                m.cup_to_dest,
                m.put_off,
                m.tilt_deg
            );
            if let Some(expected) = refuse {
                fails.push(format!("top {top} scale {scale} was expected to refuse ({expected}) and reached: move it to MUST_REACH"));
            }
            if m.trunk_max > 0.01 {
                trunk_gave.push((top, scale, m.trunk_max));
            }
            if m.hand_at_attach >= 0.02
                || m.elbow_deg >= 170.0
                || m.jump_at_attach >= 0.02
                || m.slide_after_attach >= 0.02
                || m.hand_to_dest >= 0.03
                || m.put_off >= 0.02
                || m.tilt_deg >= 5.0
            {
                fails.push(format!("top {top} scale {scale}: {m:?}"));
            }
        }
    }
    println!("measurement: the trunk gave (full-body weight over 0.01) in {trunk_gave:?}");
    assert!(fails.is_empty(), "reach and place failed: {fails:#?}");
    // The full-body node runs on real content: at least one passing round bends the trunk. (Measured 2026-12-07: all
    // five at weight 1: a 0.80-1.00 m top lies 0.5-0.75 m below the shoulder, past the 0.50 m arm at scale 1 wherever
    // the body stands, so the trunk carries the hand there.)
    assert!(!trunk_gave.is_empty(), "no passing round bent the trunk: the full-body IK is unproven on real content");
}

/// The stand pose's limits are the tunables: a walker 1.2 m back from its stand pose refuses the pick-up at the
/// default `interact.use.stand_max_m` (1 m; the cup stays on the table, unheld) and aligns and picks it up at 2 m;
/// `interact.use.body_reach_share` at 0.5 bends the trunk for a grip on a 1.40 m shelf the default leaves to the arm (a lower one is at the arm's full length: the body stands its
/// capsule's radius off the edge).
#[test]
fn the_stand_pose_limits_and_the_trunk_share_are_the_tunables() {
    use sf_interaction_bevy::{USE_BODY_REACH_SHARE, USE_STAND_MAX_M};
    let Some(asset) = current_humanoid() else { return };
    let back = Vec3::new(0.0, 0.0, -1.2);
    let far = reach_and_place(&asset, 0.8, 1.0, back, &[]);
    println!("measurement: 1.2 m back, default stand_max_m: {:?}", far.refused);
    assert!(far.refused.as_deref().is_some_and(|r| r.contains("aligns")), "refused as too far: {far:?}");
    assert!(!far.refused_holds && far.refused_cup_off < 0.01, "the cup stays where it rested: {far:?}");
    let walked = reach_and_place(&asset, 0.8, 1.0, back, &[(&USE_STAND_MAX_M, 2.0)]);
    assert!(walked.refused.is_none() && walked.aligned_m > 1.0, "aligned and picked up: {walked:?}");
    // A high table: the stand pose leaves the grip inside the default share.
    let (default, low) = (reach_and_place(&asset, 1.4, 1.0, Vec3::ZERO, &[]), reach_and_place(&asset, 1.4, 1.0, Vec3::ZERO, &[(&USE_BODY_REACH_SHARE, 0.5)]));
    println!("measurement: trunk weight at attach {:.3} (share 0.85), {:.3} (share 0.5)", default.trunk_at_attach, low.trunk_at_attach);
    assert!(low.trunk_at_attach > default.trunk_at_attach, "a lower share bends the trunk more: {low:?} vs {default:?}");
}

// --- Review pass B (wt/reach-place findings 3, 4, 8): the stand check reads tick state, the carry holds through a
// put-down's align, the stand pose aims at the use's grip with its carrying hand.

/// A cup on a table `top` m high and 1.8 m wide (its near edge 0.35 m ahead of the origin), `cup_x` m aside, and a walker at the
/// origin drawn by `asset` at anim LOD `tier` (A3: its pose never evaluated), on the base mod's uses with `patches`:
/// (app, worldspace, walker, its animator, cup).
fn table_cup(asset: &Arc<AnimAsset>, patches: &str, tier: AnimTier, (cup_x, top): (f32, f32)) -> (App, WorldspaceId, Entity, Entity, Entity) {
    let ws = WorldspaceId::new("pass_b");
    let mut app = real_app_with(&ws, patches);
    spawn_table(&mut app, &ws, Vec3::new(0.0, -0.05, 0.0), Vec3::new(3.0, 0.05, 3.0));
    spawn_table(&mut app, &ws, Vec3::new(0.0, top / 2.0, 0.7), Vec3::new(0.9, top / 2.0, 0.35));
    let walker = spawn_drawn_walker(&mut app, &ws, WorldPos::ORIGIN, asset);
    let animator = app.world().get::<Mover>(walker).and_then(|m| m.animator).expect("an animator");
    app.world_mut().entity_mut(animator).insert(AnimLod::forced(tier));
    let half = Vec3::new(0.04, 0.05, 0.04);
    let cup = spawn_item(&mut app, &ws, 85, "misc_com_redware_cup_01", WorldPos::ORIGIN.offset(Vec3::new(cup_x, top + half.y + 0.005, 0.42)), half);
    for _ in 0..3 {
        app.update();
    }
    (app, ws, walker, animator, cup)
}

/// The table top of the pass B tests, m (the cup clips assume 0.80 m, AN27).
const PASS_B_TOP: f32 = 0.8;

/// What the link decided for a walker's first held use: the stand pose it aligns onto (feet, yaw), a refusal, or the
/// use started where it stood.
#[derive(Debug, PartialEq)]
enum Decided {
    Align(Vec3, f32),
    Refused(String),
    Started,
}

/// Asks `walker` to pick up `cup` (`cup.pick_up`, asked) and returns the link's decision, with the drawn right
/// shoulder's distance from the rest pose's that frame (m; 0 when the body was never drawn). `bend`: the pick-up
/// clip held at its `attach` mark on the full-body slot meanwhile (the body drawn mid-animation, bent at the hips).
fn first_decision(app: &mut App, walker: Entity, animator: Entity, cup: Entity, bend: bool) -> (Decided, f32) {
    use crate::held_host::{rest_arms, use_clip};
    use crate::npc_hold::{ReachRefused, UseAlign, UseHeld};
    use sf_anim_graph::{MontageClip, RootMotionMode, SlotRequest};
    use sf_interaction_bevy::object_use::RIGHT;
    use sf_interaction_bevy::sf_interaction::use_run::MARK_ATTACH;
    let pose = bend.then(|| {
        let mut a = app.world_mut().get_mut::<Animator>(animator).expect("animator");
        let asset = a.asset.clone();
        let clip = use_clip(&a, "use.pick_up.cup").expect("the pick-up clip");
        let at = clip.timeline.time_of(MARK_ATTACH).expect("an attach mark");
        let slot = asset.graph.slot(mw_graphs::names::slots::FULL).expect("a full-body slot");
        let req = SlotRequest { root_motion: RootMotionMode::Progress, blend_in: 0.0, blend_out: 0.0, priority: 1, ..SlotRequest::new(MontageClip::Bound(clip.clip)) };
        a.instance.play_slot(&asset.binding(), slot, req).expect("the clip plays");
        (slot, at)
    });
    let hold_bent = |app: &mut App| {
        if let Some((slot, at)) = pose {
            app.world_mut().get_mut::<Animator>(animator).expect("animator").instance.set_slot_progress(slot, at);
        }
    };
    for _ in 0..10 {
        hold_bent(app);
        app.update();
    }
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    app.world_mut().write_message(UseHeld { holder: walker, use_id: sf_records::RecordId::new("cup.pick_up") });
    for _ in 0..60 {
        hold_bent(app);
        // The pose the link reads this frame: the last drawn one.
        let a = app.world().get::<Animator>(animator).expect("animator");
        let rest = rest_arms(a)[RIGHT].expect("a right arm").0;
        let upper = a.asset.skeleton.find("Bip01 R UpperArm").expect("an upper arm");
        let drawn = if a.output.posed { a.output.model.translation(upper).distance(rest) } else { 0.0 };
        app.update();
        let w = app.world();
        if let Some(r) = w.get::<ReachRefused>(walker) {
            return (Decided::Refused(r.reason.clone()), drawn);
        }
        if let Some(u) = w.get::<UseAlign>(walker) {
            return (Decided::Align(u.to, u.yaw), drawn);
        }
        if running(app, walker).is_some() {
            return (Decided::Started, drawn);
        }
    }
    panic!("the link decided nothing in 60 frames");
}

/// Finding 3: the stand pose and the refusal are tick state. The same pick-up asked of a walker drawn mid-animation
/// (its pick-up clip held at the attach mark: bent at the hips, the drawn shoulder well off the rest pose's), of one
/// drawn standing, and of one never drawn (anim LOD A3) gets the same decision, to the bit: the same stand pose (feet
/// and yaw), or the same refusal. Before the fix the stand pose came from the drawn shoulder.
#[test]
fn the_stand_pose_is_the_same_whether_the_body_is_drawn_bent_or_not_at_all() {
    let Some(asset) = current_humanoid() else { return };
    let mut decided = Vec::new();
    for (tier, bend) in [(AnimTier::A0, true), (AnimTier::A0, false), (AnimTier::A3, false)] {
        let (mut app, _, walker, animator, cup) = table_cup(&asset, "", tier, (-0.18, PASS_B_TOP));
        let (d, drawn_off) = first_decision(&mut app, walker, animator, cup, bend);
        println!("measurement: {tier:?} bent {bend}: {d:?}, drawn shoulder {drawn_off:.3} m off the rest pose's");
        if bend {
            assert!(drawn_off > 0.05, "the bent body's drawn shoulder is off the rest pose's ({drawn_off} m): the test proves something");
        }
        decided.push(d);
    }
    assert!(matches!(decided[0], Decided::Align(..)), "the walker 0.35 m off the table aligns: {decided:?}");
    assert!(decided.iter().all(|d| *d == decided[0]), "one decision whatever is drawn: {decided:?}");
}

/// Finding 4: a put-down's align runs with the carry holding the cup in the hand. A walker carrying a cup is asked to
/// set it on a second table to its right (its near edge 0.85 m off the origin, facing the walker's side): it aligns at least 0.5 m onto the put-down's stand pose, and on every
/// tick until the put-down use starts the cup (where it is drawn: the walker's `HeldAttach`) stays within 2 cm of the hand's grip (the drawn hand
/// joint times the carry's grip offset). Before the fix the carry stopped at the ask and the cup hung in the air.
#[test]
fn a_put_down_keeps_the_cup_in_the_hand_while_the_walker_aligns() {
    use crate::npc_hold::LetGo;
    let Some(asset) = current_humanoid() else { return };
    let (mut app, ws, walker, animator, cup) = table_cup(&asset, "", AnimTier::A0, (-0.3, PASS_B_TOP));
    spawn_table(&mut app, &ws, Vec3::new(1.2, PASS_B_TOP / 2.0, 0.0), Vec3::new(0.35, PASS_B_TOP / 2.0, 0.3));
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    let carrying = (0..900).any(|_| {
        app.update();
        running(&app, walker).as_deref() == Some("cup.carry")
    });
    assert!(carrying, "the walker picked the cup up and carries it");
    for _ in 0..60 {
        app.update();
    }
    let feet = |app: &App| app.world().get::<Mover>(walker).expect("a mover").loco.position;
    let start = feet(&app);
    let spot = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.97, PASS_B_TOP, 0.0)), ..WorldTransform::IDENTITY };
    app.world_mut().write_message(LetGo { holder: walker, at: Some(spot) });
    let hands = app.world().resource::<ObjectUseData>().table().frames.get(HUMANOID_FAMILY).expect("the humanoid hands").clone();
    let mut offset = match app.world().get::<UseProp>(cup).map(|p| p.placement) {
        Some(PropPlacement::InHand { side, offset }) => Some((side, offset)),
        _ => None,
    };
    let (mut worst, mut ticks) = (0.0_f32, 0);
    let started = (0..900).any(|_| {
        app.update();
        if running(&app, walker).as_deref() == Some("cup.put_down") {
            return true;
        }
        let w = app.world();
        if let Some(UseProp { placement: PropPlacement::InHand { side, offset: o }, .. }) = w.get::<UseProp>(cup) {
            offset = Some((*side, *o));
        }
        let (side, o) = offset.expect("the carry's grip offset");
        let drawn = w.get::<HeldDrawn>(walker).expect("drawn");
        let a = w.get::<Animator>(animator).expect("animator");
        let hand = joint_world(a, a.asset.skeleton.find(&hands.bones[side]).expect("the hand joint"), &drawn.frame, drawn.scale).expect("posed");
        let grip = hand.pos.offset(hand.rotation * o.translation);
        // Where the cup is drawn (the carried body's pose this frame; the physics pose trails it by a tick in motion).
        let is = w.get::<HeldAttach>(walker).and_then(|a| a.0).expect("the cup is drawn on the walker's hold");
        let off = grip.delta(is.pos).as_vec3().length();
        if off > 0.005 {
            println!("measurement: tick {ticks}: {off:.4} m off, running {:?}", running(&app, walker));
        }
        worst = worst.max(off);
        ticks += 1;
        false
    });
    assert!(started, "the put-down started (refused: {:?})", app.world().get::<crate::npc_hold::ReachRefused>(walker));
    let aligned = start.delta(feet(&app)).as_vec3().with_y(0.0).length();
    println!("measurement: aligned {aligned:.3} m over {ticks} ticks; the cup at most {worst:.4} m off the hand's grip");
    assert!(aligned >= 0.5, "the walker aligned at least 0.5 m before the put-down ({aligned} m)");
    assert!(worst < 0.02, "the cup stayed in the hand while the walker aligned: {worst} m off its grip");
}

/// Picks up the cup from a 1.20 m shelf (`cup.pick_up` asked; high enough that the stand pose is not pressed against
/// the shelf's edge, so the shoulder's side shows) with the uses patched by `patches`: the feet when the cup attached, the
/// hand that took it (the runtime's carrying side) and that hand joint's distance from its grip target then, m.
fn pick_up_with(asset: &Arc<AnimAsset>, patches: &str) -> (Vec3, usize, f32) {
    use crate::held_host::UseSpace;
    use crate::npc_hold::UseHeld;
    use sf_interaction_bevy::UseHands;
    let (mut app, _, walker, animator, cup) = table_cup(asset, patches, AnimTier::A0, (-0.18, 1.2));
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    app.world_mut().write_message(UseHeld { holder: walker, use_id: sf_records::RecordId::new("cup.pick_up") });
    let hands = app.world().resource::<ObjectUseData>().table().frames.get(HUMANOID_FAMILY).expect("the humanoid hands").clone();
    let mut grips: [Option<WorldTransform>; 2] = [None, None];
    for _ in 0..900 {
        app.update();
        let w = app.world();
        assert!(w.get::<crate::npc_hold::ReachRefused>(walker).is_none(), "the pick-up was refused: {:?}", w.get::<crate::npc_hold::ReachRefused>(walker));
        if let Some(PropPlacement::InHand { side, .. }) = w.get::<UseProp>(cup).map(|p| p.placement)
            && running(&app, walker).as_deref() == Some("cup.pick_up")
        {
            let drawn = w.get::<HeldDrawn>(walker).expect("drawn");
            let a = w.get::<Animator>(animator).expect("animator");
            let hand = joint_world(a, a.asset.skeleton.find(&hands.bones[side]).expect("the hand joint"), &drawn.frame, drawn.scale).expect("posed");
            let target = grips[side].expect("the hand reached for its grip before attach");
            let feet = WorldPos::ORIGIN.delta(w.get::<Mover>(walker).expect("a mover").loco.position).as_vec3();
            return (feet, side, hand.pos.delta(target.pos).as_vec3().length());
        }
        if let (Some(space), Some(h)) = (w.get::<UseSpace>(walker), w.get::<UseHands>(walker)) {
            for (i, g) in grips.iter_mut().enumerate() {
                if let Some((t, _)) = h.ik[i] {
                    *g = Some(space.to_world(&t));
                }
            }
        }
    }
    panic!("the cup never attached");
}

/// Finding 8: the stand pose aims at the use's grip with its carrying hand. The cup's pick-up patched to the left hand
/// (`hands: left`) stands the body for its left arm, not the right: its feet are more than 0.1 m from the right-handed
/// pick-up's (the shoulders' spread, mirrored), the runtime carries with the left hand (the link's `carrying_side`
/// agrees with it), and that hand is on its grip within 2 cm when the cup attaches. Before the fix both stood for the
/// right arm.
#[test]
fn a_left_handed_pick_up_stands_for_the_left_arm_and_reaches_with_it() {
    use sf_interaction_bevy::object_use::{LEFT, RIGHT};
    let Some(asset) = current_humanoid() else { return };
    let (right_feet, right_side, right_off) = pick_up_with(&asset, "");
    let left = r#"[ patch(kind: "sf.interact.use", id: "cup.pick_up", set: { "hands": left }) ]"#;
    let (left_feet, left_side, left_off) = pick_up_with(&asset, left);
    let apart = right_feet.with_y(0.0).distance(left_feet.with_y(0.0));
    println!("measurement: right feet {right_feet:?} (hand off grip {right_off:.4} m), left feet {left_feet:?} (hand off grip {left_off:.4} m), {apart:.3} m apart");
    assert_eq!((right_side, left_side), (RIGHT, LEFT), "the runtime carries with the use's hand");
    assert!(apart > 0.1, "the left-handed stand pose is the left arm's ({apart} m from the right's)");
    assert!(right_off < 0.02 && left_off < 0.02, "each hand is on its grip at attach: right {right_off} m, left {left_off} m");
}
