//! A long life for the streaming: two places in one worldspace and a hall behind a door, walked, travelled and loaded
//! again hundreds of times, over the real stages, the real fade and cooked models from a store. After the warm-up
//! nothing may be held more of than before (`sf_diag_bevy::Levels` names what is).
//!
//! Stood in for: the player (the camera is put where a step, a door or a load takes it), the save file (a load is the
//! blackout, a replaced overlay and the travel with a reload its hook asks for), the fade's seconds (none) and the
//! render world (none).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use big_space::prelude::FloatingOrigin;
use glam::DVec3;
use sf_coords::{WorldPos, WorldTransform};
use sf_diag_bevy::Levels;
use sf_vfs::VfsPath;
use sf_world::{IndexParams, IndexedPlacement, Location, MemoryIndex, ModelInfo, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};

use super::tests::{settle, streaming_app_config, ws};
use super::*;

const ROUNDS: usize = 200;
/// Between the village and the farm: neither is resident at the other.
const FARM_X: f64 = 6000.0;
const FARM: &str = "farm";

fn hall() -> WorldspaceId {
    WorldspaceId::new("hall")
}

/// A row of plates 60 m apart from `x`, across a cell border, and a loose thing beside each second one.
fn row(name: &str, x: f64, n: u32) -> Vec<Placement> {
    let place = |i: u32, z: f64, class| {
        let key = format!("{name}/{i}/{z}");
        Placement {
            id: PlacementId::from_key("test", key.as_bytes()),
            base: RecordRef::new("thing", key.as_str()),
            model: Some(VfsPath::new("plate.mdl").unwrap()),
            transform: WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(x + f64::from(i) * 60.0, 0.0, z))),
            class,
            flags: PlacementFlags::empty(),
        }
    };
    (0..n)
        .flat_map(|i| [Some(place(i, 0.0, PlacementClass::Static)), (i % 2 == 0).then(|| place(i, 5.0, PlacementClass::Dynamic))])
        .flatten()
        .collect()
}

fn index() -> MemoryIndex {
    let model = |_: &VfsPath| Some(ModelInfo { min: Vec3::new(-4.0, -0.3, -4.0), max: Vec3::new(4.0, 0.3, 4.0), bytes: 50_000, lod_distance: 0.0 });
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let mut index = MemoryIndex::new();
    let outside = [row("village", 0.0, 12), row(FARM, FARM_X, 6)].concat();
    for (space, placements) in [(ws(), outside), (hall(), row("hall", 0.0, 3))] {
        let (pages, _) = sf_world::build_pages(&params, placements, &model);
        let directory = sf_world::build_directory(space, &params, &pages);
        index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    }
    index
}

/// The loose things: one entity each, and the set of those in processing range, as a game's bodies are.
struct Loose;

#[derive(Component)]
struct LooseThing;

#[derive(Resource, Default)]
struct Processed(BTreeSet<PlacementId>);

impl PlacementSpawner for Loose {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        world.spawn((LooseThing, cx.local, ChildOf(cx.parent)));
        1
    }
    fn activate(&self, world: &mut World, _: &ActivateCx<'_>, p: &IndexedPlacement) {
        assert!(world.resource_mut::<Processed>().0.insert(p.placement.id), "activated twice");
    }
    fn deactivate(&self, world: &mut World, _: &ActivateCx<'_>, p: &IndexedPlacement) {
        assert!(world.resource_mut::<Processed>().0.remove(&p.placement.id), "deactivated without being active");
    }
}

struct Life {
    app: App,
    player: Entity,
}

impl Life {
    fn new(dir: &std::path::Path) -> Self {
        let mut app = streaming_app_config(dir, f32::MAX, StreamingConfig::default());
        app.insert_resource(WorldIndexSource(Arc::new(index()))).init_resource::<Processed>();
        app.world_mut().resource_mut::<PlacementSpawners>().set(PlacementClass::Dynamic, Arc::new(Loose));
        {
            let mut fade = app.world_mut().resource_mut::<FadeTransition>();
            (fade.fade_secs, fade.max_hold_secs) = (0.0, 5.0);
        }
        app.world_mut().resource_mut::<RevealGate>().precompile_max_secs = 0.0;
        let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
        let (cell, at) = to_grid(WorldPos::ORIGIN);
        let player = app.world_mut().spawn((cell, at, Camera3d::default(), StreamingAnchor::gameplay(), FloatingOrigin, ChildOf(root))).id();
        app.world_mut().resource_mut::<FadeCutHooks>().add(move |world: &mut World| {
            world.insert_resource(WorldOverlay::default());
            world.write_message(StartTravel { traveler: player, to: place(ws(), 30.0), rotation: Quat::IDENTITY, reload: true, party: false });
        });
        Self { app, player }
    }

    fn walk(&mut self, x: f64) {
        self.app.world_mut().entity_mut(self.player).insert(to_grid(WorldPos::from_f64(DVec3::new(x, 2.0, 0.0))));
        settle(&mut self.app);
    }

