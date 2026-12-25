//! R0 activation → physics (physics.md "Streaming").
//!
//! Statics: [`PhysicsHook`] wraps the placement spawners of the classes the
//! app picks; activation queues a `Fixed` collider, deactivation removes it at
//! once. Each model's shape is built once on the task pool (from the app's
//! [`PhysicsShapeSource`], sharing the controller's triangle mesh) and shared
//! by every placement. Inserts run under [`PhysicsSettings::insert_budget_ms`]
//! per frame, refreshing the query structure every
//! [`PhysicsSettings::insert_batch`] bodies and stopping while the predicted
//! cost of the next refresh still fits: inserting a whole R0 at once costs
//! one 40 ms step (P1 spike).
//!
//! Items ([`ItemContent::is_item`], P4): `body.cook` shapes from
//! [`PhysicsBodySource`], inserted as sleeping dynamic bodies (`Fixed` when
//! the adapter holds them until grabbed), `DEBRIS` or `PROP` by mass and
//! size. Their visuals spawn under an [`ItemPivot`], which follows the body
//! while it moves. Deactivation writes a moved item's rest pose into the
//! `PlacementOverlay` (`move_to`, plus a `physics` state blob), so the cell
//! loads it there next time; activation reads the overlay too, for cells
//! whose visuals stayed loaded.
//!
//! An item can ride another placement instead of lying in the world: [`crate::rides`].
//!
//! Terrain: the active worldspace's R0 cells are covered with heightfield
//! chunks sampled from `TerrainHeightsMap` on the task pool; a chunk whose
//! heights aren't resident yet is retried when the map changes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use bevy_asset::{AssetServer, UntypedHandle};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, IVec2, IVec3, Vec2, Vec3};
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use sf_controller::StaticShape;
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyDesc, BodyId, BodyKind, BodyShape, HeightShape, Layer, MeshShape, PhysicsWorld, ShapeRef, SurfaceId};
use sf_terrain_bevy::TerrainHeightsMap;
use sf_terrain_bevy::sf_terrain::{TerrainHeights, WorldRect};
use sf_tunables::{AnyDef, Def, Lifetime, Scope, Source, Unit, def};
use sf_tunables_bevy::Tunables;
use sf_world::{IndexedPlacement, Level, Location, Partition, Placement, PlacementId, PlacementOverlay, RecordRef, ResetClass, Scheduler, WorldspaceId};
use sf_world_bevy::{ActivateCx, ActiveWorldspace, LoadedModel, OverlayReset, PlacementSpawner, PlacementSpawners, Rehomed, SpawnCx, Streaming, WorldOverlay};

use crate::rides::{RIDES_STATE_OWNER, Ride, Rides};
use crate::{Physics, PhysicsSettings, PhysicsStats};

/// Loads a model's `collision.cook` shape (the app's bake store). Called on
/// the task pool.
#[derive(Resource, Clone)]
pub struct PhysicsShapeSource(pub ShapeLoader);

/// Model path → its collision shape.
pub type ShapeLoader = Arc<dyn Fn(&str) -> Option<Arc<StaticShape>> + Send + Sync>;

/// Item bodies: `body.cook` shapes and the adapter's item rules. Without it,
/// every hooked placement is static collision.
#[derive(Resource, Clone)]
pub struct PhysicsBodySource {
    pub loader: BodyLoader,
    pub items: Arc<dyn ItemContent>,
    /// Model path → its `support.cook` mesh: the render collision of statics
    /// that items rest inside ([`ItemContent::is_support`]). `None`: every
    /// static keeps its `collision.cook` shape.
    pub supports: Option<ShapeLoader>,
}

/// Model path → its body shape.
pub type BodyLoader = Arc<dyn Fn(&str) -> Option<Arc<BodyShape>> + Send + Sync>;

/// The adapter's item rules (physics.md "Adapter hooks", `item_body`).
pub trait ItemContent: Send + Sync + 'static {
    /// Whether a placement is a loose item: a body from its `body.cook`
    /// shape instead of static collision.
    fn is_item(&self, placement: &Placement) -> bool;
    /// Simulated mass and hold decision of an item; `volume` is its shape's
    /// unit-scale volume, m³.
    fn item_body(&self, worldspace: &WorldspaceId, placement: &Placement, volume: f32) -> ItemBody;
    /// Whether a static placement simulates with its `support.cook` mesh
    /// instead of its `collision.cook` shape (`items.check` found items
    /// inside its collision: a coarse proxy around shelves).
    fn is_support(&self, _worldspace: &WorldspaceId, _placement: &Placement) -> bool {
        false
    }
    /// An item body's surface material (contact reports: impact and slide
    /// sounds). Static meshes carry theirs per triangle (`collision.cook`).
    fn surface(&self, _worldspace: &WorldspaceId, _placement: &Placement) -> SurfaceId {
        SurfaceId::DEFAULT
    }
}

/// How one item goes into the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemBody {
    /// Simulated mass, kg (`None`: shape volume × the world's density).
    pub mass: Option<f32>,
    /// Held until grabbed (`items.check` unsupported, or the adapter's rule):
    /// inserted `Fixed`.
    pub hold: bool,
}

/// The visual root of an item placement: its spawner's entities hang under
/// it, and it follows the item's body while the body moves. Its transform is
/// relative to `origin` (the stream cell's origin, as the spawn's parent).
#[derive(Component, Clone, Debug)]
pub struct ItemPivot {
    pub worldspace: WorldspaceId,
    pub id: PlacementId,
    pub origin: WorldPos,
}

/// An item pivot's base record and model (on the [`ItemPivot`] entity): what the game's hooks match a carried
/// item's def and prop class against (IN35, interaction-object-use.md "Bindings").
#[derive(Component, Clone, Debug, PartialEq)]
pub struct ItemBase {
    pub base: RecordRef,
    /// The VFS model path.
    pub model: Option<String>,
}

/// Overlay state owner of item bodies (`PlacementOverlay::set_state`).
pub const STATE_OWNER: &str = "physics";
/// Overlay state owner of an item that counts as small whatever its size and weight, by any blob: it lies on
/// [`Layer::DEBRIS`], so feet and flights pass it, and it can still be looked at and taken (an arrow that was shot).
pub const SMALL_STATE_OWNER: &str = "physics.small";
/// Version byte of the `physics` state blob: v1 = asleep flag, linear and
/// angular velocity (6 × f32 LE).
pub const STATE_VERSION: u8 = 1;
/// Length of a v1 `physics` blob: version, asleep flag, 6 × f32.
const STATE_LEN: usize = 2 + 6 * 4;

/// The motion an item had when it left (the `physics` overlay blob,
/// interaction-destruction.md "Spill", `IN38b3b`): an item that left awake
/// comes back awake with these velocities (a spill, a throw that crossed a
/// cell edge); asleep, it comes back at rest as any item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemMotion {
    pub asleep: bool,
    /// Linear velocity, m/s.
    pub linear: Vec3,
    /// Angular velocity, rad/s.
    pub angular: Vec3,
}

impl ItemMotion {
    /// Awake with zero velocity: falls from where it is placed and settles.
    pub const DROPPED: Self = Self { asleep: false, linear: Vec3::ZERO, angular: Vec3::ZERO };

