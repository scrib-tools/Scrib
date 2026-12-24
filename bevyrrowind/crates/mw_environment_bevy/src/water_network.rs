//! The simulated waters (RF-6, `water-river-flow.md`) in the game, as many as a world has: a host gives each its ground, springs,
//! drains and pools ([`Waters`]); one worker thread solves them one after another, then each network's mesh is drawn as a
//! [`WaterMeshSurface`] and the same water answers the CPU query (wading, swimming, floating). [`WaterNetworks`] keeps the result for
//! the app's life; its entities are spawned under the worldspace's root each time the world is entered. No kinds of water:
//! whatever the ground makes.
//!
//! [`SHOW`] paints the surface in false colours instead (level, speed, agitation), each from 0 (its lowest, for the
//! level) in blue to its 99th percentile in red; [`NetworkStatus`] says it in one line.

use std::path::PathBuf;
use std::sync::Arc;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Instant;

use bevy_app::{App, Update};
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_log::{error, info, warn};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use glam::{DVec2, DVec3, Vec3};
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Group, Id, Scope, Source, def};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_water::network::save::{self, Answer, NetworkJob, solve_or_load};
pub use sf_water::network::save::{GroundFn, folder};
use sf_water::network::spray::Spray;
use sf_water::network::{self, Inflow, NetworkError, Outlet, Pool, Rest};
use sf_water::solids::{TileFn, solid_ground};
use sf_water::{Fall, FallSheet, SheetSettings, WaterLevels, Network, NetworkInput, NetworkMesh, NetworkSettings, WaterBody, WaterKind, WaterShape, WaveTerms, WorldspaceWater};
use sf_water_bevy::fall::WaterFallSettings;
use sf_water_bevy::{RestBodies, RestBodySource, RestLevels, WaterMeshSurface, WaterRegionsInput};
pub use sf_water_fx_bevy::ShadeMarch;
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};
use sf_world_bevy::big_space::prelude::Stationary;

/// What [`SHOW`] offers, in the order of [`paint`]'s quantities after the water itself.
const VIEWS: &[&str] = &["water", "level", "current", "agitation"];

