//! Spill motion (interaction-destruction.md "Spill", row `IN38b3b`): the `physics` overlay blob
//! ([`ItemMotion`]) is read on item activation. An awake blob puts the item
//! in awake with its velocities and never held; no blob, or an asleep one,
//! leaves it as before; the deactivation writer's blob decodes to the
//! velocities the body had.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::cook::{FitSettings, fit_render};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, ShapeRef};
use sf_physics::HolderLimits;
use sf_world::{Delta, IndexedPlacement, Partition, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, ResetClass, WorldspaceId};
use bevy_transform::components::Transform;
use sf_world_bevy::{ActivateCx, ActiveWorldspace, OverlayReset, PlacementSpawner, Rehomed, SpawnCx, WorldOverlay};

use crate::stream::{ItemCrossing, item_crossings, rehome_found_items};
use crate::{CarryInput, Holder, ItemBody, ItemContent, ItemMotion, ItemPivot, Physics, PhysicsBodySource, PhysicsHook, PhysicsPlugin, PhysicsShapeSource, PhysicsStreaming, SMALL_STATE_OWNER, STATE_OWNER};

const ID: PlacementId = PlacementId(9);

struct Nothing;
impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
}

/// Every item is held by the adapter's rule (`hold`), so a body that goes in
/// dynamic shows the blob overrode it.
struct Items {
    hold: bool,
}
impl ItemContent for Items {
    fn is_item(&self, p: &Placement) -> bool {
        p.class == PlacementClass::Dynamic
    }
    fn item_body(&self, _: &WorldspaceId, _: &Placement, _: f32) -> ItemBody {
        ItemBody { mass: Some(1.0), hold: self.hold }
    }
}

fn cube() -> Arc<sf_physics::BodyShape> {
    let h = 0.1;
    let p: Vec<Vec3> = (0..8)
        .map(|i| Vec3::new(if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { -h } else { h }))
        .collect();
    let t = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    Arc::new(fit_render(&p, &t, &FitSettings::default()).unwrap())
}

fn base() -> WorldPos {
    WorldPos::new(IVec3::new(1, 0, 1), Vec3::new(5.0, 0.0, 5.0))
}

