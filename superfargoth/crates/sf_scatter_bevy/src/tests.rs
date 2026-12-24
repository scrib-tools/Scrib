//! The gate and the stand-ins through the real streaming, headless.

use std::sync::Arc;
use std::time::Duration;

use bevy::asset::AssetPlugin;
use bevy::mesh::{Mesh3d, MeshPlugin};
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use sf_coords::{WorldPos, WorldTransform};
use sf_tunables_bevy::Tunables;
use sf_vfs::VfsPath;
use sf_world::{
    IndexParams, IndexedPlacement, MemoryIndex, ModelInfo, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId,
};
use sf_world_bevy::{
    ActivateCx, ActiveWorldspace, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingAnchor, WorldIndexSource, WorldStreamingPlugin,
    WorldspaceRegistry, to_grid,
};
use sf_worldgen::scatter_species::Layer;
use sf_worldgen::standin::StandinLook;

use super::*;

const CLASSES: [(PlacementClass, ScatterLayer, Layer); 3] = [
    (PlacementClass::Custom(40), ScatterLayer::Canopy, Layer::Canopy),
    (PlacementClass::Custom(41), ScatterLayer::Understorey, Layer::Understorey),
    (PlacementClass::Custom(42), ScatterLayer::Ground, Layer::Ground),
];
/// Plants per class.
const N: usize = 400;

fn model(k: usize) -> VfsPath {
    VfsPath::new(&format!("standin/plant_{k}")).unwrap()
}

/// What hangs on the class inside the gate (physics in a game): the ids that are solid.
#[derive(Resource, Default)]
struct Solid(std::collections::HashSet<PlacementId>);

struct SolidHook(Arc<dyn PlacementSpawner>);

impl PlacementSpawner for SolidHook {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        self.0.spawn(world, cx, p)
    }
    fn needs_model(&self, p: &IndexedPlacement) -> bool {
        self.0.needs_model(p)
    }
    fn activate(&self, world: &mut World, _: &ActivateCx<'_>, p: &IndexedPlacement) {
        assert!(world.resource_mut::<Solid>().0.insert(p.placement.id), "solid twice");
    }
    fn deactivate(&self, world: &mut World, _: &ActivateCx<'_>, p: &IndexedPlacement) {
        world.resource_mut::<Solid>().0.remove(&p.placement.id);
    }
}

fn placements() -> Vec<Placement> {
    let mut out = Vec::new();
    for (k, (class, ..)) in CLASSES.iter().enumerate() {
        for i in 0..N {
            let at = |v: usize| f64::from(u32::try_from(v).unwrap()) - 10.0;
            out.push(Placement {
                id: PlacementId::from_key("test", format!("{k}/{i}").as_bytes()),
                base: RecordRef::new("plant", "x"),
                model: Some(model(k)),
                transform: WorldTransform::from_pos(WorldPos::from_f64(bevy::math::DVec3::new(at(i % 20), 0.0, at(i / 20)))),
                class: *class,
                flags: PlacementFlags::empty(),
            });
        }
    }
    out
}

fn app(overrides: &[(&str, &str)]) -> App {
    let ws = WorldspaceId::new("test");
    let params = IndexParams::default();
    let info = |_: &VfsPath| Some(ModelInfo { min: Vec3::new(-1.0, 0.0, -1.0), max: Vec3::ONE, bytes: 0, lod_distance: 0.0 });
    let (pages, _) = sf_world::build_pages(&params, placements(), &info);
    let directory = sf_world::build_directory(ws.clone(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins((WorldStreamingPlugin::default(), ScatterPlugin))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<Solid>();
    set(&mut app, overrides);
    let looks: Vec<_> = CLASSES.iter().enumerate().map(|(k, c)| (model(k), StandinLook::of_layer(c.2))).collect();
    let plants = app.world_mut().resource_scope(|w, mut meshes: Mut<Assets<Mesh>>| {
        StandinSpawner::new(looks.iter().map(|(m, l)| (m, l)), &mut meshes, &mut w.resource_mut::<Assets<StandardMaterial>>())
    });
    assert_eq!(plants.mesh_count(), 3);
    let mut spawners = PlacementSpawners::default();
    for (class, layer, _) in CLASSES {
        spawners.set(class, Arc::new(plants.on(layer))).wrap(class, |inner| Arc::new(SolidHook(inner)));
        gate(&mut spawners, class, layer);
    }
    app.insert_resource(spawners);
    app.finish();
    app.cleanup();
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
    let (cell, transform) = to_grid(WorldPos::ORIGIN);
    app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), sf_world_bevy::big_space::prelude::FloatingOrigin, ChildOf(root)));
    app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root)));
    app.world_mut().resource_mut::<Streaming>().begin_burst();
    settle(&mut app);
    app
}

fn set(app: &mut App, values: &[(&str, &str)]) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    for (name, value) in values {
        let id = t.0.id(name).unwrap();
        t.0.set_text(id, value).unwrap();
    }
}

