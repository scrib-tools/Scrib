//! `AI31` errands in the game (`errand.rs` module docs), headless on the drive harness (a flat 40 m navmesh room)
//! with physics, the interaction shell and the base pack's object-use data: a walker fetches a bucket from the
//! floor, carries it slower (its two-hand class's `speed_mul`), puts it down on a floor spot near the anchor and the
//! errand ends `Delivered`; a rock (no carry use) ends `Blocked`; a gone prop `Missing`; `ai.errand.reach_m`
//! changes where the walker stops to pick up.

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::TimeUpdateStrategy;
use bevy_transform::components::Transform;
use sf_ai::errand::ErrandResult;
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::{Frame, TagFilter};
use sf_interaction_bevy::{HeldProp, HolderBones, InteractionPlugin, ObjectUseSystems, rebuild_interaction_data, rebuild_object_use_data};
use sf_nav_bevy::NavCorridor;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::{PlacementId, RecordRef};
use sf_world_bevy::ActiveWorldspace;
use sf_world_bevy::big_space::prelude::CellCoord;

use super::directive_drive_tests::{HZ, spawn};
use super::drive_tests::{SPEED, app_with, home, nav_ws};
use crate::errand::{ErrandDone, ErrandTarget, StartErrand, WalkerErrand};

const OBJECT_USE: &str = include_str!("../../mw_mods/data/records/object_use.ron");
const KEY: u128 = 0x31;

/// The hand frame's bones at a fixed pose (the host samples them from the drawn skeleton in the game).
fn bones(mut q: Query<&mut HolderBones>) {
    for mut b in &mut q {
        for name in ["Bip01 R Hand", "Bip01 L Hand", "Bip01 Head", "Bip01 Spine2"] {
            b.0.insert(name.into(), Frame { translation: Vec3::new(0.3, 1.0, 0.4), rotation: Quat::IDENTITY });
        }
    }
}

#[derive(Resource, Default)]
struct Ended(Vec<ErrandDone>);

fn gather(mut done: MessageReader<ErrandDone>, mut ended: ResMut<Ended>) {
    ended.0.extend(done.read().copied());
}

/// The app, a walker at home and an item of `record` on the floor `offset` from home: (app, walker, item).
fn setup(record: &str, offset: Vec3, reach_m: Option<&str>) -> (App, Entity, Entity) {
    let ws = nav_ws();
    let mut app = app_with(|app| {
        if !app.is_plugin_added::<TunablesPlugin>() {
            app.add_plugins(TunablesPlugin);
        }
        app.add_plugins((PhysicsPlugin::default(), InteractionPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .init_resource::<Ended>()
            .add_systems(Update, gather);
        crate::walkers::add_held(app);
        app.add_systems(Update, bones.after(crate::npc_hold::link).before(ObjectUseSystems::Step));
    });
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    if let Some(r) = reach_m {
        app.world_mut().write_message(SetTunable::new("ai.errand.reach_m", r, SetBy::Console));
    }
    // The floor under the room, and the item resting on it.
    let floor = BodyDesc::new(
        BodyKind::Fixed,
        WorldTransform { pos: home().offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY },
        ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)),
        Layer::STATIC,
    );
    app.world_mut().resource_mut::<Physics>().insert(&ws, &floor);
    let at = WorldTransform { pos: home().offset(offset + Vec3::new(0.0, 0.15, 0.0)), ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at, ShapeRef::Box(Vec3::new(0.15, 0.15, 0.15)), Layer::DEBRIS);
    desc.mass = Some(2.0);
    let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(0x31), body);
    let item = app
        .world_mut()
        .spawn((
            ItemPivot { worldspace: ws.clone(), id: PlacementId(0x31), origin: WorldPos::ORIGIN },
            ItemBase { base: RecordRef::new("MISC", record), model: None },
            Transform::default(),
        ))
        .id();
    let (walker, _) = spawn(&mut app, KEY, vec![]);
    app.world_mut().entity_mut(walker).insert((CellCoord::default(), Transform::default()));
    app.update();
    (app, walker, item)
}

fn feet(app: &App, e: Entity) -> WorldPos {
    app.world().get::<Mover>(e).expect("mover").loco.position
}

fn item_at(app: &App, item: Entity) -> Option<WorldPos> {
    let pivot = app.world().get::<ItemPivot>(item)?;
    let body = app.world().resource::<PhysicsStreaming>().body(&nav_ws(), pivot.id)?;
    app.world().resource::<Physics>().worlds.get(&nav_ws())?.pose(body).map(|t| t.pos)
}

