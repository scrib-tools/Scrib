//! The level's simulated shore (`superfargoth/docs/specs/shore-sim.md`; the Swash port): a level with a `shore:` line
//! builds its [`ShoreSetup`] from its land, objects and sea; the shore plugin runs the solver in the level's world.
//! [`add`] needs `sf_water_host_bevy` (the sea it stands in) and a renderer. What the game hands in: the level and its worldspace,
//! [`RiversRest`] if it solves the level's rivers beside the running game, and the surf's sound (`sf_audio_bevy::surf`).
//! The panel's `shore.enabled` toggle adds or removes the square live (off = the old sea only). S3c: the surface read
//! back from the GPU becomes the CPU water query's water inside the square. S3b: the swell around the square reaches the
//! query too (`WaterLocalSwell`, published by the shore plugin each frame).

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::{DVec2, Vec2};
use sf_shore::{LevelCoast, Outside, RimTargets, ShoreSettings, ShoreSetup};
use sf_shore_bevy::{ShoreCoast, ShoreLevel, ShorePlugin, ShoreRim, ShoreSquare};
use sf_tunables_bevy::Tunables;
use sf_water_host_bevy::{SeaPlace, Water};
use sf_world::WorldspaceId;

#[cfg(test)]
mod tests;

/// The host's systems in `Update`; a game writes [`RiversRest`] before them.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShoreHostSystems;

/// There only in a game that solves a level's rivers while it runs: whether they have come to rest. The rim of the pinned square
/// waits for it; without the resource the water is taken as it is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RiversRest(pub bool);

/// A level's shore at `cells` cells per side (`ShoreSetup::from_level`), `None` when the level has no `shore` or sea.
#[must_use]
pub fn setup_of(level: &sf_level::Level, cells: u32) -> Option<ShoreSetup> {
    ShoreSetup::from_level(level, cells)
}

/// The setup built at level load, kept while the toggle is off so switching back needs no rebuild.
#[derive(Resource)]
pub struct ShoreSetupCache(pub ShoreSetup);

/// The moving window's host for a level with a sea and no `shore` pin (`shore-sim.md` D3), kept while the toggle is
/// off so switching back needs no rebuild.
#[derive(Resource)]
pub struct ShoreCoastCache(pub LevelCoast);

/// The shore square's rim targets (`water-seams.md` J2): what water owns the outside of the square at its rim,
/// built at load from the bed (sea or dry) and rebuilt once the level's river network has rested.
#[derive(Resource)]
pub struct ShoreRimTargets {
    pub targets: RimTargets,
    /// Whether `targets` includes the level's river network.
    pub with_network: bool,
}

/// The level a pinned shore belongs to, for rebuilding its rim targets when the river network arrives.
#[derive(Resource)]
pub struct ShoreGround {
    pub level: Arc<sf_level::Level>,
    pub ws: WorldspaceId,
}

/// The rim targets of `setup` for `level` (`water-seams.md` J2): what water owns the place outside the square at each
/// rim band cell — the level's river network where it is at least `shore.join.min_depth` deep (it wins over the sea
/// where both cover the place), else the sea where the ground lies under sea level, else dry. `water`: the solved
/// water world, `ws`: the level's worldspace.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // world metres to the rim targets' f32
pub fn rim_targets_of(
    level: &sf_level::Level,
    setup: &ShoreSetup,
    water: Option<&sf_water::WaterWorld>,
    ws: &WorldspaceId,
    settings: &ShoreSettings,
) -> RimTargets {
    let sea_level = level.sea.map_or(0.0, |s| s.level);
    let land = level.land.as_ref();
    let ws_water = water.and_then(|w| w.get(ws));
    let min_depth = f64::from(settings.join.min_depth);
    let outside = |p: Vec2| -> Outside {
        let xz = DVec2::new(f64::from(p.x), f64::from(p.y));
        if let Some(s) = ws_water.and_then(|w| w.network_sample(xz))
            && s.depth > min_depth
        {
            return Outside::Held { level: (s.level - sea_level) as f32, current: Vec2::new(s.current.x as f32, s.current.y as f32) };
        }
        if land.and_then(|l| l.ground(xz)).is_some_and(|g| g < sea_level) { Outside::Sea } else { Outside::Dry }
    };
    // J5-look: the sea's share S over the square from the held rim, for the water level map.
    RimTargets::build(setup, settings.rim, settings.join.river_rim, outside).with_river_share(&setup.bed, settings.join.reach_widths)
}

