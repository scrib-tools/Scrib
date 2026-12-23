//! `AI12e2`: the crossing host against a real `Streaming` (`WorldStreamingPlugin` over an
//! in-memory index of an exterior and an interior, the actor class spawner wrapped in
//! `ActorPoseHook`, as `crossing_wiring_tests.rs` and `bodiless_spawn_tests.rs`), with the
//! bodiless chain after it (`follow_bodiless`, `spawn_bodiless`): an `AiLinkCrossed` for a body in
//! the exterior's Active cell leaves no body there; an unloaded interior keeps it tier 0 at the
//! arrival, an Active one gives it exactly one body; the exterior's reload spawns no twin. The
//! view side (a seen end holds the cross) is `cross_goto_tests.rs`'.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin, Update};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, IVec3, Quat, Vec3};
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use bevy_time::TimePlugin;
use sf_ai_bevy::{AiActor, AiBodilessStats, AiLinkCrossed, AiLogical};
use sf_character_bevy::CharacterPlacement;
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::{ActorKey, GameInstant};
use sf_nav::{GridBackend, GridCell, GridConfig, LinkSide, PolyFlags};
use sf_nav_bevy::NavMeshes;
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{
    IndexParams, IndexedPlacement, Level, LinkId, Location, MemoryIndex, Partition, Placement, PlacementClass, PlacementFlags, PlacementId,
    RecordRef, RingConfig, RingRadii, SchedulerConfig, WorldspaceId,
};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingAnchor, StreamingConfig, StreamingSystems,
    WorldIndexSource, WorldOverlay, WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};

use super::{LinkCrossStats, cross_bodies};
use crate::bodiless::{BodilessSpawns, follow_bodiless, spawn_bodiless};
use crate::crossing::BodyCell;
use crate::logical::Tier0Transitions;
use crate::poses::{ActorPoseHook, ResidentActors};
use crate::walkers::ActorSpace;

pub(crate) const PARTITION: Partition = Partition::STREAMING;
/// The walker, indexed in the exterior at x = 124 m (its door's front).
pub(crate) const ID: PlacementId = PlacementId(42);
pub(crate) const HOME_X: f64 = 124.0;
/// A stander that gives the interior its cell.
const FILLER: PlacementId = PlacementId(50);
/// Anchor x with no exterior content within any ring.
pub(crate) const AWAY_X: f64 = 5000.0;

pub(crate) fn outside() -> WorldspaceId {
    mw_world::ids::exterior()
}

pub(crate) fn inside() -> WorldspaceId {
    WorldspaceId::new("test_interior")
}

pub(crate) fn out_at(x: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, 0.0, 60.0))
}

/// The interior end of the door: 4 m into the room.
pub(crate) fn arrive() -> Location {
    Location::new(inside(), WorldPos::from_f64(DVec3::new(4.0, 0.0, 4.0)))
}

fn actor(id: PlacementId, pos: WorldPos) -> Placement {
    Placement {
        id,
        base: RecordRef::new("NPC_", "test_npc"),
        model: None,
        transform: WorldTransform { pos, rotation: Quat::from_rotation_y(0.7), scale: Vec3::ONE },
        class: PlacementClass::Actor,
        flags: PlacementFlags::empty(),
    }
}

/// What the spawner was handed: the worldspace and cell.
#[derive(Component, Clone, Debug)]
struct SpawnedAt {
    worldspace: WorldspaceId,
    cell: IVec3,
}

/// The actor class's inner spawner: a body as `attach` leaves one (its `AiActor`, a mover on the
/// placement, its `BodyCell`, under `cx.parent` at `cx.local`).
struct Bodies;

impl PlacementSpawner for Bodies {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        let origin = PARTITION.cell_origin(cx.cell);
        world.spawn((
            CharacterPlacement(p.placement.id),
            AiActor(ActorKey(p.placement.id.0)),
            Mover::new(p.placement.transform.pos, 0.0, MoverParams::default(), origin),
            cx.local,
            ActorSpace(cx.worldspace.clone()),
            BodyCell { worldspace: cx.worldspace.clone(), cell: cx.cell },
            SpawnedAt { worldspace: cx.worldspace.clone(), cell: cx.cell },
            ChildOf(cx.parent),
        ));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
}

/// A flat walkable grid over the interior's x 0-39, z 0-39 (cell size 1 m), at y = 0.
fn navmesh() -> NavMeshes {
    let mut backend = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 40 }).unwrap();
    let row = ".".repeat(40);
    let rows: Vec<&str> = (0..40).map(|_| row.as_str()).collect();
    backend
        .insert_rows(&inside(), mw_bake::nav::HUMANOID, 0.5, &rows, |c| {
            (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK))
        })
        .unwrap();
    NavMeshes(Box::new(backend))
}