    /// The v1 blob: `[STATE_VERSION, asleep u8, linear xyz, angular xyz (f32 LE)]`.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut blob = Vec::with_capacity(STATE_LEN);
        blob.extend_from_slice(&[STATE_VERSION, u8::from(self.asleep)]);
        for x in self.linear.to_array().into_iter().chain(self.angular.to_array()) {
            blob.extend_from_slice(&x.to_le_bytes());
        }
        blob
    }

    /// Reads a v1 blob; `None` for another version, a short blob or a
    /// non-finite velocity.
    #[must_use]
    pub fn decode(blob: &[u8]) -> Option<Self> {
        if blob.len() != STATE_LEN || blob[0] != STATE_VERSION {
            return None;
        }
        let f = |i: usize| {
            let at = 2 + i * 4;
            f32::from_le_bytes([blob[at], blob[at + 1], blob[at + 2], blob[at + 3]])
        };
        let (linear, angular) = (Vec3::new(f(0), f(1), f(2)), Vec3::new(f(3), f(4), f(5)));
        (linear.is_finite() && angular.is_finite()).then_some(Self { asleep: blob[1] != 0, linear, angular })
    }
}

/// Collision meshes kept for a way back, counted in triangles: what a mesh holds grows with them.
pub const UNUSED_TRIANGLES: Def<u32> = def!(count "physics.shapes.unused_triangles" = 1_000_000)
    .range(0, 50_000_000)
    .unit(Unit::Count)
    .help("Triangles of collision meshes kept for models no body uses now; over it the ones longest unused go and are read again when needed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live);

/// This module's tunables (a game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&UNUSED_TRIANGLES];

fn kept_triangles(tunables: Option<&Tunables>) -> usize {
    let kept = tunables.and_then(|t| t.id_of(&UNUSED_TRIANGLES).ok().map(|id| t.read(id)));
    kept.unwrap_or(UNUSED_TRIANGLES.default_value()) as usize
}

/// Shape cache key prefix of body shapes (mesh shapes use the bare model path).
const BODY: &str = "body:";
/// Shape cache key prefix of `support.cook` meshes.
const SUPPORT: &str = "support:";

pub(crate) type Key = (WorldspaceId, PlacementId);
type Chunks = Vec<(IVec2, Option<Arc<HeightShape>>)>;

enum ShapeState {
    Loading(Task<Option<ShapeRef>>),
    Ready(Option<ShapeRef>),
}

impl ShapeState {
    /// The triangles of a mesh that only the cache holds; `None`: in use, still loading or no mesh.
    fn unused_triangles(&self) -> Option<usize> {
        match self {
            Self::Ready(Some(ShapeRef::Mesh(m))) if Arc::strong_count(m) == 1 => Some(m.held_triangles()),
            _ => None,
        }
    }
}

struct Pending {
    shape: String,
    placement: Placement,
    /// Bounding radius around the placement's origin, m (`IndexedPlacement::radius`).
    radius: f32,
    item: bool,
    /// An item whose overlay blob says it left awake ([`ItemMotion`]).
    motion: Option<ItemMotion>,
    /// The overlay says it counts as small ([`SMALL_STATE_OWNER`]).
    small: bool,
    /// What it rides ([`crate::rides`]).
    ride: Option<Ride>,
}

/// Streamed placements whose static body is inserted `Kinematic` instead of
/// fixed (a door leaf, a lift), on the same layer. The owner of the moving
/// thing lists the placement at spawn, before the drain puts its body in (the
/// set is read only then: listing a placement whose body is already in does
/// not convert it), moves the body with `PhysicsWorld::set_kinematic_target`
/// and removes the entry when the placement leaves: streaming never clears it.
#[derive(Resource, Default, Debug)]
pub struct KinematicPlacements(HashSet<Key>);

impl KinematicPlacements {
    /// Lists a placement; false if it already was.
    pub fn insert(&mut self, worldspace: &WorldspaceId, id: PlacementId) -> bool {
        self.0.insert((worldspace.clone(), id))
    }

    /// Unlists a placement; false if it was not listed.
    pub fn remove(&mut self, worldspace: &WorldspaceId, id: PlacementId) -> bool {
        self.0.remove(&(worldspace.clone(), id))
    }

    #[must_use]
    pub fn contains(&self, worldspace: &WorldspaceId, id: PlacementId) -> bool {
        self.0.contains(&(worldspace.clone(), id))
    }
}

/// Queued activations, placed bodies, the shape cache and terrain chunks.
#[derive(Resource, Default)]
pub struct PhysicsStreaming {
    pending: HashMap<Key, Pending>,
    order: VecDeque<Key>,
    waiting: HashMap<String, Vec<Key>>,
    shapes: HashMap<String, ShapeState>,
    /// When a body last took each mesh shape ([`Self::clock`]), and whether one left since the last look.
    used: HashMap<String, u64>,
    clock: u64,
    left: bool,
    /// Scaled copies being built, by model + scale.
    scaling: HashMap<String, Task<()>>,
    pub(crate) placed: HashMap<Key, BodyId>,
    pub(crate) rides: Rides,
    /// Items in the world: the pose they went in at (moved = differs).
    items: HashMap<Key, WorldTransform>,
    /// Their placements (coverage freezes write the overlay).
    item_placements: HashMap<Key, Placement>,
    /// Items first seen moved since they went in (the coverage scan, 4 Hz), with the game ms
    /// (`OverlayReset::now_ms`, `None` without one) of that sight: their reset stamp's birth
    /// (`IN15c2`), so a save or an unload later never restarts the window; and the items the
    /// crossing scan looks at (`IN15c3`).
    moved_ms: HashMap<Key, Option<u64>>,
    /// The streaming cell whose Active list holds each item (its activation's, then its
    /// re-homes'): the cell it leaves by ([`rehome_items`]).
    item_cells: HashMap<Key, IVec3>,
    /// Seconds since the last coverage check.
    coverage_s: f32,
    terrain: Terrain,
    /// Predicted cost of one query refresh after a full batch, seconds:
    /// reserved out of the budget.
    refresh_s: f64,
    /// Recent refresh cost per body inserted, seconds (decaying maximum).
    refresh_per_body_s: f64,
    /// Recent cost of one `PhysicsWorld::insert`, statics and items apart,
    /// seconds (decaying maxima): the next insert must fit the budget.
    insert_static_s: f64,
    insert_item_s: f64,
}

#[derive(Default)]
struct Terrain {
    worldspace: Option<WorldspaceId>,
    chunks: HashMap<IVec2, BodyId>,
    /// Wanted, heights not resident: retried when the heights change.
    missing: HashSet<IVec2>,
    task: Option<Task<Chunks>>,
    /// Built, waiting for frame budget.
    ready: Chunks,
    building: HashSet<IVec2>,
}

impl PhysicsStreaming {
    pub fn pending_count(&self) -> usize {
        self.pending.len() + self.terrain.building.len()
    }

    /// Collision meshes held, and the triangles of those no body uses.
    pub fn shape_counts(&self) -> (usize, usize) {
        (self.shapes.len(), self.shapes.values().filter_map(ShapeState::unused_triangles).sum())
    }

    /// Drops the meshes longest without a new body until those no body uses hold at most `keep` triangles. A dropped
    /// one is read again on the task pool when its model comes back.
    fn trim_shapes(&mut self, keep: usize) {
        let mut unused: Vec<(u64, usize, String)> = self
            .shapes
            .iter()
            .filter_map(|(model, state)| Some((self.used.get(model).copied().unwrap_or(0), state.unused_triangles()?, model.clone())))
            .collect();
        let mut held: usize = unused.iter().map(|u| u.1).sum();
        if held <= keep {
            return;
        }
        unused.sort_unstable();
        for (_, triangles, model) in unused {
            if held <= keep {
                break;
            }
            held -= triangles;
            self.used.remove(&model);
            self.shapes.remove(&model);
        }
    }

    pub fn terrain_count(&self) -> usize {
        self.terrain.chunks.len()
    }

    pub fn placed_count(&self) -> usize {
        self.placed.len()
    }

    /// Item bodies in the worlds.
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// Awake items (diagnostics): placement, the pose it went in at, how far
    /// it is from there now, and its linear and angular speed.
    pub fn awake_items(&self, physics: &Physics) -> Vec<(PlacementId, WorldTransform, f32, f32, f32)> {
        let mut out = Vec::new();
        for (key, start) in &self.items {
            let (Some(&id), Some(w)) = (self.placed.get(key), physics.worlds.get(&key.0)) else { continue };
            if w.is_sleeping(id) != Some(false) {
                continue;
            }
            let (Some(pose), Some((v, a))) = (w.pose(id), w.velocity(id)) else { continue };
            if v == Vec3::ZERO && a == Vec3::ZERO && pose.pos == start.pos {
                continue;
            }
            out.push((key.1, *start, start.pos.delta_f32(pose.pos).length(), v.length(), a.length()));
        }
        out
    }

    /// The body of a placement, if it has one.
    pub fn body(&self, worldspace: &WorldspaceId, id: PlacementId) -> Option<BodyId> {
        self.placed.get(&(worldspace.clone(), id)).copied()
    }

    /// The pose an item's body went into the world at (its cell's activation), wherever it is now.
    #[must_use]
    pub fn item_start(&self, worldspace: &WorldspaceId, id: PlacementId) -> Option<WorldTransform> {
        self.items.get(&(worldspace.clone(), id)).copied()
    }

    /// Lists a body the host inserted itself for a placement streaming does not place (its own
    /// spawn path, tests): [`Self::body`] finds it.
    pub fn insert_placed(&mut self, worldspace: &WorldspaceId, id: PlacementId, body: BodyId) {
        let key = (worldspace.clone(), id);
        self.rides.came_by_hand(&key);
        self.placed.insert(key, body);
    }

    /// Whether static collision around `pos` is still streaming in (the
    /// collision-ready gate, physics.md "Streaming"): a streaming cell with
    /// content that the horizontal square of half size `margin` around `pos`
    /// touches is not activated (R0) yet in `scheduler`, or a non-item
    /// placement of `worldspace` whose bounds reach that square was
    /// activated but its body is not in the world yet (shape loading, or
    /// waiting for insert budget).
    ///
    /// Both halves are time-sliced: the scheduler activates a cell's
    /// placements a few per frame and marks the cell active after the last
    /// one, and inserts run under a frame budget. A character must not
    /// simulate where this holds, or it falls through a floor that arrives
    /// a few frames later; items wait the same way, each over its own bounds,
    /// before they go in. Without a scheduler (tests, synthetic worlds) only
    /// the queued statics count. [`CollisionReady`] reads it from systems.
    pub fn collision_loading(&self, scheduler: Option<&Scheduler>, worldspace: &WorldspaceId, pos: WorldPos, margin: f32) -> bool {
        scheduler.is_some_and(|s| !cells_activated(s, worldspace, pos, margin))
            || self.pending.iter().any(|((ws, _), p)| !p.item && ws == worldspace && reaches(p, pos, margin))
    }
}

/// Whether queued static `p`'s bounds reach the horizontal square of half
/// size `margin` around `pos`.
fn reaches(p: &Pending, pos: WorldPos, margin: f32) -> bool {
    let d = pos.delta_f32(p.placement.transform.pos);
    let reach = margin.max(0.0) + p.radius;
    d.x.abs() <= reach && d.z.abs() <= reach
}

/// Whether every streaming cell with content that the horizontal square of
/// half size `margin` around `pos` touches is activated (R0) in `ws`. Unlike
/// [`Scheduler::covers`], cells without content don't hold it up (nothing
/// there to collide with), and a worldspace the scheduler doesn't know
/// (tests, synthetic worlds) counts as activated. One cell lookup per
/// corner: cheap enough per queued item per frame.
fn cells_activated(scheduler: &Scheduler, ws: &WorldspaceId, pos: WorldPos, margin: f32) -> bool {
    let Some(dir) = scheduler.directory(ws) else { return true };
    let m = margin.max(0.0);
    [(-m, -m), (m, -m), (-m, m), (m, m)].into_iter().all(|(dx, dz)| {
        let cell = dir.partition.cell_of(pos.offset(Vec3::new(dx, 0.0, dz)));
        dir.find(cell).is_none() || scheduler.whole_level(ws, cell) >= Level::Active
    })
}

/// The collision-ready gate for systems: [`PhysicsStreaming::collision_loading`]
/// with the world scheduler of [`Streaming`].
#[derive(bevy_ecs::system::SystemParam)]
pub struct CollisionReady<'w> {
    physics: Option<Res<'w, PhysicsStreaming>>,
    streaming: Option<Res<'w, Streaming>>,
}

