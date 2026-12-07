//! IN9 NPC held props (`npc_hold.rs` module docs): a walker asked to hold a redware cup gets a carrier, grabs
//! the cup's body, links it with its class and gates and runs its carry use (the cup in its hand); `LetGo`
//! puts it down and the link goes; an item with no carry use is let go at once (an NPC holds for a use).

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::{
    ActiveUse, HeldProp, HolderBones, InteractionPlugin, ObjectUseSystems, PropPlacement, UseProp, rebuild_interaction_data,
    rebuild_object_use_data,
};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

use crate::npc_hold::{HoldProp, LetGo};
use crate::walkers::test_harness::spawn_wanderer;

const OBJECT_USE: &str = include_str!("../../mw_mods/data/records/object_use.ron");

/// The hand frame's bones at a fixed pose (the host samples them from the drawn skeleton in the game).
fn bones(mut q: Query<&mut HolderBones>) {
    for mut b in &mut q {
        for name in ["Bip01 R Hand", "Bip01 L Hand", "Bip01 Head", "Bip01 Spine2"] {
            b.0.insert(name.into(), Frame { translation: Vec3::new(0.3, 1.0, 0.4), rotation: Quat::IDENTITY });
        }
    }
}

/// The app, a walker and two items beside it: a redware cup and a plain rock (no class): (app, walker, cup, rock).
fn setup() -> (App, Entity, Entity, Entity) {
    let ws = WorldspaceId::new("npc_hold");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    crate::walkers::add_held(&mut app);
    app.add_systems(Update, bones.after(crate::npc_hold::link).before(ObjectUseSystems::Step));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let walker = spawn_wanderer(&mut app, &ws, WorldPos::ORIGIN, 9, 1);
    // A walker as the game spawns it: a child of its cell, no `CellCoord` of its own (BG-216).
    app.world_mut().entity_mut(walker).insert(Transform::default());
    let item = |app: &mut App, id: u128, record: &str, x: f32| {
        let at = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(x, 0.8, 0.5)), ..WorldTransform::IDENTITY };
        let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at, ShapeRef::Box(Vec3::new(0.04, 0.05, 0.04)), Layer::DEBRIS);
        desc.mass = Some(0.3);
        let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
        app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(id), body);
        app.world_mut()
            .spawn((
                ItemPivot { worldspace: ws.clone(), id: PlacementId(id), origin: WorldPos::ORIGIN },
                ItemBase { base: RecordRef::new("MISC", record), model: None },
                Transform::default(),
            ))
            .id()
    };
    let cup = item(&mut app, 81, "misc_com_redware_cup_01", 0.2);
    let rock = item(&mut app, 82, "misc_some_rock", -0.2);
    app.update();
    (app, walker, cup, rock)
}

fn run(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn holds(app: &App, walker: Entity) -> bool {
    app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some())
}

#[test]
fn a_walker_holds_a_cup_for_its_carry_use_and_lets_go() {
    let (mut app, walker, cup, _) = setup();
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    run(&mut app, 4);
    assert!(holds(&app, walker), "the walker's carrier grabbed the cup");
    let held = app.world().get::<HeldProp>(walker).expect("linked");
    assert_eq!((held.prop, held.class.as_ref().map(RecordId::as_str)), (cup, Some("cup")));
    assert_eq!(app.world().get::<ActiveUse>(walker).map(|a| a.use_id.as_str().to_owned()).as_deref(), Some("cup.carry"));
    assert!(matches!(app.world().get::<UseProp>(cup).map(|p| p.placement), Some(PropPlacement::InHand { .. })), "in the hand");
    // One at a time: a second ask is refused while it holds.
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    run(&mut app, 2);
    assert!(holds(&app, walker));

    app.world_mut().write_message(LetGo { holder: walker, at: None });
    run(&mut app, 3);
    assert!(!holds(&app, walker), "put down");
    assert!(app.world().get::<HeldProp>(walker).is_none() && app.world().get::<ActiveUse>(walker).is_none(), "the link went");
}