pub(crate) struct Scene {
    pub(crate) app: App,
    /// The exterior's visual and gameplay anchors.
    pub(crate) outside: [Entity; 2],
    /// The walker's cell.
    a: IVec3,
}

fn index_of(ws: WorldspaceId, params: &IndexParams, placements: Vec<Placement>, index: &mut MemoryIndex) {
    let (pages, _) = sf_world::build_pages(params, placements, &|_| None);
    let directory = sf_world::build_directory(ws, params, &pages);
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
}

/// The streaming app with both worldspaces indexed, the exterior's anchors on the walker (its
/// cell Active), the interior's anchors at the arrival when `interior_active`, and the host then
/// the bodiless chain, as the game orders them (`cross_bodies` after the drive, the chain on the
/// next tick's step).
fn scene(interior_active: bool) -> Scene {
    scene_with(interior_active, &[])
}

/// [`scene`] with more people in the exterior, each at its x.
pub(crate) fn scene_with(interior_active: bool, more: &[(PlacementId, f64)]) -> Scene {
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let mut index = MemoryIndex::new();
    let mut people = vec![actor(ID, out_at(HOME_X))];
    people.extend(more.iter().map(|(id, x)| actor(*id, out_at(*x))));
    index_of(outside(), &params, people, &mut index);
    index_of(inside(), &params, vec![actor(FILLER, WorldPos::from_f64(DVec3::new(2.0, 0.0, 2.0)))], &mut index);

    let ring = RingRadii::new(20.0, 30.0);
    let rings = RingConfig { active: ring, near: ring, far: RingRadii::new(100.0, 120.0), ..RingConfig::default() };
    let config = StreamingConfig { scheduler: SchedulerConfig { rings, ..SchedulerConfig::default() }, ..StreamingConfig::default() };
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, AssetPlugin::default(), MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins((WorldStreamingPlugin { config }, TunablesPlugin))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(outside())))
        .insert_resource(GameClock::new(GameInstant::ZERO, 1.0))
        .insert_resource(navmesh())
        .add_message::<AiLinkCrossed>()
        .init_resource::<ResidentActors>()
        .init_resource::<AiLogical>()
        .init_resource::<Tier0Transitions>()
        .init_resource::<BodilessSpawns>()
        .init_resource::<AiBodilessStats>()
        .init_resource::<LinkCrossStats>()
        .add_systems(Update, (cross_bodies, follow_bodiless, spawn_bodiless).chain().after(StreamingSystems::Transition));
    app.finish();
    app.cleanup();
    let mut spawners = PlacementSpawners::default();
    spawners.set(PlacementClass::Actor, Arc::new(ActorPoseHook(Arc::new(Bodies))));
    app.insert_resource(spawners);

    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &outside()).root;
    let (cell, transform) = to_grid(out_at(HOME_X));
    let visual = app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root))).id();
    let gameplay = app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root))).id();
    if interior_active {
        let root = WorldspaceRegistry::ensure_in(app.world_mut(), &inside()).root;
        let (cell, transform) = to_grid(arrive().pos);
        app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), ChildOf(root)));
        app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root)));
    }
    app.world_mut().resource_mut::<Streaming>().begin_burst();
    settle_steady(&mut app);
    Scene { app, outside: [visual, gameplay], a: PARTITION.cell_of(out_at(HOME_X)) }
}

