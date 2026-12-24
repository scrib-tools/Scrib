//! What every flight's look shares, a spell's bolt ([`crate::cast::bolt_look`]) and an arrow ([`crate::shot_look`]) alike.
//! Presentation only: it reads the flights and writes nothing they read. The kind of flight says which model, what stands in
//! for it and what comes with it ([`Drawing::spawn`]); this module does the rest.
//!
//! - **Model**: a runtime import. None, or one that does not load: the [`StandIn`], with one warning a fault and run.
//! - **Place**: under the active worldspace's root, between the flight's last two ticks as every body is drawn, in grid
//!   coordinates; the model's front along the flight ([`face`]).
//! - **Life**: one [`FlightLook`] for each flight in [`Projectiles`] after the tick's step, gone on the tick its flight is. A
//!   flight launched and ended in one tick never has any.
//! - Where nothing is drawn (no assets, no worldspace) nothing runs ([`drawable`]).

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::prelude::*;
use bevy_asset::{AssetServer, Assets, Handle};
use bevy_camera::visibility::Visibility;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_light::NotShadowCaster;
use bevy_log::warn;
use bevy_math::Vec3;
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_shape::{Cuboid, Sphere};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use bevy_world_serialization::{WorldAsset, WorldAssetRoot};
use big_space::prelude::CellCoord;
use sf_combat::projectile::Projectile;
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::projectile::{ProjectileSpawned, Projectiles};
use sf_coords::WorldPos;
use sf_world_bevy::{ActiveWorldspace, SubtreeLayers, WorldspaceEntry, WorldspaceRegistry, to_grid};

/// The drawn side of the flight of `token`; its one child of ours is the [`FlightBody`].
#[derive(Component, Clone, Debug, PartialEq)]
pub struct FlightLook {
    pub token: u64,
    /// Where the flight was at the last two ticks.
    prev: WorldPos,
    curr: WorldPos,
    stand_in: StandIn,
}

/// What is seen of a flight: its model, or what stands in for it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightBody {
    Model,
    StandIn,
}

/// What a flight is drawn as without a model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StandIn {
    /// A ball that glows and shades nothing: it is a light.
    Glow { radius: f32, emissive: LinearRgba },
    /// A thin stick along the flight.
    Stick { length: f32, thick: f32, color: LinearRgba },
}

/// What was already warned about: each fault once in a run.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct Warned(pub(crate) BTreeSet<String>);

impl Warned {
    pub(crate) fn once(&mut self, fault: String) {
        if !self.0.contains(&fault) {
            warn!("flight: {fault}");
            self.0.insert(fault);
        }
    }
}

/// Where a kind of flight gives its new ones their look: after the ended ones lost theirs.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NewLooks;

/// The shared half; every kind of flight asks for it ([`add`]).
struct FlightLooks;

impl Plugin for FlightLooks {
    fn build(&self, app: &mut App) {
        app.init_resource::<Warned>()
            .add_message::<ProjectileSpawned>()
            .configure_sets(FixedUpdate, NewLooks.after(CombatSystems::Delivery).run_if(drawable))
            .add_systems(FixedUpdate, follow_flights.after(CombatSystems::Delivery).before(NewLooks).run_if(drawable))
            .add_systems(RunFixedMainLoop, place.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop))
            .add_systems(Update, replace_failed.run_if(drawable));
    }
}

/// Registers the shared half, once however many kinds ask.
pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<FlightLooks>() {
        app.add_plugins(FlightLooks);
    }
}

/// Whether this app has what a look is made of.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn drawable(
    flights: Option<Res<Projectiles>>,
    places: Option<Res<WorldspaceRegistry>>,
    server: Option<Res<AssetServer>>,
    models: Option<Res<Assets<WorldAsset>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    materials: Option<Res<Assets<StandardMaterial>>>,
) -> bool {
    flights.is_some() && places.is_some() && server.is_some() && models.is_some() && meshes.is_some() && materials.is_some()
}

/// The looks of flights in the air move on, those of ended ones go.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow_flights(mut commands: Commands, flights: Res<Projectiles>, mut looks: Query<(Entity, &mut FlightLook, &mut Transform)>) {
    if looks.is_empty() {
        return;
    }
    let flying: BTreeMap<u64, _> = flights.0.iter().map(|(_, p)| (p.token, p)).collect();
    for (entity, mut look, mut transform) in &mut looks {
        if let Some(flight) = flying.get(&look.token) {
            (look.prev, look.curr) = (look.curr, flight.pos);
            face(&mut transform, flight.vel);
        } else {
            commands.entity(entity).try_despawn();
        }
    }
}

/// What a kind of flight needs to give its new ones a look (in [`NewLooks`]).
#[derive(SystemParam)]
pub(crate) struct Drawing<'w, 's> {
    pub(crate) commands: Commands<'w, 's>,
    flights: Res<'w, Projectiles>,
    looks: Query<'w, 's, &'static FlightLook>,
    spawned: MessageReader<'w, 's, ProjectileSpawned>,
    active: Option<Res<'w, ActiveWorldspace>>,
    places: Res<'w, WorldspaceRegistry>,
    server: Res<'w, AssetServer>,
    shapes: Shapes<'w>,
}

/// A flight without a look: where it left from, if it did so this tick, and what it is.
pub(crate) struct Unseen {
    from: WorldPos,
    pub(crate) flight: Projectile,
}