impl CollisionReady<'_> {
    /// Whether static collision around `pos` in `worldspace` is still
    /// streaming in (see [`PhysicsStreaming::collision_loading`]). False
    /// without physics streaming (nothing would ever come in).
    pub fn loading(&self, worldspace: &WorldspaceId, pos: WorldPos, margin: f32) -> bool {
        let scheduler = self.streaming.as_deref().map(Streaming::scheduler);
        self.physics.as_deref().is_some_and(|s| s.collision_loading(scheduler, worldspace, pos, margin))
    }
}

/// Wraps a placement spawner: R0 activation queues the placement's body
/// (an item's, or with `statics` a static collider), deactivation removes
/// it.
pub struct PhysicsHook {
    pub inner: Arc<dyn PlacementSpawner>,
    /// Non-items get static collision (else only items get bodies).
    pub statics: bool,
}

fn is_item(world: &World, placement: &Placement) -> bool {
    world.get_resource::<PhysicsBodySource>().is_some_and(|b| b.items.is_item(placement))
}

impl PlacementSpawner for PhysicsHook {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        let p = &placement.placement;
        if !is_item(world, p) {
            return self.inner.spawn(world, cx, placement);
        }
        // Items spawn under a pivot that carries the placement's translation
        // and rotation (scale stays on the visuals: LOD ranges read it).
        let origin = p.transform.pos.offset(-cx.local.translation);
        let pivot_local = Transform { translation: cx.local.translation, rotation: cx.local.rotation, scale: Vec3::ONE };
        let pivot = world
            .spawn((
                pivot_local,
                Visibility::Inherited,
                ChildOf(cx.parent),
                ItemPivot { worldspace: cx.worldspace.clone(), id: p.id, origin },
                ItemBase { base: p.base.clone(), model: p.model.as_ref().map(|m| m.as_str().to_owned()) },
            ))
            .id();
        let inner = SpawnCx { parent: pivot, local: Transform::from_scale(cx.local.scale), ..*cx };
        1 + self.inner.spawn(world, &inner, placement)
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        self.inner.needs_model(placement)
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        self.inner.prepare(assets, placement, model)
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.inner.activate(world, cx, placement);
        let mut p = placement.placement.clone();
        let Some(model) = &p.model else { return };
        let item = is_item(world, &p);
        if !item && !self.statics {
            return;
        }
        let key = (cx.worldspace.clone(), p.id);
        remove_placed(world, &key);
        let (mut motion, mut small, mut ride) = (None, false, None);
        if item && let Some(overlay) = world.get_resource::<WorldOverlay>() {
            // Visuals that stayed loaded carry the transform from before a move.
            let overlay = overlay.0.read().expect("overlay lock");
            if overlay.is_removed(p.id) || overlay.is_disabled(p.id) {
                return;
            }
            if let Some((ws, moved)) = overlay.placed(p.id)
                && ws == cx.worldspace
            {
                p.transform = moved.transform;
            }
            motion = overlay.state(p.id, STATE_OWNER).and_then(ItemMotion::decode).filter(|m| !m.asleep);
            small = overlay.state(p.id, SMALL_STATE_OWNER).is_some();
            ride = overlay.state(p.id, RIDES_STATE_OWNER).and_then(Ride::decode);
        }
        let support = !item
            && world.get_resource::<PhysicsBodySource>().is_some_and(|b| b.supports.is_some() && b.items.is_support(cx.worldspace, &p));
        let shape = if item {
            format!("{BODY}{}", model.as_str())
        } else if support {
            format!("{SUPPORT}{}", model.as_str())
        } else {
            model.as_str().to_owned()
        };
        if let Some(mut s) = world.get_resource_mut::<PhysicsStreaming>() {
            if item {
                s.item_cells.insert(key.clone(), cx.cell);
            }
            s.pending.insert(key.clone(), Pending { shape, placement: p, radius: placement.radius, item, motion, small, ride });
            s.order.push_back(key);
        }
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.inner.deactivate(world, cx, placement);
        let key = (cx.worldspace.clone(), placement.placement.id);
        // A reload after a save load discards live poses: the overlay is the loaded one.
        if !cx.discard {
            persist_item(world, &key, &placement.placement);
        }
        remove_placed(world, &key);
    }
}

