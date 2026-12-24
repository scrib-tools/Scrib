//! What sticks in a placement that moves goes along, in the place where it struck; with the streamed place of the tests above. The
//! thing struck is a loose one, itself put in the world in play. How a door swings with it: `sf_physics_bevy` `rides_tests.rs`.

use bevy_math::Quat;
use sf_physics_bevy::sf_physics::{BodyId, BodyKind, PhysicsWorld};
use sf_physics_bevy::{ItemPivot, PhysicsStreaming, RIDES_STATE_OWNER, Ride};

use super::*;

/// How far a piece may be from its place, m and rad.
const SLIP: f32 = 2e-3;

impl Field {
    fn movers(on: bool) -> Self {
        let mut field = Self::new(true);
        field.app.world_mut().resource_mut::<StickSettings>().movers = on;
        field
    }

    fn body(&self, id: PlacementId) -> BodyId {
        self.app.world().resource::<PhysicsStreaming>().body(&ws(), id).expect("its body is in")
    }

    fn w(&mut self) -> &mut PhysicsWorld {
        self.app.world_mut().resource_mut::<Physics>().into_inner().world_mut(&ws()).unwrap()
    }

    /// A loose thing at [`here`] and its body.
    fn thing(&mut self) -> (PlacementId, BodyId) {
        self.ends(Vec3::Z, |_, _| {});
        self.settle();
        let id = *self.lying().last().unwrap();
        self.until("the thing has a body", |f| f.app.world().resource::<PhysicsStreaming>().body(&ws(), id).is_some());
        (id, self.body(id))
    }

    /// Moves `body` by `off` and turns it by `yaw`.
    fn shove(&mut self, body: BodyId, off: Vec3, yaw: f32) {
        let w = self.w();
        let pose = w.pose(body).unwrap();
        w.set_pose(body, WorldTransform { pos: pose.pos.offset(off), rotation: Quat::from_rotation_y(yaw) * pose.rotation, ..pose });
    }

    fn ride(&self, id: PlacementId) -> Option<Ride> {
        self.state(id, RIDES_STATE_OWNER).and_then(|b| Ride::decode(&b))
    }

    /// How far `rider` is from where a shot along `dir` put it, seen from `host`, which was at `hit` then.
    fn slip(&mut self, rider: BodyId, host: BodyId, hit: &WorldTransform, dir: Vec3) -> f32 {
        let (is, now) = (self.w().pose(rider).unwrap(), self.w().pose(host).unwrap());
        let turned = now.rotation * hit.rotation.inverse();
        // Its tip: see `a_shot_sticks_at_its_angle`.
        let tip = here().offset(Vec3::Z * RADIUS + dir * DEPTH);
        let want = now.pos.offset(turned * hit.pos.delta_f32(tip));
        let tip = is.pos.offset(is.rotation * Vec3::NEG_Z * FRONT);
        want.delta_f32(tip).length() + (is.rotation * Vec3::NEG_Z).angle_between(turned * dir)
    }
}