fn settle(app: &mut App) {
    for frame in 0..5000 {
        app.update();
        if frame > 3 && app.world().resource::<Streaming>().is_idle() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("streaming never went idle");
}

/// Drawn plants per class, told apart by where they end; and the solid ids.
fn drawn(app: &mut App) -> ([usize; 3], std::collections::HashSet<PlacementId>) {
    let mut out = [0; 3];
    for r in app.world_mut().query_filtered::<&VisibilityRange, With<Mesh3d>>().iter(app.world()) {
        let end = r.end_margin.start;
        out[usize::from(end < 600.0) + usize::from(end < 200.0)] += 1;
    }
    (out, app.world().resource::<Solid>().0.clone())
}

#[test]
fn every_layer_is_there_by_default_and_the_small_ones_end_nearer() {
    let mut a = app(&[]);
    let (n, solid) = drawn(&mut a);
    assert_eq!(n, [N, N, N]);
    assert_eq!(solid.len(), 3 * N);
    let mut b = app(&[("scatter.draw.ground_m", "300")]);
    assert_eq!(drawn(&mut b).0, [N, 2 * N, 0], "an override moves the draw distance");
}

#[test]
fn a_lower_density_keeps_a_subset_and_an_off_layer_has_nothing_drawn_or_solid() {
    let (_, half) = drawn(&mut app(&[("scatter.density", "0.5")]));
    let (n, few) = drawn(&mut app(&[("scatter.density", "0.2")]));
    assert_eq!(n.iter().sum::<usize>(), few.len(), "what is drawn is what is solid");
    assert!(few.is_subset(&half) && few.len() < half.len(), "{} of {}", few.len(), half.len());
    // 1200 ids: the share within a tenth of all.
    assert!(half.len().abs_diff(600) < 120 && few.len().abs_diff(240) < 120, "{} {}", half.len(), few.len());
    assert!(drawn(&mut app(&[("scatter.density", "0")])).1.is_empty());

    let (n, solid) = drawn(&mut app(&[("scatter.show.canopy", "false")]));
    assert_eq!((n, solid.len()), ([0, N, N], 2 * N));
}

/// The console during play: the resident cells follow, once, after the settle time, and nothing stays solid.
#[test]
fn a_live_change_reloads_the_resident_cells() {
    let mut a = app(&[("scatter.settle_s", "0.05")]);
    set(&mut a, &[("scatter.show.ground", "false"), ("scatter.density", "0.5")]);
    a.update();
    assert_eq!(drawn(&mut a).0, [N, N, N], "not before it settles");
    std::thread::sleep(Duration::from_millis(60));
    settle(&mut a);
    let (n, solid) = drawn(&mut a);
    assert_eq!(n[2], 0);
    assert!(n[0] < N && n[1] < N && n[0] + n[1] == solid.len());
    set(&mut a, &[("scatter.show.ground", "true"), ("scatter.density", "1")]);
    a.update();
    std::thread::sleep(Duration::from_millis(60));
    settle(&mut a);
    let (n, solid) = drawn(&mut a);
    assert_eq!((n, solid.len()), ([N, N, N], 3 * N));
}

/// Draws one entity per placement and keeps what it was given.
#[derive(Resource, Default)]
struct Drawn(Vec<(&'static str, PlacementClass, f32, f32)>);
struct Note(&'static str);

impl PlacementSpawner for Note {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        world.resource_mut::<Drawn>().0.push((self.0, p.placement.class, cx.max_distance, cx.end.end));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        self.0 == "statics"
    }
}

/// A model of the game goes to the statics' spawner, loaded, ending with its layer; a generated one stays the class's.
#[test]
fn a_games_model_draws_as_a_static_to_the_end_of_its_layer() {
    let id = |s: &str| VfsPath::new(s).unwrap();
    let mut spawners = PlacementSpawners::default();
    let class = PlacementClass::Custom(9);
    spawners.set(PlacementClass::Static, Arc::new(Note("statics"))).set(class, Arc::new(Note("own")));
    beside_models(&mut spawners, class, ScatterLayer::Ground, &Arc::new([id("standin/a")].into()));
    let mut world = World::new();
    world.init_resource::<Drawn>();
    world.init_resource::<ScatterView>();
    let end = world.resource::<ScatterView>().draw_m(ScatterLayer::Ground).unwrap()[0];
    #[allow(clippy::default_trait_access)] // the LOD screen is not re-exported
    let (ws, layers, lod) = (WorldspaceId::new("w"), bevy::camera::visibility::RenderLayers::default(), Default::default());
    let parent = world.spawn_empty().id();
    let s = spawners.for_class(class).unwrap().clone();
    for (model, needs) in [("standin/a", false), ("meshes/b.nif", true)] {
        let mut placement = placements()[0].clone();
        (placement.model, placement.class) = (Some(id(model)), class);
        let p = IndexedPlacement { placement, radius: 1.0 };
        assert_eq!(s.needs_model(&p), needs);
        let cx = SpawnCx {
            worldspace: &ws,
            cell: IVec3::ZERO,
            level: sf_world::Level::Near,
            parent,
            layers: &layers,
            local: Transform::IDENTITY,
            model: None,
            max_distance: 1e5,
            end_band: 0.0,
            end: sf_world_bevy::EndInputs::of(&p, 1e5, 0.0, None),
            lod: &lod,
        };
        s.spawn(&mut world, &cx, &p);
    }
    assert_eq!(world.resource::<Drawn>().0, [("own", class, 1e5, 1e5), ("statics", PlacementClass::Static, end, end)]);
}