/// Rebuilds the pinned square's rim targets once its level's river network has rested (`water-seams.md` J2).
#[allow(clippy::cast_possible_truncation)] // world metres (f64) to the render-space f32 of the held water and rim targets
pub fn build_rim_targets(
    ground: Option<Res<ShoreGround>>,
    setup: Option<Res<ShoreSetupCache>>,
    tunables: Option<ResMut<Tunables>>,
    (water, rest): (Option<Res<Water>>, Option<Res<RiversRest>>),
    rim: Option<ResMut<ShoreRimTargets>>,
    solver_rim: Option<ResMut<ShoreRim>>,
    mut commands: Commands,
) {
    let (Some(ground), Some(setup), Some(mut tunables), Some(mut rim)) = (ground, setup, tunables, rim) else { return };
    if rim.with_network {
        return;
    }
    let has_network = ground.level.land.as_ref().is_some_and(|l| l.water.is_some());
    if !has_network {
        return;
    }
    if rest.is_some_and(|rest| !rest.0) {
        return;
    }
    let Ok(settings) = ShoreSettings::read(&mut tunables.0) else { return };
    let water = water.as_ref().map(|w| &w.world);
    rim.targets = rim_targets_of(&ground.level, &setup.0, water, &ground.ws, &settings);
    rim.with_network = true;
    // The moving window's rim takes the same held water when it moves (`ShoreHeldWater`, J2).
    if let (Some(ws_water), Some(cell)) = (water.and_then(|w| w.get(&ground.ws)), ground.level.land.as_ref().and_then(|l| l.water.as_ref()).and_then(|w| w.cell)) {
        let ws_water = ws_water.cover();
        let (sea_level, min_depth) = (ground.level.sea.map_or(0.0, |s| s.level), f64::from(settings.join.min_depth));
        commands.insert_resource(sf_shore_bevy::ShoreHeldWater {
            cell_m: cell as f32,
            at: Arc::new(move |p| {
                let s = ws_water.network_sample(DVec2::new(f64::from(p.x), f64::from(p.y))).filter(|s| s.depth > min_depth)?;
                Some(((s.level - sea_level) as f32, Vec2::new(s.current.x as f32, s.current.y as f32)))
            }),
        });
    }
    if let Some(mut solver_rim) = solver_rim {
        solver_rim.0 = Arc::new(rim.targets.clone());
    }
}

/// Adds the shore plugin and the `shore.enabled` toggle for a level with a `shore:` line (a pinned square, or the
/// moving window while `shore.window.follow` is on), or the moving window for a level with a sea and land. `false`: `level`, which
/// stands in `ws`, has no such shore, and nothing was added.
pub fn add(app: &mut App, level: &Arc<sf_level::Level>, ws: &WorldspaceId) -> bool {
    let settings = {
        let Some(mut tunables) = app.world_mut().get_resource_mut::<Tunables>() else {
            warn!("shore: no Tunables resource; the shore stays off");
            return false;
        };
        match ShoreSettings::read(&mut tunables.0) {
            Ok(s) => s,
            Err(e) => {
                warn!("shore: tunables: {e}");
                return false;
            }
        }
    };
    let Some(shore) = level.shore else {
        // No `shore` pin: a level with a sea and land gets the moving window that engages near the camera's coast.
        if !(level.sea.is_some() && level.land.is_some()) {
            return false;
        }
        let Some(host) = LevelCoast::from_level(level) else { return false };
        info!("shore: {} follows the camera near its coast (moving window, {} m)", level.name, settings.window.size);
        app.add_plugins(ShorePlugin);
        app.world_mut().insert_resource(ShoreCoastCache(host.clone()));
        if settings.enabled {
            app.insert_resource(ShoreCoast::new(host));
        }
        app.add_systems(Update, (sync_enabled, sync_query_level).in_set(ShoreHostSystems));
        return true;
    };
    let Some(setup) = setup_of(level, settings.cells) else { return false };
    info!(
        "shore: {} cells {:.1} m at ({:.1}, {:.1}), rim {:.2} m deep, far {:.2} m",
        level.name, setup.frame.size, shore.at.x, shore.at.y, setup.placement.shelf, setup.placement.far
    );
    app.add_plugins(ShorePlugin);
    let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
    app.insert_resource(ShoreRim(Arc::new(targets.clone())));
    app.world_mut().insert_resource(ShoreRimTargets { targets, with_network: false });
    app.insert_resource(ShoreGround { level: Arc::clone(level), ws: ws.clone() });
    app.world_mut().insert_resource(ShoreSetupCache(setup));
    // `shore.window.follow`: the same level's coast as the moving window host; `sync_enabled` picks one each frame.
    if let Some(host) = LevelCoast::from_level(level) {
        app.world_mut().insert_resource(ShoreCoastCache(host));
    }
    if settings.enabled {
        if follow_on(app.world().get_resource::<Tunables>()) && app.world().contains_resource::<ShoreCoastCache>() {
            let host = app.world().resource::<ShoreCoastCache>().0.clone();
            app.world_mut().remove_resource::<ShoreRim>();
            app.insert_resource(ShoreCoast::new(host));
        } else {
            let setup = app.world().resource::<ShoreSetupCache>().0.clone();
            app.insert_resource(ShoreSquare::new(setup));
        }
    }
    app.add_systems(Update, (rebuild_on_cells, sync_enabled, build_rim_targets).chain().in_set(ShoreHostSystems));
    app.add_systems(Update, sync_query_level.in_set(ShoreHostSystems));
    true
}