#[test]
fn a_walker_lets_go_of_an_item_with_no_use_at_once() {
    let (mut app, walker, _, rock) = setup();
    app.world_mut().write_message(HoldProp { holder: walker, prop: rock });
    run(&mut app, 5);
    assert!(!holds(&app, walker), "no class, no carry use: let go");
    assert!(app.world().get::<HeldProp>(walker).is_none() && app.world().get::<ActiveUse>(walker).is_none());
}

/// Gathers the furniture rests.
#[derive(Resource, Default)]
struct Rests(Vec<sf_interaction_bevy::FurnitureRested>);

fn rests(mut seen: ResMut<Rests>, mut rested: MessageReader<sf_interaction_bevy::FurnitureRested>) {
    seen.0.extend(rested.read().copied());
}

/// A floor and a listed movable chair (class `chair`, a fixed body on the static layer) 0.6 m east of the walker:
/// (its pivot, its body).
fn chair(app: &mut App) -> (Entity, BodyId) {
    let ws = WorldspaceId::new("npc_hold");
    let floor = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.insert(&ws, &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
    let at = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.6, 0.45, 0.5)), ..WorldTransform::IDENTITY };
    let body = physics.insert(&ws, &BodyDesc::fixed(at, ShapeRef::Box(Vec3::new(0.22, 0.45, 0.22)), Layer::STATIC));
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(90), body);
    let placement = sf_world::Placement {
        id: PlacementId(90),
        base: RecordRef::new("STAT", "furn_com_r_chair_01"),
        model: None,
        transform: at,
        class: sf_world::PlacementClass::Static,
        flags: sf_world::PlacementFlags::empty(),
    };
    app.world_mut().resource_mut::<sf_interaction_bevy::Furniture>().list(&ws, bevy_math::IVec3::ZERO, placement, RecordId::new("chair"));
    let pivot = app
        .world_mut()
        .spawn((sf_interaction_bevy::FurniturePivot { worldspace: ws, id: PlacementId(90), origin: WorldPos::ORIGIN }, Transform::default()))
        .id();
    app.init_resource::<Rests>().add_systems(Update, rests);
    (pivot, body)
}

fn chair_world(app: &App, body: BodyId) -> (Option<BodyKind>, Option<f32>, Option<WorldTransform>) {
    let w = app.world().resource::<Physics>().world(&WorldspaceId::new("npc_hold")).unwrap();
    (w.kind(body), w.mass(body), w.pose(body))
}

/// `IN6b`: a walker asked to hold a movable chair loosens it (a dynamic body, the class's 7 kg), grabs it, links it
/// as a chair and carries it in its hands (`chair.carry`); put down on a spot, it settles, sleeps and rests there
/// (fixed again, one `FurnitureRested`).
#[test]
fn a_walker_carries_a_movable_chair_and_puts_it_down_where_it_rests() {
    let (mut app, walker, ..) = setup();
    let (pivot, body) = chair(&mut app);
    app.world_mut().write_message(HoldProp { holder: walker, prop: pivot });
    run(&mut app, 6);
    assert!(holds(&app, walker), "the walker's carrier grabbed the chair");
    let held = app.world().get::<HeldProp>(walker).expect("linked");
    assert_eq!((held.prop, held.class.as_ref().map(RecordId::as_str)), (pivot, Some("chair")));
    assert_eq!(app.world().get::<ActiveUse>(walker).map(|a| a.use_id.as_str().to_owned()).as_deref(), Some("chair.carry"));
    assert!(matches!(app.world().get::<UseProp>(pivot).map(|p| p.placement), Some(PropPlacement::InHand { .. })), "in the hands");
    let (kind, ..) = chair_world(&app, body);
    assert!(matches!(kind, Some(BodyKind::Dynamic { .. } | BodyKind::Kinematic)), "loose: {kind:?}");

    let spot = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(2.0, 0.0, 0.5)), rotation: Quat::from_rotation_y(1.0), ..WorldTransform::IDENTITY };
    app.world_mut().write_message(LetGo { holder: walker, at: Some(spot) });
    let mut frames = 0;
    while app.world().resource::<Rests>().0.is_empty() && frames < 600 {
        app.update();
        frames += 1;
    }
    assert!(!holds(&app, walker), "put down");
    let rested = app.world().resource::<Rests>().0.clone();
    assert_eq!(rested.len(), 1, "rested once asleep ({frames} frames)");
    let at = rested[0].pose.pos.to_f64().as_vec3();
    assert!((at - Vec3::new(2.0, 0.45, 0.5)).length() < 0.05, "on the spot, standing on the floor: {at}");
    let (kind, ..) = chair_world(&app, body);
    assert_eq!(kind, Some(BodyKind::Fixed));
    let state = app.world().resource::<sf_interaction_bevy::Furniture>().get(PlacementId(90)).unwrap().state;
    assert!(matches!(state, sf_interaction_bevy::PieceState::Rested { .. }), "{state:?}");
}

