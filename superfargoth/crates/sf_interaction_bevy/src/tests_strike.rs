//! `IN36` headless tests (`physics` feature): a body that hits a character, on the physics plugin's own step, capsules
//! and carry. A holder grabs a crate and throws it at someone: one [`CharacterStruck`] by the thrower, none on the
//! thrower. Held against them, off, slow or debris: none. Dropped on them: one with no culprit. A body that breaks on
//! whom it hits still counts.

use std::time::Duration;

use bevy_app::TaskPoolPlugin;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::{Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::PlayerKey;
use sf_interaction::{UserKey, body_damage};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, BodyKind, CharacterShape, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{CarryInput, CharacterCapsule, Holder, ImpactOnCharacter, Physics, PhysicsBody, PhysicsPlugin, TickView};
use sf_records::RecordId;
use sf_script_bevy::PLAYER;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;
use smallvec::SmallVec;

use super::*;

const SHAPE: CharacterShape = CharacterShape { radius: 0.3, height: 1.8 };
const THROWER: UserKey = UserKey::Player(PlayerKey(7));

#[derive(Resource, Default)]
struct Seen(Vec<CharacterStruck>);

fn record(mut struck: MessageReader<CharacterStruck>, mut seen: ResMut<Seen>) {
    seen.0.extend(struck.read().copied());
}

/// Every impact the physics reported, that a test is not vacuous.
#[derive(Resource, Default)]
struct Reported(usize);

fn count(mut impacts: MessageReader<ImpactOnCharacter>, mut n: ResMut<Reported>) {
    n.0 += impacts.read().count();
}

/// A body to take out of the world on the step it hits someone, as a break does.
#[derive(Resource)]
struct Fragile(BodyId);

fn shatter(fragile: Option<Res<Fragile>>, events: Res<sf_physics_bevy::PhysicsEvents>, mut physics: ResMut<Physics>) {
    use sf_physics_bevy::sf_physics::PhysicsEvent;
    let Some(f) = fragile else { return };
    if events.0.iter().any(|e| matches!(e, PhysicsEvent::Hit { by, .. } if *by == f.0)) {
        physics.worlds.active_world_mut().unwrap().remove(f.0);
    }
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn at(pos: Vec3) -> WorldTransform {
    WorldTransform { pos: WorldPos::ORIGIN.offset(pos), ..WorldTransform::IDENTITY }
}

fn stand(app: &mut App, feet: Vec3) -> Entity {
    let feet = WorldPos::ORIGIN.offset(feet);
    app.world_mut().spawn(CharacterCapsule { feet, lead: Vec3::ZERO, shape: SHAPE, intent: Vec3::ZERO }).id()
}

/// A floor, a thrower at the origin looking along +x and a victim `far` metres in front of them.
fn app(far: f32) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws())))
        .init_resource::<Seen>()
        .init_resource::<Reported>()
        .add_systems(FixedUpdate, shatter.after(ImpactSystems))
        .add_systems(Update, (record, count).after(StrikeSystems));
    let floor = BodyDesc::fixed(at(Vec3::new(0.0, -0.5, 0.0)), ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(&ws(), &floor);
    app.update();
    switch(&mut app, true);
    let thrower = stand(&mut app, Vec3::ZERO);
    let eye = WorldTransform { rotation: Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::X), ..at(Vec3::new(0.0, 1.4, 0.0)) };
    app.world_mut().entity_mut(thrower).insert((
        Holder::new(HolderLimits { throw_impulse: 30.0, ..HolderLimits::default() }),
        TickView(Some(eye)),
        InteractionUser { user: THROWER, actor: PLAYER, priority: 30, tags: SmallVec::new() },
    ));
    let victim = stand(&mut app, Vec3::new(far, 0.0, 0.0));
    app.update();
    (app, thrower, victim)
}

/// `interact.impact.hurts_people`, as the console sets it.
fn switch(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new(IMPACT_HURTS_PEOPLE.name(), on.to_string(), SetBy::Console));
    app.update();
    assert_eq!(app.world().resource::<InteractionSettings>().0.impact_hurts_people, on);
}

/// A loose 3 kg crate at `pos`.
fn crate_at(app: &mut App, pos: Vec3, layer: Layer) -> BodyId {
    let desc = BodyDesc { mass: Some(3.0), ccd: true, ..BodyDesc::new(BodyKind::Dynamic { asleep: false }, at(pos), ShapeRef::Box(Vec3::splat(0.12)), layer) };
    app.world_mut().resource_mut::<Physics>().insert(&ws(), &desc)
}

/// The thrower holds a crate it grabbed in front of itself.
fn held_crate(app: &mut App, thrower: Entity) -> BodyId {
    let id = crate_at(app, Vec3::new(1.0, 1.4, 0.0), Layer::PROP);
    app.world_mut().write_message(CarryInput::GrabBody { holder: thrower, body: id });
    run(app, 20);
    assert_eq!(app.world().get::<Holder>(thrower).unwrap().carrier.held(), Some(id), "grabbed");
    id
}

