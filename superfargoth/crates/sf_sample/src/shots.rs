//! Throwing: a creature whose `fight` names an item in `throws` throws it at the player, as long as it has some. The engine draws, aims
//! and flies it (`sf_combat_bevy`, `sf_shots_bevy`); here is what the sample says of its items ([`ShotItems`]). What misses lies in
//! the world as any other item (`items.rs`). How many are left goes with the body: a new one has all of them again.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use bevy::prelude::*;
use sf_action_bevy::{ActionBody, ActionSystems};
use sf_combat::lead::Ballistics;
use sf_combat::projectile::ProjectileSpec;
use sf_combat::{Shot, ShotPower};
use sf_combat_bevy::lodge::ShotTaken;
use sf_combat_bevy::npc_shot::Launcher;
use sf_combat_bevy::projectile::SfProjectilePlugin;
use sf_combat_bevy::{CombatData, Combatant, ShotReleased};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::Layer;
use sf_physics_bevy::Physics;
use sf_records::RecordId;
use sf_rpg::{ActorKey, Attrs};
use sf_shots_bevy::flight::Loosed;
use sf_shots_bevy::look::StandIn;
use sf_shots_bevy::{ItemsShot, SfShotsPlugin, ShotItems, ShotSettings, body::STICK};
use sf_world::{Placement, PlacementId, PlacementOverlay, WorldspaceId};
use sf_world_bevy::WorldOverlay;

use crate::items::{Items, Laid, placement};

/// The overlay's word for a thing that was thrown.
const MARK: &str = "sample.shot"; // content: code (save format word)

/// How each thrown item flies (its `sf.combat.projectile` record); [`crate::fight::Fights::read`] checked them.
#[derive(Resource, Default)]
pub(crate) struct Flights(pub BTreeMap<RecordId, ProjectileSpec>);

/// What a creature still has to throw.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Throws {
    pub item: RecordId,
    pub left: u32,
}

pub(crate) fn add(app: &mut App, flights: Flights) {
    app.insert_resource(flights)
        .insert_resource(ItemsShot(Arc::new(Thrown)))
        .add_plugins((SfProjectilePlugin::<Physics>::default(), SfShotsPlugin))
        .add_systems(FixedUpdate, ready.before(ActionSystems::Command));
}

/// Who has something left can throw; the engine's fighter reads it from [`Launcher`].
fn ready(mut commands: Commands, settings: Res<ShotSettings>, flights: Res<Flights>, mut bodies: Query<(Entity, &Throws, &ActionBody, &Combatant, Option<&mut Launcher>)>) {
    for (body, throws, stands, fighter, written) in &mut bodies {
        let can = settings.enabled && throws.left > 0 && !fighter.fighter.dead();
        let next = flights.0.get(&throws.item).filter(|_| can).map(|spec| {
            let spec = settings.flown(spec.clone());
            Launcher { flight: Ballistics::of(&spec, spec.speed_at(1.0)), muzzle_m: settings.muzzle_m(stands), radius: spec.radius }
        });
        match (next, written) {
            (Some(next), Some(mut l)) => _ = l.set_if_neq(next),
            (Some(next), None) => _ = commands.entity(body).insert(next),
            (None, Some(_)) => _ = commands.entity(body).remove::<Launcher>(),
            (None, None) => {}
        }
    }
}

struct Thrown;

