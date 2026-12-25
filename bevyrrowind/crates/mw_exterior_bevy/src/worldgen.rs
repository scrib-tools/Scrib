//! A generated world as the exterior (worldgen slice G1, `view world:<guide dir>`): the terrain comes from a
//! [`TerrainTiles`] provider that generates tiles on demand (the app builds it, `sf_worldgen::tiles`) instead of
//! the bake store, and the exterior's streaming index is built in memory from [`WorldgenSetup::content`]: empty
//! when the app gives none (nothing of the loaded content streams in), else the content's placements already at
//! their places in the generated world (WG-X4: anchor members through the anchor transform) plus any extra passes
//! ([`WorldgenContent::extra`], WG-X5 flora scatter). Sky, atmosphere, clouds, weather, water and the camera stay
//! the exterior's. The cloud layer rises by [`CLOUD_BASE_LIFT_M`] so high summits can pierce it
//! (`WeatherOverrides::cloud_base_lift_m`).
//!
//! Scaffold `WorldgenPlacementStatics` (WG-X4): the static scene's cell tables and the near precombines are baked
//! per **source** cell, so a generated world turns both off (`exterior.rs`) and its statics spawn one entity per
//! placement (the `--off scene` path); the far field is off too. Removal path: bake the generated world as its own
//! worldspace (index, scene, precombine, far field) in a one-time bake step.
//!
//! Slice G2: the provider's GPU field fills the clipmaps (`sf_terrain_bevy` gpu fill; `--off gputerrain` goes back
//! to CPU tiles), and the erosion filter is live: the console's `worldgen.filter false` / `worldgen.octaves <n>`
//! (or `--set`) rebuild the provider with the new filter and the terrain refills (`sf_world_host_bevy`).
//!
//! RG-P5a (rockgen.md "(f)"): library rocks (`ROCK_LIBRARY`, model `rockgen/<class>/<index>`) index with the
//! variant bounds of [`WorldgenContent::models`] and draw through a [`RockSpawner`] registered at startup when the
//! content carries [`WorldgenContent::rock_libraries`] (`--off rocklibrary`: the app reads none).
//!
//! A world folder's own plants (`mw_worldgen::world_scatter`, classes [`SCATTER_PLANTS`]) draw as stand-ins
//! ([`WorldgenContent::standins`], `sf_scatter_bevy`), trees solid by their trunks; they and the rocks stand behind
//! the live `scatter.show.*` / `scatter.density` gates. A plant or rock of those classes whose model is the game's own draws
//! as a static of the bake ([`add_game_models`]), solid by the bake's shape in the canopy and among the rocks.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use bevy::math::{DVec3, IVec3};
use bevy::prelude::*;
use sf_bake::{Manifest, Store};
use sf_coords::WorldPos;
use sf_model::steps::ModelInfoStep;
use sf_terrain_bevy::sf_terrain::TerrainTiles;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Source, Unit, def};
use sf_vfs::VfsPath;
use sf_world::{
    IndexParams, IndexReader, MemoryIndex, ModelInfo, Placement, PlacementClass, WorldIndex, WorldspaceId, build_directory, build_pages,
};
use sf_world_bevy::{PlacementSpawners, WorldIndexSource};
use sf_world_host_bevy::add_live_filter;
pub use sf_world_host_bevy::{EYE_M, WORLDGEN_SHARP, WorldgenTiles, start_view, summary};
use mw_assets::SharedVfs;
use mw_assets::cooked::TextureCompanions;
use mw_walkers_bevy::physics::PhysicsHooked;
use mw_world::source::{ROCK_LIBRARY, SCATTER_PLANTS, WORLD_HOUSES};
use sf_rockgen::Libraries;
use sf_rockgen_bevy::{RockDebug, RockLodSettings, RockMaterial, RockMaterialSettings, RockSpawner, RockgenPlugin};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_scatter_bevy::{PlantBatch, ScatterLayer, ScatterPlugin, StandinSpawner, beside_models, gate};
use sf_tunables_bevy::Tunables;
use sf_worldgen::standin::StandinLook;

use crate::rock_materials::{RockTextureTable, material_set};

/// `worldgen.cloud_base_lift_m`: what a generated world adds to every cloud base (the weather's heights are
/// halved, `CLOUD_WORLD_SCALE`, so the layer sits at ~0.6-1.2 km; a 5.5 km summit needs it near 3 km).
pub const CLOUD_BASE_LIFT_M: Def<f32> = def!(float "worldgen.cloud_base_lift_m" = 2500.0)
    .range(0.0, 8000.0)
    .unit(Unit::Meters)
    .help("A generated world raises every cloud base by this, so its summits can pierce the layer")
    .source(Source::Guess);

