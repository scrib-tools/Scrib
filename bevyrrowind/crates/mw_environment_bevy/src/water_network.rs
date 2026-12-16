//! One simulated water (RF-6, `water-river-flow.md`) in the game: a host gives the ground, the springs and the drains
//! ([`Waters`]); the solve runs on a worker thread, then the network's one mesh is drawn as a [`WaterMeshSurface`] and
//! the same water answers the CPU query (wading, swimming, floating). No kinds of water: whatever the ground makes.
//!
//! [`SHOW`] paints the surface in false colours instead (level, speed, agitation), each from 0 (its lowest, for the
//! level) in blue to its 99th percentile in red; [`NetworkStatus`] says it in one line.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use bevy_app::{App, Update};
use bevy_asset::{Assets, RenderAssetUsages};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_log::{error, info, warn};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use glam::{DVec2, DVec3};
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Group, Id, Scope, Source, def};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_water::network::spray::Spray;
use sf_water::network::{self, Inflow, NetworkError, Outlet, Rest};
use sf_water::{Fall, FallSheet, SheetSettings, Network, NetworkInput, NetworkMesh, NetworkSettings, WaterBody, WaterKind, WaterShape, WaveTerms, WorldspaceWater};
use sf_water_bevy::fall::WaterFallSettings;
use sf_water_bevy::{WaterMeshSurface, WaterRegionsInput};
pub use sf_water_fx_bevy::ShadeMarch;
use sf_world::WorldspaceId;
use sf_world_bevy::WorldspaceRegistry;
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

/// This module's tunables (the app's catalog).
pub const TUNABLES: &[&dyn AnyDef] = &[&SHOW];

/// The ground's height at a world XZ, `None` where the world ends.
pub type GroundFn = Arc<dyn Fn(DVec2) -> Option<f64> + Send + Sync>;

/// One connected water to run until it rests.
#[derive(Clone)]
pub struct Waters {
    pub worldspace: WorldspaceId,
    pub ground: GroundFn,
    pub inflows: Vec<Inflow>,
    pub outlets: Vec<Outlet>,
    /// Smallest cell; `None`: `water.network.cell_m`.
    pub cell_m: Option<f64>,
}

struct Solved {
    network: Network,
    mesh: NetworkMesh,
    sheets: Vec<FallSheet>,
    origin: DVec2,
    seconds: f64,
}

#[derive(Resource)]
struct Job {
    worldspace: WorldspaceId,
    /// For what the land shades ([`shade`]).
    ground: GroundFn,
    work: Option<JoinHandle<Result<Solved, NetworkError>>>,
}

#[derive(Resource, Clone, Copy)]
struct Show(Id<&'static str>);

/// The water at rest, and the line that tells what is drawn.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct NetworkStatus {
    /// How the solve ended; `None` while it runs, or when it failed.
    pub rest: Option<Rest>,
    pub cells: usize,
    /// Wall time of the solve.
    pub seconds: f64,
    /// Lowest and highest value of each false-colour view.
    ranges: [[f32; 2]; 3],
    /// Empty when only the water shows.
    pub line: String,
}

/// Where the simulated water falls, once it rests: from which lip, how much, how fast, onto what. World XZ and heights,
/// metres. For what draws and sounds the falls; the water's own mesh leaves them open.
#[derive(Resource, Clone, Debug, PartialEq)]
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
    let [coarser, to_shore, steps] = [&network::NETWORK_COARSER, &network::NETWORK_TO_SHORE, &network::NETWORK_STEPS].map(|d| app.add_tunable(d).id());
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
        fall_drop_m: t.read(fall_drop),
        fall_grade: t.read(fall_grade),
        fall_drowned_m: t.read(fall_drowned),
        // Half the machine: the frame goes on beside it.
        threads: std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)),
    }
}

/// Starts the solve of `waters`; its surface appears when it is done.
pub fn add(app: &mut App, waters: Waters) {
    let (set, sheet) = (settings(app, waters.cell_m), sheet_settings(app));
    let show = app.add_tunable(&SHOW).id();
    let (worldspace, ground) = (waters.worldspace.clone(), waters.ground.clone());
    let work = std::thread::Builder::new().name("water-network".into()).spawn(move || solve(&waters, &set, &sheet)).expect("spawn the water network thread");
    app.insert_resource(Job { worldspace, ground, work: Some(work) })
        .insert_resource(Show(show))
        .insert_resource(NetworkStatus { line: "The water is running until it rests...".into(), ..NetworkStatus::default() })
        .add_systems(Update, (arrive, view).chain())
        // Where a fall lands: foam and rings. After the people and things are listed, before the water takes the list.
        .add_systems(bevy_app::PostUpdate, sf_water_bevy::fall_foot::feed_feet.after(crate::reactive_bodies::feed_bodies).before(sf_water_bevy::WaterSystems::Drive).run_if(resource_exists::<sf_water_bevy::reactive::WaterBodies>));
}