/// It goes along, body and drawn, is taken off it as anything else, and the next one falls when the thing is gone.
#[test]
fn it_goes_with_the_thing_it_struck_and_falls_when_that_is_gone() {
    let dir = Vec3::new(0.3, -0.4, 0.8).normalize();
    let mut field = Field::movers(true);
    let (thing, host) = field.thing();
    let hit = field.w().pose(host).unwrap();
    for _ in 0..2 {
        field.ends(dir, |_, e| (e.on_mover, e.body) = (true, Some(host.to_bits())));
    }
    field.settle();
    let [_, first, second] = field.lying()[..] else { panic!("the thing and two in it") };
    field.until("both have bodies", |f| [first, second].iter().all(|id| f.app.world().resource::<PhysicsStreaming>().body(&ws(), *id).is_some()));
    let riders = [field.body(first), field.body(second)];
    assert_eq!(field.ride(first).map(|r| (r.host, r.spawned)), Some((thing, true)));
    field.shove(host, Vec3::new(0.5, 0.2, -0.3), 1.0);
    for _ in 0..20 {
        field.app.update();
        for rider in riders {
            assert_eq!(field.w().kind(rider), Some(BodyKind::Held));
            let slip = field.slip(rider, host, &hit, dir);
            assert!(slip < SLIP, "{slip}");
        }
    }
    let world = field.app.world_mut();
    assert_eq!(world.query::<&ItemPivot>().iter(world).filter(|p| p.id == first).count(), 1, "drawn where its body is");

    let request = TakeRequest { player: PlayerId::HOST, target: first, record: RecordId::new(DART), kind: TakeKind::Item };
    field.app.world_mut().write_message(request);
    (0..3).for_each(|_| field.app.update());
    assert_eq!((field.lying(), field.ride(first)), (vec![thing, second], None));

    remove_broken(field.app.world_mut(), thing);
    field.until("it falls", |f| f.ride(second).is_none());
    assert!(field.state(second, STATE_OWNER).and_then(|b| ItemMotion::decode(&b)).is_some_and(|m| !m.asleep));
    assert!(matches!(field.w().kind(riders[1]), Some(BodyKind::Dynamic { .. })));
}

/// Its model is still read while the thing moves on: it comes to where it struck on the thing, not to where that was.
#[test]
fn one_that_comes_late_comes_to_its_place() {
    let mut field = Field::movers(true);
    // The thing's model is known by now, so another one's is waited for.
    let (_, host) = field.thing();
    field.app.world_mut().resource_mut::<Fronts>().0.clear();
    field.open.store(false, Ordering::Relaxed);
    let hit = field.w().pose(host).unwrap();
    field.ends(Vec3::Z, |_, e| (e.on_mover, e.body) = (true, Some(host.to_bits())));
    (0..5).for_each(|_| field.app.update());
    assert_eq!(field.waiting(), 1);
    field.shove(host, Vec3::new(-0.4, 0.3, 0.2), -0.7);
    field.open.store(true, Ordering::Relaxed);
    field.settle();
    let id = *field.lying().last().unwrap();
    field.until("it has a body", |f| f.app.world().resource::<PhysicsStreaming>().body(&ws(), id).is_some());
    let rider = field.body(id);
    let slip = field.slip(rider, host, &hit, Vec3::Z);
    assert!(slip < SLIP, "{slip}");
}

/// Switched off, or in something that moves and is no placement: it falls, as before. A wall that is none keeps it, riding nothing.
#[test]
fn without_the_switch_or_a_placement_it_falls_off_what_moves() {
    for (on, placement, mover) in [(false, true, true), (true, false, true), (true, false, false)] {
        let mut field = Field::movers(on);
        let (_, host) = field.thing();
        let body = Some(if placement { host.to_bits() } else { u64::MAX });
        field.ends(Vec3::Z, |_, e| (e.on_mover, e.body) = (mover, body));
        field.settle();
        let id = *field.lying().last().unwrap();
        assert_eq!((field.ride(id), field.state(id, STATE_OWNER).is_some()), (None, mover), "{on} {placement} {mover}");
    }
}

/// They count for the cap like every other.
#[test]
fn the_first_goes_off_the_thing_too() {
    let mut field = Field::movers(true);
    let (_, host) = field.thing();
    for _ in 0..3 {
        field.ends(Vec3::Z, |_, e| (e.on_mover, e.body) = (true, Some(host.to_bits())));
        field.settle();
    }
    let all = field.lying();
    // The thing itself lies as a shot too and would be the first.
    let thing = all[0];
    field.app.world().resource::<WorldOverlay>().0.write().unwrap().clear_state(thing, MARK);
    field.app.world_mut().resource_mut::<StickSettings>().max = 2;
    field.ends(Vec3::Z, |_, e| (e.on_mover, e.body) = (true, Some(host.to_bits())));
    field.settle();
    let left = field.lying();
    assert_eq!((left.len(), left[0]), (2, all[3]));
    assert_eq!((field.drawn(thing), field.all_drawn(), field.ride(all[1])), (1, 3, None));
}
