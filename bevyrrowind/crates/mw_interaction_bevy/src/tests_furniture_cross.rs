//! IN6: a chair carried over a streaming cell border, over the real streaming runtime (`WorldStreamingPlugin` on an
//! in-memory index, as `mw_walkers_bevy`'s crossing tests): put down or still held, it stays when the cell it came from
//! unloads, and leaves with the cell it is in. Drawn by its cell's static scene at first, as outdoors, or as an entity.

use std::collections::HashSet;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin, UntypedHandle};
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Vec3};
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::{GlobalTransform, Transform};
use glam::{DVec3, Quat};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::SlotRef;
use sf_interaction_bevy::{Furniture, FurniturePivot, InteractionIndex, LoosenFurniture, PieceState, home};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{CarryInput, Holder, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordId};
use sf_world::{
    IndexParams, IndexedPlacement, Level, MemoryIndex, Partition, PlacementClass, PlacementId, RingConfig, RingRadii, SchedulerConfig, WorldspaceId,
};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActivateCx, ActiveWorldspace, CellScene, PlacementSpawner, PlacementSpawners, SceneCellCx, SceneCells, SpawnCx, StreamCell, Streaming,
    StreamingAnchor, StreamingConfig, WorldIndexSource, WorldOverlay, WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};

use crate::FurnitureDefs;
use crate::index::FurnitureHook;
use crate::tests::{chair_def, placement};

const PARTITION: Partition = Partition::STREAMING;
const CHAIR: PlacementId = PlacementId(90);
const CHAIR_RECORD: &str = "furn_com_r_chair_01";
/// Half the chair's box, and how high its centre is on the floor.
const HALF: Vec3 = Vec3::new(0.25, 0.45, 0.25);
/// 4 m west of the border of the cells `A` and `B` (x = 128 m), and where it is carried to.
const HOME_X: f64 = 124.0;
const OVER_X: f64 = 131.0;
/// What keeps `B` loaded without the chair.
const FILLERS: [(PlacementId, f64); 2] = [(PlacementId(91), 156.0), (PlacementId(92), 200.0)];
/// Where the anchors stand: both cells loaded; `A` too far; `A` alone; nothing near.
const BORDER_X: f64 = 140.0;
const IN_B_X: f64 = 200.0;
const IN_A_X: f64 = 110.0;
const AWAY_X: f64 = 5000.0;

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn at(x: f64, y: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, y, 60.0))
}

/// Draws nothing, and gives each placement a box body in R0, as the physics hook does.
struct Boxes;

impl PlacementSpawner for Boxes {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        world.spawn((cx.local, ChildOf(cx.parent)));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, p: &IndexedPlacement) {
        let desc = BodyDesc::fixed(p.placement.transform, ShapeRef::Box(HALF), Layer::STATIC);
        let body = world.resource_mut::<Physics>().insert(cx.worldspace, &desc);
        world.resource_mut::<PhysicsStreaming>().insert_placed(cx.worldspace, p.placement.id, body);
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, p: &IndexedPlacement) {
        let body = world.resource::<PhysicsStreaming>().body(cx.worldspace, p.placement.id).expect("activated");
        assert!(world.resource_mut::<Physics>().world_mut(cx.worldspace).expect("a world").remove(body));
    }
}

/// A static scene that draws the chair where the index has it.
struct Scene(Arc<HashSet<PlacementId>>);

impl CellScene for Scene {
    fn acquire(&self, _: &World, _: &WorldspaceId, _: IVec3) -> Option<UntypedHandle> {
        None
    }
    fn ready(&self, _: &World, _: &WorldspaceId, _: IVec3) -> bool {
        true
    }
    fn covered(&self, _: &World, _: &WorldspaceId, cell: IVec3, _: &[PlacementId]) -> Option<Arc<HashSet<PlacementId>>> {
        (cell == cell_a()).then(|| self.0.clone())
    }
    fn upload(&self, _: &mut World, _: &SceneCellCx<'_>) -> u64 {
        0
    }
    fn release(&self, _: &mut World, _: &WorldspaceId, _: IVec3) {}
}

fn cell_a() -> IVec3 {
    PARTITION.cell_of(at(HOME_X, 0.45))
}

fn cell_b() -> IVec3 {
    PARTITION.cell_of(at(OVER_X, 0.45))
}

struct Lab {
    app: App,
    anchors: [Entity; 2],
    holder: Entity,
}