/// Writes an item that moved since it went in to the overlay (physics.md
/// "Deactivation"): `move_to` its current pose and a `physics` state blob.
fn persist_item(world: &mut World, key: &Key, placement: &Placement) {
    let Some(moved) = moved_item(world, key) else { return };
    let born = stamp_ms(world, key);
    let Some(overlay) = world.get_resource::<WorldOverlay>() else { return };
    let mut overlay = overlay.0.write().expect("overlay lock");
    write_moved(&mut overlay, placement, key, moved, born);
}

/// An item that moved since it went in: its pose and motion now.
struct Moved {
    pose: WorldTransform,
    motion: ItemMotion,
    /// It rode something until somebody took hold of it.
    let_go: bool,
}

/// The pose and motion of an item that moved since it went in.
fn moved_item(world: &World, key: &Key) -> Option<Moved> {
    let s = world.get_resource::<PhysicsStreaming>()?;
    let (Some(&inserted), Some(&id)) = (s.items.get(key), s.placed.get(key)) else { return None };
    let w = world.get_resource::<Physics>().and_then(|p| p.worlds.get(&key.0))?;
    let pose = w.pose(id)?;
    if !has_moved(inserted, pose) {
        return None;
    }
    let rides = s.rides.contains(key);
    if rides && w.kind(id) == Some(BodyKind::Held) {
        return Some(Moved { pose, motion: ItemMotion { asleep: true, ..ItemMotion::DROPPED }, let_go: false });
    }
    let asleep = w.is_sleeping(id).unwrap_or(true);
    let (linear, angular) = w.velocity(id).unwrap_or_default();
    Some(Moved { pose, motion: ItemMotion { asleep, linear, angular }, let_go: rides })
}

/// Moved = more than 1 mm or 1 mrad from the pose it went in at (physics.md "Streaming").
fn has_moved(inserted: WorldTransform, pose: WorldTransform) -> bool {
    inserted.pos.delta(pose.pos).length() > 1e-3 || inserted.rotation.angle_between(pose.rotation) > 1e-3
}

/// The birth of a moved item's reset stamp: when it was first seen moved, else now; `None`
/// without an [`OverlayReset`] (nothing stamps).
fn stamp_ms(world: &World, key: &Key) -> Option<u64> {
    let reset = world.get_resource::<OverlayReset>()?;
    let first = world.get_resource::<PhysicsStreaming>().and_then(|s| s.moved_ms.get(key).copied().flatten());
    Some(first.unwrap_or(reset.now_ms))
}

/// Writes a moved item to `overlay`: `move_to` its pose, its `physics` blob, and (with a clock)
/// its reset stamp born at `born_ms` (world-reactions.md "Reset and persistence", `IN15c2`): a
/// moved object is `Broken` class; one already stamped keeps its class (a spilled item stays
/// `Ephemeral`) with the window restarted at this move. A spawned one without a stamp is pinned
/// (a player put it there) and stays so: a reset would forget it whole, not put it back.
fn write_moved(overlay: &mut PlacementOverlay, placement: &Placement, key: &Key, moved: Moved, born_ms: Option<u64>) {
    overlay.move_to(placement, &Location { worldspace: key.0.clone(), pos: moved.pose.pos }, moved.pose.rotation);
    overlay.set_state(placement.id, STATE_OWNER, moved.motion.encode());
    if moved.let_go {
        overlay.clear_state(placement.id, RIDES_STATE_OWNER);
    }
    if let Some(born) = born_ms {
        let class = overlay.delta(placement.id).map_or(ResetClass::Broken, |d| d.class);
        overlay.mark_change(placement.id, class, born);
    }
}

/// Layers a moving item lands on when a save puts it at rest ([`persist_moved_items`]).
const SAVE_REST_LAYERS: Layer = Layer::WORLD.union(Layer::PROP);

/// Where body `id` lies once dropped straight down from `from` (`PhysicsWorld::rest_below_from`, down to the kill
/// height): how a save puts down what is still in the air. `None`: nothing below.
#[must_use]
pub fn put_down(world: &PhysicsWorld, id: BodyId, from: WorldTransform) -> Option<WorldTransform> {
    #[allow(clippy::cast_possible_truncation, reason = "a fall depth in meters")]
    let depth = (from.pos.to_f64().y - world.kill_height()?).max(0.0) as f32;
    world.rest_below_from(id, from, depth, SAVE_REST_LAYERS)
}

/// Saving (save.md "One path for unload and save"): writes every resident item that moved
/// into `overlay` (a copy of the live one, for the snapshot), as its deactivation would,
/// without removing anything, then puts the save **at rest** (world-reactions.md "Saved at
/// rest", `IN15c2`): no save carries a velocity. A resident item still moving is saved on what
/// is below it (`PhysicsWorld::rest_below`, down to the kill height; nothing below keeps its
/// pose), and every awake `physics` blob in the copy (resident or one that left a cell
/// mid-flight) becomes [`ItemMotion::DROPPED`]: it settles where the save put it. A stream-out
/// keeps its velocities (the live world resumes the flight); a load never replays one.
pub fn persist_moved_items(world: &World, overlay: &mut PlacementOverlay) {
    let Some(s) = world.get_resource::<PhysicsStreaming>() else { return };
    let physics = world.get_resource::<Physics>();
    for (key, placement) in &s.item_placements {
        let Some(mut moved) = moved_item(world, key) else { continue };
        if !moved.motion.asleep {
            let w = physics.and_then(|p| p.worlds.get(&key.0));
            let below = w.zip(s.placed.get(key)).and_then(|(w, &id)| put_down(w, id, moved.pose));
            moved.pose = below.unwrap_or(moved.pose);
            moved.motion = ItemMotion::DROPPED;
        }
        write_moved(overlay, placement, key, moved, stamp_ms(world, key));
    }
    let moving: Vec<PlacementId> = overlay
        .states_of(STATE_OWNER)
        .filter(|(_, blob)| ItemMotion::decode(blob).is_some_and(|m| !m.asleep && m != ItemMotion::DROPPED))
        .map(|(id, _)| id)
        .collect();
    for id in moving {
        overlay.set_state(id, STATE_OWNER, ItemMotion::DROPPED.encode());
    }
}

/// Coverage check period (physics.md "Coverage": 4 Hz) and the margin around
/// a body that must be `Active`, meters.
const COVERAGE_PERIOD_S: f32 = 0.25;
const COVERAGE_MARGIN: f32 = 1.0;

