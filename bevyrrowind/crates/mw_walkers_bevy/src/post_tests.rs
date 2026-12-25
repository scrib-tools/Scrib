//! An NPC that keeps a post (`AI_W` distance 0: shopkeepers, guards; 705 of `Morrowind.esm`'s 2675), made by the game's own
//! spawn systems ([`super::attach`], the directive stack from its record) and run by the drive on the fixed tick: it makes
//! gestures, rolls its idles with them off, is walked round, and goes back to its placement and the yaw it has there,
//! whatever took it away or turned it.

use sf_people_bevy::Scripted;
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Quat, Vec3};
use bevy_transform::components::Transform;
use mw_ai::placed::PlacedActors;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_graphs::names::params as gp;
use sf_action_bevy::ActionBody;
use sf_ai::ActorKey;
use sf_ai::alloc::Pin;
use sf_ai::PerceptTarget;
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiPerceptClock, AiPerceptionSettings, AiPin, AiSchedules, AiTimeSkips, Perceivable};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_character::{CharacterState, OutfitKey};
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, OutfitCacheKey, SmoothBodies};
use sf_controller::Locomotion;
use sf_controller_bevy::{Avoider, ControllerSettings, Dormant, Mover, MoverParams};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::performer::Channels;
use sf_ids::GameInstant;
use sf_nav_bevy::NavWorldGraph;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_sky_bevy::GameClock;
use sf_world::PlacementId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRoot};
use tes3::esp::{AiPackage, AiTravelPackage, AiWanderPackage, Cell, CellData, CellFlags, Npc, Reference};

use super::drive_tests::{app_with, home, nav_ws, spawn_wanderer, wrap};
use super::greeting_tests::{hello_sheet, hello_table_and_voice};
use super::held_real_tests::{SKELETON, baked_humanoid};
use super::mannerism_tests::{dress, gesture, give_torch, light, replaced, run, set};
use super::performer_tests::meet;
use super::search_tests::planar;
use super::slot_use_tests::{asset, asset_of, chair, chairs_app};
use super::{Walker, WalkerContent, attach};
use crate::directive_drive::DirectiveDrive;
use crate::greeting::Greeting;
use crate::head_track::{HeadTrackSettings, track_heads};
use crate::mannerism::{Falling, Mannerisms};
use sf_people_bevy::performer::{Part, WalkerBody, displace};
use crate::post::Placed;

const HZ: usize = 60;
const KEEPER: &str = "test_keeper";
const DRIFTER: &str = "test_drifter";
/// Its record walks it somewhere first.
const MOVER: &str = "test_mover";
/// The yaw the NPC is placed with.
const YAW: f32 = 1.0;

/// The content file of [`records`], and the reference that places [`KEEPER`] at [`home`], facing [`YAW`].
const FILE: &str = "test";
const KEEPER_REF: u32 = 7;

/// A point of the room in the content's coordinates.
#[allow(clippy::cast_possible_truncation)]
fn mw(p: WorldPos) -> [f32; 3] {
    let DVec3 { x, y, z } = p.to_f64() / mw_world::convert::UNIT_METERS_F64;
    [x as f32, -z as f32, y as f32]
}

/// Where [`MOVER`] goes.
fn away() -> WorldPos {
    home().offset(Vec3::new(6.0, 0.0, -3.0))
}

/// Somebody who keeps a post with every idle, one whose record has no package and one whose record goes away first; and the
/// shipped day patterns.
fn records() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    mw_ai::schedules::register_schedule_kinds(&mut db).unwrap();
    let source = db.add_source(FILE, &[]);
    let stays = || AiPackage::Wander(AiWanderPackage { distance: 0, idle2: 60, idle3: 60, ..AiWanderPackage::default() });
    let goes = AiPackage::Travel(AiTravelPackage { location: mw(away()), ..AiTravelPackage::default() });
    for (id, ai_packages) in [(KEEPER, vec![stays()]), (DRIFTER, vec![]), (MOVER, vec![goes, stays()])] {
        db.define(source, RecordId::new(id), Npc { id: id.into(), ai_packages, ..Npc::default() }).unwrap();
    }
    // The content turns the other way round (clockwise from above).
    let placed = Reference { id: KEEPER.into(), refr_index: KEEPER_REF, translation: mw(home()), rotation: [0.0, 0.0, -YAW], ..Reference::default() };
    let data = CellData { flags: CellFlags::IS_INTERIOR, grid: (0, 0) };
    let cell = Cell { name: nav_ws().as_str().into(), data, references: [((source.0, KEEPER_REF), placed)].into_iter().collect(), ..Cell::default() };
    db.define(source, RecordId::new("room"), cell).unwrap();
    let out = apply_record_file(&mut db, source, &mw_base::GAME.text("records/schedules.ron"), RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    Arc::new(db)
}

fn keeper_key() -> u128 {
    mw_world::ids::placement_id(FILE, KEEPER_REF).0
}