pub const TUNABLES: &[&dyn AnyDef] = &[&CLOUD_BASE_LIFT_M];

/// The panel readout of [`WorldgenContent::about`] (a kit row's `action`).
// tunables: const (format: the readout's id)
pub const WORLD_READOUT: &str = "worldgen.world";

/// What the viewer needs to show a generated world.
pub struct WorldgenSetup {
    /// The terrain tiles (for the exterior worldspace).
    pub tiles: Arc<dyn TerrainTiles>,
    /// The ground's height at world X, Z, as [`crate::strike_land`] reads it.
    pub ground: crate::worldgen_roads::GroundHeight,
    /// The start line: `worldgen world: <dir>, <w>x<h> @ <s> m, ...`.
    pub label: String,
    /// Added to every cloud base, meters ([`CLOUD_BASE_LIFT_M`] unless the app chose another).
    pub cloud_base_lift_m: f32,
    /// Per-level tile generation summary, cumulative (logged while it changes).
    pub timings: Arc<dyn Fn() -> String + Send + Sync>,
    /// The filter octaves `tiles` was built with.
    pub octaves: u32,
    /// The same world with the filter at `(octaves, sharp_scale)` (`(0, 0.0)` = bare guide): the live switches.
    pub rebuild: Arc<dyn Fn(u32, f32) -> WorldgenTiles + Send + Sync>,
    /// What streams in the exterior; `None`: nothing (the bare generated land).
    pub content: Option<WorldgenContent>,
    /// The guide's road ribbons (GR-1b, [`crate::worldgen_roads`]); `None`: no roads (`--off roads`).
    pub roads: Option<crate::worldgen_roads::WorldgenRoads>,
    /// The folder's own grass (`cover.toml`); `None`: what the content's land textures grow.
    pub cover: Option<Arc<sf_worldgen::world::cover::WorldCover>>,
}

/// The exterior's placements in a generated world, already at their final places (engine frame).
#[derive(Default)]
pub struct WorldgenContent {
    /// The content's own references, moved (WG-X4: anchor members and what lies inside stamped footprints).
    pub placements: Vec<Placement>,
    /// Extra placements from later passes, each with a name for the log (WG-X5: flora scatter). Indexed with
    /// `placements`; their ids must not collide with them.
    pub extra: Vec<(String, Vec<Placement>)>,
    /// Model infos the bake lacks (RG-P5a: library rocks' `rockgen/<class>/<index>`, the variant's engine-frame
    /// bounds); looked up before the bake's `model.info` ([`content_models`]).
    pub models: HashMap<VfsPath, ModelInfo>,
    /// The rock variant libraries the library rocks name (RG-P5a); with a [`ROCK_LIBRARY`] placement, `add`
    /// registers their [`RockSpawner`].
    pub rock_libraries: Option<Arc<Libraries>>,
    /// The look of every plant model without a mesh of its own (`standin/<species>`); with any, `add` registers the
    /// stand-ins' spawners and the gates of the scatter layers.
    pub standins: HashMap<VfsPath, StandinLook>,
    /// The world in one line (seed, counts), for a scene panel's readout ([`WORLD_READOUT`]); empty: none.
    pub about: String,
}

impl WorldgenContent {
    /// Every placement: the content's, then the extra lists'.
    pub fn all(&self) -> impl Iterator<Item = &Placement> {
        self.placements.iter().chain(self.extra.iter().flat_map(|(_, e)| e))
    }
}

/// The index's model lookup: `content`'s own [`WorldgenContent::models`] first, then the bake's `infos`.
pub fn content_models<'a, S: std::hash::BuildHasher>(
    content: Option<&'a WorldgenContent>,
    infos: &'a HashMap<VfsPath, ModelInfo, S>,
) -> impl Fn(&VfsPath) -> Option<ModelInfo> + 'a {
    move |m| content.and_then(|c| c.models.get(m)).or_else(|| infos.get(m)).copied()
}

