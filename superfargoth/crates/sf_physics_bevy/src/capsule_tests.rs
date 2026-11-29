//! Host-fed character capsules (physics-fix-plan.md slice 11): a character the host moves
//! itself (the player's action body) gets the movers' capsule through [`CharacterCapsule`].
//! Thrown bodies hit it, it pushes light clutter by the capped push, and what it carries never
//! collides with it.

use std::time::Duration;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyDesc, BodyId, BodyKind, CharacterShape, HolderLimits, Layer, ShapeRef};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::character::Capsules;
use crate::{CarryInput, CharacterCapsule, CharacterPhysics, CharacterStats, Holder, ImpactOnCharacter, Physics, PhysicsPlugin, PhysicsSystems, TickView};

const SHAPE: CharacterShape = CharacterShape { radius: 0.3, height: 1.8 };
const EYE: f32 = 1.6;

fn base() -> WorldPos {
    WorldPos::new(bevy_math::IVec3::new(2, 0, -1), Vec3::new(30.0, 4.0, 60.0))
}

fn at(d: Vec3) -> WorldTransform {
    WorldTransform { pos: base().offset(d), ..WorldTransform::IDENTITY }
}

/// A host-moved character: walks at `velocity` (world, m/s) every fixed tick; a holder's eye
/// looks at `look_at`, else straight down.
#[derive(Component, Clone, Copy)]
struct Walk {
    feet: WorldPos,
    velocity: Vec3,
    look_at: Option<WorldPos>,
}

/// What the host does after its move: the feet, this tick's motion and the intent.
#[allow(clippy::needless_pass_by_value)]
fn walk(time: Res<Time<Fixed>>, mut walkers: Query<(&mut Walk, &mut CharacterCapsule, Option<&mut TickView>)>) {
    let dt = time.delta_secs();
    for (mut w, mut c, view) in &mut walkers {
        let lead = w.velocity * dt;
        w.feet = w.feet.offset(lead);
        *c = CharacterCapsule { feet: w.feet, lead, shape: SHAPE, intent: w.velocity };
        if let Some(mut v) = view {
            // Looking straight down, the hand is inside the holder's own capsule.
            let eye = w.feet.offset(Vec3::Y * EYE);
            let dir = w.look_at.map_or(Vec3::NEG_Y, |p| eye.delta_f32(p).normalize());
            v.0 = Some(WorldTransform { pos: eye, rotation: Quat::from_rotation_arc(Vec3::NEG_Z, dir), scale: Vec3::ONE });
        }
    }
}

#[derive(Resource, Default)]
struct Impacts(Vec<ImpactOnCharacter>);

fn collect(mut read: MessageReader<ImpactOnCharacter>, mut out: ResMut<Impacts>) {
    out.0.extend(read.read().cloned());
}

/// A floor (top at `base()`) and a character standing at `feet` (offset from `base()`).
fn app(ws: &WorldspaceId, feet: Vec3, velocity: Vec3) -> (App, Entity) {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::new);
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<Impacts>()
        .add_systems(FixedUpdate, walk.after(PhysicsSystems::Step).before(PhysicsSystems::Capsules))
        .add_systems(Update, collect.after(PhysicsSystems::WriteBack));
    let floor = BodyDesc::fixed(at(Vec3::new(0.0, -0.5, 0.0)), ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(ws, &floor);
    let feet = base().offset(feet);
    let capsule = CharacterCapsule { feet, lead: Vec3::ZERO, shape: SHAPE, intent: Vec3::ZERO };
    let e = app.world_mut().spawn((Walk { feet, velocity, look_at: None }, capsule)).id();
    (app, e)
}

fn pose(app: &App, ws: &WorldspaceId, id: BodyId) -> WorldTransform {
    app.world().resource::<Physics>().world(ws).unwrap().pose(id).unwrap()
}

fn sane(p: WorldTransform) {
    let d = base().delta_f32(p.pos);
    assert!(d.is_finite() && p.rotation.is_finite(), "NaN pose");
    assert!(d.y > -0.02, "through the floor: {d:?}");
}