impl Drawing<'_, '_> {
    /// The flights without a look; none where there is no place to draw in.
    pub(crate) fn unseen(&mut self) -> Vec<Unseen> {
        let left_from: BTreeMap<u64, WorldPos> = self.spawned.read().map(|s| (s.launch.token, s.launch.from)).collect();
        if self.flights.0.is_empty() || self.place().is_none() {
            return Vec::new();
        }
        let seen: BTreeSet<u64> = self.looks.iter().map(|l| l.token).collect();
        let unseen = self.flights.0.iter().map(|(_, p)| p).filter(|p| !seen.contains(&p.token));
        unseen.map(|p| Unseen { from: left_from.get(&p.token).copied().unwrap_or(p.pos), flight: p.clone() }).collect()
    }

    /// The worldspace the player is in.
    pub(crate) fn place(&self) -> Option<WorldspaceEntry> {
        self.places.get(self.active.as_ref()?.0.as_ref()?)
    }

    /// `of`'s look with `more` on it: `model` along the flight, or the stand-in.
    pub(crate) fn spawn(&mut self, of: &Unseen, name: String, model: Option<String>, stand_in: StandIn, more: impl Bundle) -> Option<Entity> {
        let (root, layers) = self.place().map(|p| (p.root, p.layers()))?;
        let (cell, mut transform) = to_grid(of.from);
        face(&mut transform, of.flight.vel);
        let look = FlightLook { token: of.flight.token, prev: of.from, curr: of.flight.pos, stand_in };
        let look = self.commands.spawn((Name::new(name), look, more, cell, transform, Visibility::Inherited, ChildOf(root))).id();
        let mut body = self.commands.spawn((Transform::IDENTITY, Visibility::Inherited, SubtreeLayers(layers.content()), ChildOf(look)));
        match model {
            Some(path) => _ = body.insert((FlightBody::Model, WorldAssetRoot(self.server.load(path)))),
            None => self.shapes.insert(&mut body, stand_in),
        }
        Some(look)
    }
}

/// Makes the stand-ins.
#[derive(SystemParam)]
struct Shapes<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

impl Shapes<'_> {
    fn insert(&mut self, body: &mut EntityCommands, stand_in: StandIn) {
        body.insert(FlightBody::StandIn);
        match stand_in {
            StandIn::Glow { radius, emissive } => {
                let mut material = StandardMaterial { base_color: LinearRgba::BLACK.into(), ..StandardMaterial::default() };
                mw_assets::set_emissive(&mut material, emissive);
                body.insert((Mesh3d(self.meshes.add(Sphere::new(radius))), MeshMaterial3d(self.materials.add(material)), NotShadowCaster));
            }
            StandIn::Stick { length, thick, color } => {
                let material = StandardMaterial { base_color: color.into(), perceptual_roughness: 1.0, ..StandardMaterial::default() };
                body.insert((Mesh3d(self.meshes.add(Cuboid::new(thick, thick, length))), MeshMaterial3d(self.materials.add(material))));
            }
        }
    }
}

/// Turns a model's front along `vel`: the engine's -Z, which is the content's +Y (north) in every model the importer reads.
/// For bolts and ammunition alike, without a turn of their own: `OpenMW` (ca5e2576) flies both along `orient * (0, 1, 0)` and
/// hangs the model under that same `orient` (`apps/openmw/mwworld/projectilemanager.cpp:433-449` `launchProjectile`, 270-288
/// `createModel`).
pub(crate) fn face(transform: &mut Transform, vel: Vec3) {
    if vel.length_squared() > 0.0 {
        transform.look_to(vel, Vec3::Y);
    }
}

/// Between the last two ticks (`sf_action_bevy`'s bodies are drawn the same way).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn place(fixed: Option<Res<Time<Fixed>>>, mut looks: Query<(&FlightLook, &mut CellCoord, &mut Transform)>) {
    let alpha = fixed.map_or(1.0, |f| f.overstep_fraction().clamp(0.0, 1.0));
    for (look, mut cell, mut transform) in &mut looks {
        let (to, at) = to_grid(look.prev.offset(look.prev.delta_f32(look.curr) * alpha));
        cell.set_if_neq(to);
        transform.translation = at.translation;
    }
}

/// A model that does not load: its flights become the stand-in.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn replace_failed(
    mut commands: Commands,
    bodies: Query<(Entity, &WorldAssetRoot, &SubtreeLayers, &ChildOf), With<FlightBody>>,
    looks: Query<&FlightLook>,
    server: Res<AssetServer>,
    mut warned: ResMut<Warned>,
    mut shapes: Shapes,
) {
    for (body, model, layers, parent) in &bodies {
        let handle: &Handle<WorldAsset> = &model.0;
        if !server.get_load_state(handle.id()).is_some_and(|s| s.is_failed()) {
            continue;
        }
        let Ok(look) = looks.get(parent.parent()) else { continue };
        warned.once(format!("the model {:?} does not load, a plain shape flies", handle.path()));
        commands.entity(body).try_despawn();
        let mut body = commands.spawn((Transform::IDENTITY, Visibility::Inherited, layers.clone(), ChildOf(parent.parent())));
        shapes.insert(&mut body, look.stand_in);
    }
}
