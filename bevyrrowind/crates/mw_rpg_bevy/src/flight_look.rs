//! What every flight's look shares, a spell's bolt ([`crate::cast::bolt_look`]) and an arrow ([`crate::shot_look`]) alike.
//! Presentation only: it reads the flights and writes nothing they read. The kind of flight says which model, what stands in
//! for it and what comes with it ([`Drawing::spawn`]); this module does the rest.
//!
//! - **Model**: a runtime import. None, or one that does not load: the [`StandIn`], with one warning a fault and run.
//! - **Place**: under the active worldspace's root, between the flight's last two ticks as every body is drawn, in grid
//!   coordinates; the model's front along the flight ([`face`]).
//! - **Life**: one [`FlightLook`] for each flight in [`Projectiles`] after the tick's step, gone on the tick its flight is. A
//!   flight launched and ended in one tick never has any.
//! - **Hand-over** ([`HeldLooks`]): the look of a flight that leaves an item outlives it. It stays where it is until the item's place
//!   is known, then lies there as the item will, at once (the item can be drawn in the same frame), and goes on the first tick that
//!   finds the item's [`ItemPivot`]: both for a frame at one pose, never neither. It also goes when the item is taken out of the world, does not come in time, or whoever holds it lets go.
//! - **Into a body** ([`Bodies`]): the model leaves its look and hangs elsewhere, the same entity, so nothing loads or flickers.
//! - Where nothing is drawn (no assets, no worldspace) nothing runs ([`drawable`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::PoisonError;

use bevy_app::prelude::*;
use bevy_asset::{AssetServer, Assets, Handle};
use bevy_camera::visibility::{RenderLayers, Visibility};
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
use sf_physics_bevy::ItemPivot;
use sf_world::PlacementId;
use sf_world_bevy::{ActiveWorldspace, SubtreeLayers, WorldOverlay, WorldspaceEntry, WorldspaceRegistry, to_grid};

/// The drawn side of the flight of `token`; its one child of ours is the [`FlightBody`].
#[derive(Component, Clone, Debug, PartialEq)]
pub struct FlightLook {
    pub token: u64,
    /// Where the flight was at the last two ticks.
    prev: WorldPos,
    curr: WorldPos,
}

/// What is seen of a flight: its model, or what stands in for it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightBody {
    Model,
    StandIn,
}

/// What a flight is drawn as without a model; on its [`FlightBody`].
#[derive(Component, Clone, Copy, Debug, PartialEq)]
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

/// The looks that stay after their flight, by its token (module docs, "Hand-over"). Who holds one says so between
/// [`CombatSystems::Delivery`] and [`follow_flights`] on the tick the flight ends.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct HeldLooks(BTreeMap<u64, Hold>);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hold {
    /// Where the item lies; `None`: not known yet, the look stays where it is.
    at: Option<WorldPos>,
    dir: Vec3,
    item: Option<PlacementId>,
    /// Ticks the item still has to come, from the one on that it is known.
    left: u32,
}

impl HeldLooks {
    /// The look of `token` stays where it is.
    pub(crate) fn hold(&mut self, token: u64) {
        self.0.insert(token, Hold::default());
    }

    /// The held look of `token`, if there is one, becomes `item`, which will lie `at` facing `dir`, and waits `ticks` for it.
    pub(crate) fn hand_over(&mut self, token: u64, item: PlacementId, at: WorldPos, dir: Vec3, ticks: u32) {
        if let Some(hold) = self.0.get_mut(&token) {
            *hold = Hold { at: Some(at), dir, item: Some(item), left: ticks };
        }
    }