/// A world with a ground box and an item 1 m above it.
fn app(ws: &WorldspaceId, hold: bool) -> App {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::new);
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    let shape = cube();
    app.insert_resource(PhysicsBodySource { loader: Arc::new(move |_: &str| Some(shape.clone())), items: Arc::new(Items { hold }), supports: None })
        .insert_resource(PhysicsShapeSource(Arc::new(|_: &str| None)))
        .init_resource::<WorldOverlay>();
    let ground = WorldTransform { pos: base().offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    app.world_mut().resource_mut::<Physics>().insert(ws, &BodyDesc::fixed(ground, ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
    app
}

fn item() -> IndexedPlacement {
    IndexedPlacement {
        placement: Placement {
            id: ID,
            base: RecordRef::new("MISC", "cube"),
            model: Some(sf_vfs::VfsPath::new("cube.nif").unwrap()),
            transform: WorldTransform { pos: base().offset(Vec3::new(0.0, 1.0, 0.0)), ..WorldTransform::IDENTITY },
            class: PlacementClass::Dynamic,
            flags: PlacementFlags::empty(),
        },
        radius: 0.2,
    }
}

fn set_blob(app: &App, motion: ItemMotion) {
    app.world().resource::<WorldOverlay>().0.write().unwrap().set_state(ID, STATE_OWNER, motion.encode());
}

/// Activates the item and updates until its body is in (the frame it goes
/// in has no physics step after the insert: `FixedUpdate` runs before `Update`).
fn activate(app: &mut App, ws: &WorldspaceId, hook: &PhysicsHook, cell_entity: Entity) -> BodyId {
    hook.activate(app.world_mut(), &ActivateCx { worldspace: ws, cell: IVec3::ZERO, cell_entity, discard: false }, &item());
    for _ in 0..500 {
        app.update();
        if let Some(b) = app.world().resource::<PhysicsStreaming>().body(ws, ID) {
            return b;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("item not inserted");
}

fn hook() -> PhysicsHook {
    PhysicsHook { inner: Arc::new(Nothing), statics: true }
}

#[test]
fn motion_blob_round_trips_and_rejects_others() {
    let m = ItemMotion { asleep: false, linear: Vec3::new(1.5, -2.0, 0.25), angular: Vec3::new(0.0, 3.0, -1.0) };
    let blob = m.encode();
    assert_eq!(blob.len(), 26);
    assert_eq!(blob[0], crate::STATE_VERSION);
    assert_eq!(ItemMotion::decode(&blob), Some(m));
    assert_eq!(ItemMotion::decode(&ItemMotion::DROPPED.encode()), Some(ItemMotion::DROPPED));
    let mut other = blob.clone();
    other[0] = 2;
    assert_eq!(ItemMotion::decode(&other), None, "another version");
    assert_eq!(ItemMotion::decode(&blob[..25]), None, "short");
    let nan = ItemMotion { linear: Vec3::NAN, ..m }.encode();
    assert_eq!(ItemMotion::decode(&nan), None, "non-finite");
}

#[test]
fn awake_blob_goes_in_awake_with_its_velocity_never_held() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, true);
    let motion = ItemMotion { asleep: false, linear: Vec3::new(0.0, -2.0, 0.0), angular: Vec3::new(0.0, 1.0, 0.0) };
    set_blob(&app, motion);
    let cell = app.world_mut().spawn_empty().id();
    let b = activate(&mut app, &ws, &hook(), cell);
    let w = app.world().resource::<Physics>().world(&ws).unwrap();
    assert_eq!(w.kind(b), Some(BodyKind::Dynamic { asleep: false }), "awake dynamic, not held");
    assert_eq!(w.is_sleeping(b), Some(false));
    assert_eq!(w.velocity(b), Some((motion.linear, motion.angular)));
    // It falls: the next steps take it down toward the ground.
    let start = w.pose(b).unwrap().pos;
    for _ in 0..10 {
        app.update();
    }
    let now = app.world().resource::<Physics>().world(&ws).unwrap().pose(b).unwrap().pos;
    assert!(start.delta(now).y < -0.1, "falling, moved {:?}", start.delta(now));
}

#[test]
fn no_blob_or_asleep_blob_goes_in_as_before() {
    let ws = WorldspaceId::new("test");
    // No blob: the adapter's rule (not held -> asleep dynamic; held -> held).
    for (hold, expect) in [(false, BodyKind::Dynamic { asleep: true }), (true, BodyKind::Held)] {
        let mut app = app(&ws, hold);
        let cell = app.world_mut().spawn_empty().id();
        let b = activate(&mut app, &ws, &hook(), cell);
        let w = app.world().resource::<Physics>().world(&ws).unwrap();
        assert_eq!(w.kind(b), Some(expect), "no blob, hold {hold}");
        assert_eq!(w.velocity(b), Some((Vec3::ZERO, Vec3::ZERO)));
    }
    // An asleep blob: as no blob.
    let mut app = app(&ws, true);
    set_blob(&app, ItemMotion { asleep: true, linear: Vec3::new(0.0, -2.0, 0.0), angular: Vec3::ZERO });
    let cell = app.world_mut().spawn_empty().id();
    let b = activate(&mut app, &ws, &hook(), cell);
    let w = app.world().resource::<Physics>().world(&ws).unwrap();
    assert_eq!(w.kind(b), Some(BodyKind::Held), "asleep blob keeps the adapter's hold");
    assert_eq!(w.velocity(b), Some((Vec3::ZERO, Vec3::ZERO)));
}

#[test]
fn item_leaving_mid_flight_comes_back_with_its_velocity() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    let hook = hook();
    let cell = app.world_mut().spawn_empty().id();
    let b = activate(&mut app, &ws, &hook, cell);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().apply_impulse(b, Vec3::new(2.0, 1.0, 0.0), None);
    for _ in 0..3 {
        app.update();
    }
    let (linear, angular) = app.world().resource::<Physics>().world(&ws).unwrap().velocity(b).unwrap();
    assert!(linear.length() > 0.5, "moving at deactivation");
    let cx = ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity: cell, discard: false };
    hook.deactivate(app.world_mut(), &cx, &item());
    let written = {
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
        ItemMotion::decode(overlay.state(ID, STATE_OWNER).expect("blob written")).expect("v1 blob")
    };
    assert_eq!(written, ItemMotion { asleep: false, linear, angular }, "the writer's blob decodes to its values");
    let b = activate(&mut app, &ws, &hook, cell);
    let w = app.world().resource::<Physics>().world(&ws).unwrap();
    assert_eq!(w.kind(b), Some(BodyKind::Dynamic { asleep: false }));
    assert_eq!(w.velocity(b), Some((linear, angular)), "comes back with the velocity it left with");
}