fn run(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn seen(app: &App) -> &[CharacterStruck] {
    &app.world().resource::<Seen>().0
}

#[test]
fn a_thrown_crate_strikes_once_by_its_thrower_and_again_once_thrown_anew() {
    let (mut app, thrower, victim) = app(3.0);
    let id = held_crate(&mut app, thrower);
    app.world_mut().write_message(CarryInput::Throw(thrower));
    run(&mut app, 90);
    let [hit] = seen(&app)[..] else { panic!("one strike: {:?}", seen(&app)) };
    assert_eq!((hit.entity, hit.culprit), (victim, Some(THROWER)));
    assert!(hit.amount > 0.0 && hit.dir.x > 0.5, "away from the thrower: {hit:?}");
    // Picked up again it is a new throw.
    app.world_mut().write_message(CarryInput::GrabBody { holder: thrower, body: id });
    run(&mut app, 90);
    assert_eq!(app.world().get::<Holder>(thrower).unwrap().carrier.held(), Some(id), "grabbed again");
    app.world_mut().write_message(CarryInput::Throw(thrower));
    run(&mut app, 90);
    assert_eq!(seen(&app).len(), 2, "{:?}", seen(&app));
}

#[test]
fn a_crate_held_against_someone_or_with_the_switch_off_does_not_hurt() {
    // In arm's reach: the crate is carried into the victim, then thrown at them with the switch off.
    let (mut app, thrower, victim) = app(2.5);
    held_crate(&mut app, thrower);
    for step in 0..40_u8 {
        let feet = WorldPos::ORIGIN.offset(Vec3::new(2.5 - f32::from(step) * 0.04, 0.0, 0.0));
        app.world_mut().get_mut::<CharacterCapsule>(victim).unwrap().feet = feet;
        app.update();
    }
    assert!(seen(&app).is_empty(), "held: {:?}", seen(&app));
    app.world_mut().get_mut::<CharacterCapsule>(victim).unwrap().feet = WorldPos::ORIGIN.offset(Vec3::new(3.0, 0.0, 0.0));
    switch(&mut app, false);
    let before = app.world().resource::<Reported>().0;
    app.world_mut().write_message(CarryInput::Throw(thrower));
    run(&mut app, 60);
    assert!(app.world().resource::<Reported>().0 > before, "it hit them");
    assert!(seen(&app).is_empty(), "off: {:?}", seen(&app));
}

#[test]
fn what_falls_on_someone_has_no_culprit_and_ragdolls_projectiles_and_debris_do_not_hurt() {
    for (layer, hurts) in [(Layer::PROP, true), (Layer::DEBRIS, true), (Layer::RAGDOLL, false), (Layer::PROJECTILE, false)] {
        let (mut app, _, victim) = app(3.0);
        crate_at(&mut app, Vec3::new(3.0, 5.0, 0.0), layer);
        run(&mut app, 90);
        assert!(app.world().resource::<Reported>().0 > 0, "{layer:?} hit them");
        let hits: Vec<_> = seen(&app).iter().map(|s| (s.entity, s.culprit)).collect();
        assert_eq!(hits, if hurts { vec![(victim, None)] } else { vec![] }, "{layer:?}");
    }
    let (mut app, ..) = app(3.0);
    let piece = crate_at(&mut app, Vec3::new(3.0, 5.0, 0.0), Layer::DEBRIS);
    app.world_mut().spawn((
        DebrisPiece { set: RecordId::new("debris.shards"), piece: 0, placement: PlacementId(9), order: 0, age_s: 0.0 },
        PhysicsBody { worldspace: ws(), id: piece },
    ));
    run(&mut app, 90);
    assert!(app.world().resource::<Reported>().0 > 0 && seen(&app).is_empty(), "a piece of debris: {:?}", seen(&app));
}

#[test]
fn a_jug_that_breaks_on_whom_it_hits_hurts_them() {
    let (mut app, thrower, victim) = app(3.0);
    let id = held_crate(&mut app, thrower);
    app.insert_resource(Fragile(id));
    app.world_mut().write_message(CarryInput::Throw(thrower));
    run(&mut app, 60);
    assert!(app.world().resource::<Physics>().world(&ws()).unwrap().pose(id).is_none(), "broken");
    assert_eq!(seen(&app).iter().map(|s| (s.entity, s.culprit)).collect::<Vec<_>>(), [(victim, Some(THROWER))]);
}

/// Thrown at a wall it comes back at them: their own throw never hurts the thrower.
#[test]
fn a_crate_bouncing_back_does_not_hurt_its_thrower() {
    let (mut app, thrower, victim) = app(6.0);
    app.world_mut().despawn(victim);
    let id = held_crate(&mut app, thrower);
    app.world_mut().write_message(CarryInput::Throw(thrower));
    run(&mut app, 12);
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.world_mut(&ws()).unwrap().set_velocity(id, Vec3::new(-9.0, 1.0, 0.0), Vec3::ZERO);
    run(&mut app, 60);
    assert!(app.world().resource::<Reported>().0 > 0, "it came back at them");
    assert!(seen(&app).is_empty(), "{:?}", seen(&app));
    assert!(body_damage(27.0, 9.0, &InteractParams::default()) > 0.0, "hard enough for anyone else");
}