/// `water.network.show`: what a simulated water's surface shows.
pub const SHOW: Def<&'static str> = def!(choice "water.network.show" = "water")
    .choices(VIEWS)
    .help("Simulated inland water: draw the water, or its level, speed or agitation in false colours (blue lowest, red highest)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .group(Group::Water);

/// What [`DRAW`] offers: the network's own mesh tiles, or the water level map on the one clipmap.
const DRAWS: &[&str] = &["mesh", "map"];

/// `water.network.draw`: who draws a simulated water's surface (`water-seams.md` J5 amended): the network's own
/// mesh tiles (owner 2026-12-20: rivers and lakes keep their own simulation and mesh), or the one water clipmap
/// (the live A/B arm). Either way the network is a rest body of the water level map, as data; the switch sets
/// only its mesh share, from which the clipmap and the tiles take one owner per pixel. Falls keep their sheets.
pub const DRAW: Def<&'static str> = def!(choice "water.network.draw" = "mesh")
    .choices(DRAWS)
    .help("Simulated inland water: its own mesh tiles (mesh) or through the one water surface's map (map, the A/B arm)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .group(Group::Water);

/// This module's tunables (the app's catalog).
pub const TUNABLES: &[&dyn AnyDef] = &[&SHOW, &DRAW, &network::world::WORLD_WATERS, &network::world::SOLIDS];

/// One connected water to run until it rests.
#[derive(Clone)]
pub struct Waters {
    /// Its name: the query's body id. A second one with the same id takes the first one's place.
    pub id: RecordId,
    pub worldspace: WorldspaceId,
    /// The bare land.
    pub ground: GroundFn,
    /// What stands on it and the water goes round.
    pub solids: Option<TileFn>,
    pub inflows: Vec<Inflow>,
    pub outlets: Vec<Outlet>,
    /// Standing water to start from: a lake nothing flows through.
    pub pools: Vec<Pool>,
    /// Smallest cell; `None`: `water.network.cell_m`.
    pub cell_m: Option<f64>,
    /// Where this water is kept once it rests, a folder of its own; `None`: run at every start.
    pub folder: Option<PathBuf>,
}

struct Solved {
    network: Arc<Network>,
    /// All that is drawn, made on the worker: the frame it arrives in only stores it.
    drawn: Vec<Mesh>,
    levels: Arc<WaterLevels>,
    sheet_meshes: Vec<Mesh>,
    mesh: Box<NetworkMesh>,
    /// The rest field flattened for the water level map (`water-seams.md` J4).
    rest: sf_water::NetworkRest,
    ranges: [[f32; 2]; 3],
    sheets: Vec<FallSheet>,
    sprays: Vec<Spray>,
    feet: Vec<Vec<network::foot::Foot>>,
    origin: DVec2,
    seconds: f64,
    loaded: bool,
}

/// What the worker is asked, and what it answers; the number tells a water from an earlier one of the same id.
type Asked = (u64, Waters, NetworkSettings);
type Answered = (u64, RecordId, Result<Solved, String>);

/// What is drawn of a water: made once, spawned at every entry of its world.
struct Kept {
    surface: Vec<Handle<Mesh>>,
    levels: Arc<WaterLevels>,
    /// What the false-colour views are painted from, once [`SHOW`] asks for one.
    mesh: Box<NetworkMesh>,
    sheets: Vec<Handle<Mesh>>,
    sprays: Vec<Spray>,
    feet: Vec<Vec<network::foot::Foot>>,
    falls: NetworkFalls,
    /// The network as a rest body of the water level map and its levels for the mirror plane: in the map only on
    /// the `map` arm of [`DRAW`] ([`view`] adds and removes it).
    rest: (RestBodySource, RestLevels),
}

struct Entry {
    number: u64,
    worldspace: WorldspaceId,
    /// For what the land shades ([`shade`]).
    ground: GroundFn,
    status: NetworkStatus,
    kept: Option<Kept>,
    /// The worldspace root its entities stand under; another one: the world was entered again.
    root: Option<Entity>,
    /// Which false-colour views stand there.
    painted: [bool; 3],
}

/// Every simulated water of the app, by id.
#[derive(Resource)]
pub struct WaterNetworks {
    list: BTreeMap<RecordId, Entry>,
    settings: NetworkSettings,
    ask: mpsc::Sender<Asked>,
    answers: Mutex<mpsc::Receiver<Answered>>,
    asked: u64,
    /// Another number whenever a water was kept or replaced.
    changed: u64,
}

impl WaterNetworks {
    /// Solves `waters` after those asked before, or reads it back if it ran before; its surface appears when it is done.
    pub fn start(&mut self, waters: Waters) {
        self.asked += 1;
        let entry = Entry { number: self.asked, worldspace: waters.worldspace.clone(), ground: waters.ground.clone(), status: NetworkStatus::default(), kept: None, root: None, painted: [false; 3] };
        if self.list.insert(waters.id.clone(), entry).is_some() {
            warn!("water network {}: replaced", waters.id);
        }
        if self.ask.send((self.asked, waters, self.settings)).is_err() {
            error!("water networks: the worker is gone, no water");
        }
    }

    #[must_use]
    pub fn status(&self, id: &RecordId) -> Option<&NetworkStatus> {
        self.list.get(id).map(|e| &e.status)
    }

    /// Where the water `id` falls, once it rests.
    #[must_use]
    pub fn falls(&self, id: &RecordId) -> Option<&NetworkFalls> {
        self.list.get(id)?.kept.as_ref().map(|k| &k.falls)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &NetworkStatus)> {
        self.list.iter().map(|(id, e)| (id, &e.status))
    }
}

/// What is drawn, in one line: still running, failed, or what the colours mean. Empty when only the water shows.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkLine(pub String);

#[derive(Resource, Clone, Copy)]
struct Show(Id<&'static str>);

#[derive(Resource, Clone, Copy)]
struct Draw(Id<&'static str>);

/// One water: how its solve went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkStatus {
    /// How the solve ended; `None` while it runs, or when it failed.
    pub rest: Option<Rest>,
    pub cells: usize,
    /// Wall time until it was there, solved or read back.
    pub seconds: f64,
    /// Read back from [`Waters::folder`], not solved.
    pub loaded: bool,
    /// Lowest and highest value of each false-colour view.
    ranges: [[f32; 2]; 3],
    /// Why there is no water.
    pub failed: Option<String>,
}

/// Where the simulated water falls, once it rests: from which lip, how much, how fast, onto what. World XZ and heights,
/// metres. For what draws and sounds the falls; the water's own mesh leaves them open.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkFalls {
    pub worldspace: WorldspaceId,
    pub falls: Vec<Fall>,
    /// The falling water itself, every fall's unbroken sheets, XZ around `origin`.
    pub sheets: Vec<FallSheet>,
    pub origin: DVec2,
}

/// A drawn surface of the network and which of [`VIEWS`] it is.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkView(pub usize);

/// A drawn sheet of falling water: shown with the water itself, while `water.falls` is on.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkSheet;

/// The droplets and the mist of a sheet ([`sf_water_fx_bevy::FallSpray`]): shown with it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkSpray;

/// The falling sheets' tunables, registered and read (Restart).
pub(crate) fn sheet_settings(app: &mut App) -> SheetSettings {
    let [min_flow, row] = [&network::sheet::FALL_MIN_FLOW, &network::sheet::FALL_ROW_M].map(|d| app.add_tunable(d).id());
    let manning = app.add_tunable(&network::NETWORK_MANNING_N).id();
    let t = app.world().resource::<Tunables>();
    SheetSettings { min_flow: t.read(min_flow), row_m: t.read(row), manning: t.read(manning) }
}

/// The side of the pieces a surface is drawn in, registered and read (Restart).
pub(crate) fn tile_side(app: &mut App) -> f32 {
    // Read by the bake, from the records; here so that it is listed and a file may set it.
    app.add_tunable(&sf_water::solids::SOLID_GAP_M);
    let side = app.add_tunable(&network::NETWORK_TILE_M).id();
    app.world().resource::<Tunables>().read(side)
}

/// The solve's tunables, registered (by the water setup too: every world has them) and read (Restart).
pub(crate) fn settings(app: &mut App, cell_m: Option<f64>) -> NetworkSettings {
    let [cell, manning, film, courant, rest, share, outflow] = [
        &network::NETWORK_CELL_M,
        &network::NETWORK_MANNING_N,
        &network::NETWORK_FILM_M,
        &network::NETWORK_COURANT,
        &network::NETWORK_REST_M_PER_MIN,
        &network::NETWORK_REST_SHARE,
        &network::NETWORK_REST_OUTFLOW,
    ]
    .map(|d| app.add_tunable(d).id());
    let [fall_drop, fall_grade, fall_drowned] = [&network::FALL_MIN_DROP_M, &network::FALL_MIN_GRADE, &network::FALL_DROWNED_M].map(|d| app.add_tunable(d).id());
    let [coarser, to_shore, steps, starts, search] =
        [&network::NETWORK_COARSER, &network::NETWORK_TO_SHORE, &network::NETWORK_STEPS, &network::NETWORK_COARSE_STARTS, &network::NETWORK_SEARCH_CELLS].map(|d| app.add_tunable(d).id());
    // Read when a water is spawned; registered here so every world has it.
    let _tile = tile_side(app);
    let t = app.world().resource::<Tunables>();
    NetworkSettings {
        cell_m: cell_m.unwrap_or_else(|| t.read(cell)),
        coarser: t.read(coarser),
        to_shore: t.read(to_shore),
        manning: t.read(manning),
        film_m: t.read(film),
        courant: t.read(courant),
        rest_m_per_min: t.read(rest),
        rest_share: t.read(share),
        rest_outflow: t.read(outflow),
        steps: t.read(steps),
        coarse_starts: t.read(starts),
        search_cells: t.read(search),
        fall_drop_m: t.read(fall_drop),
        fall_grade: t.read(fall_grade),
        fall_drowned_m: t.read(fall_drowned),
        // Half the machine: the frame goes on beside it.
        threads: std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)),
    }
}