    pub(crate) fn let_go(&mut self, token: u64) {
        self.0.remove(&token);
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// One tick on: those whose item is there, was there and is gone, or is late, are over.
    fn step(&mut self, pivots: &Query<&ItemPivot>, overlay: Option<&WorldOverlay>) {
        let items: BTreeSet<PlacementId> = self.0.values().filter_map(|h| h.item).collect();
        if items.is_empty() {
            return;
        }
        let mut over: BTreeSet<PlacementId> = pivots.iter().map(|p| p.id).filter(|id| items.contains(id)).collect();
        if let Some(overlay) = overlay {
            let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
            over.extend(items.into_iter().filter(|id| overlay.placed(*id).is_none()));
        }
        self.0.retain(|_, hold| {
            let Some(item) = hold.item else { return true };
            let stays = hold.left > 0 && !over.contains(&item);
            hold.left = hold.left.saturating_sub(1);
            stays
        });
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
            .init_resource::<HeldLooks>()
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
pub(crate) fn drawable(
    flights: Option<Res<Projectiles>>,
    places: Option<Res<WorldspaceRegistry>>,
    server: Option<Res<AssetServer>>,
    models: Option<Res<Assets<WorldAsset>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    materials: Option<Res<Assets<StandardMaterial>>>,
) -> bool {
    flights.is_some() && places.is_some() && server.is_some() && models.is_some() && meshes.is_some() && materials.is_some()
}

/// The looks of flights in the air move on, held ones go where their item will lie, those of other ended ones go.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn follow_flights(
    mut commands: Commands,
    flights: Res<Projectiles>,
    mut held: ResMut<HeldLooks>,
    pivots: Query<&ItemPivot>,
    overlay: Option<Res<WorldOverlay>>,
    mut looks: Query<(Entity, &mut FlightLook, &mut Transform)>,
) {
    if !held.0.is_empty() {
        let drawn: BTreeSet<u64> = looks.iter().map(|(_, look, _)| look.token).collect();
        held.0.retain(|token, _| drawn.contains(token));
        held.step(&pivots, overlay.as_deref());
    }
    if looks.is_empty() {
        return;
    }
    let flying: BTreeMap<u64, _> = flights.0.iter().map(|(_, p)| (p.token, p)).collect();
    for (entity, mut look, mut transform) in &mut looks {
        if let Some(flight) = flying.get(&look.token) {
            (look.prev, look.curr) = (look.curr, flight.pos);
            face(&mut transform, flight.vel);
        } else if let Some(hold) = held.0.get(&look.token) {
            // At once, not over a tick: the item may be drawn in this very frame.
            look.curr = hold.at.unwrap_or(look.curr);
            look.prev = look.curr;
            face(&mut transform, hold.dir);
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
        let look = FlightLook { token: of.flight.token, prev: of.from, curr: of.flight.pos };
        let look = self.commands.spawn((Name::new(name), look, more, cell, transform, Visibility::Inherited, ChildOf(root))).id();
        let mut body = self.commands.spawn(ChildOf(look));
        self.shapes.dress(&mut body, &self.server, model, stand_in, layers.content());
        Some(look)
    }
}

/// What is seen of a flight, for a thing that is drawn on where it struck ([`crate::shot_body`]).
#[derive(SystemParam)]
pub(crate) struct Bodies<'w, 's> {
    looks: Query<'w, 's, (Entity, &'static FlightLook, &'static Children)>,
    seen: Query<'w, 's, (), With<FlightBody>>,
    children: Query<'w, 's, &'static Children>,
    meshes: Query<'w, 's, (), With<Mesh3d>>,
    server: Res<'w, AssetServer>,
    shapes: Shapes<'w>,
}

impl Bodies<'_, '_> {
    /// The [`FlightBody`] of the flight of `token`, out of its look, which is gone; without one a new one of `model`, else `stand_in`.
    /// It belongs to nothing yet, stands at its own origin and is drawn in `layers`.
    pub(crate) fn take(&mut self, commands: &mut Commands, token: u64, model: Option<String>, stand_in: StandIn, layers: RenderLayers) -> Entity {
        let look = self.looks.iter().find(|(_, look, _)| look.token == token);
        let seen = look.and_then(|(look, _, parts)| Some((look, parts.iter().find(|p| self.seen.contains(*p))?)));
        let Some((look, body)) = seen else {
            let mut body = commands.spawn_empty();
            self.shapes.dress(&mut body, &self.server, model, stand_in, layers);
            return body.id();
        };
        // What the model spawned already has the layers of the flight.
        for mesh in std::iter::once(body).chain(self.children.iter_descendants(body)).filter(|e| self.meshes.contains(*e)) {
            commands.entity(mesh).try_insert(layers.clone());
        }
        commands.entity(body).try_remove::<ChildOf>().try_insert(SubtreeLayers(layers));
        commands.entity(look).try_despawn();
        body
    }
}

/// Makes the stand-ins.
#[derive(SystemParam)]
struct Shapes<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

impl Shapes<'_> {
    /// Makes `body` a [`FlightBody`]: `model`, else `stand_in`.
    fn dress(&mut self, body: &mut EntityCommands, server: &AssetServer, model: Option<String>, stand_in: StandIn, layers: RenderLayers) {
        body.insert((Transform::IDENTITY, Visibility::Inherited, SubtreeLayers(layers), stand_in));
        match model {
            Some(path) => _ = body.insert((FlightBody::Model, WorldAssetRoot(server.load(path)))),
            None => self.insert(body, stand_in),
        }
    }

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

/// A model that does not load becomes the stand-in, in the air or in a body.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn replace_failed(
    mut commands: Commands,
    bodies: Query<(Entity, &WorldAssetRoot, &StandIn), With<FlightBody>>,
    server: Res<AssetServer>,
    mut warned: ResMut<Warned>,
    mut shapes: Shapes,
) {
    for (body, model, stand_in) in &bodies {
        let handle: &Handle<WorldAsset> = &model.0;
        if !server.get_load_state(handle.id()).is_some_and(|s| s.is_failed()) {
            continue;
        }
        warned.once(format!("the model {:?} does not load, a plain shape flies", handle.path()));
        let mut body = commands.entity(body);
        body.remove::<WorldAssetRoot>();
        shapes.insert(&mut body, *stand_in);
    }
}