/// The chair in `A` 1.2 m east of a carrier who looks east, a floor under everything, the anchor at `x`.
fn lab(scene: bool, x: f64) -> Lab {
    assert_ne!(cell_a(), cell_b());
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let placed = |id, record: &str, x| placement(id, record, at(x, 0.45).to_f64(), Quat::IDENTITY).placement;
    let all = std::iter::once(placed(CHAIR, CHAIR_RECORD, HOME_X)).chain(FILLERS.iter().map(|(id, x)| placed(*id, "filler", *x)));
    let (pages, _) = sf_world::build_pages(&params, all, &|_| None);
    let directory = sf_world::build_directory(ws(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    let ring = RingRadii::new(20.0, 30.0);
    let rings = RingConfig { active: ring, near: ring, far: RingRadii::new(100.0, 120.0), ..RingConfig::default() };
    let config = StreamingConfig { scheduler: SchedulerConfig { rings, ..SchedulerConfig::default() }, ..StreamingConfig::default() };

    let mut db = RecordDb::new();
    crate::tests_object_use::apply(&mut db);
    let mut app = crate::tests_object_use::rebuilt(&db);
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, AssetPlugin::default(), MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins((WorldStreamingPlugin { config }, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws())));
    if scene {
        app.insert_resource(SceneCells(Some(Arc::new(Scene(Arc::new(HashSet::from([CHAIR])))))));
    }
    app.finish();
    app.cleanup();
    app.world_mut().resource_mut::<FurnitureDefs>().0.insert(RecordId::new(CHAIR_RECORD), chair_def());
    let mut spawners = PlacementSpawners::default();
    spawners.set(PlacementClass::Static, Arc::new(FurnitureHook(Arc::new(Boxes))));
    app.insert_resource(spawners);
    let floor = WorldTransform { pos: at(HOME_X, -0.5), ..WorldTransform::IDENTITY };
    let floor = BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(200.0, 0.5, 20.0)), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(&ws(), &floor);

    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let (cell, transform) = to_grid(at(x, 0.0));
    let visual = app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root))).id();
    let gameplay = app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root))).id();
    let (cell, transform) = to_grid(at(HOME_X - 1.2, 1.6));
    let look = transform.with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
    let holder = app.world_mut().spawn((cell, look, Holder::new(HolderLimits::default()))).id();
    let mut lab = Lab { app, anchors: [visual, gameplay], holder };
    lab.app.world_mut().resource_mut::<Streaming>().begin_burst();
    lab.settle();
    lab
}

impl Lab {
    /// Frames until streaming stayed idle for 10 in a row (its IO needs real time).
    fn settle(&mut self) {
        let mut idle = 0;
        for frame in 0..20_000 {
            self.app.update();
            idle = if frame > 3 && self.app.world().resource::<Streaming>().is_idle() { idle + 1 } else { 0 };
            if idle >= 10 {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("streaming never stayed idle");
    }

    fn walk_to(&mut self, x: f64) {
        for anchor in self.anchors {
            self.app.world_mut().entity_mut(anchor).insert(to_grid(at(x, 0.0)));
        }
        self.settle();
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn levels(&self) -> (Level, Level) {
        let s = self.app.world().resource::<Streaming>().scheduler();
        (s.level(&ws(), cell_a()), s.level(&ws(), cell_b()))
    }

    fn body(&self) -> BodyId {
        self.app.world().resource::<PhysicsStreaming>().body(&ws(), CHAIR).expect("a body")
    }

    /// Where the chair's body stands; `None`: it left the world.
    fn stands(&self) -> Option<WorldPos> {
        self.app.world().resource::<Physics>().world(&ws())?.pose(self.body()).map(|p| p.pos)
    }

    /// The chair's pivots: the streaming cell each hangs under and where it is drawn.
    fn drawn(&mut self) -> Vec<(IVec3, WorldPos)> {
        let world = self.app.world_mut();
        let pivots: Vec<(Entity, WorldPos)> = world
            .query::<(Entity, &FurniturePivot, &Transform)>()
            .iter(world)
            .filter(|(_, p, _)| p.id == CHAIR)
            .map(|(e, p, t)| (e, p.origin.offset(t.translation)))
            .collect();
        pivots
            .into_iter()
            .map(|(e, pos)| {
                let up: Vec<Entity> = std::iter::successors(Some(e), |e| world.get::<ChildOf>(*e).map(ChildOf::parent)).collect();
                let cell = up.iter().find_map(|e| world.get::<StreamCell>(*e)).expect("under a cell").cell;
                assert!(up.iter().all(|e| world.get::<GlobalTransform>(*e).is_some()), "drawn");
                (cell, pos)
            })
            .collect()
    }

    fn piece(&self) -> Option<(IVec3, PieceState)> {
        self.app.world().resource::<Furniture>().get(CHAIR).map(|p| (p.cell, p.state))
    }

    fn overlay_has(&self) -> Option<WorldPos> {
        self.app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner).placed(CHAIR).map(|(_, p)| p.transform.pos)
    }

    /// Loosens the chair, grabs it and carries it to [`OVER_X`].
    fn carry_over(&mut self) {
        self.app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
        self.frames(3);
        let (holder, body) = (self.holder, self.body());
        self.app.world_mut().write_message(CarryInput::GrabBody { holder, body });
        self.frames(3);
        assert_eq!(self.held(), Some(body));
        for _ in 0..180 {
            self.app.world_mut().get_mut::<Transform>(holder).expect("the holder").translation.x += 7.0 / 180.0;
            self.app.update();
        }
        self.frames(60);
        assert_eq!(self.held(), Some(body), "still in the hands");
        assert!(self.stands().is_some_and(|p| PARTITION.cell_of(p) == cell_b()), "{:?}", self.stands());
    }

    fn held(&self) -> Option<BodyId> {
        self.app.world().get::<Holder>(self.holder).expect("the holder").carrier.held()
    }

    fn put_down(&mut self) {
        let holder = self.holder;
        self.app.world_mut().write_message(CarryInput::Drop(holder));
        for _ in 0..900 {
            self.app.update();
            if matches!(self.piece(), Some((_, PieceState::Rested { .. }))) {
                return self.frames(3);
            }
        }
        panic!("never rested: {:?}", self.piece());
    }

    /// The chair is there: listed by `B`, its body and its one pivot at the same place, under `B`; the overlay has it in `B`.
    fn assert_there(&mut self) {
        let stands = self.stands().expect("its body is there");
        let drawn = self.drawn();
        assert_eq!(drawn.iter().map(|d| d.0).collect::<Vec<_>>(), [cell_b()], "one set of visuals, under the new cell");
        assert!(drawn[0].1.delta_f32(stands).length() < 0.05, "drawn at {:?}, stands at {stands:?}", drawn[0].1);
        assert_eq!(self.piece().map(|p| p.0), Some(cell_b()));
        assert!(self.overlay_has().is_some_and(|p| PARTITION.cell_of(p) == cell_b()));
    }

    fn seat_x(&self) -> Option<f32> {
        self.app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: CHAIR, slot: 0 }).map(|s| s.world.translation.x)
    }
}