fn holds(app: &App, walker: Entity) -> bool {
    app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some())
}

/// Runs until the errand ends (or `secs`): the result, the walker's distance to the item when it first held it, and
/// the corridor speeds seen while it held it.
fn run(app: &mut App, walker: Entity, item: Entity, secs: usize) -> (Option<ErrandResult>, Option<f32>, Vec<f32>) {
    let (mut picked_at, mut speeds) = (None, Vec::new());
    for _ in 0..secs * HZ {
        let before = item_at(app, item);
        app.update();
        if holds(app, walker) {
            if picked_at.is_none() {
                picked_at = before.map(|p| p.delta_f32(feet(app, walker)).with_y(0.0).length());
            }
            if app.world().get::<WalkerErrand>(walker).is_some_and(|e| e.errand().stage() == sf_ai::errand::ErrandStage::Carry) {
                speeds.push(app.world().get::<NavCorridor>(walker).expect("corridor").follower.speed);
            }
        }
        if let Some(d) = app.world().resource::<Ended>().0.iter().find(|d| d.holder == walker) {
            return (Some(d.result), picked_at, speeds);
        }
    }
    (None, picked_at, speeds)
}

fn place_errand(walker: Entity, item: Entity, anchor: Vec3) -> StartErrand {
    StartErrand { holder: walker, prop: item, to: ErrandTarget::Place { at: home().offset(anchor), placement: None, spot: TagFilter::default() } }
}

#[test]
fn a_walker_fetches_a_bucket_carries_it_slower_and_puts_it_down_near_the_anchor() {
    let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(4.0, 0.0, 0.0), None);
    let anchor = Vec3::new(-4.0, 0.0, 3.0);
    app.world_mut().write_message(place_errand(walker, bucket, anchor));
    let (result, picked_at, speeds) = run(&mut app, walker, bucket, 40);
    assert_eq!(result, Some(ErrandResult::Delivered), "the errand ended delivered");
    assert!(picked_at.is_some_and(|d| d <= 1.0), "picked up within reach: {picked_at:?}");
    // Two-hand class: 0.75 x the walk speed while carrying (the pack's `sf.interact.carry_class` row).
    assert!(!speeds.is_empty() && speeds.iter().all(|s| (s - SPEED * 0.75).abs() < 1e-4), "carry speeds {speeds:?}");
    assert!(!holds(&app, walker) && app.world().get::<HeldProp>(walker).is_none(), "put down, the link went");
    assert!(app.world().get::<WalkerErrand>(walker).is_none());
    assert!((app.world().get::<NavCorridor>(walker).expect("corridor").follower.speed - SPEED).abs() < 1e-4, "walk speed back");
    let rest = item_at(&app, bucket).expect("the bucket is still in the world");
    let off = home().offset(anchor).delta_f32(rest);
    assert!(off.with_y(0.0).length() <= 1.5 && off.y.abs() < 0.5, "on the floor near the anchor: {off:?}");
}

#[test]
fn an_item_with_no_carry_use_ends_blocked_and_a_gone_one_missing() {
    let (mut app, walker, rock) = setup("misc_some_rock", Vec3::new(2.0, 0.0, 0.0), None);
    app.world_mut().write_message(place_errand(walker, rock, Vec3::new(-2.0, 0.0, 0.0)));
    assert_eq!(run(&mut app, walker, rock, 20).0, Some(ErrandResult::Blocked));
    assert!(!holds(&app, walker));

    let (mut app, walker, cup) = setup("misc_com_redware_cup_01", Vec3::new(2.0, 0.0, 0.0), None);
    app.world_mut().entity_mut(cup).despawn();
    app.world_mut().write_message(place_errand(walker, cup, Vec3::new(-2.0, 0.0, 0.0)));
    assert_eq!(run(&mut app, walker, cup, 2).0, Some(ErrandResult::Missing));
}

#[test]
fn the_reach_override_changes_where_the_walker_picks_up() {
    let picked = |reach: Option<&str>| {
        let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(5.0, 0.0, 0.0), reach);
        app.world_mut().write_message(place_errand(walker, bucket, Vec3::new(-3.0, 0.0, 0.0)));
        run(&mut app, walker, bucket, 40).1.expect("picked up")
    };
    let (near, far) = (picked(None), picked(Some("2.5")));
    assert!(near <= 1.0 && far > 1.5, "default reach {near} m, override 2.5 m: {far} m");
}