/// `shore.cells` is read live, like every tunable: the setup built in [`add`] uses the value known then, which is not
/// yet the scene's command-line layer (`--set` lands after the level is added) and may change later in the options
/// menu. A different value rebuilds the setup at that size, its rim targets, and the square (the shore plugin rebuilds
/// its runtime for a new square).
fn rebuild_on_cells(
    ground: Option<Res<ShoreGround>>,
    tunables: Option<ResMut<Tunables>>,
    cache: Option<ResMut<ShoreSetupCache>>,
    square: Option<Res<ShoreSquare>>,
    rim: Option<ResMut<ShoreRimTargets>>,
    host_rim: Option<Res<ShoreRim>>,
    mut commands: Commands,
) {
    let (Some(ground), Some(mut tunables), Some(mut cache), Some(mut rim)) = (ground, tunables, cache, rim) else { return };
    let Ok(cells_id) = tunables.id_of(&sf_shore::tunables::CELLS) else { return };
    let cells: u32 = tunables.read(cells_id);
    if sf_shore::solver_cells(cells) == cache.0.cells {
        return;
    }
    let Ok(settings) = ShoreSettings::read(&mut tunables.0) else { return };
    let Some(setup) = setup_of(&ground.level, cells) else { return };
    info!("shore: {} rebuilt at shore.cells {} (was {})", ground.level.name, cells, cache.0.cells);
    let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
    if host_rim.is_some() {
        // Only the pinned square takes the host's rim; the moving window builds its own (it follows the grid). The rim
        // stays while the shore is off, so it follows the size then too: the solver refuses a rim of another grid.
        commands.insert_resource(ShoreRim(Arc::new(targets.clone())));
    }
    if square.is_some() {
        commands.insert_resource(ShoreSquare::new(setup.clone()));
    }
    *rim = ShoreRimTargets { targets, with_network: false };
    cache.0 = setup;
}

/// S3c/S3b: hands the simulated surface read back from the GPU and the local swell around the square to the CPU water
/// query: inside the square the query answers with the sim's level, depth and normal; around it, within the 150 m ramp,
/// `sea_at` takes the FFT swell's place; outside, or with the square off, the sea as before (water-seams.md §5).
fn sync_query_level(place: Option<Res<SeaPlace>>, level: Option<Res<ShoreLevel>>, swell: Option<Res<sf_water_bevy::WaterLocalSwell>>, water: Option<ResMut<Water>>) {
    let (Some(place), Some(level), Some(mut water)) = (place, level, water) else { return };
    let Some(ws) = water.world.get_mut(&place.worldspace) else { return };
    ws.set_sim_surface(level.surface.clone().map(|s| s as Arc<dyn sf_water::SimSurface>));
    ws.set_local_swell(swell.as_ref().map(|s| Arc::new(s.swell.clone())));
}

/// Whether `shore.window.follow` is on (a level's `shore` square follows the eye as the moving window).
fn follow_on(tunables: Option<&Tunables>) -> bool {
    tunables.is_some_and(|t| t.id_of(&sf_shore::tunables::WINDOW_FOLLOW).is_ok_and(|id| t.read(id)))
}

/// Live `shore.enabled` (default on) and `shore.window.follow` (the panel's "pinned / follows you"): off removes the
/// [`ShoreSquare`] or the moving window's [`ShoreCoast`]; on puts back the square of a level's `shore` line, or, while
/// following (and always for a level without a `shore` line), the moving window over the same coast.
#[allow(clippy::too_many_arguments)]
fn sync_enabled(
    tunables: Option<Res<Tunables>>,
    cache: Option<Res<ShoreSetupCache>>,
    square: Option<Res<ShoreSquare>>,
    coast_cache: Option<Res<ShoreCoastCache>>,
    coast: Option<Res<ShoreCoast>>,
    rim_targets: Option<Res<ShoreRimTargets>>,
    rim: Option<Res<ShoreRim>>,
    mut commands: Commands,
) {
    let Some(tunables) = tunables else { return };
    let enabled = tunables.id_of(&sf_shore::tunables::ENABLED).is_ok_and(|id| tunables.read(id));
    let follow = coast_cache.is_some() && (cache.is_none() || follow_on(Some(&tunables)));
    let want_square = enabled && !follow && cache.is_some();
    let want_coast = enabled && follow;
    match (want_square, square.is_some(), cache) {
        (true, false, Some(cache)) => {
            commands.insert_resource(ShoreSquare::new(cache.0.clone()));
        }
        (false, true, _) => {
            commands.remove_resource::<ShoreSquare>();
        }
        _ => {}
    }
    // The host's rim belongs to the pinned square only; the moving window builds its own from its grid.
    match (want_coast, rim.is_some(), rim_targets) {
        (true, true, _) => {
            commands.remove_resource::<ShoreRim>();
        }
        (false, false, Some(targets)) => {
            commands.insert_resource(ShoreRim(Arc::new(targets.targets.clone())));
        }
        _ => {}
    }
    match (want_coast, coast.is_some(), coast_cache) {
        (true, false, Some(cache)) => {
            commands.insert_resource(ShoreCoast::new(cache.0.clone()));
        }
        (false, true, _) => {
            commands.remove_resource::<ShoreCoast>();
        }
        _ => {}
    }
}