/// The content index's log line (`+ <name> <count>` per extra list).
pub fn index_line(c: &WorldgenContent, index: &WorldIndex, with_info: usize, seconds: f32) -> String {
    use std::fmt::Write as _;
    let mut extra = String::new();
    for (name, e) in &c.extra {
        let _ = write!(extra, " + {name} {}", e.len());
    }
    format!(
        "worldgen content index: {} placements ({} content{extra}), {} cells, {} pages, {} models with model.info, \
         {} without (points), in {seconds:.2} s; static scene, precombine and far field off (source-cell products): \
         statics spawn per placement",
        index.stats.placements,
        c.placements.len(),
        index.stats.cells,
        index.stats.pages,
        with_info,
        index.stats.missing_models.len(),
    )
}

/// `p` moved to engine position `pos` (metres, absolute): rotation, scale, class and flags kept.
pub fn placed_at(mut p: Placement, pos: DVec3) -> Placement {
    p.transform.pos = WorldPos::from_f64(pos);
    p
}

/// `model.info` of `models` from the bake, as `sf_world::bake` indexes them (bounds and radii); a model without one
/// is indexed as a point.
pub fn model_infos<'a>(
    store: &Store,
    manifest: &Manifest,
    models: impl IntoIterator<Item = &'a VfsPath>,
) -> HashMap<VfsPath, ModelInfo> {
    let mut out = HashMap::new();
    let mut seen = HashSet::new();
    for m in models {
        if !seen.insert(m) {
            continue;
        }
        let info = manifest
            .get(ModelInfoStep::ID, m.as_str())
            .and_then(|d| store.get(&d).ok())
            .and_then(|bytes| ModelInfoStep::decode(&bytes).ok())
            .and_then(|i| sf_world::bake::index_model_info(&i));
        if let Some(info) = info {
            out.insert(m.clone(), info);
        }
    }
    out
}

/// The exterior's in-memory index of `content` (empty without).
pub fn content_index(
    ext: &WorldspaceId,
    content: Option<&WorldgenContent>,
    models: &dyn Fn(&VfsPath) -> Option<ModelInfo>,
) -> WorldIndex {
    let params = IndexParams::default();
    let placements = content.into_iter().flat_map(WorldgenContent::all).cloned();
    let (pages, stats) = build_pages(&params, placements, models);
    let directory = build_directory(ext.clone(), &params, &pages);
    WorldIndex { directory, pages, stats }
}

/// The exterior's directory is empty (nothing streams); every other worldspace reads the bake's.
struct WorldgenIndex {
    own: MemoryIndex,
    base: Arc<dyn IndexReader>,
}

impl IndexReader for WorldgenIndex {
    fn directory(&self, ws: &WorldspaceId) -> Result<Option<Vec<u8>>, String> {
        match self.own.directory(ws)? {
            Some(d) => Ok(Some(d)),
            None => self.base.directory(ws),
        }
    }

    fn page(&self, ws: &WorldspaceId, page: IVec3) -> Result<Option<Vec<u8>>, String> {
        if self.own.directory(ws)?.is_some() {
            return self.own.page(ws, page);
        }
        self.base.page(ws, page)
    }
}

/// Replaces the exterior's index with the in-memory one of [`WorldgenSetup::content`] and logs the world; call
/// after `WorldIndexSource` is inserted.
pub(crate) fn add(app: &mut App, ext: &WorldspaceId, setup: &WorldgenSetup, store: &Store, manifest: &Manifest) {
    info!("{}", setup.label);
    let base = app.world().resource::<WorldIndexSource>().0.clone();
    let started = Instant::now();
    let content = setup.content.as_ref();
    let models = content
        .into_iter()
        .flat_map(|c| c.all().filter_map(|p| p.model.as_ref()).filter(|m| !c.models.contains_key(*m)));
    let infos = model_infos(store, manifest, models);
    let index = content_index(ext, content, &content_models(content, &infos));
    if let Some(c) = content {
        let with_info = infos.len() + c.models.len();
        info!("{}", index_line(c, &index, with_info, started.elapsed().as_secs_f32()));
        if !index.stats.duplicate_ids.is_empty() {
            warn!("worldgen content index: {} duplicate placement ids", index.stats.duplicate_ids.len());
        }
        if let Some(libs) = c.rock_libraries.clone().filter(|_| c.all().any(|p| p.class == ROCK_LIBRARY)) {
            if !app.is_plugin_added::<RockgenPlugin>() {
                app.add_plugins(RockgenPlugin);
            }
            // RG-P5b: solid through the physics shape source (added before; `--off physics`: none to wrap).
            mw_walkers_bevy::physics::add_rock_shapes(app, libs.clone());
            app.insert_resource(RockLibrarySource(libs))
                .add_systems(Startup, register_rock_spawner.after(crate::exterior::SpawnersSetup));
        }
        if !c.about.is_empty() {
            let about = c.about.clone();
            app.kit_value(WORLD_READOUT, move |_| Some(KitValue::Text(about.clone())));
        }
        if !c.standins.is_empty() {
            add_standins(app, c.standins.clone());
        }
        add_game_models(app, c);
    }
    let mut own = MemoryIndex::new();
    own.insert(&index);
    app.insert_resource(WorldIndexSource(Arc::new(WorldgenIndex { own, base })));
    add_live_filter(app, setup.octaves, setup.timings.clone(), setup.rebuild.clone());
    crate::worldgen_roads::add(app, ext, setup.roads.as_ref());
}