/// Frames until streaming stayed idle for 10 in a row (async IO needs real time).
pub(crate) fn settle_steady(app: &mut App) {
    let mut idle = 0;
    for frame in 0..20_000 {
        app.update();
        idle = if frame > 3 && app.world().resource::<Streaming>().is_idle() { idle + 1 } else { 0 };
        if idle >= 10 {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("streaming never stayed idle");
}

pub(crate) fn move_outside_anchors(s: &mut Scene, x: f64) {
    for anchor in s.outside {
        s.app.world_mut().entity_mut(anchor).insert(to_grid(out_at(x)));
    }
    settle_steady(&mut s.app);
}

fn level_outside(s: &Scene) -> Level {
    s.app.world().resource::<Streaming>().scheduler().level(&outside(), s.a)
}

fn level_inside(s: &Scene) -> Level {
    s.app.world().resource::<Streaming>().scheduler().level(&inside(), PARTITION.cell_of(arrive().pos))
}

/// Every entity carrying placement `ID`'s `CharacterPlacement`.
fn bodies(s: &mut Scene) -> Vec<Entity> {
    let world = s.app.world_mut();
    world.query::<(Entity, &CharacterPlacement)>().iter(world).filter(|(_, p)| p.0 == ID).map(|(e, _)| e).collect()
}

fn the_body(s: &mut Scene) -> Entity {
    let found = bodies(s);
    assert_eq!(found.len(), 1, "exactly one entity for the placement: {found:?}");
    found[0]
}

fn cross(s: &mut Scene, entity: Entity) {
    let m = AiLinkCrossed { entity, key: Some(ActorKey(ID.0)), link: LinkId(7), side: LinkSide::A, arrive: arrive() };
    s.app.world_mut().resource_mut::<Messages<AiLinkCrossed>>().write(m);
}

fn host(s: &Scene) -> LinkCrossStats {
    *s.app.world().resource::<LinkCrossStats>()
}

fn overlay_placed(s: &Scene) -> Option<(WorldspaceId, WorldPos)> {
    let overlay = s.app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner);
    overlay.placed(ID).map(|(w, p)| (w.clone(), p.transform.pos))
}

#[test]
fn a_crossing_into_an_unloaded_interior_leaves_a_tier_zero_actor_and_no_twin() {
    let mut s = scene(false);
    assert_eq!(level_outside(&s), Level::Active);
    assert_eq!(level_inside(&s), Level::Unloaded, "nobody near the interior");
    let body = the_body(&mut s);

    // A crossing the host cannot move (no placement on the entity) changes nothing.
    let stray = s.app.world_mut().spawn_empty().id();
    cross(&mut s, stray);
    s.app.update();
    assert_eq!(host(&s), LinkCrossStats { moved: 0, unmoved: 1 });
    assert_eq!(the_body(&mut s), body);

    cross(&mut s, body);
    s.app.update();
    assert_eq!(host(&s), LinkCrossStats { moved: 1, unmoved: 1 });
    assert!(bodies(&mut s).is_empty(), "the body left the exterior");
    let state = s.app.world().resource::<AiLogical>().get(ActorKey(ID.0)).cloned().expect("demoted");
    assert_eq!(state.pos, arrive(), "tier 0 at the arrival");
    assert_eq!(overlay_placed(&s), Some((inside(), arrive().pos)), "the overlay holds it inside");
    let kept = s.app.world().resource::<ResidentActors>().kept_placement(ID).map(|(w, p)| (w.clone(), p.transform.pos));
    assert_eq!(kept, Some((inside(), arrive().pos)), "kept at the arrival");

    // The exterior unloads and loads again: its list no longer spawns the walker.
    move_outside_anchors(&mut s, AWAY_X);
    assert_ne!(level_outside(&s), Level::Active);
    move_outside_anchors(&mut s, HOME_X);
    assert_eq!(level_outside(&s), Level::Active);
    assert!(bodies(&mut s).is_empty(), "no twin from the exterior's reload");
    assert!(s.app.world().resource::<AiLogical>().contains(ActorKey(ID.0)), "still tier 0");
    assert_eq!(s.app.world().resource::<AiBodilessStats>().spawned, 0, "the interior is not loaded");
}

#[test]
fn a_crossing_into_an_active_interior_gives_exactly_one_body_there() {
    let mut s = scene(true);
    assert_eq!((level_outside(&s), level_inside(&s)), (Level::Active, Level::Active));
    let body = the_body(&mut s);
    assert_eq!(s.app.world().get::<SpawnedAt>(body).unwrap().worldspace, outside());

    cross(&mut s, body);
    let mut appeared = None;
    for frame in 0..10 {
        s.app.update();
        assert!(s.app.world().get_entity(body).is_err(), "frame {frame}: the exterior body is gone");
        if !bodies(&mut s).is_empty() {
            appeared = Some(frame);
            break;
        }
    }
    assert!(appeared.is_some(), "no body appeared inside");
    let inner = the_body(&mut s);
    let spawned = s.app.world().get::<SpawnedAt>(inner).unwrap().clone();
    assert_eq!((spawned.worldspace, spawned.cell), (inside(), PARTITION.cell_of(arrive().pos)), "spawned into the interior");
    for _ in 0..10 {
        s.app.update();
    }
    assert_eq!(the_body(&mut s), inner, "exactly one body, no twin");
    assert_eq!(host(&s), LinkCrossStats { moved: 1, unmoved: 0 });
    assert_eq!(s.app.world().resource::<AiBodilessStats>().spawned, 1);
}
