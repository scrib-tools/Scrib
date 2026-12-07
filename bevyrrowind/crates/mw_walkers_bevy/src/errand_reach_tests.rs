//! Errands through reach and place (superfargoth `interaction-object-use.md` "Reach and place"; review fix pass A of
//! wt/reach-place): walkers drawn by this build's humanoid graph with the baked use clips, on the errand harness (a
//! flat 40 m navmesh room) with physics and the base mod's object uses. A cup taken from a 0.80 m table and set on
//! another table's put-down slot goes through the pick-up and the put-down uses (their stand poses and reach) and lands
//! within 2 cm of the spot; set on a floor spot (out of the reach: no crouch, BG-240) the put-down falls back to setting
//! it there with no reach and the errand still ends; a cup on the floor (pick-up out of the reach) is taken by the
//! carry's attach and the errand does not hang; a cup received through a hand-over and put down later is set on the
//! surface below it, never let go from the air. After each, no stand pose or refusal is left on the walker. Skips
//! without an install or the clip library (`BEVYRROWIND_ANIM_SOURCES` in a worktree).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::TimeUpdateStrategy;
use bevy_transform::components::Transform;
use sf_ai::errand::ErrandResult;
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::GameInstant;
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::{Frame, IndexedSlot, KindTag, SlotRef, TagFilter, TagId};
use sf_interaction_bevy::{InteractionIndex, InteractionPlugin, rebuild_interaction_data, rebuild_object_use_data};
use sf_physics_bevy::{CarryInput, Holder, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesPlugin;
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;
use sf_world_bevy::big_space::prelude::CellCoord;

use super::directive_drive_tests::{HZ, spawn};
use super::drive_tests::{app_with, home, nav_ws};
use super::held_real_tests::{current_humanoid, running, spawn_item, spawn_table};
use crate::errand::{ErrandDone, ErrandTarget, StartErrand, WalkerErrand};
use crate::npc_hold::{GiveProp, ReachRefused, UseAlign, UseHeld};

const OBJECT_USE: &str = include_str!("../../mw_mods/data/records/object_use.ron");
const KEY: u128 = 0x3a;
const CUP: &str = "misc_com_redware_cup_01";
const CUP_HALF: Vec3 = Vec3::new(0.04, 0.05, 0.04);
/// The second table's put-down slot.
const SLOT_TABLE: PlacementId = PlacementId(0xb0);
/// Table tops the cup clips assume (AN27), m; tables are 0.7 x 1.0 m.
const TOP: f32 = 0.8;
const TABLE_HALF: Vec3 = Vec3::new(0.35, TOP / 2.0, 0.5);
/// The pick-up table's and the put-down table's centres, from home (x only).
const TABLE_A_X: f32 = 2.0;
const TABLE_B_X: f32 = -2.0;

/// This build's humanoid graph with the baked clips, once per test binary.
fn asset() -> Option<Arc<AnimAsset>> {
    static ASSET: OnceLock<Option<Arc<AnimAsset>>> = OnceLock::new();
    ASSET.get_or_init(current_humanoid).clone()
}

#[derive(Resource, Default)]
struct Ended(Vec<ErrandDone>);

fn gather(mut done: MessageReader<ErrandDone>, mut ended: ResMut<Ended>) {
    ended.0.extend(done.read().copied());
}

fn at(offset: Vec3) -> WorldPos {
    home().offset(offset)
}

/// The errand harness with physics, the interaction runtime, the animation plugin and the walkers' held host; the
/// floor, the two tables (the second with a put-down slot on its top, near edge) and a walker at home drawn by
/// `asset` in the game's hierarchy (a child of its cell, its mover naming the animator).
fn setup(asset: &Arc<AnimAsset>) -> (App, Entity) {
    let ws = nav_ws();
    let mut app = app_with(|app| {
        if !app.is_plugin_added::<TunablesPlugin>() {
            app.add_plugins(TunablesPlugin);
        }
        app.add_plugins((PhysicsPlugin::default(), InteractionPlugin, SfAnimPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .insert_resource(GameClock::new(GameInstant(0), 1.0))
            .init_resource::<Ended>()
            .add_systems(Update, gather);
        crate::walkers::add_held(app);
    });
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let origin = home().to_f64().as_vec3();
    spawn_table(&mut app, &ws, origin + Vec3::new(0.0, -0.5, 0.0), Vec3::new(20.0, 0.5, 20.0));
    for x in [TABLE_A_X, TABLE_B_X] {
        spawn_table(&mut app, &ws, origin + Vec3::new(x, TOP / 2.0, 0.0), TABLE_HALF);
    }
    let slot = IndexedSlot {
        local: Frame::default(),
        world: Frame { translation: slot_at().to_f64().as_vec3(), rotation: Quat::IDENTITY },
        kind: KindTag::Surface { family: TagId::of("table") },
        band: 0.45,
        owner: Entity::PLACEHOLDER,
        tags: std::iter::empty().collect(),
        users: TagFilter::default(),
        adverts: std::iter::empty().collect(),
    };
    app.world_mut().resource_mut::<InteractionIndex>().0.insert(SlotRef { placement: SLOT_TABLE, slot: 0 }, slot);
    let (walker, _) = spawn(&mut app, KEY, vec![]);
    let animator = app.world_mut().spawn((Transform::default(), Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
    let cell = app.world_mut().spawn((CellCoord::default(), Transform::default())).id();
    let mut e = app.world_mut().entity_mut(walker);
    e.insert((Transform::default(), ChildOf(cell)));
    e.get_mut::<Mover>().expect("a mover").animator = Some(animator);
    app.update();
    (app, walker)
}

/// The put-down slot on the second table's top, its near edge (toward home).
fn slot_at() -> WorldPos {
    at(Vec3::new(TABLE_B_X + TABLE_HALF.x - 0.12, TOP, 0.0))
}

/// A cup on the first table's top, its near edge.
fn cup_on_table(app: &mut App) -> Entity {
    spawn_item(app, &nav_ws(), 0x3a1, CUP, at(Vec3::new(TABLE_A_X - TABLE_HALF.x + 0.12, TOP + CUP_HALF.y + 0.005, 0.0)), CUP_HALF)
}

fn cup_pose(app: &App, cup: Entity) -> Option<WorldTransform> {
    let id = app.world().get::<ItemPivot>(cup)?.id;
    let body = app.world().resource::<PhysicsStreaming>().body(&nav_ws(), id)?;
    app.world().resource::<Physics>().world(&nav_ws())?.pose(body)
}

fn holds(app: &App, walker: Entity) -> bool {
    app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some())
}

fn step(app: &mut App) {
    app.world_mut().resource_mut::<GameClock>().advance(Duration::from_secs_f64(1.0 / 60.0));
    app.update();
}

/// What an errand run showed.
#[derive(Debug, Default)]
struct Run {
    result: Option<ErrandResult>,
    secs: f32,
    /// The walker's held uses in the order they ran.
    uses: Vec<String>,
    /// Every refusal the link recorded: (use, reason).
    refused: Vec<(String, String)>,
    /// The errand's chosen put-down pose.
    spot: Option<WorldTransform>,
    /// The cup's position (from home) the frame the walker let go of it.
    let_go: Option<Vec3>,
}

impl Run {
    fn ran(&self, id: &str) -> bool {
        self.uses.iter().any(|u| u == id)
    }

    fn refused(&self, id: &str) -> Option<&str> {
        self.refused.iter().find(|(u, _)| u == id).map(|(_, r)| r.as_str())
    }
}

/// Runs the errand to `to` for `cup` until it ends (or `secs`), then a quarter second for the cup to settle.
fn errand(app: &mut App, walker: Entity, cup: Entity, to: ErrandTarget, secs: usize) -> Run {
    app.world_mut().write_message(StartErrand { holder: walker, prop: cup, to });
    let mut run = Run::default();
    let mut held = false;
    for frame in 0..secs * HZ {
        step(app);
        if let Some(u) = running(app, walker)
            && run.uses.last() != Some(&u)
        {
            run.uses.push(u);
        }
        if let Some(r) = app.world().get::<ReachRefused>(walker) {
            let seen = (r.use_id.as_str().to_owned(), r.reason.clone());
            if !run.refused.contains(&seen) {
                run.refused.push(seen);
            }
        }
        if let Some(s) = app.world().get::<WalkerErrand>(walker).and_then(WalkerErrand::spot) {
            run.spot = Some(s);
        }
        if holds(app, walker) {
            held = true;
        } else if held && run.let_go.is_none() {
            run.let_go = Some(home().delta(cup_pose(app, cup).expect("a body").pos).as_vec3());
        }
        if let Some(d) = app.world().resource::<Ended>().0.iter().find(|d| d.holder == walker) {
            run.result = Some(d.result);
            #[allow(clippy::cast_precision_loss)]
            let s = frame as f32 / 60.0;
            run.secs = s;
            break;
        }
    }
    // A quarter second to settle: then the wander takes the walker back, and on this harness (no walker collision
    // with physics) it walks through the table and its body pushes the cup.
    for _ in 0..HZ / 4 {
        step(app);
    }
    run
}

/// How far the cup at rest is off `spot`: its bottom on the spot (horizontal, vertical), m.
fn off_spot(app: &App, cup: Entity, spot: &WorldTransform) -> (f32, f32) {
    let pose = cup_pose(app, cup).expect("the cup is a body");
    let d = spot.pos.delta(pose.pos).as_vec3() - Vec3::Y * CUP_HALF.y;
    (d.with_y(0.0).length(), d.y.abs())
}

/// Nothing of the reach is left on the walker: no stand pose to align onto, no refusal, nothing held.
fn clean(app: &App, walker: Entity) {
    assert!(app.world().get::<UseAlign>(walker).is_none(), "a stand pose was left on the walker");
    assert!(app.world().get::<ReachRefused>(walker).is_none(), "a refusal was left on the walker");
    assert!(!holds(app, walker), "the walker still holds the cup");
}

fn place(at: WorldPos, placement: Option<PlacementId>) -> ErrandTarget {
    ErrandTarget::Place { at, placement, spot: TagFilter::default() }
}

/// Finding 2: an errand's pick-up runs the class's pick-up (stand pose, reach) and its put-down onto a table slot
/// the put-down, both reaching; the cup ends within 2 cm of the slot.
#[test]
fn an_errand_takes_a_cup_from_a_table_and_sets_it_on_another_through_the_reach() {
    let Some(asset) = asset() else { return };
    let (mut app, walker) = setup(&asset);
    let cup = cup_on_table(&mut app);
    app.update();
    let run = errand(&mut app, walker, cup, place(slot_at(), Some(SLOT_TABLE)), 60);
    println!("measurement: table to table: {run:?}");
    assert_eq!(run.result, Some(ErrandResult::Delivered), "{run:?}");
    assert!(run.ran("cup.pick_up"), "the errand's pick-up went through the class's pick-up use: {:?}", run.uses);
    assert!(run.ran("cup.put_down"), "the errand's put-down went through the class's put-down use: {:?}", run.uses);
    assert!(run.refused.is_empty(), "nothing refused on 0.80 m tables: {:?}", run.refused);
    let spot = run.spot.expect("a spot");
    assert!(spot.pos.delta(slot_at()).as_vec3().length() < 1e-3, "the slot was chosen: {spot:?}");
    let (side, up) = off_spot(&app, cup, &spot);
    println!("measurement: cup off the slot {side:.4} m aside, {up:.4} m up");
    assert!(side < 0.02 && up < 0.02, "on the slot: {side} m aside, {up} m up");
    clean(&app, walker);
}

/// Finding 1 (the blocker): a floor spot is out of the reach (no crouch, BG-240); the put-down is refused and the
/// cup is set on the spot with no reach, and the errand ends within its time.
#[test]
fn an_errand_to_a_floor_spot_sets_the_cup_there_and_ends() {
    let Some(asset) = asset() else { return };
    let (mut app, walker) = setup(&asset);
    let cup = cup_on_table(&mut app);
    app.update();
    // 7 m from the put-down slot: past `ai.errand.spot_radius_m` (5 m), so the spot is the floor.
    let run = errand(&mut app, walker, cup, place(at(Vec3::new(0.0, 0.0, 7.0)), None), 60);
    println!("measurement: table to floor: {run:?}");
    assert_eq!(run.result, Some(ErrandResult::Delivered), "the errand ended (before: carried forever): {run:?}");
    assert!(run.refused("cup.put_down").is_some_and(|r| r.contains("no reach")), "the put-down was refused and fell back: {:?}", run.refused);
    assert!(!run.ran("cup.put_down"), "no put-down clip ran: {:?}", run.uses);
    let spot = run.spot.expect("a spot");
    assert!(home().delta(spot.pos).as_vec3().y.abs() < 0.05, "a floor spot: {spot:?}");
    let (side, up) = off_spot(&app, cup, &spot);
    println!("measurement: cup off the floor spot {side:.4} m aside, {up:.4} m up, ended after {:.1} s", run.secs);
    assert!(side < 0.02 && up < 0.02, "on the floor spot: {side} m aside, {up} m up");
    clean(&app, walker);
}

/// Finding 2 with finding 1's rule: a cup on the floor is out of the pick-up's reach; the errand takes it by the
/// carry's attach (as before the reach), carries it and ends.
#[test]
fn a_refused_pick_up_takes_the_cup_by_the_carry_and_the_errand_ends() {
    let Some(asset) = asset() else { return };
    let (mut app, walker) = setup(&asset);
    let cup = spawn_item(&mut app, &nav_ws(), 0x3a2, CUP, at(Vec3::new(2.0, CUP_HALF.y + 0.005, 2.0)), CUP_HALF);
    app.update();
    let run = errand(&mut app, walker, cup, place(slot_at(), Some(SLOT_TABLE)), 60);
    println!("measurement: floor to table: {run:?}");
    assert!(run.refused("cup.pick_up").is_some_and(|r| r.contains("carry")), "the pick-up was refused and fell back to the carry: {:?}", run.refused);
    assert!(!run.ran("cup.pick_up") && run.ran("cup.carry"), "taken by the carry: {:?}", run.uses);
    assert_eq!(run.result, Some(ErrandResult::Delivered), "{run:?}");
    clean(&app, walker);
}

/// Finding 6: a cup received through a hand-over has no `TakenFrom`; put down later it is set on the surface below
/// it (here the floor), at rest from the let-go on, never let go from the hand's height.
#[test]
fn a_given_cup_put_down_later_is_set_on_the_surface_below_it() {
    let Some(asset) = asset() else { return };
    let (mut app, walker) = setup(&asset);
    let player_at = at(Vec3::new(0.6, 0.0, 0.0));
    let player = app
        .world_mut()
        .spawn((
            Mover::new(player_at, 0.0, sf_controller_bevy::MoverParams::default(), WorldPos::ORIGIN),
            Holder::new(crate::npc_hold::walker_limits()),
            CellCoord::default(),
            Transform::from_translation(player_at.to_f64().as_vec3() + Vec3::Y * 1.6),
        ))
        .id();
    let cup = spawn_item(&mut app, &nav_ws(), 0x3a3, CUP, at(Vec3::new(0.6, 1.0, 0.3)), CUP_HALF);
    for _ in 0..2 {
        step(&mut app);
    }
    let body = app.world().resource::<PhysicsStreaming>().body(&nav_ws(), app.world().get::<ItemPivot>(cup).expect("pivot").id).expect("body");
    app.world_mut().write_message(CarryInput::GrabBody { holder: player, body });
    for _ in 0..2 {
        step(&mut app);
    }
    app.world_mut().write_message(GiveProp { giver: player, receiver: walker });
    let carried = (0..120).any(|_| {
        step(&mut app);
        running(&app, walker).as_deref() == Some("cup.carry")
    });
    assert!(carried, "the walker carries the given cup");
    assert!(app.world().get::<crate::npc_hold::TakenFrom>(walker).is_none(), "a given cup was taken from no rest pose");
    app.world_mut().write_message(UseHeld { holder: walker, use_id: RecordId::new("cup.put_down") });
    let mut lows = Vec::new();
    for _ in 0..600 {
        step(&mut app);
        if !holds(&app, walker) {
            lows.push(home().delta(cup_pose(&app, cup).expect("a body").pos).as_vec3().y - CUP_HALF.y);
            if lows.len() == 30 {
                break;
            }
        }
    }
    println!("measurement: given cup's bottom over the floor after the let-go: {lows:?}");
    assert!(!lows.is_empty(), "the put-down let go");
    assert!(lows.iter().all(|y| y.abs() < 0.02), "set on the floor from the let-go on, never dropped from the hand: {lows:?}");
    clean(&app, walker);
}