/// The chair's mass is its class's `mass_kg` (data), and a mod layer that makes it heavier than the walker carries
/// turns the hold down (a drag: NPCs hold for a use).
#[test]
fn the_chairs_mass_is_its_class_data_and_too_heavy_a_chair_is_refused() {
    let (mut app, walker, ..) = setup();
    let (pivot, body) = chair(&mut app);
    app.world_mut().write_message(sf_interaction_bevy::LoosenFurniture { placement: PlacementId(90) });
    run(&mut app, 2);
    let (_, mass, _) = chair_world(&app, body);
    assert!((mass.unwrap() - 7.0).abs() < 1e-3, "the base mod's chair class: {mass:?}");

    let (mut app, walker2, ..) = setup();
    let _ = walker;
    let heavy = r#"[ patch(kind: "sf.interact.prop_class", id: "chair", set: { "mass_kg": 30.0 }) ]"#;
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let base = db.add_source("mw", &[]);
    apply_record_file(&mut db, base, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    let over = db.add_source("heavy", &[base]);
    apply_record_file(&mut db, over, heavy, RecordFormat::Ron).expect("override");
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let (pivot2, body2) = chair(&mut app);
    let _ = pivot;
    app.world_mut().write_message(HoldProp { holder: walker2, prop: pivot2 });
    run(&mut app, 8);
    assert!(!holds(&app, walker2), "30 kg is a drag for the walker: let go");
    assert_eq!(app.world().get::<crate::npc_hold::HoldRefused>(walker2).map(|r| r.prop), Some(pivot2));
    let (_, mass, _) = chair_world(&app, body2);
    assert!((mass.unwrap() - 30.0).abs() < 1e-3, "the override's mass: {mass:?}");
}

/// Review pass B, finding 8: the stand pose's target is the use's grip for its carrying hand, not the prop's centre.
/// A bucket's carry takes it by the bail (`top+0.02`, off the centre by half its height and more), with the holder's
/// dominant hand; a cup's pick-up patched to `hands: left` takes the left whatever the holder's hand.
#[test]
fn the_stand_target_is_the_grip_of_the_carrying_hand() {
    use crate::held_host::{carrying_side, grip_point};
    use sf_interaction_bevy::object_use::{LEFT, RIGHT};
    use sf_interaction_bevy::sf_interaction::object_use::{Bounds, ObjectUseTable};
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    let test = db.add_source("test", &[]);
    let left = r#"[ patch(kind: "sf.interact.use", id: "cup.pick_up", set: { "hands": left }) ]"#;
    let patched = apply_record_file(&mut db, test, left, RecordFormat::Ron).expect("the patch");
    assert!(patched.errors.is_empty(), "{:?}", patched.errors);
    let (table, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    let bucket = table.get(&RecordId::new("bucket.carry")).expect("bucket.carry");
    let bounds = Bounds { min: Vec3::new(-0.15, 0.0, -0.15), max: Vec3::new(0.15, 0.3, 0.15) };
    assert_eq!((carrying_side(bucket, true), carrying_side(bucket, false)), (RIGHT, LEFT));
    let bail = grip_point(&table, bucket, RIGHT, &bounds);
    assert!(bail.distance(Vec3::new(0.0, 0.32, 0.0)) < 1e-6, "the bail, not the centre: {bail:?}");
    let cup = table.get(&RecordId::new("cup.pick_up")).expect("cup.pick_up");
    assert_eq!((carrying_side(cup, true), carrying_side(cup, false)), (LEFT, LEFT));
}