/// Asks for the water of `waters` ([`WaterNetworks::start`]); the first call brings the systems.
pub fn add(app: &mut App, waters: Waters) {
    if !app.is_plugin_added::<WaterNetworksPlugin>() {
        app.add_plugins(WaterNetworksPlugin);
    }
    app.world_mut().resource_mut::<WaterNetworks>().start(waters);
}

/// The collection, its worker and its systems, once an app. Without a water it costs a few comparisons a frame.
pub struct WaterNetworksPlugin;

impl bevy_app::Plugin for WaterNetworksPlugin {
    fn build(&self, app: &mut App) {
        let (settings, sheet, tile_m) = (settings(app, None), sheet_settings(app), tile_side(app));
        let show = app.add_tunable(&SHOW).id();
        let draw = app.add_tunable(&DRAW).id();
        let (ask, asked) = mpsc::channel::<Asked>();
        let (answer, answers) = mpsc::channel::<Answered>();
        // One after another: a solve takes its own share of the machine (`NetworkSettings::threads`).
        let work = move || {
            for (number, waters, set) in asked {
                let solved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| solve(&waters, &set, &sheet, tile_m)));
                let solved = solved.map_or_else(|_| Err("the solve panicked".into()), |s| s.map_err(|e| format!("{e:?}")));
                if answer.send((number, waters.id, solved)).is_err() {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("water-networks".into()).spawn(work).expect("spawn the water networks' thread");
        app.insert_resource(WaterNetworks { list: BTreeMap::new(), settings, ask, answers: Mutex::new(answers), asked: 0, changed: 0 })
            .insert_resource(Show(show))
            .insert_resource(Draw(draw))
            .init_resource::<NetworkLine>()
            .init_resource::<sf_water_bevy::fall_foot::WaterFallFeet>()
            .add_systems(Update, (arrive, place, feet, view).chain())
            // Where a fall lands: foam and rings. After the people and things are listed, before the water takes the list.
            .add_systems(bevy_app::PostUpdate, sf_water_bevy::fall_foot::feed_feet.after(crate::reactive_bodies::feed_bodies).before(sf_water_bevy::WaterSystems::Drive).run_if(resource_exists::<sf_water_bevy::reactive::WaterBodies>));
    }
}

/// What is solved, or looked for on disk: `settings` with the water's own cell.
fn job(waters: &Waters, settings: NetworkSettings) -> NetworkJob {
    let cell_m = waters.cell_m.unwrap_or(settings.cell_m);
    let land = waters.ground.clone();
    NetworkJob {
        ground: waters.solids.as_ref().map_or_else(|| land.clone(), |tiles| solid_ground(land.clone(), tiles.clone(), cell_m)),
        inflows: waters.inflows.clone(),
        outlets: waters.outlets.clone(),
        pools: waters.pools.clone(),
        settings: NetworkSettings { cell_m, ..settings },
    }
}

/// Whether `waters` would be read back, not solved.
pub(crate) fn is_kept(waters: &Waters, settings: NetworkSettings) -> bool {
    waters.folder.as_ref().is_some_and(|folder| save::is_kept(&job(waters, settings), folder))
}

fn solve(waters: &Waters, set: &NetworkSettings, sheet: &SheetSettings, tile_m: f32) -> Result<Solved, NetworkError> {
    let t = Instant::now();
    let job = job(waters, *set);
    let ground = |p: DVec2| (job.ground)(p);
    let Answer { network, loaded, trouble } = match &waters.folder {
        Some(folder) => solve_or_load(&job, folder),
        None => Answer { network: Network::solve(&NetworkInput { ground: &ground, inflows: &job.inflows, outlets: &job.outlets, pools: &job.pools }, &job.settings), loaded: false, trouble: None },
    };
    if let Some(trouble) = trouble {
        warn!("water network {}: the saved water was not used or not kept, {trouble}", waters.id);
    }
    let network = network?;
    let middle = waters.inflows.first().map(|i| i.area.middle()).or_else(|| waters.pools.first().map(|p| p.at));
    let origin = middle.unwrap_or_default().round();
    let mesh = network.mesh(&ground, origin);
    let rest = sf_water::NetworkRest::of(&network);
    let sheets: Vec<FallSheet> = network.falls().iter().flat_map(|f| f.sheets(&ground, &|p| network.sample(p), origin, sheet)).collect();
    let drawn = mesh.tiles(tile_m).into_iter().map(|tile| {
        let mut drawn = gpu_mesh(&tile);
        drawn.insert_attribute(sf_water_bevy::mesh::ATTRIBUTE_WATER_FLOW, tile.current.clone());
        drawn
    });
    Ok(Solved {
        drawn: drawn.collect(),
        // 16 x 16 squares a tile.
        levels: Arc::new(network.levels(origin, tile_m / 16.0)),
        sheet_meshes: sheets.iter().map(sf_water_bevy::fall::sheet_mesh).collect(),
        ranges: [0, 1, 2].map(|k| range(&quantity(&mesh, k), k == 0)),
        sprays: sheets.iter().filter_map(Spray::of).collect(),
        feet: sheets.iter().map(network::foot::feet).collect(),
        network: Arc::new(network),
        mesh: Box::new(mesh),
        rest,
        sheets,
        origin,
        seconds: t.elapsed().as_secs_f64(),
        loaded,
    })
}

/// A finished water, one a frame: log, query, meshes.
#[allow(clippy::cast_possible_truncation)] // the mirror levels' origin in f32 render space (world coordinates)
fn arrive(mut networks: ResMut<WaterNetworks>, mut meshes: ResMut<Assets<Mesh>>, water: Option<ResMut<crate::water::Water>>, rest_bodies: Option<ResMut<RestBodies>>) {
    let networks = &mut *networks;
    let Ok((number, id, solved)) = networks.answers.get_mut().unwrap_or_else(PoisonError::into_inner).try_recv() else { return };
    let Some(entry) = networks.list.get_mut(&id).filter(|e| e.number == number) else { return };
    let Solved { network, drawn, levels, sheet_meshes, mesh, rest: network_rest, ranges, sheets, sprays, feet, origin, seconds, loaded } = match solved {
        Ok(solved) => solved,
        Err(why) => {
            error!("water network {id}: no water, {why}");
            entry.status.failed = Some(why);
            return;
        }
    };
    let rest = network.rest.clone();
    let cells = network.cells().count();
    // The sloping water's levels for the SSPR mirror plane (J5): shared with the mesh tiles' `Arc` so a shown
    // mesh and its rest body count once in `mirror_plane`.
    let rest_levels = RestLevels { levels: levels.clone(), origin: Vec3::new(origin.x as f32, 0.0, origin.y as f32) };
    info!(
        "water network {id}: {cells} cells, {} triangles in {} tiles, {} in {seconds:.2} s, at rest: {} ({} steps, {} grids, {:.1} % still, {:.1} % trembling), in {:.2} m3/s, out {:.2?}",
        mesh.indices.len() / 3, drawn.len(), if loaded { "read back" } else { "solved" }, rest.settled, rest.steps, rest.grids, rest.share * 100.0, rest.trembling * 100.0, rest.inflow, rest.outflow
    );
    for why in &network.dropped {
        error!("water network {id}: a spring or a pool was left out, {why:?}");
    }
    if !rest.settled {
        warn!("water network {id}: still moving, worst at {:?}", rest.worst.first());
    }
    for f in network.falls() {
        info!("water network {id}: a fall of {:.2} m3/s, {:.1} m down, {:.1} m wide at {:.1}", f.discharge, f.drop, f.lip.iter().map(|l| l.width).sum::<f64>(), f.lip[f.lip.len() / 2].at);
    }
    entry.status.ranges = ranges;
    entry.kept = Some(Kept {
        surface: drawn.into_iter().map(|tile| meshes.add(tile)).collect(),
        levels,
        mesh,
        sheets: sheet_meshes.into_iter().map(|s| meshes.add(s)).collect(),
        sprays,
        feet,
        falls: NetworkFalls { worldspace: entry.worldspace.clone(), falls: network.falls().to_vec(), sheets, origin },
        rest: (RestBodySource::Network(network_rest), rest_levels),
    });
    networks.changed += 1;
    (entry.status.cells, entry.status.seconds, entry.status.loaded, entry.status.rest) = (cells, seconds, loaded, Some(rest));
    // A water solved again leaves the map; [`view`] puts the new one in.
    if let Some(mut bodies) = rest_bodies {
        bodies.remove(&format!("{id}"));
    }
    if let Some(water) = water {
        let body = WaterBody {
            id,
            worldspace: entry.worldspace.clone(),
            kind: WaterKind::River,
            shape: WaterShape::Bounds,
            level: 0.0,
            priority: 0,
            optics: None,
            waves: WaveTerms::for_kind(WaterKind::River),
            flow: None,
        };
        let world = &mut water.into_inner().world;
        if world.get(&entry.worldspace).is_none() {
            world.insert(entry.worldspace.clone(), WorldspaceWater::new(Vec::new()));
        }
        if let Some(ws) = world.get_mut(&entry.worldspace) {
            ws.add_network(body, network);
        }
    }
}

/// Spawns the kept waters under their worldspace's root, again whenever that is a new one (leaving the world despawns them with it);
/// a false-colour view only once [`SHOW`] asks for it.
#[allow(clippy::too_many_arguments)] // system parameters
fn place(mut commands: Commands, (tunables, show): (Res<Tunables>, Res<Show>), mut meshes: ResMut<Assets<Mesh>>, mut networks: ResMut<WaterNetworks>, registry: Res<WorldspaceRegistry>, mut materials: ResMut<Assets<StandardMaterial>>, regions: Option<Res<WaterRegionsInput>>) {
    let view = asked_view(&tunables, *show);
    let new = |e: &Entry, root: Entity| e.root != Some(root);
    let due = |e: &Entry| e.kept.is_some() && registry.get(&e.worldspace).is_some_and(|w| new(e, w.root) || view > 0 && !e.painted[view - 1]);
    if !networks.list.values().any(due) {
        return;
    }
    let look = regions.and_then(|r| r.looks.get(usize::from(mw_water::optics_index(crate::worldgen_water::LOOK))).copied()).unwrap_or_default();
    for entry in networks.list.values_mut().filter(|e| due(e)) {
        let (Some(kept), Some(world)) = (&entry.kept, registry.get(&entry.worldspace)) else { continue };
        let (cell, transform) = sf_world_bevy::to_grid(WorldPos::from_f64(DVec3::new(kept.falls.origin.x, 0.0, kept.falls.origin.y)));
        let place = || (cell, transform, Stationary, RenderLayers::layer(world.layer), ChildOf(world.root), Visibility::Hidden);
        let entered = new(entry, world.root);
        if entered {
            (entry.root, entry.painted) = (Some(world.root), [false; 3]);
        }
        if view > 0 && !entry.painted[view - 1] {
            entry.painted[view - 1] = true;
            let mut painted = gpu_mesh(&kept.mesh);
            painted.insert_attribute(Mesh::ATTRIBUTE_COLOR, paint(&quantity(&kept.mesh, view - 1), entry.status.ranges[view - 1]));
            let plain = materials.add(StandardMaterial { unlit: true, double_sided: true, cull_mode: None, ..StandardMaterial::default() });
            commands.spawn((NetworkView(view), Mesh3d(meshes.add(painted)), MeshMaterial3d(plain), place()));
        }
        if !entered {
            continue;
        }
        for tile in &kept.surface {
            commands.spawn((NetworkView(0), WaterMeshSurface::sloping(tile.clone(), look, kept.levels.clone()), place()));
        }
        for sheet in &kept.sheets {
            commands.spawn((NetworkSheet, WaterMeshSurface::falling(sheet.clone(), look), place()));
        }
        // Each at its own foot, looking downstream.
        for spray in &kept.sprays {
            let foot = spray.at;
            let (cell, at) = sf_world_bevy::to_grid(WorldPos::from_f64(foot));
            let at = at.with_rotation(sf_water_fx_bevy::facing(spray.along));
            let shade = shade(entry.ground.clone(), foot, spray.rise());
            commands.spawn((NetworkSpray, sf_water_fx_bevy::FallSpray(*spray), shade, cell, at, Stationary, RenderLayers::layer(world.layer), ChildOf(world.root), Visibility::Hidden));
        }
    }
}

/// The falls that foam and make rings are those of the worldspace the player is in.
fn feet(networks: Res<WaterNetworks>, active: Option<Res<ActiveWorldspace>>, mut feet: ResMut<sf_water_bevy::fall_foot::WaterFallFeet>, mut last: Local<Option<(u64, WorldspaceId)>>) {
    let here = active.and_then(|a| a.0.clone()).unwrap_or_else(mw_world::ids::exterior);
    if last.as_ref().is_some_and(|(changed, ws)| *changed == networks.changed && *ws == here) {
        return;
    }
    feet.0 = networks.list.values().filter(|e| e.worldspace == here).filter_map(|e| e.kept.as_ref()).flat_map(|k| k.feet.iter().cloned()).collect();
    *last = Some((networks.changed, here));
}

/// What the land lets through of a light to the spray at `foot`: the ground's shadow height there toward the light
/// ([`sf_terrain_bevy::sf_terrain::shadow`], as the far shadow map has it), against the spray from the water up to `rise`. The ground
/// alone: no rocks, trees or houses.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn shade(ground: GroundFn, foot: DVec3, rise: f64) -> sf_water_fx_bevy::FallShade {
    use sf_terrain_bevy::sf_terrain::shadow::{ShadowMarch, shadow_height, visibility};
    /// Half the sun's disc, metres of penumbra for a metre to what casts the shadow.
    const PENUMBRA: f32 = 0.005; // tunables: const (physics: the sun is 0.53 degrees wide)
    /// The first look at the ground, metres from the foot.
    const FIRST: f64 = 1.0; // tunables: const (maths: closer is the spray's own cliff and pool)
    sf_water_fx_bevy::FallShade(Arc::new(move |toward, march| {
        if f64::from(march.reach_m) <= FIRST {
            return 1.0;
        }
        let height = |x: f64, z: f64| ground(DVec2::new(x, z)).map(|h| h as f32);
        let march = ShadowMarch { steps: march.steps, first: FIRST, reach: f64::from(march.reach_m) };
        let high = shadow_height(&height, [foot.x, foot.z], toward.as_dvec3().to_array(), march);
        [0.1, 0.5, 1.0].iter().map(|k| visibility(high, (foot.y + k * rise) as f32, PENUMBRA)).sum::<f32>() / 3.0
    }))
}