fn solve(waters: &Waters, set: &NetworkSettings, sheet: &SheetSettings) -> Result<Solved, NetworkError> {
    let t = Instant::now();
    let ground = |p: DVec2| (waters.ground)(p);
    let network = Network::solve(&NetworkInput { ground: &ground, inflows: &waters.inflows, outlets: &waters.outlets, pools: &[] }, set)?;
    let origin = waters.inflows.first().map_or(DVec2::ZERO, |i| i.area.middle()).round();
    let mesh = network.mesh(&ground, origin);
    let sheets = network.falls().iter().flat_map(|f| f.sheets(&ground, &|p| network.sample(p), origin, sheet)).collect();
    Ok(Solved { network, mesh, sheets, origin, seconds: t.elapsed().as_secs_f64() })
}

/// The finished water: log, query, meshes.
#[allow(clippy::too_many_arguments)] // system parameters
fn arrive(
    mut commands: Commands,
    mut job: ResMut<Job>,
    mut status: ResMut<NetworkStatus>,
    registry: Res<WorldspaceRegistry>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    regions: Option<Res<WaterRegionsInput>>,
    water: Option<ResMut<crate::water::Water>>,
) {
    if !job.work.as_ref().is_some_and(JoinHandle::is_finished) {
        return;
    }
    let Some(entry) = registry.get(&job.worldspace) else { return };
    let solved = match job.work.take().map(JoinHandle::join) {
        Some(Ok(Ok(solved))) => solved,
        failed => {
            let why = if let Some(Ok(Err(e))) = failed { format!("{e:?}") } else { "the solve panicked".into() };
            error!("water network in {}: no water, {why}", job.worldspace.as_str());
            status.line = format!("No water: {why}");
            return;
        }
    };
    let Solved { network, mesh, sheets, origin, seconds } = solved;
    let rest = network.rest.clone();
    let cells = network.cells().count();
    info!(
        "water network in {}: {cells} cells, {} triangles, {seconds:.1} s, at rest: {} ({} steps, {} grids, {:.1} % still, {:.1} % trembling), in {:.2} m3/s, out {:.2?}",
        job.worldspace.as_str(), mesh.indices.len() / 3, rest.settled, rest.steps, rest.grids, rest.share * 100.0, rest.trembling * 100.0, rest.inflow, rest.outflow
    );
    if !rest.settled {
        warn!("water network: still moving, worst at {:?}", rest.worst.first());
    }
    for f in network.falls() {
        info!("water network: a fall of {:.2} m3/s, {:.1} m down, {:.1} m wide at {:.1}", f.discharge, f.drop, f.lip.iter().map(|l| l.width).sum::<f64>(), f.lip[f.lip.len() / 2].at);
    }
    let sprays: Vec<Spray> = sheets.iter().filter_map(Spray::of).collect();
    let drawn_sheets: Vec<Mesh> = sheets.iter().map(sf_water_bevy::fall::sheet_mesh).collect();
    commands.insert_resource(sf_water_bevy::fall_foot::WaterFallFeet(sheets.iter().map(network::foot::feet).collect()));
    commands.insert_resource(NetworkFalls { worldspace: job.worldspace.clone(), falls: network.falls().to_vec(), sheets, origin });
    if let Some(water) = water {
        let body = WaterBody {
            id: RecordId::new("network"),
            worldspace: job.worldspace.clone(),
            kind: WaterKind::River,
            shape: WaterShape::Bounds,
            level: 0.0,
            priority: 0,
            optics: None,
            waves: WaveTerms::for_kind(WaterKind::River),
            flow: None,
        };
        let world = &mut water.into_inner().world;
        if world.get(&job.worldspace).is_none() {
            world.insert(job.worldspace.clone(), WorldspaceWater::new(Vec::new()));
        }
        if let Some(ws) = world.get_mut(&job.worldspace) {
            ws.add_network(body, Arc::new(network));
        }
    }
    let look = regions.and_then(|r| r.looks.get(usize::from(mw_water::optics_index(crate::worldgen_water::LOOK))).copied()).unwrap_or_default();
    let (cell, transform) = sf_world_bevy::to_grid(WorldPos::from_f64(DVec3::new(origin.x, 0.0, origin.y)));
    let place = || (cell, transform, Stationary, RenderLayers::layer(entry.layer), ChildOf(entry.root), Visibility::Hidden);
    let mut drawn = gpu_mesh(&mesh);
    drawn.insert_attribute(sf_water_bevy::mesh::ATTRIBUTE_WATER_FLOW, mesh.current.clone());
    commands.spawn((NetworkView(0), WaterMeshSurface::still(meshes.add(drawn), look), place()));
    for sheet in drawn_sheets {
        commands.spawn((NetworkSheet, WaterMeshSurface::falling(meshes.add(sheet), look), place()));
    }
    // Each at its own foot, looking downstream.
    for spray in sprays {
        let foot = spray.at + DVec3::new(origin.x, 0.0, origin.y);
        let (cell, at) = sf_world_bevy::to_grid(WorldPos::from_f64(foot));
        let at = at.with_rotation(sf_water_fx_bevy::facing(spray.along));
        let shade = shade(job.ground.clone(), foot, spray.rise());
        commands.spawn((NetworkSpray, sf_water_fx_bevy::FallSpray(spray), shade, cell, at, Stationary, RenderLayers::layer(entry.layer), ChildOf(entry.root), Visibility::Hidden));
    }
    let plain = materials.add(StandardMaterial { unlit: true, double_sided: true, cull_mode: None, ..StandardMaterial::default() });
    let speeds: Vec<f32> = mesh.current.iter().map(|c| c[0].hypot(c[1])).collect();
    let levels: Vec<f32> = mesh.positions.iter().map(|p| p[1]).collect();
    for (k, values) in [levels.as_slice(), &speeds, &mesh.agitation].into_iter().enumerate() {
        let (range, colours) = paint(values, k == 0);
        status.ranges[k] = range;
        let mut painted = gpu_mesh(&mesh);
        painted.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
        commands.spawn((NetworkView(k + 1), Mesh3d(meshes.add(painted)), MeshMaterial3d(plain.clone()), place()));
    }
    status.rest = Some(rest);
    (status.cells, status.seconds) = (cells, seconds);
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

/// What shows with the falling water.
type Falling = (Or<(With<NetworkSheet>, With<NetworkSpray>)>, Without<NetworkView>);

/// Shows the view [`SHOW`] asks for, and says what its colours mean; the falling water with the water itself.
fn view(
    tunables: Res<Tunables>,
    show: Res<Show>,
    falls: Option<Res<WaterFallSettings>>,
    mut status: ResMut<NetworkStatus>,
    mut surfaces: Query<(&NetworkView, &mut Visibility)>,
    mut sheets: Query<&mut Visibility, Falling>,
) {
    if status.rest.is_none() {
        return;
    }
    let name = tunables.read(show.0);
    let want = VIEWS.iter().position(|v| *v == name).unwrap_or(0);
    for (of, mut shown) in &mut surfaces {
        shown.set_if_neq(if of.0 == want { Visibility::Inherited } else { Visibility::Hidden });
    }
    let falling = want == 0 && falls.is_none_or(|f| f.shown);
    for mut shown in &mut sheets {
        shown.set_if_neq(if falling { Visibility::Inherited } else { Visibility::Hidden });
    }
    let line = match want {
        0 => String::new(),
        k => {
            let ([low, high], unit) = (status.ranges[k - 1], if k == 1 { "m" } else { "m/s" });
            format!("{name}: blue {low:.2} {unit}, green {:.2}, red {high:.2} or more", f32::midpoint(low, high))
        }
    };
    if status.line != line {
        status.line = line;
    }
}

fn gpu_mesh(from: &NetworkMesh) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, from.positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, from.normals.clone());
    mesh.insert_indices(Indices::U32(from.indices.clone()));
    mesh
}

/// The range shown (from 0, or from the 1st percentile for a level, to the 99th) and a colour per value.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn paint(values: &[f32], from_lowest: bool) -> ([f32; 2], Vec<[f32; 4]>) {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let share = |q: f32| sorted.get(((sorted.len().saturating_sub(1)) as f32 * q) as usize).copied().unwrap_or(0.0);
    let low = if from_lowest { share(0.01) } else { 0.0 };
    let high = share(0.99).max(low + 1e-3);
    // Blue, cyan, green, yellow, red.
    let ramp = |t: f32| [(4.0 * t - 2.0).clamp(0.0, 1.0), (2.0 - (4.0 * t - 2.0).abs()).clamp(0.0, 1.0), (2.0 - 4.0 * t).clamp(0.0, 1.0), 1.0];
    ([low, high], values.iter().map(|v| ramp(((v - low) / (high - low)).clamp(0.0, 1.0))).collect())
}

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