/// Coverage (physics.md "Streaming"): every 0.25 s each awake item checks
/// that the cells around it are `Active`. One that rolled or was thrown out of
/// R0 freezes: its pose goes to the overlay (as on deactivation), its body
/// leaves the world, and its visual stays where it stopped (R1 semantics).
/// Nothing simulates without ground around it. Worldspaces the scheduler
/// doesn't know (tests, synthetic worlds) are always covered.
pub(crate) fn coverage(world: &mut World) {
    let dt = world.get_resource::<Time>().map_or(0.0, Time::delta_secs);
    {
        let Some(mut s) = world.get_resource_mut::<PhysicsStreaming>() else { return };
        s.coverage_s += dt;
        if s.coverage_s < COVERAGE_PERIOD_S || s.items.is_empty() {
            return;
        }
        s.coverage_s = 0.0;
        s.rides.ask_again();
    }
    note_moves(world);
    rehome_items(world);
    let (Some(s), Some(physics), Some(streaming)) =
        (world.get_resource::<PhysicsStreaming>(), world.get_resource::<Physics>(), world.get_resource::<Streaming>())
    else {
        return;
    };
    let scheduler = streaming.scheduler();
    let mut out: Vec<(Key, Placement)> = Vec::new();
    for (key, placement) in &s.item_placements {
        let (Some(&id), Some(w)) = (s.placed.get(key), physics.worlds.get(&key.0)) else { continue };
        if w.is_sleeping(id) != Some(false) || scheduler.directory(&key.0).is_none() {
            continue;
        }
        let Some(pose) = w.pose(id) else { continue };
        if !scheduler.covers(&key.0, pose.pos, COVERAGE_MARGIN, Level::Active) {
            out.push((key.clone(), placement.clone()));
        }
    }
    for (key, placement) in out {
        persist_item(world, &key, &placement);
        remove_placed(world, &key);
    }
}

/// Notes each awake item first seen moved since it went in, with the game ms of that sight
/// ([`PhysicsStreaming`] `moved_ms`: its reset stamp's birth, `IN15c2`, `None` without an
/// [`OverlayReset`]). Runs with the coverage check (4 Hz): a moving item stays awake far longer.
fn note_moves(world: &mut World) {
    let now = world.get_resource::<OverlayReset>().map(|r| r.now_ms);
    let (Some(s), Some(physics)) = (world.get_resource::<PhysicsStreaming>(), world.get_resource::<Physics>()) else { return };
    let first: Vec<Key> = s
        .items
        .iter()
        .filter(|&(key, _)| !s.moved_ms.contains_key(key))
        .filter(|&(key, &inserted)| {
            let (Some(&id), Some(w)) = (s.placed.get(key), physics.worlds.get(&key.0)) else { return false };
            let stirs = w.is_sleeping(id) == Some(false) || w.host(id).is_some();
            stirs && w.pose(id).is_some_and(|pose| has_moved(inserted, pose))
        })
        .map(|(key, _)| key.clone())
        .collect();
    if first.is_empty() {
        return;
    }
    let mut s = world.resource_mut::<PhysicsStreaming>();
    for key in first {
        s.moved_ms.insert(key, now);
    }
}

/// An item whose body stands in another streaming cell than the one listing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ItemCrossing {
    pub worldspace: WorldspaceId,
    pub id: PlacementId,
    pub from: IVec3,
    pub to: IVec3,
}

/// Every moved item whose body (where it rests, rolls or is carried) is in another cell of its
/// worldspace than the one listing it (`partition_of`: each worldspace's streaming partition).
pub(crate) fn item_crossings(world: &World, partition_of: impl Fn(&WorldspaceId) -> Option<Partition>) -> Vec<ItemCrossing> {
    let (Some(s), Some(physics)) = (world.get_resource::<PhysicsStreaming>(), world.get_resource::<Physics>()) else { return Vec::new() };
    let mut found = Vec::new();
    for key in s.moved_ms.keys() {
        let (Some(&from), Some(&id), Some(w)) = (s.item_cells.get(key), s.placed.get(key), physics.worlds.get(&key.0)) else { continue };
        let (Some(partition), Some(pose)) = (partition_of(&key.0), w.pose(id)) else { continue };
        let to = partition.cell_of(pose.pos);
        if to != from {
            found.push(ItemCrossing { worldspace: key.0.clone(), id: key.1, from, to });
        }
    }
    found
}

/// Re-homes each of `found` that `rehome` accepts (`Streaming::rehome`, streaming.md "Re-homing a
/// placement"; world-reactions.md "Holder link wins on stream-out", `IN15c3`): the item's pose,
/// motion and stamp go to the overlay (the cell it is in lists it at its next fetch, its old
/// cell's reload spawns no twin), its [`ItemPivot`] moves under the new cell's near group with
/// its drawn position kept, and the new cell's unload deactivates it, so a crate carried, thrown
/// or rolled out of its cell is never removed with that cell. Into a cell that is only `Near`
/// (`Rehomed::listed` false) the body freezes where it is, as a coverage freeze: nothing
/// simulates outside `Active`. A refusal changes nothing: the next scan asks again.
pub(crate) fn rehome_found_items(
    world: &mut World,
    found: Vec<ItemCrossing>,
    mut rehome: impl FnMut(&WorldspaceId, PlacementId, IVec3, IVec3) -> Option<Rehomed>,
) {
    let mut pivots = world.query::<(Entity, &ItemPivot)>();
    for c in found {
        let key = (c.worldspace.clone(), c.id);
        let Some(placement) = world.get_resource::<PhysicsStreaming>().and_then(|s| s.item_placements.get(&key).cloned()) else { continue };
        let Some(r) = rehome(&c.worldspace, c.id, c.from, c.to) else { continue };
        persist_item(world, &key, &placement);
        if let Some(mut s) = world.get_resource_mut::<PhysicsStreaming>() {
            s.item_cells.insert(key.clone(), c.to);
        }
        let pivot = pivots.iter(world).find(|(_, p)| p.worldspace == c.worldspace && p.id == c.id).map(|(e, _)| e);
        if let Some(mut e) = pivot.and_then(|e| world.get_entity_mut(e).ok())
            && let Some(old) = e.get::<ItemPivot>().map(|p| p.origin)
        {
            if let Some(mut t) = e.get_mut::<Transform>() {
                t.translation = r.local(old.offset(t.translation));
            }
            if let Some(mut p) = e.get_mut::<ItemPivot>() {
                p.origin = r.origin;
            }
            e.insert(ChildOf(r.parent));
        }
        if !r.listed {
            remove_placed(world, &key);
        }
    }
}

/// Re-homes every moved item that crossed into another loaded cell ([`rehome_found_items`]).
fn rehome_items(world: &mut World) {
    let Some(streaming) = world.get_resource::<Streaming>() else { return };
    let scheduler = streaming.scheduler();
    let found = item_crossings(world, |ws| scheduler.directory(ws).map(|d| d.partition));
    if found.is_empty() {
        return;
    }
    world.resource_scope(|world, mut streaming: Mut<Streaming>| {
        rehome_found_items(world, found, |ws, id, from, to| streaming.rehome(ws, id, from, to));
    });
}

fn remove_placed(world: &mut World, key: &Key) {
    let Some(mut s) = world.get_resource_mut::<PhysicsStreaming>() else { return };
    s.pending.remove(key);
    s.items.remove(key);
    s.item_placements.remove(key);
    s.moved_ms.remove(key);
    s.item_cells.remove(key);
    let Some(id) = s.placed.remove(key) else { return };
    s.left = true;
    s.rides.left(key);
    if let Some(mut physics) = world.get_resource_mut::<Physics>()
        && let Some(w) = physics.worlds.get_mut(&key.0)
    {
        w.remove(id);
    }
    if let Some(mut stats) = world.get_resource_mut::<PhysicsStats>() {
        stats.removals += 1;
    }
}

