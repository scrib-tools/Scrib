//! Ships on the host's water (`docs/specs/ships.md`): [`launch`] gives a hull its body and what carries it
//! (`sf_buoyancy_bevy`); after each physics step its dry rooms are put where the hull is now. Without a ship nothing runs.
//!
//! What stands on [`Helm`] sails it: before each step the pushes of its sails, rudder and anchor (`sf_ship::sail`) in the wind
//! [`ShipWind`], which the host writes.
//!
//! [`crew`]: its stations worked by hand, or with [`Hands::wheel_only`] the wheel alone.
//!
//! The hull is on [`Layer::VESSEL`]: one stands on it as on the ground, and puts no force on it.
//! The host adds `BuoyancyPlugin<Water>` and orders its water step before the physics.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_buoyancy_bevy::{BuoyancySystems, FloatBody, Floater};
use sf_controller::ProbeQuery;
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::cook::{FitSettings, fit_authored};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, Pontoon, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsSettings, PhysicsStats, PhysicsSystems};
pub use sf_ship;
use sf_ship::{Controls, Motion, ShipDef};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_water::{WaterQuery, DryVolumes, Placement, RecordId, Volume, VolumeShape};
use sf_water_host_bevy::Water;
use sf_world::WorldspaceId;

pub mod crew;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_crew;

/// A ship afloat; its body and pose are its [`PhysicsBody`]'s.
#[derive(Component, Clone, Debug)]
pub struct Ship {
    pub def: Arc<ShipDef>,
}

/// Where its controls stand; whoever sails it writes them.
#[derive(Component, Clone, Debug, Default)]
pub struct Helm {
    pub controls: Controls,
    /// Where its anchor holds.
    holds: Option<WorldPos>,
}

impl Helm {
    /// The anchor has caught on the bed.
    #[must_use]
    pub fn holds(&self) -> Option<WorldPos> {
        self.holds
    }
}

/// The wind over the water, m/s, as the velocity it blows toward. The host writes it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShipWind(pub Vec3);

/// `ship.wheel_only`: the player's choice between a crew's work and a boat ride.
pub const WHEEL_ONLY: Def<bool> = def!(bool "ship.wheel_only" = false)
    .help("At a ship's wheel one steers, goes and stops; its anchor and sails look after themselves. Off: each is worked by hand")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
/// `ship.wheel_only.pull`: a boat ride must not get stuck facing the wind.
pub const WHEEL_ONLY_PULL: Def<f32> = def!(float "ship.wheel_only.pull" = 0.5)
    .range(0.0, 1.0)
    .help("With ship.wheel_only: the least a set sail pulls ahead, as a share of what a following wind would do")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&WHEEL_ONLY, &WHEEL_ONLY_PULL];

/// Who works the ships: the live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Hands {
    pub wheel_only: bool,
    pub pull: f32,
}

impl Default for Hands {
    fn default() -> Self {
        Self { wheel_only: WHEEL_ONLY.default_value(), pull: WHEEL_ONLY_PULL.default_value() }
    }
}

pub struct ShipPlugin;

impl Plugin for ShipPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hands>();
        let _ = app.add_tunable(&WHEEL_ONLY).bind_resource(|h: &mut Hands, v| h.wheel_only = v);
        let _ = app.add_tunable(&WHEEL_ONLY_PULL).bind_resource(|h: &mut Hands, v| h.pull = v);
        app.init_resource::<ShipWind>()
            .add_systems(FixedUpdate, sail.in_set(BuoyancySystems::Apply).run_if(any_with_component::<Ship>))
            .add_systems(FixedUpdate, rooms.after(PhysicsSystems::Step).run_if(any_with_component::<Ship>.or_else(any_match_removed)));
    }
}

fn any_match_removed(mut gone: RemovedComponents<Ship>) -> bool {
    gone.read().count() > 0
}

/// Puts a ship's body into `ws` at `pose` (its keel's middle) and returns what its entity needs; the host spawns and draws it.
///
/// # Errors
/// The def is not sound, or its parts make no body.
pub fn launch(physics: &mut Physics, ws: &WorldspaceId, def: &ShipDef, pose: WorldTransform) -> Result<(Ship, Helm, Floater, PhysicsBody), String> {
    if let Some(problem) = def.problem() {
        return Err(problem.to_owned());
    }
    let hulls: Vec<_> = def.parts.iter().chain(def.stations.iter().map(|s| &s.place)).map(sf_ship::Part::corners).collect();
    let shape = fit_authored(&hulls, &FitSettings::default()).map_err(|e| e.to_string())?;
    let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, pose, ShapeRef::Body(Arc::new(shape)), Layer::VESSEL);
    let id: BodyId = physics.insert(ws, &BodyDesc { mass: Some(def.mass_kg), ..desc });
    let pontoons = def.cells().iter().map(|c| Pontoon { center: c.center, radius: c.radius, volume: c.volume }).collect();
    let mut body = FloatBody::new(id, pontoons, Some(def.density()));
    body.hull = true;
    body.glide = Some((def.glide.ahead, def.glide.across));
    let floater = Floater { worldspace: ws.clone(), bodies: vec![body] };
    let helm = Helm { controls: Controls::moored(def), holds: None };
    Ok((Ship { def: Arc::new(def.clone()) }, helm, floater, PhysicsBody { worldspace: ws.clone(), id }))
}