impl ShotItems for Thrown {
    fn shoot(&self, world: &mut World, r: &ShotReleased) -> Result<Loosed, &'static str> {
        let throws = world.get::<Throws>(r.who).filter(|t| t.left > 0).cloned().ok_or("it has nothing left")?;
        let spec = world.resource::<Flights>().0.get(&throws.item).cloned().ok_or("no record says how it flies")?;
        let by = &world.get::<Combatant>(r.who).ok_or("it does not fight")?.fighter;
        let power = ShotPower::new(by.offense.attack * r.strength);
        let shot = Shot::of(&world.resource::<CombatData>().movesets, by, false, (r.mov, r.hit), r.strength, power).ok_or("its move has no such shot")?;
        if let Some(mut t) = world.get_mut::<Throws>(r.who) {
            t.left -= 1;
        }
        let speed = spec.speed_at(r.strength);
        Ok(Loosed { item: throws.item, spec, speed, shot, piece: Some(Attrs::new()), thrown: false, sounds: None })
    }

    /// An item is a shape, no file.
    fn model(&self, _: &World, _: &RecordId) -> Option<String> {
        None
    }

    fn body_model(&self, _: &World, _: &RecordId) -> Option<String> {
        None
    }

    fn bounds(&self, world: &World, item: &RecordId) -> Option<[Vec3; 2]> {
        let points = world.resource::<Items>().0.get(item)?.shape.mesh().positions;
        let corner = |pick: fn(Vec3, Vec3) -> Vec3| points.iter().map(|p| Vec3::from(*p)).reduce(pick);
        Some([corner(Vec3::min)?, corner(Vec3::max)?])
    }

    /// As it is drawn where it lies (`view.rs`).
    fn stand_in(&self, world: &mut World, item: &RecordId) -> StandIn {
        let Some(item) = world.resource::<Items>().0.get(item).cloned() else { return STICK };
        let mesh = world.get_resource_mut::<Assets<Mesh>>().map(|mut m| m.add(crate::view::mesh(&item.shape)));
        let look = world.get_resource_mut::<Assets<StandardMaterial>>().map(|mut m| m.add(crate::view::paint(item.material.srgb())));
        mesh.zip(look).map_or(STICK, |(mesh, material)| StandIn::Thing { mesh, material })
    }

    /// The sample's items lie still, so what falls lies on the floor below at once.
    fn fallen(&self, world: &World, worldspace: &WorldspaceId, from: &WorldTransform) -> Option<WorldTransform> {
        let physics = world.resource::<Physics>().world(worldspace)?;
        let deep = physics.kill_height().map_or(0.0, |h| -from.pos.delta_f32(WorldPos::from_f64(from.pos.to_f64().with_y(h))).y).max(0.0);
        let down = physics.probe(Layer::STATIC).probe_one(ProbeQuery::ray(from.pos, Vec3::NEG_Y, deep)).map_or(deep, |h| h.distance);
        let yaw = from.rotation.to_euler(EulerRot::YXZ).0;
        Some(WorldTransform { pos: from.pos.offset(Vec3::NEG_Y * down), rotation: Quat::from_rotation_y(yaw), ..*from })
    }

    /// One with something written on it (`meters.rs`).
    fn missed(&self, _: &World, _: &RecordId, piece: &Attrs) -> bool {
        !piece.is_empty()
    }

    fn lay(&self, _: &World, overlay: &mut PlacementOverlay, worldspace: &WorldspaceId, item: &RecordId, _: &Attrs, transform: WorldTransform) -> Option<Placement> {
        let there = placement(item, transform);
        let id = overlay.spawn(worldspace.clone(), there.clone());
        Some(Placement { id, ..there })
    }

    /// The items follow the overlay (`items::lay`), which only has to hear of the change: `stick` writes through the lock.
    fn show(&self, world: &mut World, _: &WorldspaceId, _: Placement) {
        world.resource_mut::<WorldOverlay>().set_changed();
    }

    fn remove(&self, world: &mut World, id: PlacementId) {
        world.resource_mut::<Laid>().0.remove(&id);
        let mut overlay = world.resource_mut::<WorldOverlay>();
        overlay.0.write().unwrap_or_else(PoisonError::into_inner).remove(id);
        overlay.set_changed();
    }

    /// What stays in a body is gone with it.
    fn keep(&self, _: &mut World, _: &ShotTaken, _: &RecordId, _: &Attrs) -> Option<ActorKey> {
        None
    }

    fn mark(&self) -> &'static str {
        MARK
    }
}