/// The place in [`VIEWS`] of what [`SHOW`] asks for.
fn asked_view(tunables: &Tunables, show: Show) -> usize {
    let name = tunables.read(show.0);
    VIEWS.iter().position(|v| *v == name).unwrap_or(0)
}

/// The place in [`DRAWS`] of what [`DRAW`] asks for: 0 = the network's own mesh tiles, 1 = the water level map.
fn asked_draw(tunables: &Tunables, draw: Draw) -> usize {
    let name = tunables.read(draw.0);
    DRAWS.iter().position(|d| *d == name).unwrap_or(0)
}

/// What shows with the falling water.
type Falling = (Or<(With<NetworkSheet>, With<NetworkSpray>)>, Without<NetworkView>);

/// Shows the view [`SHOW`] asks for and the draw [`DRAW`] asks for, and says what the colours mean: the
/// network's own mesh tiles show only on the `mesh` arm (the `map` arm is drawn by the water level map on the
/// one clipmap), its false-colour views whenever asked, and the falling water with the water itself (J5). The
/// networks are rest bodies of the water level map on both arms; the arm sets who draws them (`RestBody::drawn`):
/// on `mesh` the map gives their pixels to their tiles and the clipmap leaves them (`water-seams.md` J5 amended).
#[allow(clippy::too_many_arguments)] // system parameters
fn view(
    tunables: Res<Tunables>,
    (show, draw): (Res<Show>, Res<Draw>),
    rest_bodies: Option<ResMut<RestBodies>>,
    falls: Option<Res<WaterFallSettings>>,
    networks: Res<WaterNetworks>,
    mut told: ResMut<NetworkLine>,
    mut surfaces: Query<(&NetworkView, &mut Visibility)>,
    mut sheets: Query<&mut Visibility, Falling>,
) {
    let want = asked_view(&tunables, *show);
    let name = VIEWS[want];
    let mesh_drawn = asked_draw(&tunables, *draw) == 0;
    if let Some(mut bodies) = rest_bodies {
        for (id, entry) in &networks.list {
            let Some(kept) = &entry.kept else { continue };
            let id = format!("{id}");
            if !bodies.bodies().iter().any(|b| b.id == id) {
                bodies.set(&id, 0, kept.rest.0.clone());
                bodies.set_levels(&id, Some(kept.rest.1.clone()));
            }
            bodies.set_drawn(&id, mesh_drawn);
        }
    }
    for (of, mut shown) in &mut surfaces {
        let visible = if of.0 == 0 { want == 0 && mesh_drawn } else { of.0 == want };
        shown.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
    }
    let falling = want == 0 && falls.is_none_or(|f| f.shown);
    for mut shown in &mut sheets {
        shown.set_if_neq(if falling { Visibility::Inherited } else { Visibility::Hidden });
    }
    let running = networks.iter().filter(|(_, s)| s.rest.is_none() && s.failed.is_none()).count();
    let failed = networks.iter().find_map(|(id, s)| Some((id, s.failed.as_ref()?)));
    let line = if running > 0 {
        let left = if networks.list.len() > 1 { format!(" ({running} of {} left)", networks.list.len()) } else { String::new() };
        format!("The water is running until it rests...{left}")
    } else if let Some((id, why)) = failed {
        format!("No water in {id}: {why}")
    } else if want == 0 {
        String::new()
    } else {
        let unit = if want == 1 { "m" } else { "m/s" };
        let each = networks.iter().map(|(_, s)| s.ranges[want - 1]).map(|[low, high]| format!("blue {low:.2} {unit}, green {:.2}, red {high:.2} or more", f32::midpoint(low, high)));
        format!("{name}: {}", each.collect::<Vec<_>>().join("; "))
    };
    told.set_if_neq(NetworkLine(line));
}