/// The libraries [`register_rock_spawner`] builds the library rocks' spawner from.
#[derive(Resource)]
struct RockLibrarySource(Arc<Libraries>);

/// Startup, after the exterior's spawners and before the `PostStartup` hooks that wrap them: the library rocks'
/// [`RockSpawner`] for [`ROCK_LIBRARY`] (RG-P5a): every variant's LOD meshes once, the materials of
/// `rock_textures.toml` ([`crate::rock_materials`]) at the live `rockgen.material.*` / `rockgen.lod.*` values.
#[allow(clippy::too_many_arguments)] // a system's parameters
fn register_rock_spawner(
    source: Res<RockLibrarySource>,
    spawners: Option<ResMut<PlacementSpawners>>,
    vfs: Option<Res<SharedVfs>>,
    server: Res<AssetServer>,
    tunables: Option<Res<Tunables>>,
    debug: Res<RockDebug>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RockMaterial>>,
) {
    let (Some(mut spawners), Some(vfs)) = (spawners, vfs) else {
        warn!("worldgen rocks library: no placement spawners or VFS; library rocks not drawn");
        return;
    };
    let libs = &source.0;
    let (settings, lod) = tunables.map_or_else(
        || (RockMaterialSettings::default(), RockLodSettings::default()),
        |t| (RockMaterialSettings::from_tunables(&t.0), RockLodSettings::from_tunables(&t.0)),
    );
    let levels = libs.classes().filter_map(|c| libs.get(c)).flat_map(|l| &l.variants).map(|v| v.lods.lods.len()).max();
    let levels = u32::try_from(levels.unwrap_or(1)).unwrap_or(u32::MAX);
    let companions = TextureCompanions::read(&vfs.0);
    let table = RockTextureTable::shipped();
    let set = material_set(&table, &vfs.0, &companions, &server, &settings, levels, debug.lod_tint, &mut materials);
    let spawner = RockSpawner::new(libs, &mut meshes, &set, lod);
    info!(
        "worldgen rocks library: {} classes, {} meshes ({levels} LOD levels), default texture {}",
        libs.len(),
        spawner.mesh_count(),
        table.default
    );
    spawners.set(ROCK_LIBRARY, Arc::new(spawner));
}

/// The looks [`register_standin_spawners`] builds the plants' spawners from.
#[derive(Resource)]
struct StandinLooks(HashMap<VfsPath, StandinLook>);

/// The stand-ins a body cannot walk through.
const SOLID_STANDINS: &[PlacementClass] = &[SCATTER_PLANTS[0], WORLD_HOUSES];

/// The stand-in plants' spawners, the trees' trunks as shapes (physics added before) and the scatter layers' gates.
fn add_standins(app: &mut App, looks: HashMap<VfsPath, StandinLook>) {
    mw_walkers_bevy::physics::add_plant_shapes(app, SOLID_STANDINS, looks.clone());
    app.add_plugins(ScatterPlugin)
        // As the near trees of a forest: a lamp's shadow cache does not follow a batch that still fills.
        .register_required_components::<PlantBatch, sf_world_bevy::NotLampShadowCaster>()
        .insert_resource(StandinLooks(looks))
        .add_systems(Startup, register_standin_spawners.after(crate::exterior::SpawnersSetup))
        .add_systems(PostStartup, gate_scatter.after(PhysicsHooked));
}

/// Every scatter class with its layer.
fn scatter_classes() -> impl Iterator<Item = (PlacementClass, ScatterLayer)> {
    std::iter::once((ROCK_LIBRARY, ScatterLayer::Rocks)).chain(SCATTER_PLANTS.into_iter().zip(PLANT_LAYERS))
}