/// The drive with the game's spawn systems over `db`, the shipped gestures outdoors and somebody looking on.
fn app(db: Arc<RecordDb>) -> App {
    app_with(|app| spawns(app, db))
}

fn spawns(app: &mut App, db: Arc<RecordDb>) {
    app.insert_resource(Placed(PlacedActors::build(&db)))
        .insert_resource(WalkerContent { db, min_walk: 100.0, max_walk: 200.0, idle_mult: 0.75 })
        .init_resource::<crate::directives::PendingPackages>()
        .add_plugins(SfAnimPlugin)
        .add_systems(Update, (attach, crate::directives::seed_directives).chain());
    dress(app);
}

/// [`app`] with the far tier (the game clock, set by hand) from `hour` on.
fn days(db: Arc<RecordDb>, hour: u64) -> App {
    app_with(|app| {
        // Nothing advances it here: the scale is the far tier's walk.
        app.insert_resource(GameClock::new(at_hour(hour), 30.0))
            .insert_resource(NavWorldGraph::default())
            .insert_resource(ActiveWorldspace(Some(nav_ws())));
        spawns(app, db);
    })
}

fn at_hour(hour: u64) -> GameInstant {
    GameInstant(hour * sf_ids::clock::MS_PER_HOUR)
}

fn secs(app: &mut App, secs: usize) {
    for _ in 0..secs * HZ {
        app.update();
    }
}

/// How far `e` is from where [`KEEPER`] is placed, m, and from the yaw it has there, radians.
fn off_post(app: &App, e: Entity) -> (f32, f32) {
    let (at, yaw) = pose(app, e);
    (planar(at, home()), wrap(yaw - YAW).abs())
}

/// The placed NPC `id` as the character spawner leaves it once dressed, its ground loaded.
fn place(app: &mut App, id: &str, key: u128, body: Arc<AnimAsset>) -> Entity {
    place_at(app, id, key, body, (home(), YAW))
}