/// Wraps `classes`' spawners with [`PhysicsHook`]: static collision, or an
/// item body for items (call once the spawners are final).
pub fn hook_physics(spawners: &mut PlacementSpawners, classes: &[sf_world::PlacementClass]) {
    hook(spawners, classes, true);
}

/// Wraps `classes`' spawners so that only their items get bodies (e.g.
/// carryable lights among the lights).
pub fn hook_items(spawners: &mut PlacementSpawners, classes: &[sf_world::PlacementClass]) {
    hook(spawners, classes, false);
}

fn hook(spawners: &mut PlacementSpawners, classes: &[sf_world::PlacementClass], statics: bool) {
    for &class in classes {
        spawners.wrap(class, |inner| Arc::new(PhysicsHook { inner, statics }));
    }
}

/// An item's layer by the framework defaults (physics.md "Layers"): `DEBRIS`
/// when light and small, else `PROP`.
fn item_layer(settings: &PhysicsSettings, mass: Option<f32>, shape: &BodyShape, scale: Vec3) -> Layer {
    let extent = ((Vec3::from_array(shape.aabb[1]) - Vec3::from_array(shape.aabb[0])) * scale.abs()).max_element();
    let mass = mass.unwrap_or(f32::MAX);
    if mass < settings.debris_mass && extent < settings.debris_extent { Layer::DEBRIS } else { Layer::PROP }
}

/// Cost assumed for one insert (and one body's share of a refresh) before any
/// was measured, seconds: the first loading frame must not overshoot (P1 spike:
/// 12.7 µs per body inserted at once).
const INSERT_PRIOR_S: f64 = 15e-6;

fn measured(estimate: f64) -> f64 {
    if estimate > 0.0 { estimate } else { INSERT_PRIOR_S }
}

/// Polls shape builds and inserts queued bodies under the frame budget.
#[allow(clippy::needless_pass_by_value, clippy::too_many_lines, clippy::cast_precision_loss, clippy::too_many_arguments)]
pub(crate) fn apply_inserts(
    mut streaming: ResMut<PhysicsStreaming>,
    mut physics: ResMut<Physics>,
    source: Option<Res<PhysicsShapeSource>>,
    bodies: Option<Res<PhysicsBodySource>>,
    settings: Res<PhysicsSettings>,
    mut stats: ResMut<PhysicsStats>,
    world_streaming: Option<Res<Streaming>>,
    kinematic: Res<KinematicPlacements>,
    tunables: Option<Res<Tunables>>,
) {
    let scheduler = world_streaming.as_deref().map(Streaming::scheduler);
    let s = &mut *streaming;
    // Finished shape builds put their placements back at the front of the queue.
    for (model, state) in &mut s.shapes {
        if let ShapeState::Loading(task) = state
            && task.is_finished()
        {
            *state = ShapeState::Ready(block_on(task));
            for key in s.waiting.remove(model).unwrap_or_default().into_iter().rev() {
                s.order.push_front(key);
            }
        }
    }
    // So do finished scaled copies.
    s.scaling.retain(|tag, task| {
        if !task.is_finished() {
            return true;
        }
        for key in s.waiting.remove(tag).unwrap_or_default().into_iter().rev() {
            s.order.push_front(key);
        }
        false
    });
    if s.order.is_empty() {
        // Only with nothing queued: a queued body may be about to take a shape nobody else holds.
        if std::mem::take(&mut s.left) {
            s.trim_shapes(kept_triangles(tunables.as_deref()));
        }
        return;
    }
    let started = Instant::now();
    let budget = f64::from(settings.insert_budget_ms) * 1e-3;
    let mut batch = 0;
    let mut touched: Vec<WorldspaceId> = Vec::new();
    // Statics first, time-sliced: stop while the refresh the inserted bodies
    // need still fits. Then, without a refresh (rapier must add them to its
    // islands in a step first), up to `item_batch` items; their broad-phase
    // work lands in the next step.
    let mut deferred: VecDeque<Key> = VecDeque::new();
    let mut held: Vec<Key> = Vec::new();
    let (mut items_phase, mut items_done, mut inserted) = (false, 0, 0_usize);
    loop {
        let elapsed = started.elapsed().as_secs_f64();
        let next = if items_phase {
            // Time-sliced like the statics: the next item must fit (its insert
            // cost is a decaying maximum). One item per frame always goes in
            // when nothing else did, so items can't starve.
            let fits = elapsed + measured(s.insert_item_s) < budget || inserted == 0;
            (fits && items_done < settings.item_batch).then(|| deferred.pop_front()).flatten()
        } else {
            // At least one static per frame: a refresh estimate over the budget
            // (one slow refresh on a busy machine) must not stall streaming.
            let fits = elapsed + measured(s.insert_static_s) + measured(s.refresh_per_body_s) * ((batch + 1) as f64) < budget;
            (fits || (batch == 0 && inserted == 0)).then(|| s.order.pop_front()).flatten()
        };
        let Some(key) = next else {
            if items_phase {
                break;
            }
            if batch > 0 {
                refresh(&mut physics, &touched, batch, s);
                batch = 0;
            }
            items_phase = true;
            // Each item goes in only once the collision under it is complete:
            // every content cell its bounds touch is activated and no static
            // reaching them is left to insert (`collision_loading`). One put
            // in before the counter or floor under it exists falls through
            // the world, or wakes when that static arrives (the streamed
            // level's collision is complete before its dynamic bodies, as
            // engines attach a cell). Items wait one by one; the rest go in.
            let statics: Vec<(&WorldspaceId, &Pending)> = s.pending.iter().filter(|(_, p)| !p.item).map(|(k, p)| (&k.0, p)).collect();
            let waits = |k: &Key| {
                let Some(item) = s.pending.get(k) else { return false };
                let (pos, r) = (item.placement.transform.pos, item.radius);
                scheduler.is_some_and(|sc| !cells_activated(sc, &k.0, pos, r))
                    || statics.iter().any(|(ws, p)| *ws == &k.0 && reaches(p, pos, r))
            };
            let (wait, go): (VecDeque<Key>, VecDeque<Key>) = deferred.drain(..).partition(|k| waits(k));
            deferred = go;
            held.extend(wait);
            continue;
        };
        let Some(pending) = s.pending.get(&key) else { continue };
        let mut loose = Layer::DEBRIS;
        match s.shapes.get(&pending.shape) {
            Some(ShapeState::Ready(shape)) => {
                let (desc, item) = match shape.clone() {
                    Some(ShapeRef::Body(_)) if pending.item && !items_phase => {
                        deferred.push_back(key);
                        continue;
                    }
                    Some(ShapeRef::Body(body)) if pending.item => {
                        items_done += 1;
                        let p = &pending.placement;
                        let Some(content) = bodies.as_ref().map(|b| b.items.clone()) else { continue };
                        let ItemBody { mass, hold } = content.item_body(&key.0, p, body.volume);
                        let own = if pending.small { Layer::DEBRIS } else { item_layer(&settings, mass, &body, p.transform.scale) };
                        if pending.ride.is_some() {
                            loose = own;
                        }
                        let layer = if pending.ride.is_some() { Layer::DEBRIS } else { own };
                        let shape = ShapeRef::Body(body);
                        // An item that left moving comes back moving, never held
                        // (`hold` is for resting items).
                        let desc = if pending.ride.is_some() {
                            BodyDesc::held(p.transform, shape, layer, mass)
                        } else if pending.motion.is_some() {
                            BodyDesc { ccd: true, kind: BodyKind::Dynamic { asleep: false }, ..BodyDesc::item(p.transform, shape, layer, mass) }
                        } else if hold {
                            BodyDesc::held(p.transform, shape, layer, mass)
                        } else {
                            BodyDesc { ccd: true, ..BodyDesc::item(p.transform, shape, layer, mass) }
                        };
                        let desc = desc.with_surface(content.surface(&key.0, p));
                        (desc, true)
                    }
                    Some(ShapeRef::Mesh(m)) => {
                        // A scale without a cached copy: built on the task pool first.
                        let scale = pending.placement.transform.scale;
                        if !m.has_scale(scale) {
                            let tag = format!("{}@{:?}", pending.shape, scale.to_array().map(f32::to_bits));
                            if !s.scaling.contains_key(&tag) {
                                let task = AsyncComputeTaskPool::get().spawn(async move { m.prepare_scale(scale) });
                                s.scaling.insert(tag.clone(), task);
                            }
                            s.waiting.entry(tag).or_default().push(key);
                            continue;
                        }
                        // A listed placement (a door leaf) moves: kinematic, same layer.
                        let kind = if kinematic.0.contains(&key) { BodyKind::Kinematic } else { BodyKind::Fixed };
                        (BodyDesc::new(kind, pending.placement.transform, ShapeRef::Mesh(m), Layer::STATIC), false)
                    }
                    _ => {
                        s.pending.remove(&key);
                        continue;
                    }
                };
                let removed = s.pending.remove(&key);
                if !item && let Some(p) = &removed {
                    s.clock += 1;
                    s.used.insert(p.shape.clone(), s.clock);
                }
                let t = Instant::now();
                let id = physics.insert(&key.0, &desc);
                let ride = removed.as_ref().and_then(|p| p.ride);
                if let Some(m) = removed.as_ref().and_then(|p| p.motion).filter(|_| ride.is_none())
                    && let Some(w) = physics.world_mut(&key.0)
                {
                    w.set_velocity(id, m.linear, m.angular);
                }
                let cost = t.elapsed().as_secs_f64();
                let estimate = if item { &mut s.insert_item_s } else { &mut s.insert_static_s };
                *estimate = cost.max(*estimate * 0.95);
                inserted += 1;
                if !touched.contains(&key.0) {
                    touched.push(key.0.clone());
                }
                if item {
                    s.items.insert(key.clone(), desc.pose);
                    if let Some(p) = removed {
                        s.item_placements.insert(key.clone(), p.placement);
                    }
                }
                if let Some(w) = physics.world_mut(&key.0) {
                    if let Some(ride) = ride {
                        let host = s.placed.get(&(key.0.clone(), ride.host)).copied();
                        s.rides.came(&key, ride, loose, w, id, host);
                    }
                    s.rides.host_came(&key, w, id, &s.placed);
                }
                s.placed.insert(key, id);
                stats.inserts += 1;
                batch += usize::from(!item);
                if batch >= settings.insert_batch {
                    refresh(&mut physics, &touched, batch, s);
                    batch = 0;
                }
            }
            Some(ShapeState::Loading(_)) => {
                let shape = pending.shape.clone();
                s.waiting.entry(shape).or_default().push(key);
            }
            None => {
                let shape = pending.shape.clone();
                let task = if let Some(path) = shape.strip_prefix(BODY) {
                    bodies.as_ref().map(|b| {
                        let (load, m) = (b.loader.clone(), path.to_owned());
                        AsyncComputeTaskPool::get().spawn(async move { load(&m).map(ShapeRef::Body) })
                    })
                } else if let Some(path) = shape.strip_prefix(SUPPORT) {
                    bodies.as_ref().and_then(|b| b.supports.clone()).map(|load| {
                        let m = path.to_owned();
                        AsyncComputeTaskPool::get()
                            .spawn(async move { load(&m).map(|shape| ShapeRef::Mesh(MeshShape::from_static(&shape))) })
                    })
                } else {
                    source.as_ref().map(|src| {
                        let (src, m) = (src.0.clone(), shape.clone());
                        AsyncComputeTaskPool::get()
                            .spawn(async move { src(&m).map(|shape| ShapeRef::Mesh(MeshShape::from_static(&shape))) })
                    })
                };
                let built = task.map_or(ShapeState::Ready(None), ShapeState::Loading);
                s.shapes.insert(shape.clone(), built);
                s.waiting.entry(shape).or_default().push(key);
            }
        }
    }
    for key in deferred.into_iter().rev().chain(held) {
        s.order.push_front(key);
    }
    stats.insert_ms += started.elapsed().as_secs_f32() * 1e3;
}