#[test]
fn a_chair_put_down_over_the_border_outlives_the_cell_it_came_from() {
    for scene in [false, true] {
        let mut lab = lab(scene, BORDER_X);
        assert_eq!(lab.levels(), (Level::Active, Level::Active));
        assert_eq!(lab.drawn().len(), usize::from(!scene), "the scene draws it until it moves");
        lab.carry_over();
        lab.put_down();
        let rests = lab.stands().expect("a body");
        lab.walk_to(IN_B_X);
        assert_eq!(lab.levels(), (Level::Far, Level::Active));
        lab.assert_there();
        assert_eq!((lab.stands(), lab.overlay_has()), (Some(rests), Some(rests)), "scene {scene}");
        assert!(lab.seat_x().is_some_and(|x| x > 130.0), "its seat is offered there: {:?}", lab.seat_x());

        // The old cell comes back without a twin; the new one takes it away and brings it back.
        lab.walk_to(BORDER_X);
        assert_eq!(lab.levels(), (Level::Active, Level::Active));
        lab.assert_there();
        lab.walk_to(AWAY_X);
        assert_eq!((lab.stands(), lab.piece(), lab.drawn().len(), lab.seat_x()), (None, None, 0, None));
        lab.walk_to(BORDER_X);
        lab.assert_there();
        assert_eq!(lab.stands(), Some(rests));
    }
}

#[test]
fn a_chair_held_over_the_border_stays_in_the_hands_when_the_cell_it_came_from_unloads() {
    for scene in [false, true] {
        let mut lab = lab(scene, BORDER_X);
        lab.carry_over();
        let body = lab.body();
        lab.walk_to(IN_B_X);
        assert_eq!(lab.levels(), (Level::Far, Level::Active));
        lab.assert_there();
        assert_eq!((lab.held(), lab.body()), (Some(body), body), "scene {scene}");
        assert!(lab.stands().is_some_and(|p| p.to_f64().y > 0.6), "in the air");
        lab.put_down();
        lab.assert_there();
        assert_eq!(lab.overlay_has(), lab.stands());

        // Held again while the new cell goes: on its floor in the overlay, at home there.
        lab.app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
        lab.frames(3);
        let holder = lab.holder;
        lab.app.world_mut().write_message(CarryInput::GrabBody { holder, body });
        lab.frames(60);
        lab.walk_to(AWAY_X);
        assert_eq!((lab.stands(), lab.piece(), lab.drawn().len(), lab.held()), (None, None, 0, None));
        let lies = lab.overlay_has().expect("saved");
        assert!((lies.to_f64().y - f64::from(HALF.y)).abs() < 0.02 && PARTITION.cell_of(lies) == cell_b(), "{lies:?}");
        assert_eq!(home::stored(lab.app.world().resource::<WorldOverlay>(), CHAIR).map(|h| h.pos), Some(lies));
    }
}

/// The cell it is carried into is not loaded: it stays its old cell's and leaves with it, on the floor.
#[test]
fn a_chair_held_into_an_unloaded_cell_is_put_down_with_the_cell_it_came_from() {
    let mut lab = lab(true, IN_A_X);
    let (a, b) = lab.levels();
    assert!(a == Level::Active && b < Level::Near, "{a:?} {b:?}");
    lab.carry_over();
    assert_eq!(lab.piece().map(|p| p.0), Some(cell_a()));
    lab.walk_to(AWAY_X);
    assert_eq!((lab.stands(), lab.piece(), lab.drawn().len()), (None, None, 0));
    let lies = lab.overlay_has().expect("saved");
    assert!((lies.to_f64().y - f64::from(HALF.y)).abs() < 0.02 && PARTITION.cell_of(lies) == cell_b(), "{lies:?}");
    // Both cells again: the new one has it.
    lab.walk_to(BORDER_X);
    lab.assert_there();
}