/// Updates `n` frames (the coverage scan, which notes first moves, runs every 15 at 60 Hz).
fn run(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// `IN15c2`: with a game clock, a moved item's reset stamp is born when it was first seen
/// moved, not when it left (a later unload never restarts the window); a stamped item keeps its
/// class (a spill stays ephemeral) with the window restarted at its new move.
#[test]
fn a_moved_item_is_stamped_from_its_first_move() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    app.insert_resource(OverlayReset { now_ms: 1_000, ..OverlayReset::default() });
    let hook = hook();
    let cell = app.world_mut().spawn_empty().id();
    let cx = ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity: cell, discard: false };
    let b = activate(&mut app, &ws, &hook, cell);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().apply_impulse(b, Vec3::new(1.0, 0.5, 0.0), None);
    run(&mut app, 20);
    app.world_mut().resource_mut::<OverlayReset>().now_ms = 5_000;
    run(&mut app, 20);
    hook.deactivate(app.world_mut(), &cx, &item());
    let delta = app.world().resource::<WorldOverlay>().0.read().unwrap().delta(ID);
    assert_eq!(delta, Some(Delta { class: ResetClass::Broken, born_ms: 1_000 }), "moved = broken, born at its first move");

    // A spilled item (stamped ephemeral) moved again keeps its class; the window restarts.
    app.world().resource::<WorldOverlay>().0.write().unwrap().mark(ID, ResetClass::Ephemeral, 0);
    app.world_mut().resource_mut::<OverlayReset>().now_ms = 9_000;
    let b = activate(&mut app, &ws, &hook, cell);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().apply_impulse(b, Vec3::new(-1.0, 0.5, 0.0), None);
    run(&mut app, 20);
    hook.deactivate(app.world_mut(), &cx, &item());
    let delta = app.world().resource::<WorldOverlay>().0.read().unwrap().delta(ID);
    assert_eq!(delta, Some(Delta { class: ResetClass::Ephemeral, born_ms: 9_000 }));

    // An item that never moved is not stamped.
    app.world().resource::<WorldOverlay>().0.write().unwrap().reset(ID);
    activate(&mut app, &ws, &hook, cell);
    run(&mut app, 20);
    hook.deactivate(app.world_mut(), &cx, &item());
    assert_eq!(app.world().resource::<WorldOverlay>().0.read().unwrap().delta(ID), None);
}

/// `IN15c2` (world-reactions.md "Saved at rest"): a save carries no velocity. A resident item
/// moving at save time is saved on the ground below it, awake with zero velocity (it settles on
/// load); an awake blob of an item that left its cell mid-flight loses its velocities; an asleep
/// blob is untouched, and the live overlay is not written.
#[test]
fn a_save_puts_moving_items_at_rest() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    let hook = hook();
    let cell = app.world_mut().spawn_empty().id();
    let b = activate(&mut app, &ws, &hook, cell);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().apply_impulse(b, Vec3::new(2.0, 1.0, 0.0), None);
    run(&mut app, 3);
    let flying = app.world().resource::<Physics>().world(&ws).unwrap().pose(b).unwrap();
    assert!(base().delta(flying.pos).y > 0.5, "mid-air at the save");

    let (left, rested) = (PlacementId(77), PlacementId(78));
    let mut copy = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    let thrown = ItemMotion { asleep: false, linear: Vec3::new(4.0, 2.0, 0.0), angular: Vec3::Y };
    let asleep = ItemMotion { asleep: true, ..thrown };
    copy.set_state(left, STATE_OWNER, thrown.encode());
    copy.set_state(rested, STATE_OWNER, asleep.encode());
    crate::stream::persist_moved_items(app.world(), &mut copy);

    let (_, saved) = copy.placed(ID).expect("the moving item is saved");
    let landed = base().delta(saved.transform.pos);
    assert!((landed.y - 0.1).abs() < 0.03, "on the ground (cube half 0.1 m): {landed}");
    let above = base().delta(flying.pos);
    assert!((landed.x - above.x).abs() < 1e-4 && (landed.z - above.z).abs() < 1e-4, "straight down: {landed} under {above}");
    assert!(saved.transform.rotation.angle_between(flying.rotation) < 1e-5, "rotation kept");
    let blob = |id| ItemMotion::decode(copy.state(id, STATE_OWNER).unwrap()).unwrap();
    assert_eq!(blob(ID), ItemMotion::DROPPED, "settles on load");
    assert_eq!(blob(left), ItemMotion::DROPPED, "a mid-flight stream-out blob loses its velocities in the save");
    assert_eq!(blob(rested), asleep, "an asleep blob is untouched");
    let live = app.world().resource::<WorldOverlay>().0.read().unwrap();
    assert!(live.placed(ID).is_none() && live.state(ID, STATE_OWNER).is_none(), "the live overlay is not written");
}