    /// Until the fade is over and the streaming idle.
    fn arrive(&mut self) {
        self.app.update();
        for _ in 0..5000 {
            self.app.update();
            if !self.app.world().resource::<FadeTransition>().is_active() {
                settle(&mut self.app);
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the fade never ended");
    }

    fn door(&mut self, space: WorldspaceId, x: f64) {
        let travel = StartTravel { traveler: self.player, to: place(space, x), rotation: Quat::IDENTITY, reload: false, party: false };
        self.app.world_mut().write_message(travel);
        self.arrive();
    }

    fn load(&mut self) {
        self.app.world_mut().write_message(StartBlackout);
        self.arrive();
    }
}

fn place(space: WorldspaceId, x: f64) -> Location {
    Location::new(space, WorldPos::from_f64(DVec3::new(x, 2.0, 0.0)))
}

fn assets<A: Asset>(world: &mut World) -> usize {
    world.resource::<Assets<A>>().len()
}

fn levels() -> Levels {
    let mut levels = Levels::default()
        .name::<LooseThing>()
        .name::<StreamCell>()
        .hold("Assets<Mesh>", assets::<Mesh>)
        .hold("Assets<StandardMaterial>", assets::<StandardMaterial>)
        .hold("Assets<CookedModelAsset>", assets::<sf_model_bevy::CookedModelAsset>)
        .hold("things in processing range", |w| w.resource::<Processed>().0.len())
        .hold("worldspaces registered", |w| w.resource::<WorldspaceRegistry>().len())
        .hold("layer pairs", |w| w.resource::<WorldspaceRegistry>().pairs_allocated());
    for (i, (name, _)) in Streaming::new(StreamingConfig::default()).held().into_iter().enumerate() {
        levels = levels.hold(format!("Streaming {name}"), move |w| w.resource::<Streaming>().held()[i].1);
    }
    levels
}

#[test]
fn long_life_of_cell_borders_doors_and_loads_holds_nothing_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = Life::new(dir.path());
    let mut levels = levels();
    let mut seen = 0;
    for round in 0..ROUNDS {
        life.walk(600.0);
        seen = seen.max(life.app.world().resource::<Processed>().0.len());
        life.walk(30.0);
        life.door(hall(), 0.0);
        // Out by the other door now and then, back on the road.
        life.door(ws(), if round % 5 == 0 { FARM_X } else { 30.0 });
        if round % 3 == 0 {
            life.load();
        }
        life.walk(30.0);
        levels.sample(life.app.world_mut());
    }
    println!("{}", levels.summary());
    assert!(seen > 0, "things were in processing range");
    assert_eq!(levels.grown(), [""; 0]);
}

/// The proof of the test above: a door that leaves one thing behind is named.
#[test]
fn long_life_names_what_a_door_leaves_behind() {
    #[derive(Component)]
    struct LeftBehind;
    let dir = tempfile::tempdir().unwrap();
    let mut life = Life::new(dir.path());
    life.app.add_systems(Update, |mut arrived: MessageReader<TravelArrived>, mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>| {
        for _ in arrived.read() {
            commands.spawn((LeftBehind, Mesh3d(meshes.add(Cuboid::default()))));
        }
    });
    let mut levels = levels().name::<LeftBehind>();
    for _ in 0..12 {
        life.door(hall(), 0.0);
        life.door(ws(), 30.0);
        levels.sample(life.app.world_mut());
    }
    let grown = levels.grown().join("\n");
    assert!(grown.contains("LeftBehind") && grown.contains("Assets<Mesh>"), "{grown}");
}

/// A disk that fails the first read of the hall's index.
struct Stumbles(MemoryIndex, std::sync::atomic::AtomicBool);

impl sf_world::IndexReader for Stumbles {
    fn directory(&self, space: &WorldspaceId) -> Result<Option<Vec<u8>>, String> {
        if *space == hall() && !self.1.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err("the disk stumbled".into());
        }
        self.0.directory(space)
    }

    fn page(&self, space: &WorldspaceId, page: IVec3) -> Result<Option<Vec<u8>>, String> {
        self.0.page(space, page)
    }
}

/// BG-562: a place whose index could not be read once is read again by the next travel into it.
#[test]
fn a_failed_index_is_read_again_on_the_way_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = Life::new(dir.path());
    life.app.insert_resource(WorldIndexSource(Arc::new(Stumbles(index(), std::sync::atomic::AtomicBool::new(false)))));
    life.app.world_mut().resource_mut::<FadeTransition>().max_hold_secs = 0.05;
    for had in [false, true] {
        let travel = StartTravel { traveler: life.player, to: place(hall(), 0.0), rotation: Quat::IDENTITY, reload: false, party: false };
        life.app.world_mut().write_message(travel);
        life.app.update();
        let mut known = None;
        for _ in 0..5000 {
            life.app.update();
            let world = life.app.world();
            let streaming = world.resource::<Streaming>();
            let answered = streaming.has_directory(&hall()) || streaming.is_unavailable(&hall());
            if answered && !world.resource::<FadeTransition>().is_active() {
                known = Some(streaming.has_directory(&hall()));
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(known, Some(had), "the hall's index");
    }
}
