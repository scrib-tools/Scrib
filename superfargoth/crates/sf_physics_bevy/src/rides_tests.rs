//! [`crate::rides`] through activation, deactivation, a save and a load: a "zorp" (an item that sticks in things) on a
//! "flapwing" (a leaf that swings) and a "glimbox" (a loose box).

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, IVec3, Quat, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_controller::{CollisionBuilder, StaticShape, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::cook::{FitSettings, fit_render};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, Place, ShapeRef};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, PlacementOverlay, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, ActiveWorldspace, PlacementSpawner, SpawnCx, WorldOverlay};

use crate::stream::persist_moved_items;
use crate::{
    ItemBody, ItemContent, ItemPivot, KinematicPlacements, Physics, PhysicsBodySource, PhysicsHook, PhysicsPlugin, PhysicsShapeSource, PhysicsStreaming,
    RIDES_STATE_OWNER, Ride,
};

/// How far a rider may part from its place, m.
const SLIP: f32 = 1e-3;
const FLAPWING: PlacementId = PlacementId(5);
const GLIMBOX: PlacementId = PlacementId(6);

struct Nothing;
impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
}

struct Items;
impl ItemContent for Items {
    fn is_item(&self, p: &Placement) -> bool {
        p.class == PlacementClass::Dynamic
    }
    fn item_body(&self, _: &WorldspaceId, p: &Placement, _: f32) -> ItemBody {
        ItemBody { mass: Some(if p.id == GLIMBOX { 10.0 } else { 0.1 }), hold: false }
    }
}

/// Every corner of a box of half size `h`, and its triangles.
fn corners(h: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let p = (0..8).map(|i| h * Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 }));
    (p.collect(), vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]])
}

fn base() -> WorldPos {
    WorldPos::new(IVec3::new(1, 0, 1), Vec3::new(5.0, 0.0, 5.0))
}

fn at(off: Vec3) -> WorldTransform {
    WorldTransform::from_pos(base().offset(off))
}

struct Stage {
    app: App,
    ws: WorldspaceId,
    cell: Entity,
}