/// A ball thrown at a standing player hits the capsule and bounces off: it never reaches the
/// capsule's axis, and the player gets an `ImpactOnCharacter`.
#[test]
fn thrown_ball_hits_the_fed_capsule() {
    let ws = WorldspaceId::new("capsule");
    let (mut app, player) = app(&ws, Vec3::ZERO, Vec3::ZERO);
    app.update();
    let ball = BodyDesc { mass: Some(0.5), ccd: true, ..BodyDesc::new(BodyKind::Dynamic { asleep: false }, at(Vec3::new(-2.0, 1.2, 0.0)), ShapeRef::Sphere(0.1), Layer::PROP) };
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &ball);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().set_velocity(id, Vec3::X * 8.0, Vec3::ZERO);
    let mut furthest = f32::MIN;
    for _ in 0..90 {
        app.update();
        let p = pose(&app, &ws, id);
        sane(p);
        furthest = furthest.max(base().delta_f32(p.pos).x);
    }
    assert!(app.world().resource::<Capsules>().0.contains_key(&player), "the fed character has a capsule");
    // The inset capsule's surface is 0.27 m from its axis, the ball 0.1 m in radius.
    assert!(furthest < -0.3, "the ball passed into the capsule: reached x {furthest} m");
    let impacts = &app.world().resource::<Impacts>().0;
    assert!(impacts.iter().any(|i| i.entity == player && i.shape.is_none()), "no impact on the player: {impacts:?}");
}

/// Walking into a light item pushes it ahead (the movers' capped push), never more than
/// `push_force · dt` per tick.
#[test]
fn walking_fed_capsule_pushes_a_light_item_within_the_cap() {
    let ws = WorldspaceId::new("capsule");
    let (mut app, _) = app(&ws, Vec3::new(-1.0, 0.0, 0.0), Vec3::X * 1.4);
    let item = BodyDesc::item(at(Vec3::new(0.0, 0.1, 0.0)), ShapeRef::Box(Vec3::splat(0.1)), Layer::DEBRIS, Some(0.5));
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &item);
    let start = pose(&app, &ws, id).pos;
    let cap = app.world().resource::<CharacterPhysics>().push.push_force / 60.0;
    let mut largest = 0.0_f32;
    for _ in 0..120 {
        app.update();
        sane(pose(&app, &ws, id));
        largest = largest.max(app.world().resource::<CharacterStats>().max_push);
    }
    let moved = start.delta_f32(pose(&app, &ws, id).pos);
    assert!(moved.x > 0.5, "the item was not pushed ahead: {moved:?}");
    assert!(largest > 0.0 && largest <= cap + 1e-4, "push {largest} N s over the cap {cap}");
}

/// The holder's capsule is its own body: the carried item reaches a hand inside the capsule
/// (looking straight down) without being shoved, and once dropped stays excluded until the
/// holder walks clear of it, then collides again. Nothing launched, nothing through the floor.
#[test]
fn held_item_never_collides_with_its_holder() {
    let ws = WorldspaceId::new("capsule");
    let (mut app, holder) = app(&ws, Vec3::ZERO, Vec3::ZERO);
    // An item at the feet, 0.4 m ahead: the pick looks at it (through the holder's own capsule).
    let spot = Vec3::new(0.0, 0.1, -0.4);
    app.world_mut().entity_mut(holder).insert((Holder::new(HolderLimits::default()), TickView::default()));
    app.world_mut().get_mut::<Walk>(holder).unwrap().look_at = Some(base().offset(spot));
    let item = BodyDesc::item(at(spot), ShapeRef::Box(Vec3::splat(0.1)), Layer::DEBRIS, Some(0.5));
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &item);
    for _ in 0..3 {
        app.update();
    }
    let capsule = app.world().resource::<Capsules>().0[&holder].id;
    assert_eq!(app.world().get::<Holder>(holder).unwrap().carrier.holder_body, Some(capsule), "the holder's body is its capsule");
    app.world_mut().write_message(CarryInput::Grab(holder));
    app.update();
    assert_eq!(app.world().get::<Holder>(holder).unwrap().carrier.held(), Some(id), "grabbed");
    app.world_mut().get_mut::<Walk>(holder).unwrap().look_at = None;
    for _ in 0..60 {
        app.update();
    }
    let held = base().delta_f32(pose(&app, &ws, id).pos);
    assert!(held.x.hypot(held.z) < 0.15 && held.y > 0.3, "the carried item stays in the hand inside the capsule: {held:?}");
    app.world_mut().write_message(CarryInput::Drop(holder));
    for _ in 0..90 {
        app.update();
        sane(pose(&app, &ws, id));
    }
    let landed = base().delta_f32(pose(&app, &ws, id).pos);
    // Shoved out, its center would be past the inset capsule's surface plus its half size (0.37 m).
    assert!(landed.x.hypot(landed.z) < 0.3, "the dropped item was shoved out of the capsule: {landed:?}");
    assert_eq!(app.world().get::<Holder>(holder).unwrap().carrier.clearing(), &[id], "still excluded while inside");
    // Walk away: once clear, the pair collides again.
    app.world_mut().get_mut::<Walk>(holder).unwrap().velocity = Vec3::X * 1.4;
    for _ in 0..60 {
        app.update();
    }
    assert!(app.world().get::<Holder>(holder).unwrap().carrier.clearing().is_empty(), "collides again once clear");
    sane(pose(&app, &ws, id));
}