/// Refreshes the query structure of `worlds` after `bodies` inserts and
/// updates the cost estimates (a decaying maximum per body: jumps up at
/// once, decays 10 % per refresh).
fn refresh(physics: &mut Physics, worlds: &[WorldspaceId], bodies: usize, s: &mut PhysicsStreaming) {
    if worlds.is_empty() {
        return;
    }
    let started = Instant::now();
    for ws in worlds {
        if let Some(w) = physics.worlds.get_mut(ws) {
            w.refresh_queries();
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let per_body = started.elapsed().as_secs_f64() / bodies.max(1) as f64;
    s.refresh_per_body_s = per_body.max(s.refresh_per_body_s * 0.9);
    s.refresh_s = s.refresh_per_body_s * 8.0;
}

/// Item visuals follow their awake bodies (interpolated); a pose is written
/// only when it changed, so resting items cost no transform propagation.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn follow_items(
    physics: Res<Physics>,
    streaming: Res<PhysicsStreaming>,
    time: Res<Time<Fixed>>,
    mut pivots: Query<(&ItemPivot, &mut Transform)>,
) {
    if streaming.items.is_empty() {
        return;
    }
    let alpha = time.overstep_fraction();
    for (pivot, mut t) in &mut pivots {
        let key = (pivot.worldspace.clone(), pivot.id);
        let (Some(id), Some(w)) = (streaming.placed.get(&key), physics.worlds.get(&pivot.worldspace)) else { continue };
        if !streaming.items.contains_key(&key) {
            continue;
        }
        // Carried items are redrawn in holder space in `PostUpdate` (`follow_held`).
        let Some(pose) = w.pose_at(*id, alpha) else { continue };
        set_pivot(pivot, &pose, &mut t);
    }
}

fn set_pivot(pivot: &ItemPivot, pose: &WorldTransform, t: &mut Mut<Transform>) {
    let translation = pivot.origin.delta_f32(pose.pos);
    if t.translation != translation || t.rotation != pose.rotation {
        t.translation = translation;
        t.rotation = pose.rotation;
    }
}

/// Carried items' visuals follow their holder-space poses (this frame's
/// [`crate::HeldPoses`], `PostUpdate` after the camera).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn follow_held(
    physics: Res<Physics>,
    streaming: Res<PhysicsStreaming>,
    held: Res<crate::HeldPoses>,
    mut pivots: Query<(&ItemPivot, &mut Transform)>,
) {
    if held.0.is_empty() || streaming.items.is_empty() {
        return;
    }
    for (pivot, mut t) in &mut pivots {
        if physics.worlds.active() != Some(&pivot.worldspace) {
            continue;
        }
        let key = (pivot.worldspace.clone(), pivot.id);
        let Some(id) = streaming.placed.get(&key) else { continue };
        let rides = || {
            let w = physics.worlds.get(&key.0)?;
            Some(w.place_on_host(*id)?.on(held.0.get(&w.host(*id)?)?))
        };
        let Some(pose) = held.0.get(id).copied().or_else(rides) else { continue };
        set_pivot(pivot, &pose, &mut t);
    }
}