impl Stage {
    fn new() -> Self {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::new);
        let ws = WorldspaceId::new("test");
        let mut app = App::new();
        app.add_plugins((TimePlugin, PhysicsPlugin::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(ActiveWorldspace(Some(ws.clone())))
            .init_resource::<WorldOverlay>();
        // A panel from the hinge 2 m along +x, 2 m tall.
        let mut b = CollisionBuilder::new(1e-3);
        b.add(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]], &[0, 1, 2, 0, 2, 3], Affine3A::IDENTITY, SurfaceId::DEFAULT);
        let panel = Arc::new(StaticShape::new(&b.finish()).unwrap());
        app.insert_resource(PhysicsShapeSource(Arc::new(move |_: &str| Some(panel.clone()))));
        let shape = |h| {
            let (p, t) = corners(h);
            Arc::new(fit_render(&p, &t, &FitSettings::default()).unwrap())
        };
        let (zorp, glimbox) = (shape(Vec3::new(0.02, 0.02, 0.35)), shape(Vec3::splat(0.3)));
        let loader = Arc::new(move |m: &str| Some(if m.starts_with("zorp") { zorp.clone() } else { glimbox.clone() }));
        app.insert_resource(PhysicsBodySource { loader, items: Arc::new(Items), supports: None });
        let ground = BodyDesc::fixed(at(Vec3::Y * -0.5), ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC);
        app.world_mut().resource_mut::<Physics>().insert(&ws, &ground);
        let cell = app.world_mut().spawn_empty().id();
        Self { app, ws, cell }
    }

    fn placement(id: PlacementId, model: &str, class: PlacementClass, transform: WorldTransform) -> IndexedPlacement {
        let model = Some(sf_vfs::VfsPath::new(model).unwrap());
        IndexedPlacement { placement: Placement { id, base: RecordRef::new("MISC", "thing"), model, transform, class, flags: PlacementFlags::empty() }, radius: 0.5 }
    }

    /// The leaf, hinged at the base; `swings`: its body can move.
    fn flapwing(&mut self, swings: bool) -> IndexedPlacement {
        if swings {
            let ws = self.ws.clone();
            self.app.world_mut().resource_mut::<KinematicPlacements>().insert(&ws, FLAPWING);
        }
        Self::placement(FLAPWING, "flapwing.nif", PlacementClass::Static, at(Vec3::ZERO))
    }

    fn glimbox() -> IndexedPlacement {
        Self::placement(GLIMBOX, "glimbox.nif", PlacementClass::Dynamic, at(Vec3::new(-3.0, 0.3, 0.0)))
    }

    fn hooked(&mut self, f: impl FnOnce(&PhysicsHook, &mut World, &ActivateCx<'_>), discard: bool) {
        let hook = PhysicsHook { inner: Arc::new(Nothing), statics: true };
        f(&hook, self.app.world_mut(), &ActivateCx { worldspace: &self.ws, cell: IVec3::ZERO, cell_entity: self.cell, discard });
    }

    fn start(&mut self, p: &IndexedPlacement) {
        self.hooked(|hook, world, cx| hook.activate(world, cx, p), false);
    }

    /// Streams `p` in until its body is there.
    fn come(&mut self, p: &IndexedPlacement) -> BodyId {
        self.start(p);
        for _ in 0..500 {
            self.app.update();
            if let Some(b) = self.app.world().resource::<PhysicsStreaming>().body(&self.ws, p.placement.id) {
                return b;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("{:?} did not come", p.placement.id);
    }

    fn go(&mut self, p: &IndexedPlacement) {
        self.hooked(|hook, world, cx| hook.deactivate(world, cx, p), false);
    }

    /// Takes `p` out for good, as a break or the player does.
    fn take(&mut self, p: &IndexedPlacement) {
        self.go(p);
        self.overlay(|o| o.remove(p.placement.id));
    }

    fn overlay<R>(&self, f: impl FnOnce(&mut PlacementOverlay) -> R) -> R {
        f(&mut self.app.world().resource::<WorldOverlay>().0.write().unwrap())
    }

    fn w(&mut self) -> &mut sf_physics::PhysicsWorld {
        self.app.world_mut().resource_mut::<Physics>().into_inner().world_mut(&self.ws).unwrap()
    }

    fn run(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    /// A zorp put in the world at `off` from the base, in the body `host`: its placement.
    fn stick(&mut self, host: BodyId, off: Vec3) -> IndexedPlacement {
        let mut p = Self::placement(PlacementId(0), "zorp.nif", PlacementClass::Dynamic, at(off));
        let world = self.app.world();
        let (s, physics) = (world.resource::<PhysicsStreaming>(), world.resource::<Physics>());
        p.placement.id = self.overlay(|o| {
            let ride = s.ride_on(physics, o, &self.ws, host, &p.placement.transform).expect("a placement's body");
            let id = o.spawn(self.ws.clone(), p.placement.clone());
            o.set_state(id, RIDES_STATE_OWNER, ride.encode());
            id
        });
        p
    }

    fn rides(&self, id: PlacementId) -> Option<Ride> {
        self.overlay(|o| o.state(id, RIDES_STATE_OWNER).and_then(Ride::decode))
    }

    fn slip(&mut self, rider: BodyId, host: BodyId, place: Place) -> f32 {
        let (is, host) = (self.w().pose(rider).unwrap(), self.w().pose(host).unwrap());
        let want = place.on(&host);
        want.pos.delta_f32(is.pos).length() + want.rotation.angle_between(is.rotation)
    }

    fn swing(&mut self, leaf: BodyId, from: f32, to: f32) {
        for i in 1..=30_u8 {
            let rotation = Quat::from_rotation_y(from + (to - from) * f32::from(i) / 30.0);
            self.w().set_kinematic_target(leaf, WorldTransform { rotation, ..at(Vec3::ZERO) });
            self.run(1);
        }
        self.run(2);
    }

    /// Its height over the ground after it had time to fall; at rest.
    fn lies(&mut self, id: BodyId) -> f32 {
        self.run(240);
        assert_eq!(self.w().is_sleeping(id), Some(true), "it came to rest");
        base().delta_f32(self.w().pose(id).unwrap().pos).y
    }
}

fn on_ground(y: f32) -> bool {
    (0.0..0.1).contains(&y)
}

#[test]
fn the_word_reads_back_and_rejects_others() {
    let place = Place { pos: Vec3::new(1.0, -2.0, 0.5), rotation: Quat::from_rotation_x(0.7) };
    let ride = Ride { host: PlacementId(0xABCD_EF01_2345), spawned: true, place };
    let blob = ride.encode();
    let back = Ride::decode(&blob).unwrap();
    assert_eq!((back.host, back.spawned, back.place.pos), (ride.host, true, place.pos));
    assert!(back.place.rotation.angle_between(place.rotation) < 1e-3);
    assert_eq!(Ride::decode(&blob[1..]), None);
    let mut other = blob.clone();
    other[0] = 9;
    assert_eq!(Ride::decode(&other), None);
    let nowhere = Ride { place: Place { pos: Vec3::NAN, ..place }, ..ride };
    assert_eq!(Ride::decode(&nowhere.encode()), None);
}

/// A leaf swings through 90 degrees, body and drawn.
#[test]
fn it_swings_with_a_door() {
    let mut s = Stage::new();
    let leaf = s.flapwing(true);
    let door = s.come(&leaf);
    let zorp = s.stick(door, Vec3::new(1.7, 1.2, -0.3));
    let place = s.rides(zorp.placement.id).unwrap().place;
    let pivot = ItemPivot { worldspace: s.ws.clone(), id: zorp.placement.id, origin: base() };
    let drawn = s.app.world_mut().spawn((pivot, Transform::IDENTITY)).id();
    let id = s.come(&zorp);
    assert_eq!((s.w().kind(id), s.w().layer(id)), (Some(BodyKind::Held), Some(Layer::DEBRIS)));
    for i in 1..=45_u8 {
        let rotation = Quat::from_rotation_y(FRAC_PI_2 * f32::from(i) / 45.0);
        s.w().set_kinematic_target(door, WorldTransform { rotation, ..at(Vec3::ZERO) });
        s.run(1);
        assert!(s.slip(id, door, place) < SLIP, "step {i}");
        let t = *s.app.world().get::<Transform>(drawn).unwrap();
        let alpha = s.app.world().resource::<bevy_time::Time<bevy_time::Fixed>>().overstep_fraction();
        let want = place.on(&s.w().pose_at(door, alpha).unwrap());
        assert!(base().delta_f32(want.pos).distance(t.translation) < SLIP, "drawn at step {i}");
    }
    let turned = base().delta_f32(s.w().pose(id).unwrap().pos);
    assert!(turned.distance(Vec3::new(-0.3, 1.2, -1.7)) < 0.01, "{turned}");
}

#[test]
fn it_goes_with_a_box_that_is_pushed_and_falls_when_that_is_taken() {
    let mut s = Stage::new();
    let glimbox = Stage::glimbox();
    let box_ = s.come(&glimbox);
    s.run(30);
    let zorp = s.stick(box_, Vec3::new(-3.0, 0.4, -0.5));
    let place = s.rides(zorp.placement.id).unwrap().place;
    let id = s.come(&zorp);
    s.w().apply_impulse(box_, Vec3::new(30.0, 25.0, 0.0), None);
    for _ in 0..90 {
        s.run(1);
        assert!(s.slip(id, box_, place) < SLIP);
    }
    assert!(base().delta_f32(s.w().pose(box_).unwrap().pos).x > -2.7, "it was pushed");
    s.take(&glimbox);
    assert!(on_ground(s.lies(id)));
    assert_eq!(s.rides(zorp.placement.id), None, "an ordinary item from here on");
    // And it comes back where it lies.
    let lies = s.w().pose(id).unwrap();
    s.go(&zorp);
    let id = s.come(&zorp);
    s.run(30);
    assert!(lies.pos.delta_f32(s.w().pose(id).unwrap().pos).length() < 0.01);
}

/// A thing that never moves is a host too, and one that is hidden is as good as gone.
#[test]
fn it_falls_when_what_never_moved_is_gone() {
    for hidden in [false, true] {
        let mut s = Stage::new();
        let leaf = s.flapwing(false);
        let wall = s.come(&leaf);
        assert_eq!(s.w().kind(wall), Some(BodyKind::Fixed));
        let zorp = s.stick(wall, Vec3::new(1.0, 1.2, -0.3));
        let id = s.come(&zorp);
        s.run(60);
        assert!(s.w().pose(id).unwrap().pos.delta_f32(zorp.placement.transform.pos).length() < SLIP, "it hangs there");
        if hidden {
            s.go(&leaf);
            s.overlay(|o| o.set_disabled(FLAPWING, true));
        } else {
            s.take(&leaf);
        }
        assert!(on_ground(s.lies(id)), "hidden: {hidden}");
    }
}

/// One that broke while nothing of it was loaded: the item falls when it loads.
#[test]
fn it_falls_when_the_host_went_unseen() {
    let mut s = Stage::new();
    let leaf = s.flapwing(true);
    let door = s.come(&leaf);
    let zorp = s.stick(door, Vec3::new(1.0, 1.2, -0.3));
    s.take(&leaf);
    let id = s.come(&zorp);
    assert!(on_ground(s.lies(id)));
    assert_eq!(s.rides(zorp.placement.id), None);
    // A spawned host leaves no removal behind: the overlay just knows it no more.
    let mut s = Stage::new();
    let mut glimbox = Stage::glimbox();
    glimbox.placement.id = s.overlay(|o| o.spawn(WorldspaceId::new("test"), glimbox.placement.clone()));
    let box_ = s.come(&glimbox);
    let zorp = s.stick(box_, Vec3::new(-3.0, 0.4, -0.5));
    let id = s.come(&zorp);
    s.take(&glimbox);
    assert!(on_ground(s.lies(id)));
}

/// Saved with the leaf open, and loaded: it is on the leaf wherever that is then.
#[test]
fn a_save_keeps_it_on_an_open_door() {
    let mut s = Stage::new();
    let leaf = s.flapwing(true);
    let door = s.come(&leaf);
    let zorp = s.stick(door, Vec3::new(1.7, 1.2, -0.3));
    let place = s.rides(zorp.placement.id).unwrap().place;
    let id = s.come(&zorp);
    s.swing(door, 0.0, FRAC_PI_2);
    let open = s.w().pose(id).unwrap();
    let mut saved = s.overlay(|o| o.clone());
    persist_moved_items(s.app.world(), &mut saved);
    let saved = PlacementOverlay::from_bytes(&saved.to_bytes()).unwrap();
    let (_, stored) = saved.placed(zorp.placement.id).unwrap();
    assert!(stored.transform.pos.delta_f32(open.pos).length() < SLIP, "saved where it was seen, not put on the ground");

    // Play goes on, then the save is loaded.
    s.swing(door, FRAC_PI_2, 0.3);
    s.hooked(|hook, world, cx| [&zorp, &leaf].into_iter().for_each(|p| hook.deactivate(world, cx, p)), true);
    s.overlay(|o| *o = saved);
    // The item is there first: it waits where it was seen.
    let id = s.come(&zorp);
    s.run(60);
    assert!(s.w().pose(id).unwrap().pos.delta_f32(open.pos).length() < SLIP);
    // The door comes in closed, and its owner opens it.
    let door = s.come(&leaf);
    assert!(s.slip(id, door, place) < SLIP);
    s.w().set_pose(door, WorldTransform { rotation: Quat::from_rotation_y(FRAC_PI_2), ..at(Vec3::ZERO) });
    s.run(1);
    assert!(s.w().pose(id).unwrap().pos.delta_f32(open.pos).length() < SLIP);
    s.swing(door, FRAC_PI_2, 0.0);
    assert!(s.slip(id, door, place) < SLIP);
}

/// The host streams out and in again: the item stays, held, and is on it again; so when both go.
#[test]
fn it_waits_for_a_host_that_is_not_loaded() {
    let mut s = Stage::new();
    let leaf = s.flapwing(true);
    let door = s.come(&leaf);
    let zorp = s.stick(door, Vec3::new(1.7, 1.2, -0.3));
    let place = s.rides(zorp.placement.id).unwrap().place;
    let id = s.come(&zorp);
    s.go(&leaf);
    let before = s.w().pose(id).unwrap();
    s.run(120);
    assert_eq!(s.w().pose(id).unwrap(), before, "neither falls nor is lost");
    let door = s.come(&leaf);
    s.swing(door, 0.0, 1.0);
    assert!(s.slip(id, door, place) < SLIP);
    // Both, the item first in again and before it is known whether the leaf comes.
    s.go(&leaf);
    s.go(&zorp);
    s.start(&leaf);
    let id = s.come(&zorp);
    s.run(30);
    let door = s.app.world().resource::<PhysicsStreaming>().body(&s.ws, FLAPWING).unwrap();
    assert!(s.slip(id, door, place) < SLIP);
    // Taken for good while it is still awaited: no body leaves, the item falls all the same.
    s.go(&leaf);
    s.run(30);
    s.overlay(|o| o.remove(FLAPWING));
    assert!(on_ground(s.lies(id)));
}

/// Taken, or pulled out by hand, it leaves the host as it was; let go in the air it falls and rides nothing after a load.
#[test]
fn it_can_be_taken_and_pulled_out() {
    let mut s = Stage::new();
    let leaf = s.flapwing(true);
    let door = s.come(&leaf);
    let (a, b) = (s.stick(door, Vec3::new(1.7, 1.2, -0.3)), s.stick(door, Vec3::new(1.0, 1.2, -0.3)));
    let (id_a, id_b) = (s.come(&a), s.come(&b));
    assert_eq!(s.w().riders(door), &[id_a, id_b]);
    s.take(&a);
    assert_eq!(s.w().riders(door), &[id_b]);
    s.swing(door, 0.0, 0.5);
    let w = s.w();
    assert!(w.release(id_b));
    w.wake(id_b);
    assert!(w.riders(door).is_empty());
    assert!(on_ground(s.lies(id_b)));
    s.go(&b);
    assert_eq!(s.rides(b.placement.id), None);
    let id_b = s.come(&b);
    s.swing(door, 0.5, 0.0);
    assert!(s.w().host(id_b).is_none() && on_ground(s.lies(id_b)));
}

/// Two hosts, one moves: only its riders are written, and none while both rest.
#[test]
fn it_costs_by_the_host_that_moves() {
    let mut s = Stage::new();
    let (leaf, glimbox) = (s.flapwing(true), Stage::glimbox());
    let (door, box_) = (s.come(&leaf), s.come(&glimbox));
    s.run(120);
    for i in 0..3_u8 {
        let p = s.stick(door, Vec3::new(1.0, 0.5 + 0.2 * f32::from(i), -0.3));
        s.come(&p);
    }
    for i in 0..5_u8 {
        let p = s.stick(box_, Vec3::new(-3.0, 0.1 + 0.1 * f32::from(i), -0.5));
        s.come(&p);
    }
    s.run(10);
    let from = s.w().rides_moved();
    s.run(120);
    assert_eq!(s.w().rides_moved(), from, "nothing moves");
    let box_at = s.w().pose(box_).unwrap();
    s.swing(door, 0.0, 0.6);
    assert_eq!(s.w().rides_moved(), from + 30 * 3);
    assert_eq!(s.w().pose(box_).unwrap(), box_at);
}

/// What rides cannot be ridden, and a body that is no placement's carries nothing.
#[test]
fn only_a_placement_that_rides_nothing_carries() {
    let mut s = Stage::new();
    let leaf = s.flapwing(true);
    let door = s.come(&leaf);
    let zorp = s.stick(door, Vec3::new(1.7, 1.2, -0.3));
    let id = s.come(&zorp);
    let loose = s.w().insert(&BodyDesc::fixed(at(Vec3::Y * 5.0), ShapeRef::Sphere(0.1), Layer::STATIC));
    let world = s.app.world();
    let asks = |b| s.overlay(|o| world.resource::<PhysicsStreaming>().ride_on(world.resource::<Physics>(), o, &s.ws, b, &at(Vec3::Y)));
    assert_eq!((asks(id), asks(loose)), (None, None));
    assert_eq!(asks(door).map(|r| (r.host, r.spawned)), Some((FLAPWING, false)));
}