/// The cell origin and a stand-in near group for a re-home answer.
fn answer(app: &mut App, to: IVec3, listed: bool) -> Rehomed {
    let parent = app.world_mut().spawn_empty().id();
    Rehomed { parent, origin: Partition::STREAMING.cell_origin(to), listed }
}

fn crossings(app: &App) -> Vec<ItemCrossing> {
    item_crossings(app.world(), |_| Some(Partition::STREAMING))
}

/// `IN15c3` (world-reactions.md "Holder link wins on stream-out"; streaming.md "Re-homing a
/// placement"): an item carried or thrown out of the cell that lists it is re-homed to the cell
/// it is in: overlay at its pose, pivot under the new cell's near group with its drawn position
/// kept, still simulated; the next crossing goes from the new cell. Into a `Near`-only cell it
/// freezes there; a refusal changes nothing.
#[test]
fn an_item_carried_out_of_its_cell_is_rehomed_where_it_is() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    let hook = hook();
    let from = Partition::STREAMING.cell_of(item().placement.transform.pos);
    let old_parent = app.world_mut().spawn_empty().id();
    let origin = Partition::STREAMING.cell_origin(from);
    let local = origin.delta_f32(item().placement.transform.pos);
    let pivot = app.world_mut().spawn((Transform::from_translation(local), ChildOf(old_parent), ItemPivot { worldspace: ws.clone(), id: ID, origin })).id();
    hook.activate(app.world_mut(), &ActivateCx { worldspace: &ws, cell: from, cell_entity: old_parent, discard: false }, &item());
    let b = loop {
        app.update();
        if let Some(b) = app.world().resource::<PhysicsStreaming>().body(&ws, ID) {
            break b;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    run(&mut app, 20);
    assert!(crossings(&app).is_empty(), "an item that never moved crosses nothing");

    // Carried 130 m along +x (past one 128 m cell): it stands in the next cell.
    let carried = base().offset(Vec3::new(130.0, 1.0, 0.0));
    let to = Partition::STREAMING.cell_of(carried);
    assert_ne!(to, from);
    {
        let mut physics = app.world_mut().resource_mut::<Physics>();
        let w = physics.world_mut(&ws).unwrap();
        assert!(w.set_pose(b, WorldTransform { pos: carried, ..WorldTransform::IDENTITY }));
        w.wake(b);
    }
    run(&mut app, 16);
    let found = crossings(&app);
    assert_eq!(found, vec![ItemCrossing { worldspace: ws.clone(), id: ID, from, to }]);

    // Refused: nothing changes, asked again later.
    let mut asked = 0;
    rehome_found_items(app.world_mut(), found.clone(), |_, _, _, _| {
        asked += 1;
        None
    });
    assert_eq!(asked, 1);
    assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().placed(ID).is_none());
    assert_eq!(app.world().get::<ChildOf>(pivot).unwrap().parent(), old_parent);
    assert_eq!(crossings(&app), found);

    // Accepted into an Active cell.
    let r = answer(&mut app, to, true);
    let drawn = origin.offset(app.world().get::<Transform>(pivot).unwrap().translation);
    rehome_found_items(app.world_mut(), found, |w, id, f, t| {
        assert_eq!((w, id, f, t), (&ws, ID, from, to));
        Some(r)
    });
    let pos = app.world().resource::<Physics>().world(&ws).unwrap().pose(b).unwrap().pos;
    let (where_, placed) = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(ID).map(|(w, p)| (w.clone(), p.transform.pos)).unwrap();
    assert_eq!(where_, ws);
    assert!(placed.delta(pos).length() < 1e-6, "the overlay holds it where it is");
    assert_eq!(Partition::STREAMING.cell_of(placed), to, "listed by the cell it is in");
    assert_eq!(app.world().get::<ChildOf>(pivot).unwrap().parent(), r.parent);
    assert_eq!(app.world().get::<ItemPivot>(pivot).unwrap().origin, r.origin);
    let redrawn = r.origin.offset(app.world().get::<Transform>(pivot).unwrap().translation);
    assert!(drawn.delta(redrawn).length() < 1e-3, "drawn where it was");
    assert_eq!(app.world().resource::<PhysicsStreaming>().body(&ws, ID), Some(b), "still simulated");
    assert!(crossings(&app).is_empty(), "now at home in {to}");

    // On into a cell only at Near: it freezes there, its pose in the overlay.
    let far = base().offset(Vec3::new(260.0, 1.0, 0.0));
    let near = Partition::STREAMING.cell_of(far);
    {
        let mut physics = app.world_mut().resource_mut::<Physics>();
        let w = physics.world_mut(&ws).unwrap();
        assert!(w.set_pose(b, WorldTransform { pos: far, ..WorldTransform::IDENTITY }));
        w.wake(b);
    }
    let found = crossings(&app);
    assert_eq!(found, vec![ItemCrossing { worldspace: ws.clone(), id: ID, from: to, to: near }]);
    let r = answer(&mut app, near, false);
    rehome_found_items(app.world_mut(), found, |_, _, _, _| Some(r));
    assert_eq!(app.world().resource::<PhysicsStreaming>().body(&ws, ID), None, "frozen outside Active");
    let placed = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(ID).map(|(_, p)| p.transform.pos).unwrap();
    assert_eq!(Partition::STREAMING.cell_of(placed), near);
}