/// Heightfield chunks over the active worldspace's R0 cells.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
pub(crate) fn terrain_chunks(
    mut streaming: ResMut<PhysicsStreaming>,
    mut physics: ResMut<Physics>,
    active: Res<ActiveWorldspace>,
    scheduler: Option<Res<Streaming>>,
    heights: Option<Res<TerrainHeightsMap>>,
    settings: Res<PhysicsSettings>,
    mut stats: ResMut<PhysicsStats>,
) {
    let s = &mut *streaming;
    let reserve = s.refresh_s;
    let t = &mut s.terrain;
    let heights_changed = heights.as_ref().is_some_and(DetectChanges::is_changed);
    // Leaving a worldspace drops its chunks.
    if t.worldspace != active.0 {
        if let Some(w) = t.worldspace.as_ref().and_then(|ws| physics.worlds.get_mut(ws)) {
            for (_, id) in t.chunks.drain() {
                w.remove(id);
            }
        }
        t.chunks.clear();
        t.missing.clear();
        t.worldspace.clone_from(&active.0);
    }
    let Some(ws) = active.0.clone() else { return };
    let field = heights.as_ref().and_then(|h| h.0.get(&ws)).filter(|_| settings.terrain);
    let chunk = f64::from(settings.terrain_chunk);
    let Some(scheduler) = scheduler.as_ref().map(|s| s.scheduler()) else { return };
    let mut wanted = HashSet::new();
    if field.is_some()
        && let Some(Partition::Grid { .. }) = scheduler.directory(&ws).map(|d| d.partition)
        && let Some(dir) = scheduler.directory(&ws)
    {
        let extent = f64::from(dir.partition.cell_extent().unwrap_or(128.0));
        for (cell, level) in scheduler.resident(&ws) {
            if level < Level::Active {
                continue;
            }
            let min = dir.partition.cell_origin(cell).to_f64();
            let (x0, z0) = ((min.x / chunk).floor() as i32, (min.z / chunk).floor() as i32);
            let (x1, z1) = (((min.x + extent) / chunk).ceil() as i32, ((min.z + extent) / chunk).ceil() as i32);
            for x in x0..x1 {
                for z in z0..z1 {
                    wanted.insert(IVec2::new(x, z));
                }
            }
        }
    }
    // Removals now.
    let w = physics.worlds.get_mut(&ws);
    if let Some(w) = w {
        t.chunks.retain(|c, id| {
            let keep = wanted.contains(c);
            if !keep {
                w.remove(*id);
                stats.removals += 1;
            }
            keep
        });
    }
    t.missing.retain(|c| wanted.contains(c));
    if heights_changed {
        t.missing.clear();
    }
    // Finished builds → bodies, in the frame budget the statics left.
    if let Some(task) = t.task.take_if(|task| task.is_finished()) {
        t.ready.extend(block_on(task));
    }
    if !t.ready.is_empty() {
        let started = Instant::now();
        let budget = f64::from((settings.insert_budget_ms - stats.insert_ms).max(0.05)) * 1e-3;
        while started.elapsed().as_secs_f64() + reserve < budget {
            let Some((c, shape)) = t.ready.pop() else { break };
            t.building.remove(&c);
            if !wanted.contains(&c) || t.chunks.contains_key(&c) {
                continue;
            }
            let Some(shape) = shape else {
                t.missing.insert(c);
                continue;
            };
            let center = DVec3::new((f64::from(c.x) + 0.5) * chunk, 0.0, (f64::from(c.y) + 0.5) * chunk);
            let pose = WorldTransform { pos: WorldPos::from_f64(center), ..WorldTransform::IDENTITY };
            let desc = BodyDesc::fixed(pose, ShapeRef::Heightfield(shape), Layer::TERRAIN);
            let id = physics.insert(&ws, &desc);
            t.chunks.insert(c, id);
            stats.inserts += 1;
        }
        if let Some(w) = physics.worlds.get_mut(&ws) {
            w.refresh_queries();
        }
        stats.insert_ms += started.elapsed().as_secs_f32() * 1e3;
    }
    // Start the next build: a batch of the nearest missing chunks.
    let (Some(field), None, true) = (field, t.task.as_ref(), t.ready.is_empty()) else { return };
    let mut todo: Vec<IVec2> =
        wanted.iter().filter(|c| !t.chunks.contains_key(c) && !t.missing.contains(c) && !t.building.contains(c)).copied().collect();
    if todo.is_empty() {
        return;
    }
    let focus = physicsfocus_chunk(&physics, &ws, chunk);
    todo.sort_by_key(|c| (*c - focus).length_squared());
    todo.truncate(16);
    t.building.extend(todo.iter().copied());
    let (field, spacing, size) = (field.clone(), settings.terrain_spacing, settings.terrain_chunk);
    t.task = Some(AsyncComputeTaskPool::get().spawn(async move { build_chunks(&field, &todo, size, spacing) }));
}

/// The chunk at the world's anchor (build order: nearest first).
#[allow(clippy::cast_possible_truncation)]
fn physicsfocus_chunk(physics: &Physics, ws: &WorldspaceId, chunk: f64) -> IVec2 {
    let p = physics.worlds.get(ws).map_or(DVec3::ZERO, |w| w.anchor().to_f64());
    IVec2::new((p.x / chunk).floor() as i32, (p.z / chunk).floor() as i32)
}

/// Heightfields for `chunks`; `None` where any sample isn't resident.
fn build_chunks(field: &TerrainHeights, chunks: &[IVec2], size: f32, spacing: f32) -> Chunks {
    let rect_size = Vec2::splat(size);
    chunks
        .iter()
        .map(|&c| {
            let min = WorldPos::from_f64(DVec3::new(f64::from(c.x) * f64::from(size), 0.0, f64::from(c.y) * f64::from(size)));
            let rect = WorldRect { min, size: rect_size };
            let (nx, nz) = rect.sample_count(spacing);
            let mut out = vec![0.0; nx * nz];
            let missing = field.sample_rect(rect, spacing, &mut out);
            let shape = (missing == 0 && nx == nz).then(|| HeightShape::new(nx, spacing, &out)).flatten();
            (c, shape)
        })
        .collect()
}

#[cfg(test)]
mod pinned_tests {
    use sf_world::{PlacementClass, PlacementFlags, RecordRef};

    use super::*;

    /// A spawned item without a reset stamp (a player put it there) that rolled gets none: a reset would delete it.
    #[test]
    fn a_moved_pinned_item_is_never_stamped() {
        let ws = WorldspaceId::new("test");
        let mut placement = Placement {
            id: PlacementId(0),
            base: RecordRef::new("ITEM", "cup"),
            model: None,
            transform: WorldTransform::IDENTITY,
            class: PlacementClass::Dynamic,
            flags: PlacementFlags::empty(),
        };
        let mut overlay = PlacementOverlay::default();
        placement.id = overlay.spawn(ws.clone(), placement.clone());
        let moved = || Moved { pose: WorldTransform::IDENTITY, motion: ItemMotion::DROPPED, let_go: false };
        write_moved(&mut overlay, &placement, &(ws.clone(), placement.id), moved(), Some(5));
        assert_eq!(overlay.delta(placement.id), None);
        placement.id = PlacementId(9);
        write_moved(&mut overlay, &placement, &(ws, placement.id), moved(), Some(5));
        assert_eq!(overlay.delta(placement.id).map(|d| d.class), Some(ResetClass::Broken), "an authored one is");
    }
}