/// The scatter classes of `c` that also hold models of the game draw those as statics; nothing for a content without any.
fn add_game_models(app: &mut App, c: &WorldgenContent) {
    let generated = |m: &VfsPath| c.standins.contains_key(m) || sf_rockgen::placed::parse_model_id(m.as_str()).is_some();
    let mixed: Vec<_> = scatter_classes()
        .filter(|(class, _)| c.all().any(|p| p.class == *class && p.model.as_ref().is_some_and(|m| !generated(m))))
        .collect();
    if mixed.is_empty() {
        return;
    }
    let own: Arc<HashSet<VfsPath>> = Arc::new(c.all().filter_map(|p| p.model.as_ref()).filter(|m| generated(m)).cloned().collect());
    let set = move |spawners: Option<ResMut<PlacementSpawners>>| {
        let Some(mut spawners) = spawners else { return };
        for (class, layer) in &mixed {
            beside_models(&mut spawners, *class, *layer, &own);
        }
    };
    app.add_systems(Startup, set.after(crate::exterior::SpawnersSetup).after(register_rock_spawner).after(register_standin_spawners));
}

/// The plant layers, in [`SCATTER_PLANTS`]' order.
const PLANT_LAYERS: [ScatterLayer; 3] = [ScatterLayer::Canopy, ScatterLayer::Understorey, ScatterLayer::Ground];

/// Startup, as [`register_rock_spawner`]: the stand-ins' spawner for every class of [`SCATTER_PLANTS`].
fn register_standin_spawners(
    looks: Res<StandinLooks>,
    spawners: Option<ResMut<PlacementSpawners>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(mut spawners) = spawners else { return };
    let plants = StandinSpawner::new(&looks.0, &mut meshes, &mut materials);
    info!("worldgen plants: {} stand-in meshes", plants.mesh_count());
    for (class, layer) in SCATTER_PLANTS.into_iter().zip(PLANT_LAYERS) {
        spawners.set(class, Arc::new(plants.on(layer)));
    }
    // Seen as far as a tree; no layer switch hides them.
    spawners.set(WORLD_HOUSES, Arc::new(plants.on(ScatterLayer::Canopy)));
}

/// `PostStartup`, outside the physics hook ([`PhysicsHooked`]): what a gate hides is not solid either.
fn gate_scatter(spawners: Option<ResMut<PlacementSpawners>>) {
    let Some(mut spawners) = spawners else { return };
    for (class, layer) in scatter_classes() {
        gate(&mut spawners, class, layer);
    }
}

#[cfg(test)]
mod tests {
    use sf_physics_bevy::{PhysicsShapeSource, PhysicsStreaming};
    use sf_world::{IndexedPlacement, PlacementFlags, PlacementId, RecordRef};
    use sf_world_bevy::ActivateCx;
    use sf_worldgen::scatter_species::Layer;

    use super::*;

    /// A tree that comes near is handed to physics, one whose layer is switched off is not: the gate is outside the hook.
    #[test]
    fn a_hidden_tree_is_not_solid() {
        for shown in [true, false] {
            let model = VfsPath::new("standin/tree").unwrap();
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<PlacementSpawners>()
                .init_resource::<PhysicsStreaming>()
                .init_resource::<Assets<Mesh>>()
                .init_resource::<Assets<StandardMaterial>>()
                .insert_resource(PhysicsShapeSource(Arc::new(|_: &str| None)));
            add_standins(&mut app, HashMap::from([(model.clone(), StandinLook::of_layer(Layer::Canopy))]));
            let mut tunables = app.world_mut().resource_mut::<Tunables>();
            let id = tunables.0.id("scatter.show.canopy").unwrap();
            tunables.0.set_text(id, if shown { "true" } else { "false" }).unwrap();
            app.update();
            let tree = IndexedPlacement {
                placement: Placement {
                    id: PlacementId::from_key("test", b"tree"),
                    base: RecordRef::new("plant", "tree"),
                    model: Some(model),
                    transform: sf_coords::WorldTransform::from_pos(WorldPos::ORIGIN),
                    class: SCATTER_PLANTS[0],
                    flags: PlacementFlags::empty(),
                },
                radius: 1.0,
            };
            let spawner = app.world().resource::<PlacementSpawners>().for_class(SCATTER_PLANTS[0]).cloned().unwrap();
            let cell_entity = app.world_mut().spawn_empty().id();
            let cx = ActivateCx { worldspace: &WorldspaceId::new("test"), cell: IVec3::ZERO, cell_entity, discard: false };
            spawner.activate(app.world_mut(), &cx, &tree);
            assert_eq!(app.world().resource::<PhysicsStreaming>().pending_count(), usize::from(shown));
        }
    }
}