/// [`place`] for a body whose pose the overlay has.
fn place_at(app: &mut App, id: &str, key: u128, body: Arc<AnimAsset>, (at, yaw): (WorldPos, f32)) -> Entity {
    let world = app.world_mut();
    let root = world.spawn((WorldspaceRoot { id: nav_ws(), layer: 0 }, Transform::IDENTITY)).id();
    let (coord, local) = sf_world_bevy::to_grid(at);
    let cell = world.spawn((coord, Transform::IDENTITY, ChildOf(root))).id();
    let body = world.spawn((Transform::IDENTITY, Animator::new(body), AnimLod::forced(AnimTier::A0))).id();
    let outfit = OutfitCacheKey { skeleton: "meshes/base_anim.nif".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let dressed = CharacterBody { body, skeleton: outfit.skeleton.clone(), key: outfit, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
    let character = Character::Record { kind: mw_actors::NPC_KIND.into(), id: RecordId::new(id), state: CharacterState::default() };
    let drawn = Transform { rotation: Quat::from_rotation_y(yaw), ..local };
    let e = world.spawn((character, dressed, CharacterPlacement(PlacementId(key)), drawn, ChildOf(cell))).id();
    app.update();
    let mut npc = app.world_mut().entity_mut(e);
    assert_eq!(npc.get::<AiActor>().map(|a| a.0), Some(ActorKey(key)), "`attach` made it an AI actor");
    assert!(npc.contains::<DirectiveDrive>(), "its packages are on its stack");
    npc.insert(AiAwareness::default()).remove::<Dormant>();
    for _ in 0..5 {
        app.update();
    }
    e
}

fn pose(app: &App, e: Entity) -> (WorldPos, f32) {
    let loco = &app.world().get::<Mover>(e).unwrap().loco;
    (loco.position, loco.motion.yaw)
}

/// A walker `x` m beside the post sent through it to the other side: how close it came and how far `e` was moved.
fn walked_into(app: &mut App, e: Entity, x: f32) -> (f32, f32) {
    let w = spawn_wanderer(app, &nav_ws(), home().offset(Vec3::new(x, 0.0, 0.05)), 77, 3);
    app.world_mut().get_mut::<Walker>(w).unwrap().driver.planner.wander.idle_chances = [0; 8];
    let goal = home().offset(Vec3::new(-x, 0.0, 0.05));
    let (mut near, mut moved) = (f32::MAX, 0.0_f32);
    for _ in 0..12 * HZ {
        let mut walker = app.world_mut().get_mut::<Walker>(w).unwrap();
        // Its post is across: it walks there the straight way.
        (walker.driver.planner.home, walker.driver.planner.wander.distance) = (goal, 0.0);
        app.update();
        near = near.min(planar(pose(app, w).0, pose(app, e).0));
        moved = moved.max(planar(pose(app, e).0, home()));
    }
    assert!(planar(pose(app, w).0, goal) < 1.0, "the walker got past");
    app.world_mut().despawn(w);
    (near, moved)
}

#[test]
fn an_npc_on_post_makes_gestures_and_is_walked_round() {
    let mut app = app(records());
    let e = place(&mut app, KEEPER, 5, asset("life.look_around"));
    assert!(app.world().get::<Walker>(e).is_some_and(|w| w.driver.planner.keeps_post()), "a walker that keeps its post");
    assert_eq!(gesture(&mut app, e, 60).as_deref(), Some("life.look_around"));

    for (x, what) in [(5.0, "with gestures"), (-5.0, "without")] {
        let (near, moved) = walked_into(&mut app, e, x);
        println!("{what}: the walker passed at {near:.2} m, the NPC on post moved {moved:.4} m");
        assert!(near < 1.0, "nobody walked into it ({near:.2} m)");
        assert!(moved < 0.01, "pushed {moved} m off its post");
        set(&mut app, "mw.rules.ai.mannerisms", "false");
    }
    // The same without a place to keep (the test can fail): a standing walker steps aside.
    app.world_mut().get_mut::<Walker>(e).unwrap().driver.planner.wander.distance = 1.0;
    app.world_mut().get_mut::<WalkerBody>(e).unwrap().set(Part::Lamp, Some(displace(Channels::POSE, Channels::NONE)));
    app.world_mut().entity_mut(e).remove::<DirectiveDrive>();
    let (_, moved) = walked_into(&mut app, e, 5.0);
    println!("without a post: moved {moved:.2} m");
    assert!(moved > 0.03, "control: a standing walker steps aside ({moved} m)");
}

#[test]
fn an_npc_taken_from_its_post_walks_back_and_faces_as_before() {
    let mut app = app(records());
    let e = place(&mut app, KEEPER, 6, asset("other"));
    let (post, yaw) = pose(&app, e);
    assert!(wrap(yaw - YAW).abs() < 0.1 && planar(post, home()) < 0.01, "placed at {post:?}, {yaw}");
    let away = away();
    let displaced = |app: &mut App, to: WorldPos| {
        app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = to;
    };
    displaced(&mut app, away);
    for _ in 0..25 * HZ {
        app.update();
    }
    let (at, faces) = pose(&app, e);
    println!("back {:.2} m from the post, {:.3} rad off", planar(at, post), wrap(faces - yaw));
    assert!(planar(at, post) <= 0.5 && wrap(faces - yaw).abs() < 0.3, "{:.2} m off, yaw {faces}", planar(at, post));

    // A step aside is none.
    let aside = post.offset(Vec3::X * 0.3);
    displaced(&mut app, aside);
    for _ in 0..10 * HZ {
        app.update();
    }
    assert!(planar(pose(&app, e).0, aside) < 0.1, "0.3 m off is on post");
    set(&mut app, "mw.ai.wander.post_m", "8.0");
    displaced(&mut app, away);
    for _ in 0..10 * HZ {
        app.update();
    }
    assert!(planar(pose(&app, e).0, away) < 0.1, "the tunable says how far off is off");
}

/// The direction `yaw` faces.
fn ahead(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, yaw.cos())
}

/// Ticks until `e` faces as placed again, and the most it turned in one tick.
fn turns_back(app: &mut App, e: Entity, secs: usize) -> Option<(usize, f32)> {
    let mut most = 0.0_f32;
    (0..secs * HZ).find_map(|tick| {
        let was = pose(app, e).1;
        app.update();
        most = most.max(wrap(pose(app, e).1 - was).abs());
        (off_post(app, e).1 <= 0.05).then_some((tick, most))
    })
}

/// A fire behind its back: it turns round, warms its hands, and turns back to how it was placed.
#[test]
fn an_npc_on_post_turns_back_after_a_gesture() {
    let mut app = chairs_app(&chair(), |app| spawns(app, records()));
    let e = place(&mut app, KEEPER, keeper_key(), asset("life.warm_hands"));
    light(&mut app, "light_pitfire00", 901, ahead(YAW) * -1.3);
    assert_eq!(gesture(&mut app, e, 60).as_deref(), Some("life.warm_hands"));
    assert!(off_post(&app, e).1 > 2.5, "it faces the fire: {:?}", off_post(&app, e));
    let over = (0..30 * HZ).any(|_| {
        app.update();
        run(&app, e).is_none()
    });
    assert!(over && off_post(&app, e).1 > 2.5, "over, still at the fire");
    let (ticks, most) = turns_back(&mut app, e, 5).expect("its back to the counter for good");
    println!("turned back in {ticks} ticks, at most {most:.3} rad a tick");
    assert!(ticks > 5 && most < 0.5, "a turn, no snap: {ticks} ticks, {most} rad");
    assert!(off_post(&app, e).0 < 0.05);
}

/// Greeted from behind, it turns to the player, stays turned while it looks at them or talks, and turns back once they are
/// gone; somebody at the counter it keeps in view as it turns.
#[test]
fn an_npc_on_post_turns_back_after_a_greeting_and_a_talk() {
    let mut app = app_with(|app| {
        hello_table_and_voice(app, true);
        app.init_resource::<AiPerceptClock>().init_resource::<AiPerceptionSettings>();
        spawns(app, records());
    });
    set(&mut app, "mw.rules.ai.mannerisms", "false");
    let e = place(&mut app, KEEPER, keeper_key(), asset("other"));
    let sheet = hello_sheet(&app, keeper_key(), 30.0);
    app.world_mut().entity_mut(e).insert(sheet);
    let far = ActionBody::new(Locomotion::new(home().offset(Vec3::X * 15.0), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, far)).id();
    let greets = |app: &App| app.world().get::<Greeting>(e).is_some_and(Greeting::in_progress);
    let behind = ahead(YAW + 2.8) * 1.5;
    assert!((0..5 * HZ).any(|_| { meet(&mut app, player, e, behind); greets(&app) }), "never greeted");
    assert!((0..30 * HZ).any(|_| { meet(&mut app, player, e, behind); !greets(&app) }), "never over");
    assert!(off_post(&app, e).1 > 1.5, "it turned to the player: {:?}", off_post(&app, e));
    let turned = pose(&app, e).1;
    for _ in 0..5 * HZ {
        meet(&mut app, player, e, behind);
    }
    assert!(wrap(pose(&app, e).1 - turned).abs() < 0.3 && off_post(&app, e).1 > 1.5, "it turned its back on who it looks at");

    // Talking, whatever it sees.
    app.world_mut().entity_mut(e).insert((AiPin(Pin::Dialogue), AiAwareness::default()));
    assert!(turns_back(&mut app, e, 5).is_none(), "it turned away in a talk");
    app.world_mut().entity_mut(e).remove::<AiPin>();
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.position = home().offset(Vec3::X * 15.0);
    let (ticks, _) = turns_back(&mut app, e, 5).expect("the greeting turned it for good");
    println!("turned back in {ticks} ticks");

    // Greeted at the counter, from the side (past the 60 degrees a greeting turns the body at, within the head's 90): it
    // keeps them in view as it turns back.
    let side = ahead(YAW - 1.3) * 1.5;
    assert!((0..5 * HZ).any(|_| { meet(&mut app, player, e, side); greets(&app) }), "never greeted again");
    assert!((0..30 * HZ).any(|_| { meet(&mut app, player, e, side); !greets(&app) }), "never over");
    assert!(off_post(&app, e).1 > 0.5, "it turned to the player: {:?}", off_post(&app, e));
    assert!((0..5 * HZ).any(|_| { meet(&mut app, player, e, side); off_post(&app, e).1 <= 0.05 }), "kept from its post by who stands at it");
}

/// Who lies dead before it holds nobody's look: it turns back to its post and its head lets go (BG-587).
#[test]
fn nobody_on_post_keeps_looking_at_a_dead_player() {
    let mut app = app_with(|app| {
        hello_table_and_voice(app, true);
        app.init_resource::<AiPerceptClock>().init_resource::<AiPerceptionSettings>();
        app.init_resource::<HeadTrackSettings>().add_systems(Update, track_heads);
        spawns(app, records());
    });
    set(&mut app, "mw.rules.ai.mannerisms", "false");
    let e = place(&mut app, KEEPER, keeper_key(), asset("other"));
    let sheet = hello_sheet(&app, keeper_key(), 30.0);
    app.world_mut().entity_mut(e).insert(sheet);
    let far = ActionBody::new(Locomotion::new(home().offset(Vec3::X * 15.0), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let seen = Perceivable { target: PerceptTarget::Player(HOST_KEY), chest_m: 1.2, head_m: 1.6 };
    let player = app.world_mut().spawn((PlayerBody, far, seen, Transform::IDENTITY)).id();
    let behind = ahead(YAW + 2.8) * 1.5;
    let look = |app: &mut App, secs: usize| {
        for _ in 0..secs * HZ {
            // The drawn body, which the heads follow, stands where the tick has it.
            let at = home().offset(behind);
            let drawn = app.world().get::<ActionBody>(player).unwrap().frame_origin.delta_f32(at);
            app.world_mut().get_mut::<Transform>(player).unwrap().translation = drawn;
            meet(app, player, e, behind);
        }
        let animator = app.world().get::<Mover>(e).unwrap().animator.expect("a drawn body");
        (off_post(app, e).1, app.world().get::<Animator>(animator).unwrap().drive.look_target.is_some())
    };
    let (off, head) = look(&mut app, 15);
    assert!(off > 1.5 && head, "it turned to the living and looks at them: {off} rad, {head}");
    app.world_mut().entity_mut(player).insert(super::script_fights_tests::corpse());
    let (off, head) = look(&mut app, 10);
    assert!(!head, "its head follows a dead body");
    assert!(off <= 0.05, "it stays turned to a dead body, {off} rad");
}

/// The same over the real clips: it turns to the player by a turn clip, greets once the drawn body faces them, and turns back to
/// its post by a turn clip.
#[test]
fn a_greeting_and_the_way_back_to_the_post_play_the_turn_clips() {
    let Some(body) = super::turn_clips_real_tests::turning_body(SKELETON) else { return };
    let mut app = app_with(|app| {
        hello_table_and_voice(app, true);
        app.init_resource::<AiPerceptClock>().init_resource::<AiPerceptionSettings>();
        spawns(app, records());
    });
    app.world_mut().resource_mut::<ControllerSettings>().params = super::anim_params();
    set(&mut app, "mw.rules.ai.mannerisms", "false");
    let e = place(&mut app, KEEPER, keeper_key(), body);
    let sheet = hello_sheet(&app, keeper_key(), 30.0);
    app.world_mut().entity_mut(e).insert(sheet);
    let far = ActionBody::new(Locomotion::new(home().offset(Vec3::X * 15.0), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, far)).id();
    let turn = |app: &App| app.world().get::<Mover>(e).unwrap().body_turn().clip();
    let drawn = |app: &App| Mover::yaw_of(app.world().get::<Mover>(e).unwrap().drawn().rotation);
    let greets = |app: &App| app.world().get::<Greeting>(e).is_some_and(Greeting::in_progress);
    let behind = ahead(YAW + 2.8) * 1.5;

    let mut clips = (0, 0);
    assert!((0..5 * HZ).any(|_| { meet(&mut app, player, e, behind); greets(&app) }), "never greeted");
    for _ in 0..30 * HZ {
        meet(&mut app, player, e, behind);
        clips.0 += usize::from(turn(&app).is_some());
        if !greets(&app) {
            break;
        }
    }
    assert!(!greets(&app), "never over");
    for _ in 0..2 * HZ {
        meet(&mut app, player, e, behind);
    }
    let off = wrap(drawn(&app) - pose(&app, e).1).abs();
    assert!(clips.0 > 20 && turn(&app).is_none() && off < 0.02, "greeted over {} frames of a turn clip, {off} rad behind", clips.0);
    assert!(wrap(drawn(&app) - YAW).abs() > 1.5, "the drawn body turned to the player");

    app.world_mut().entity_mut(e).insert(AiAwareness::default());
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.position = home().offset(Vec3::X * 15.0);
    for _ in 0..8 * HZ {
        app.update();
        clips.1 += usize::from(turn(&app).is_some());
    }
    println!("measurement: {} frames of a turn clip to the player, {} back", clips.0, clips.1);
    assert!(clips.1 > 20 && turn(&app).is_none(), "{} frames of a turn clip", clips.1);
    assert!(off_post(&app, e).1 < 0.05 && wrap(drawn(&app) - YAW).abs() < 0.05, "drawn {} rad off its post", wrap(drawn(&app) - YAW));
}

/// Loaded away from its post (an errand, a save): it ends there, by its own walk or over a rest, at the placement's yaw.
#[test]
fn an_npc_loaded_while_away_ends_at_its_real_post() {
    for rests in [false, true] {
        let mut app = days(records(), 10);
        let first = place(&mut app, KEEPER, keeper_key(), asset("other"));
        secs(&mut app, 1);
        app.world_mut().despawn(first);
        secs(&mut app, 1);
        assert!(app.world().resource::<AiDirectives>().get(ActorKey(keeper_key())).is_some(), "its stack outlives its body");
        let e = place_at(&mut app, KEEPER, keeper_key(), asset("other"), (away(), YAW + 2.0));
        if rests {
            let from = app.world().resource::<GameClock>().now;
            app.world_mut().resource_mut::<GameClock>().skip(8 * sf_ids::clock::MS_PER_HOUR);
            let to = app.world().resource::<GameClock>().now;
            app.world_mut().resource_mut::<AiTimeSkips>().record(from, to);
            for _ in 0..3 {
                app.update();
            }
            assert!(off_post(&app, e).0 < 0.5, "the rest put it at its post: {:?}", off_post(&app, e));
        }
        let mut far = 0.0_f32;
        for _ in 0..30 * HZ {
            app.update();
            far = far.max(off_post(&app, e).0);
        }
        let (m, rad) = off_post(&app, e);
        println!("rests {rests}: {m:.2} m and {rad:.3} rad off, at most {far:.2} m away");
        assert!(m <= 0.5 && rad <= 0.05, "{m} m, {rad} rad off");
        assert!(!rests || far <= 0.5, "it walked off to where it was loaded: {far} m");
    }
}

/// Loaded on its post, turned: the placement's yaw is its, not the one it came in with.
#[test]
fn an_npc_loaded_turned_on_its_post_faces_as_placed() {
    let mut app = app(records());
    let e = place_at(&mut app, KEEPER, keeper_key(), asset("other"), (home(), YAW + 2.5));
    assert!(turns_back(&mut app, e, 5).is_some(), "{:?}", off_post(&app, e));
}

/// The shipped shop hours: to its bed at 20:00, back at 08:00, awake or through the far tier, at the placed spot and yaw.
#[test]
fn a_shopkeeper_back_at_eight_ends_at_its_placed_spot_and_yaw() {
    for awake in [true, false] {
        let db = records();
        let mut app = days(db.clone(), 12);
        let cal = sf_calendar::CalendarView::new(&sf_calendar::Calendar::default()).unwrap();
        let mut index = mw_ai::ScheduleIndex::default();
        let in_room = |p: WorldPos| sf_world::Location::new(nav_ws(), p);
        let (key, npc) = (ActorKey(keeper_key()), db.get::<Npc>(&RecordId::new(KEEPER)).unwrap());
        let bed = in_room(home().offset(Vec3::new(-9.0, 0.0, 8.0)));
        index.insert_placed(&db, &cal, &mw_ai::schedules::QuestSafety::default(), key, npc, &RecordId::new("mw.shop"), &in_room(home()), Some(&bed)).unwrap();
        app.insert_resource(AiSchedules::new(mw_ai::MorrowindSchedules::new(index), cal));
        let e = place(&mut app, KEEPER, keeper_key(), asset("other"));
        secs(&mut app, 2);
        assert!(off_post(&app, e).0 <= 0.5);
        app.world_mut().resource_mut::<GameClock>().now = at_hour(20);
        secs(&mut app, 30);
        assert!(planar(pose(&app, e).0, bed.pos) < 4.0, "at its bed: {:?}", off_post(&app, e));
        if awake {
            app.world_mut().resource_mut::<GameClock>().now = at_hour(24 + 8);
        } else {
            app.world_mut().entity_mut(e).insert(Dormant);
            secs(&mut app, 1);
            for hour in [8, 9] {
                app.world_mut().resource_mut::<GameClock>().now = at_hour(24 + hour);
                secs(&mut app, 1);
            }
            assert!(planar(pose(&app, e).0, bed.pos) < 4.0, "the body stays until it is wanted");
            app.world_mut().entity_mut(e).remove::<Dormant>();
            for _ in 0..10 {
                app.update();
            }
            assert!(off_post(&app, e).0 <= 0.5, "the far tier walked it: {:?}", off_post(&app, e));
        }
        secs(&mut app, 40);
        let (m, rad) = off_post(&app, e);
        println!("awake {awake}: {m:.2} m and {rad:.3} rad off");
        assert!(m <= 0.5 && rad <= 0.05, "awake {awake}: {m} m, {rad} rad off");
    }
}

/// An `AI_W` of distance 0 reached after an `AI_T`: its post is where the walk ended (`OpenMW` `aiwander.cpp` 293-297).
#[test]
fn a_post_reached_after_a_travel_is_where_the_walk_ended() {
    let mut app = days(records(), 12);
    let e = place(&mut app, MOVER, 12, asset("other"));
    secs(&mut app, 30);
    let (at, yaw) = pose(&app, e);
    assert!(planar(at, away()) < 2.0, "{} m from where its record sends it", planar(at, away()));
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = home();
    secs(&mut app, 30);
    let (back, faces) = pose(&app, e);
    assert!(planar(back, at) <= 0.5 && wrap(faces - yaw).abs() <= 0.05, "{} m off", planar(back, at));
    // The far tier keeps it there too, not at its spawn.
    let stack = app.world().resource::<AiDirectives>().get(ActorKey(12)).unwrap();
    let home = stack.serving().and_then(|d| d.spec.kind.stay_near()).unwrap().0.pos;
    assert!(planar(home, away()) < 0.01);
}

/// A script's `AIWander 0` (`StayNear` of radius 0) gives an NPC whose record has no package a walker that keeps a post; a
/// level's scripted actor is given none.
#[test]
fn a_scripted_body_is_given_no_walker() {
    use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec};
    let mut app = app(records());
    let free = place(&mut app, DRIFTER, 8, asset("other"));
    let scripted = place(&mut app, DRIFTER, 9, asset("other"));
    app.world_mut().entity_mut(scripted).insert(Scripted);
    assert!(app.world().get::<Walker>(free).is_none(), "no package, no walker");
    for radius in [0.0, 4.0] {
        for key in [8, 9] {
            let mut dirs = app.world_mut().resource_mut::<AiDirectives>();
            let stack = dirs.get_mut(ActorKey(key)).unwrap();
            let kind = DirectiveKind::StayNear { home: sf_world::Location::new(nav_ws(), home()), radius };
            let _ = stack.push(DirectiveSpec::new(kind, DirectiveSource::Script), stack.clock(), &mw_ai::MorrowindPolicy, &mut Vec::new());
        }
        for _ in 0..3 {
            app.update();
        }
        let given = app.world().get::<Walker>(free).map(|w| w.driver.planner.wander.distance);
        assert_eq!(given, Some(radius));
        assert!(app.world().get::<Walker>(scripted).is_none() && app.world().get::<Avoider>(scripted).is_none());
    }
    // The hands' host follows: with its walker a body is a person's, and no longer once a script takes it over.
    let person = |app: &App| app.world().get::<sf_people_bevy::Person>(free).is_some();
    assert!(person(&app));
    app.world_mut().entity_mut(free).remove::<Walker>().insert(Scripted);
    assert!(!person(&app));
}

/// `Arrille` in his shop as the install's records have him, on the last bake's body (skips without them): a gesture of his
/// own with the gestures on and none of Morrowind's idles; off, the idles.
#[test]
fn a_shopkeeper_of_the_install_makes_gestures_and_classic_rolls_his_idles() {
    let Some(body) = baked_humanoid() else { return };
    let db = mw_testkit::vanilla().expect("found for the bake").db.clone();
    let mut app = app(db);
    let e = place(&mut app, "arrille", 10, body);
    let animator = app.world().get::<Mover>(e).unwrap().animator.unwrap();
    let idle = |app: &mut App| {
        let mut a = app.world_mut().get_mut::<Animator>(animator).unwrap();
        let id = a.param(gp::IDLE_VARIANT).expect("a humanoid graph");
        let was = a.instance.params.get(id)[0];
        a.set_float(gp::IDLE_VARIANT, -1.0);
        was
    };
    let clip = gesture(&mut app, e, 60).expect("a gesture");
    idle(&mut app);
    for _ in 0..60 * HZ {
        app.update();
    }
    let on = idle(&mut app);
    println!("arrille: {clip}; idle with the gestures on {on}");
    assert!(replaced(&app, e) && on < 0.0, "one of Morrowind's idles with the gestures on: {on}");

    // At night with a torch: no gesture, and the idles, whose arm the torch layer keeps up.
    give_torch(&mut app, e);
    app.update();
    for _ in 0..60 * HZ {
        app.update();
        assert!(run(&app, e).is_none(), "a gesture with a torch in the hand");
    }
    let lit = idle(&mut app);
    assert!((2.0..=9.0).contains(&lit), "with a torch he rolls his idles: {lit}");
    app.world_mut().entity_mut(e).remove::<sf_character_bevy::HeldProps>();
    assert!(gesture(&mut app, e, 60).is_some(), "without it his gestures");

    set(&mut app, "mw.rules.ai.mannerisms", "false");
    for _ in 0..60 * HZ {
        app.update();
        assert!(run(&app, e).is_none());
    }
    let off = idle(&mut app);
    println!("off: idle {off}");
    assert!((2.0..=9.0).contains(&off), "Classic rolls his idles: {off}");
    assert!(planar(pose(&app, e).0, home()) < 0.01, "and he stays behind his counter");
}

/// What an NPC on post costs a tick with its gestures (the shipped rows, in the rain, seen, the player about), with them
/// off, and without a walker. The roof ray hits an empty world here.
#[test]
#[ignore = "measurement: per-tick cost of 100 awake NPCs on post that make gestures"]
fn post_crowd_gestures_tick_cost() {
    const CROWD: u16 = 100;
    let mut app = app_with(|app| {
        app.init_resource::<AiPerceptClock>().init_resource::<AiPerceptionSettings>();
        spawns(app, records());
    });
    app.insert_resource(Falling(vec![(RecordId::new("mw_precip/rain"), 0.8)]));
    let body = ActionBody::new(Locomotion::new(home().offset(Vec3::X * 3.0), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((PlayerBody, body));
    let clips = ["life.look_around", "life.shiver", "life.stretch", "life.yawn", "life.cross_arms"].join("\", \"");
    let body = asset(&clips);
    let crowd: Vec<Entity> = (0..CROWD)
        .map(|i| {
            let at = home().offset(Vec3::new(f32::from(i % 10) * 2.5 - 11.25, 0.0, f32::from(i / 10) * 2.5 - 11.25));
            place_at(&mut app, KEEPER, 1000 + u128::from(i), body.clone(), (at, YAW))
        })
        .collect();
    // Seconds enough for every gesture, the pauses between them included.
    let us = |app: &mut App, secs: usize| {
        let (mut ticks, mut begun) = (Vec::with_capacity(secs * HZ), 0);
        let mut was = vec![false; crowd.len()];
        for _ in 0..secs * HZ {
            let t = std::time::Instant::now();
            app.update();
            ticks.push(t.elapsed().as_secs_f64() * 1.0e6);
            for (e, was) in crowd.iter().zip(&mut was) {
                let now = run(app, *e).is_some();
                begun += usize::from(now && !*was);
                *was = now;
            }
        }
        ticks.sort_by(f64::total_cmp);
        let mean = ticks.iter().sum::<f64>() / f64::from(u32::try_from(ticks.len()).unwrap());
        (mean, ticks[ticks.len() / 2], ticks[ticks.len() * 99 / 100], begun)
    };
    // The first 45 s or so run a third faster, whatever the arm.
    let _ = us(&mut app, 60);
    // In turns, so that a machine that slows down or speeds up shows.
    let mut arms = Vec::new();
    for _ in 0..3 {
        for (what, value) in [("gestures on", "true"), ("gestures off", "false")] {
            set(&mut app, "mw.rules.ai.mannerisms", value);
            let _ = us(&mut app, 5);
            arms.push((what, us(&mut app, 30)));
        }
    }
    for &e in &crowd {
        app.world_mut().entity_mut(e).remove::<(Walker, Avoider, Mannerisms, DirectiveDrive)>();
    }
    let _ = us(&mut app, 2);
    arms.push(("no walker", us(&mut app, 30)));
    for (what, (mean, median, p99, begun)) in arms {
        println!("{CROWD} on post, {what}: mean {mean:.0} us a tick, median {median:.0}, p99 {p99:.0}; {begun} gestures");
    }
}

/// What an NPC on post costs a tick, with and without the walker it now has (`AI8j`'s crowd of 60, test profile).
#[test]
#[ignore = "measurement: per-tick cost of 60 NPCs on post, awake and dormant"]
fn post_crowd_tick_cost() {
    let mut app = app(records());
    let us = |app: &mut App| {
        let t = std::time::Instant::now();
        for _ in 0..600 {
            app.update();
        }
        t.elapsed().as_secs_f64() * 1.0e6 / 600.0
    };
    let crowd: Vec<Entity> = (0..60_u16)
        .map(|i| {
            let e = place(&mut app, KEEPER, 100 + u128::from(i), asset("life.look_around"));
            let (x, z) = (f32::from(i % 8) * 2.5 - 8.75, f32::from(i / 8) * 2.5 - 8.75);
            let at = home().offset(Vec3::new(x, 0.0, z));
            app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = at;
            let mut walker = app.world_mut().get_mut::<Walker>(e).unwrap();
            walker.driver.planner.home = at;
            app.world_mut().entity_mut(e).remove::<DirectiveDrive>();
            e
        })
        .collect();
    set(&mut app, "mw.rules.ai.mannerisms", "false");
    let with = us(&mut app);
    for &e in &crowd {
        app.world_mut().entity_mut(e).insert(Dormant);
    }
    let dormant = us(&mut app);
    for &e in &crowd {
        app.world_mut().entity_mut(e).remove::<(Walker, Avoider, Mannerisms)>();
    }
    let dormant_without = us(&mut app);
    for &e in &crowd {
        app.world_mut().entity_mut(e).remove::<Dormant>();
    }
    let without = us(&mut app);
    println!(
        "60 on post: awake {:.2} us/NPC/tick more with a walker ({with:.0} vs {without:.0} us), dormant {:.3} us more",
        (with - without) / 60.0,
        (dormant - dormant_without) / 60.0
    );
}

/// `attach` gives a spawned person the moves of its record's row, less the mantle and the vault its body has no root-motion
/// clip for.
#[test]
fn a_spawned_walker_has_the_link_moves_its_body_can_play() {
    use sf_action::{BASE_RULES, ObstacleClass, Origin, ProbeNeed, RuleSetBuilder, SlotTable, TRAVERSAL_RULES};
    use sf_action_bevy::ActionRules;
    let mut b = RuleSetBuilder::new();
    b.add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Framework, &TRAVERSAL_RULES);
    let rules = b.build().expect("the rules load");
    let slots_of = |class: ObstacleClass| -> Vec<String> {
        let over = rules.iter().filter(|r| matches!(&r.rule.entry.probe, Some(ProbeNeed::Obstacle { classes, .. }) if classes.contains(&class)));
        over.flat_map(|r| r.rule.slots.clone()).collect()
    };
    let (mantle, vault) = (slots_of(ObstacleClass::Mantle), slots_of(ObstacleClass::Vault));
    let mut db = RecordDb::new();
    sf_ai::register_move_kinds(&mut db).unwrap();
    let src = db.add_source("moves", &[]);
    let out = apply_record_file(&mut db, src, &mw_base::GAME.text("records/moves.ron"), RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let mut app = app(records());
    crate::moves::load(app.world_mut(), &db);
    app.insert_resource(ActionRules { rules, slots: Box::new(SlotTable::new()) });
    let both: Vec<&str> = mantle.iter().chain(&vault).map(String::as_str).collect();
    let mantles: Vec<&str> = mantle.iter().map(String::as_str).collect();
    let still = |c: &mut sf_anim::Clip| c.root_motion = None;
    let moves = |c: &mut sf_anim::Clip| c.root_motion = Some(sf_anim::RootMotionTrack { frames: vec![[0.0; 4]; 256], attitude: Vec::new() });
    let bodies = [asset_of(&both, moves), asset_of(&mantles, moves), asset_of(&both, still), asset("other")];
    let got: Vec<_> = (90..).zip(bodies).map(|(key, body)| {
        let e = place(&mut app, KEEPER, key, body);
        let limits = app.world().get::<sf_nav_bevy::NavCorridor>(e).expect("a corridor").filter.links.limits.expect("limits");
        app.world_mut().despawn(e);
        assert!(limits.drop_m > 0.0, "a drop needs no clip");
        (limits.mantle_m > 2.25, limits.mantle_m > 0.0, limits.vault)
    }).collect();
    assert_eq!(got, [(true, true, true), (true, true, false), (false, false, false), (false, false, false)]);
}