/// `IN15c3` with `IN15c2`: a prop held in a camera holder's hand at save time is saved on the
/// ground under the hand (near its holder), at rest, never in the air.
#[test]
fn a_held_item_saves_on_the_ground_under_its_holder() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    let cell = app.world_mut().spawn_empty().id();
    let b = activate(&mut app, &ws, &hook(), cell);
    // A camera 1 m behind the item (+z), at its height, looking along -z at it.
    let (cell, t) = sf_world_bevy::to_grid(item().placement.transform.pos.offset(Vec3::new(0.0, 0.0, 1.0)));
    let cam = app.world_mut().spawn((Holder::new(HolderLimits::default()), cell, t)).id();
    run(&mut app, 3);
    app.world_mut().write_message(CarryInput::Grab(cam));
    run(&mut app, 30);
    assert_eq!(app.world().get::<Holder>(cam).unwrap().carrier.held(), Some(b), "grabbed");
    let hand = app.world().resource::<Physics>().world(&ws).unwrap().pose(b).unwrap();
    assert!(base().delta(hand.pos).y > 0.5, "held up in the air: {:?}", base().delta(hand.pos));

    let mut copy = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    crate::stream::persist_moved_items(app.world(), &mut copy);
    let (_, saved) = copy.placed(ID).expect("the held item is saved");
    let d = base().delta(saved.transform.pos);
    let under = base().delta(hand.pos);
    assert!(d.y < 0.2 && d.y > 0.0, "on the ground, not in the hand: {d:?}");
    assert!((d.x - under.x).abs() < 1e-4 && (d.z - under.z).abs() < 1e-4, "straight under the hand");
    assert_eq!(ItemMotion::decode(copy.state(ID, STATE_OWNER).unwrap()), Some(ItemMotion::DROPPED));
}

/// A stick of 0.7 m along Z, 2 cm thick, its origin in the middle.
fn stick() -> Arc<sf_physics::BodyShape> {
    let (h, l) = (0.01, 0.35);
    let p: Vec<Vec3> = (0..8)
        .map(|i| Vec3::new(if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { -l } else { l }))
        .collect();
    let t = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    Arc::new(fit_render(&p, &t, &FitSettings::default()).unwrap())
}

