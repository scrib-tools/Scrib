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

pub(super) fn placements() -> Vec<Placement> {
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
    let mut app = built(overrides, placements());
    settle(&mut app);
    app
}

/// The app with `placements` round its one visitor, a load burst armed, no frame run.
fn built(overrides: &[(&str, &str)], placements: Vec<Placement>) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, bevy::camera::visibility::VisibilityPlugin)).init_asset::<StandardMaterial>();
    furnish(&mut app, overrides, placements);
    // No renderer here: say that there is one that draws batches (`scatter.batched` still decides).
    app.world_mut().resource_mut::<ScatterView>().can_batch = true;
    app
}

/// Puts the streamed world of `placements` and its visitor into `app`; gives the world's root.
pub(super) fn furnish(app: &mut App, overrides: &[(&str, &str)], placements: Vec<Placement>) -> Entity {
    let ws = WorldspaceId::new("test");
    let params = IndexParams::default();
    let info = |_: &VfsPath| Some(ModelInfo { min: Vec3::new(-1.0, 0.0, -1.0), max: Vec3::ONE, bytes: 0, lod_distance: 0.0 });
    let (pages, _) = sf_world::build_pages(&params, placements, &info);
    let directory = sf_world::build_directory(ws.clone(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    app.add_plugins((WorldStreamingPlugin::default(), ScatterPlugin))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .insert_resource(sf_world_bevy::StaticGpuCulling(true))
        .init_resource::<Solid>();
    set(app, overrides);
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
    root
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

/// The plants as slots: how many, in how many batches; every slot was sent, and once.
fn slots(app: &mut App) -> (usize, usize) {
    use bevy::pbr::gpu_instance_batch::GpuBatchedMesh3d;
    use sf_bigworld_bevy::upload::{SLOT_BYTES, SlotUploads, WriteTarget};
    let mut sent = std::collections::HashMap::<Entity, Vec<bool>>::new();
    for w in &app.world().resource::<SlotUploads>().0 {
        let WriteTarget::Batch(batch) = w.target else { panic!("not a batch") };
        let seen = sent.entry(batch).or_default();
        let first = usize::try_from(w.offset).unwrap() / SLOT_BYTES;
        seen.resize(seen.len().max(first + w.bytes.len() / SLOT_BYTES), false);
        for s in &mut seen[first..first + w.bytes.len() / SLOT_BYTES] {
            assert!(!*s, "a slot is sent twice");
            *s = true;
        }
    }
    let plants = batched_plants(app.world_mut());
    let mut batches = 0;
    let mut written = 0;
    for (e, b) in app.world_mut().query_filtered::<(Entity, &GpuBatchedMesh3d), With<PlantBatch>>().iter(app.world()) {
        let seen = &sent[&e];
        assert!(seen.iter().all(|s| *s) && seen.len() <= b.max_capacity as usize);
        batches += 1;
        written += seen.len();
    }
    assert_eq!(written, plants, "every plant is on its way to the card");
    (plants, batches)
}

#[test]
fn batched_plants_are_the_same_plants_without_an_entity_each() {
    let on = ("scatter.batched", "true");
    let mut a = app(&[on]);
    a.update();
    let (plants, batches) = slots(&mut a);
    assert_eq!((plants, a.world().resource::<Solid>().0.len()), (3 * N, 3 * N));
    // Three kinds in the few cells round the origin.
    assert!(batches <= 3 * 4, "{batches}");
    assert_eq!(drawn(&mut a).0, [0; 3], "no entity for a plant");

    let mut few = app(&[on, ("scatter.density", "0.2"), ("scatter.show.canopy", "false")]);
    few.update();
    let left = few.world().resource::<Solid>().0.len();
    assert_eq!(slots(&mut few).0, left);
    assert!(left > 0 && left < N);
}

#[test]
fn the_switch_changes_between_entities_and_batches_live() {
    let mut a = app(&[("scatter.settle_s", "0.05")]);
    assert_eq!(slots(&mut a), (0, 0));
    for (value, entities) in [("true", 0), ("false", 3 * N)] {
        set(&mut a, &[("scatter.batched", value)]);
        a.update();
        std::thread::sleep(Duration::from_millis(60));
        settle(&mut a);
        a.update();
        let (n, solid) = drawn(&mut a);
        assert_eq!((n.iter().sum::<usize>(), solid.len()), (entities, 3 * N));
        assert_eq!(slots(&mut a).0, 3 * N - entities, "the old cells took their batches with them");
    }
}

/// Slots stand where the renderer draws: when the origin shifts, all of a cell's are sent again, at their new place.
#[test]
fn an_origin_shift_moves_every_slot_in_the_same_frame() {
    use bevy::ecs::system::RunSystemOnce;
    use sf_bigworld_bevy::upload::SlotUploads;
    let mut world = World::new();
    world.init_resource::<SlotUploads>();
    let group = world.spawn(GlobalTransform::from_xyz(100.0, 0.0, 0.0)).id();
    let spawn_batch = world.spawn(ChildOf(group)).id();
    let (mesh, material, layers) = (Handle::default(), Handle::default(), bevy::camera::visibility::RenderLayers::default());
    for x in [1.0, 2.0] {
        let at = Transform::from_xyz(x, 5.0, 0.0).with_scale(Vec3::splat(2.0));
        batch::add(&mut world, spawn_batch, &batch::Plant { mesh: &mesh, material: &material, layers: &layers, at, ends: [50.0, 60.0] });
    }
    let sent = |world: &mut World| -> Vec<f32> {
        world.run_system_once(batch::send).unwrap();
        // The first row of each slot ends with x.
        let bytes: Vec<u8> = std::mem::take(&mut world.resource_mut::<SlotUploads>().0).into_iter().flat_map(|w| w.bytes).collect();
        bytes.chunks(64).map(|slot| f32::from_le_bytes(slot[12..16].try_into().unwrap())).collect()
    };
    assert_eq!(sent(&mut world), [101.0, 102.0]);
    assert!(sent(&mut world).is_empty(), "nothing moved, nothing is sent");
    *world.get_mut::<GlobalTransform>(group).unwrap() = GlobalTransform::from_xyz(-900.0, 0.0, 0.0);
    assert_eq!(sent(&mut world), [-899.0, -898.0]);
}

/// The large and far come in with the burst or after it (`stream.burst.far`), and a game's start waits for the end of the burst.
#[test]
fn a_burst_goes_on_until_the_far_trees_are_in_when_told_to() {
    let ws = WorldspaceId::new("test");
    // Tall trees all over the far ring, more than one frame of a burst can place.
    let at = |v: u32| (f64::from(v) - 100.0) * 26.0;
    let mut tree = placements()[0].clone();
    tree.transform.scale = Vec3::splat(6.0);
    let trees: Vec<Placement> = (0..40_000_u32)
        .map(|i| {
            let mut p = tree.clone();
            p.id = PlacementId::from_key("far", &i.to_le_bytes());
            p.transform.pos = WorldPos::from_f64(bevy::math::DVec3::new(at(i % 200), 0.0, at(i / 200)));
            p
        })
        .collect();
    let mut drawn_in_the_end = Vec::new();
    for (far, all_in) in [("false", false), ("true", true)] {
        let mut app = built(&[("stream.burst.far", far)], trees.clone());
        while !app.world().resource::<Streaming>().has_directory(&ws) {
            app.update();
        }
        app.world_mut().resource_mut::<Streaming>().begin_burst();
        for _ in 0..5000 {
            app.update();
            if !app.world().resource::<Streaming>().in_burst() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let streaming = app.world().resource::<Streaming>();
        assert!(!streaming.in_burst());
        assert_eq!(streaming.is_idle(), all_in, "burst far {far}");
        settle(&mut app);
        drawn_in_the_end.push(drawn(&mut app).0.iter().sum::<usize>());
    }
    assert!(drawn_in_the_end[0] > 30_000 && drawn_in_the_end[0] == drawn_in_the_end[1], "the same trees either way: {drawn_in_the_end:?}");
}

/// Without a renderer that culls on the card a batch would draw nothing.
#[test]
fn no_batches_where_they_would_not_draw() {
    let mut a = built(&[("scatter.batched", "true")], placements());
    a.insert_resource(sf_world_bevy::StaticGpuCulling(false));
    settle(&mut a);
    assert_eq!(drawn(&mut a).0, [N, N, N]);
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

/// How long a world of plants takes to come in, without a renderer (its own share of each frame comes on top).
#[test]
#[ignore = "measurement: how long a world of plants takes to come in"]
fn measure_a_world_of_plants() {
    // Small plants round the visitor, all in the near ring; and tall trees out to the end of the far one.
    for (what, kinds, each, step, scale) in [("near plants", 3, 66_000_u32, 6.2, 1.0), ("far trees", 1, 68_000, 21.0, 6.0)] {
        let first = placements();
        let rows = each.isqrt();
        let at = |v: u32| (f64::from(v) - f64::from(rows) / 2.0) * step;
        let mut wide = Vec::new();
        for k in 0..kinds {
            for i in 0..each {
                let mut p = first[k * N].clone();
                p.id = PlacementId::from_key("test", format!("{k}/{i}").as_bytes());
                p.transform = WorldTransform::from_pos(WorldPos::from_f64(bevy::math::DVec3::new(at(i % rows), 0.0, at(i / rows))));
                p.transform.scale = Vec3::splat(scale);
                wide.push(p);
            }
        }
        for (batched, far) in [("false", "false"), ("true", "false"), ("false", "true"), ("true", "true")] {
            let mut app = built(&[("scatter.batched", batched), ("stream.burst.far", far)], wide.clone());
            let (start, mut frames, mut burst) = (std::time::Instant::now(), 0, None);
            // As a game's start does: armed once the directory is in, or it would end at once.
            while !app.world().resource::<Streaming>().has_directory(&WorldspaceId::new("test")) {
                app.update();
            }
            app.world_mut().resource_mut::<Streaming>().begin_burst();
            loop {
                app.update();
                frames += 1;
                let streaming = app.world().resource::<Streaming>();
                if burst.is_none() && !streaming.in_burst() {
                    burst = Some((frames, streaming.stats().placements_spawned));
                }
                if frames > 3 && streaming.is_idle() {
                    break;
                }
            }
            let all = app.world().resource::<Streaming>().stats().placements_spawned;
            println!("{what}, batched {batched}, burst far {far}: {all} in after {:.2} s, {frames} frames; the burst ended (frame, placements in) {burst:?}", start.elapsed().as_secs_f32());
        }
    }
}