fn gpu_mesh(from: &NetworkMesh) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, from.positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, from.normals.clone());
    mesh.insert_indices(Indices::U32(from.indices.clone()));
    mesh
}

/// The values of view `k + 1` of [`VIEWS`], a vertex each.
fn quantity(mesh: &NetworkMesh, k: usize) -> Vec<f32> {
    match k {
        0 => mesh.positions.iter().map(|p| p[1]).collect(),
        1 => mesh.current.iter().map(|c| c[0].hypot(c[1])).collect(),
        _ => mesh.agitation.clone(),
    }
}

/// The range shown: from 0, or from the 1st percentile for a level, to the 99th.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn range(values: &[f32], from_lowest: bool) -> [f32; 2] {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let share = |q: f32| sorted.get(((sorted.len().saturating_sub(1)) as f32 * q) as usize).copied().unwrap_or(0.0);
    let low = if from_lowest { share(0.01) } else { 0.0 };
    [low, share(0.99).max(low + 1e-3)]
}

/// A colour per value: blue, cyan, green, yellow, red over the range.
fn paint(values: &[f32], [low, high]: [f32; 2]) -> Vec<[f32; 4]> {
    let ramp = |t: f32| [(4.0 * t - 2.0).clamp(0.0, 1.0), (2.0 - (4.0 * t - 2.0).abs()).clamp(0.0, 1.0), (2.0 - 4.0 * t).clamp(0.0, 1.0), 1.0];
    values.iter().map(|v| ramp(((v - low) / (high - low)).clamp(0.0, 1.0))).collect()
}

