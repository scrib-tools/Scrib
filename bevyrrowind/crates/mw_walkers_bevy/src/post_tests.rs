//! An NPC that keeps a post (`AI_W` distance 0: shopkeepers, guards; 705 of `Morrowind.esm`'s 2675), made by the game's own
//! spawn systems ([`super::attach`], the directive stack from its record) and run by the drive on the fixed tick: it makes
//! gestures, rolls its idles with them off, is walked round, and goes back when something took it away.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_transform::components::Transform;
use mw_graphs::build::params as gp;
use sf_ai::ActorKey;
use sf_ai_bevy::{AiActor, AiAwareness};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_character::{CharacterState, OutfitKey};
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, OutfitCacheKey, SmoothBodies};
use sf_controller_bevy::{Avoider, Dormant, Mover};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::performer::Channels;
use sf_records::{RecordDb, RecordId};
use sf_world::PlacementId;
use sf_world_bevy::WorldspaceRoot;
use tes3::esp::{AiPackage, AiWanderPackage, Npc};

use super::drive_tests::{app_with, home, nav_ws, spawn_wanderer, wrap};
use super::held_real_tests::baked_humanoid;
use super::mannerism_tests::{dress, gesture, give_torch, replaced, run, set};
use super::search_tests::planar;
use super::slot_use_tests::asset;
use super::{Scripted, Walker, WalkerContent, attach};
use crate::directive_drive::DirectiveDrive;
use crate::mannerism::Mannerisms;
use crate::performer::{Part, WalkerBody, displace};

const HZ: usize = 60;
const KEEPER: &str = "test_keeper";
const DRIFTER: &str = "test_drifter";
/// The yaw the NPC is placed with.
const YAW: f32 = 1.0;

/// Somebody who keeps a post with every idle, and one whose record has no package.
fn records() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    db.register::<Npc>(mw_actors::NPC_KIND).unwrap();
    db.register::<tes3::esp::Creature>(mw_actors::CREATURE_KIND).unwrap();
    let source = db.add_source("test", &[]);
    let stays = AiPackage::Wander(AiWanderPackage { distance: 0, idle2: 60, idle3: 60, ..AiWanderPackage::default() });
    for (id, ai_packages) in [(KEEPER, vec![stays]), (DRIFTER, vec![])] {
        db.define(source, RecordId::new(id), Npc { id: id.into(), ai_packages, ..Npc::default() }).unwrap();
    }
    Arc::new(db)
}

/// The drive with the game's spawn systems over `db`, the shipped gestures outdoors and somebody looking on.
fn app(db: Arc<RecordDb>) -> App {
    app_with(|app| {
        app.insert_resource(WalkerContent { db, min_walk: 100.0, max_walk: 200.0, idle_mult: 0.75 })
            .init_resource::<crate::directives::PendingPackages>()
            .add_plugins(SfAnimPlugin)
            .add_systems(Update, (attach, crate::directives::seed_directives).chain());
        dress(app);
    })
}

/// The placed NPC `id` as the character spawner leaves it once dressed, its ground loaded.
fn place(app: &mut App, id: &str, key: u128, body: Arc<AnimAsset>) -> Entity {
    let world = app.world_mut();
    let root = world.spawn((WorldspaceRoot { id: nav_ws(), layer: 0 }, Transform::IDENTITY)).id();
    let (coord, local) = sf_world_bevy::to_grid(home());
    let cell = world.spawn((coord, Transform::IDENTITY, ChildOf(root))).id();
    let body = world.spawn((Transform::IDENTITY, Animator::new(body), AnimLod::forced(AnimTier::A0))).id();
    let outfit = OutfitCacheKey { skeleton: "meshes/base_anim.nif".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let dressed = CharacterBody { body, skeleton: outfit.skeleton.clone(), key: outfit, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
    let character = Character::Record { kind: mw_actors::NPC_KIND.into(), id: RecordId::new(id), state: CharacterState::default() };
    let at = Transform { rotation: Quat::from_rotation_y(YAW), ..local };
    let e = world.spawn((character, dressed, CharacterPlacement(PlacementId(key)), at, ChildOf(cell))).id();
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
    let away = home().offset(Vec3::new(6.0, 0.0, -3.0));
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
            let mut dirs = app.world_mut().resource_mut::<sf_ai_bevy::AiDirectives>();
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
}

/// `Arrille` in his shop as the install's records have him, on the last bake's body (skips without them): a gesture of his
/// own with the gestures on and none of Morrowind's idles; off, the idles.
#[test]
fn a_shopkeeper_of_the_install_makes_gestures_and_classic_rolls_his_idles() {
    let Some(body) = baked_humanoid() else { return };
    let (install, _) = mw_install::MorrowindInstall::detect(None).expect("found for the bake");
    let vfs = Arc::new(mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs);
    let db = Arc::new(mw_records::load(&vfs, &install.game_files()).expect("its records").db);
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