/// An arrow in a wall (combat-delivery.md "Stick"): placed 8 cm deep and without a `physics` blob it stays to the millimetre,
/// whatever the engine wakes; touched, it falls out, and it comes back where it fell, never where it stuck. The word
/// `physics.small` puts it on the debris layer, however long it is, and a reload keeps that.
#[test]
fn a_stick_in_a_wall_stays_until_it_is_touched() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    let shape = stick();
    app.insert_resource(PhysicsBodySource { loader: Arc::new(move |_: &str| Some(shape.clone())), items: Arc::new(Items { hold: false }), supports: None });
    // The wall's face is 8 cm behind the stick's end at z = 0.35.
    let wall = WorldTransform { pos: base().offset(Vec3::new(0.0, 1.0, 0.27 + 0.5)), ..WorldTransform::IDENTITY };
    let insert = |app: &mut App, at, half| {
        let at = WorldTransform { pos: at, ..WorldTransform::IDENTITY };
        app.world_mut().resource_mut::<Physics>().insert(&ws, &BodyDesc::fixed(at, ShapeRef::Box(half), Layer::STATIC));
    };
    insert(&mut app, wall.pos, Vec3::new(2.0, 2.0, 0.5));
    let cell = app.world_mut().spawn_empty().id();
    let hook = hook();
    let cx = ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity: cell, discard: false };
    let world = |app: &App| app.world().resource::<Physics>().world(&ws).unwrap().pose(app.world().resource::<PhysicsStreaming>().body(&ws, ID).unwrap()).unwrap();
    let layer = |app: &App, b| app.world().resource::<Physics>().world(&ws).unwrap().layer(b);

    let b = activate(&mut app, &ws, &hook, cell);
    assert_eq!(layer(&app, b), Some(Layer::PROP), "0.7 m long: by its size no debris");
    hook.deactivate(app.world_mut(), &cx, &item());
    app.world().resource::<WorldOverlay>().0.write().unwrap().set_state(ID, SMALL_STATE_OWNER, Vec::new());
    let b = activate(&mut app, &ws, &hook, cell);
    assert_eq!(layer(&app, b), Some(Layer::DEBRIS));

    let start = world(&app);
    run(&mut app, 120);
    assert_eq!(world(&app).pos, start.pos, "left alone");
    // A static that streams in against it wakes it in the engine.
    insert(&mut app, base().offset(Vec3::new(0.0, 1.0, -0.4)), Vec3::new(0.1, 0.1, 0.1));
    run(&mut app, 120);
    let moved = start.pos.delta(world(&app).pos).length();
    assert!(moved < 1e-3, "an engine wake moved it {moved} m");

    app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().wake(b);
    run(&mut app, 120);
    let fell = world(&app);
    assert!(start.pos.delta(fell.pos).y < -0.9, "touched, it falls: {:?}", start.pos.delta(fell.pos));
    hook.deactivate(app.world_mut(), &cx, &item());
    let b = activate(&mut app, &ws, &hook, cell);
    run(&mut app, 30);
    let back = fell.pos.delta(world(&app).pos).length();
    assert!(back < 1e-2, "it comes back where it fell, {back} m off");
    assert_eq!(layer(&app, b), Some(Layer::DEBRIS), "a reload keeps the word");
}

/// DQ-7: an item hidden before its cell activates gets no body; shown again it does.
#[test]
fn a_hidden_item_gets_no_body() {
    let ws = WorldspaceId::new("test");
    let mut app = app(&ws, false);
    let cell_entity = app.world_mut().spawn_empty().id();
    let hide = |app: &App, on| app.world().resource::<WorldOverlay>().0.write().unwrap().set_disabled(ID, on);
    hide(&app, true);
    hook().activate(app.world_mut(), &ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity, discard: false }, &item());
    assert!(app.world().get_resource::<PhysicsStreaming>().is_none_or(|s| s.pending_count() == 0), "nothing on its way in");
    hide(&app, false);
    let _body = activate(&mut app, &ws, &hook(), cell_entity);
}