#[cfg(test)]
#[path = "water_network_tests.rs"]
mod many_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_math::Vec3;

    /// A fall with a 60 m wall 30 m east of its foot: the low sun behind the wall does not reach it, a sun over the wall or from
    /// the west does, and the edge of the shadow passes over it without a jump.
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::float_cmp)] // small counts; exact zeros and ones
    fn a_wall_toward_the_sun_shades_the_spray() {
        let ground: GroundFn = Arc::new(|p| (p.x.abs() < 500.0).then_some(if p.x > 30.0 { 60.0 } else { 0.0 }));
        let shade = shade(ground, DVec3::ZERO, 3.0).0;
        let march = ShadeMarch { reach_m: 600.0, steps: 40 };
        let sun = |degrees: f32, west: bool| { let e = degrees.to_radians(); Vec3::new(if west { -e.cos() } else { e.cos() }, e.sin(), 0.0) };
        assert_eq!((shade(sun(30.0, false), march), shade(sun(30.0, true), march), shade(sun(80.0, false), march)), (0.0, 1.0, 1.0));
        assert_eq!(shade(sun(30.0, false), ShadeMarch { reach_m: 0.0, ..march }), 1.0, "reach 0: never shaded");
        assert_eq!(shade(sun(30.0, false), ShadeMarch { reach_m: 20.0, ..march }), 1.0, "the wall is out of reach");
        let over: Vec<f32> = (0..4000).map(|k| shade(sun(50.0 + 0.01 * k as f32 / 2.0, false), march)).collect();
        let jump = over.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let part = over.iter().filter(|v| (0.01..0.99).contains(*v)).count();
        let t = Instant::now();
        let asked: f32 = (0..1000).map(|k| shade(sun(20.0 + 0.01 * k as f32, false), march)).sum();
        println!("the shadow's edge takes {:.2} degrees of sun, {jump:.4} at most in 0.005 degrees; one question {:.2} us ({asked})", part as f32 * 0.005, t.elapsed().as_secs_f64() * 1e3);
        assert!(over[0] == 0.0 && over[3999] == 1.0 && jump < 0.02, "{jump}");
    }
}