/// The tick's pushes of sails, rudder and anchor on the ships of the active worldspace.
fn sail(
    mut ships: Query<(&Ship, &mut Helm, &PhysicsBody)>,
    mut physics: ResMut<Physics>,
    water: Option<Res<Water>>,
    (wind, hands): (Res<ShipWind>, Res<Hands>),
    settings: Res<PhysicsSettings>,
    stats: Res<PhysicsStats>,
) {
    // The step drops this tick: an impulse now would land twice in the next one (as in `sf_buoyancy_bevy`).
    if stats.steps >= settings.max_steps_per_frame {
        return;
    }
    let Some(ws) = physics.worlds.active().cloned() else { return };
    let Some(world) = physics.worlds.active_world_mut() else { return };
    let dt = world.params().dt();
    for (Ship { def }, mut helm, body) in ships.iter_mut().filter(|(_, _, b)| b.worldspace == ws) {
        let (Some(pose), Some((mass_center, _)), Some((velocity, spin)), Some(mass)) = (world.pose(body.id), world.mass_center(body.id), world.velocity(body.id), world.mass(body.id)) else {
            continue;
        };
        let motion = Motion { rotation: pose.rotation, velocity, spin, mass_center, wind: wind.0 };
        let place = |at: Vec3| pose.pos.offset(pose.rotation * at);
        let helm = helm.bypass_change_detection();
        let mut forgiving = def.forgiving;
        if hands.wheel_only {
            def.trim_alone(&mut helm.controls, &motion, dt);
            forgiving = forgiving.max(hands.pull);
        }
        let mut pushes: Vec<_> = def.sails.iter().zip(&helm.controls.sails).map(|(sail, trim)| sail.push(*trim, &motion, forgiving)).collect();
        if let Some(rudder) = &def.rudder {
            let at = place(rudder.at);
            let wet = water.as_ref().and_then(|w| w.world.sample_round_hull(&ws, at)).filter(|s| s.height > at.to_f64().y);
            pushes.push(rudder.push(helm.controls.wheel, &motion, wet.map(|s| s.velocity)));
        }
        if let Some(anchor) = &def.anchor {
            let at = place(anchor.at);
            if helm.controls.anchor <= 0.0 {
                helm.holds = None;
            } else if helm.controls.anchor >= 1.0 && helm.holds.is_none() {
                let bed = world.probe(Layer::STATIC | Layer::TERRAIN).cast(&ProbeQuery::ray(at, Vec3::NEG_Y, anchor.chain_m));
                helm.holds = bed.map(|(_, hit)| at.offset(Vec3::NEG_Y * hit.distance));
            }
            if let Some(holds) = &mut helm.holds {
                let (push, dragged) = anchor.push(at.delta_f32(*holds), mass, &motion, dt);
                pushes.push(push);
                *holds = holds.offset(dragged);
            }
        }
        for push in pushes.iter().filter(|p| p.force != Vec3::ZERO) {
            world.wake(body.id);
            world.push_at(body.id, push.force * dt, place(push.at));
        }
    }
}

/// The dry rooms of every ship of the active worldspace, where the step has just moved them.
fn rooms(ships: Query<(Entity, &Ship, &PhysicsBody)>, physics: Res<Physics>, water: Option<ResMut<Water>>) {
    let (Some(mut water), Some(ws)) = (water, physics.worlds.active()) else { return };
    let Some(world) = physics.worlds.active_world() else { return };
    let mut dry = DryVolumes::default();
    for (entity, ship, body) in ships.iter().filter(|(_, _, b)| b.worldspace == *ws) {
        let Some(pose) = world.pose(body.id) else { continue };
        for (i, room) in ship.def.dry.iter().enumerate() {
            let place = Placement { rotation: pose.rotation, ..Placement::at(pose.pos.offset(pose.rotation * room.center()).to_f64()) };
            dry.put(RecordId::new(&format!("ship/{entity}/{i}")), Volume::new(Arc::new(VolumeShape::cuboid(0.5 * room.size)), place));
        }
    }
    if let Some(water) = water.world.get_mut(ws) {
        water.set_moving_dry(Some(Arc::new(dry)));
    }
}
