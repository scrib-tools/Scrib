//! The level's simulated shore (`superfargoth/docs/specs/shore-sim.md`; the Swash port): a level with a `shore:` line
//! builds its [`ShoreSetup`] from its land, objects and sea; the shore plugin runs the solver in the level's world.
//! The panel's `shore.enabled` toggle adds or removes the square live (off = the old sea only). S3c: the surface read
//! back from the GPU becomes the CPU water query's water inside the square. S3b: the swell around the square reaches the
//! query too (`WaterLocalSwell`, published by the shore plugin each frame).

use std::sync::Arc;

use bevy::math::{DVec2, Vec2};
use bevy::prelude::*;
use mw_environment_bevy::water::{SeaPlace, Water};
use mw_environment_bevy::water_network::WaterNetworks;
use sf_shore::{LevelCoast, Outside, RimTargets, ShoreSettings, ShoreSetup};
use sf_shore_bevy::{ShoreCoast, ShoreLevel, ShorePlugin, ShoreRim, ShoreSquare};
use sf_tunables_bevy::Tunables;
use sf_world::WorldspaceId;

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
struct ShoreGround {
    level: Arc<sf_level::Level>,
    ws: WorldspaceId,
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

/// The solved water the rim targets read: the water world and the river networks' solve status.
#[derive(bevy::ecs::system::SystemParam)]
struct RimWater<'w> {
    water: Option<Res<'w, Water>>,
    networks: Option<Res<'w, WaterNetworks>>,
}

/// Rebuilds the pinned square's rim targets once its level's river network has rested (`water-seams.md` J2).
#[allow(clippy::cast_possible_truncation)] // world metres (f64) to the render-space f32 of the held water and rim targets
fn build_rim_targets(
    ground: Option<Res<ShoreGround>>,
    setup: Option<Res<ShoreSetupCache>>,
    tunables: Option<ResMut<Tunables>>,
    solved: RimWater,
    rim: Option<ResMut<ShoreRimTargets>>,
    solver_rim: Option<ResMut<ShoreRim>>,
    mut commands: Commands,
) {
    let RimWater { water, networks } = solved;
    let (Some(ground), Some(setup), Some(mut tunables), Some(mut rim)) = (ground, setup, tunables, rim) else { return };
    if rim.with_network {
        return;
    }
    let has_network = ground.level.land.as_ref().is_some_and(|l| l.water.is_some());
    if !has_network {
        return;
    }
    // Wait for the network's solve when the network plugin runs.
    if let Some(networks) = networks {
        let id = sf_records::RecordId::new(&ground.level.name);
        if networks.status(&id).is_none_or(|s| s.rest.is_none()) {
            return;
        }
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
/// moving window while `shore.window.follow` is on), or the moving window for a level with a sea and land.
pub fn add(app: &mut App, level: &Arc<sf_level::Level>) {
    let settings = {
        let Some(mut tunables) = app.world_mut().get_resource_mut::<Tunables>() else {
            warn!("shore: no Tunables resource; the shore stays off");
            return;
        };
        match ShoreSettings::read(&mut tunables.0) {
            Ok(s) => s,
            Err(e) => {
                warn!("shore: tunables: {e}");
                return;
            }
        }
    };
    let Some(shore) = level.shore else {
        // No `shore` pin: a level with a sea and land gets the moving window that engages near the camera's coast.
        if !(level.sea.is_some() && level.land.is_some()) {
            return;
        }
        let Some(host) = LevelCoast::from_level(level) else { return };
        info!("shore: {} follows the camera near its coast (moving window, {} m)", level.name, settings.window.size);
        app.add_plugins((ShorePlugin, sf_audio_bevy::surf::SurfAudioPlugin { playback: true }));
        app.world_mut().insert_resource(ShoreCoastCache(host.clone()));
        if settings.enabled {
            app.insert_resource(ShoreCoast::new(host));
        }
        app.add_systems(Update, (sync_enabled, sync_query_level));
        return;
    };
    let Some(setup) = setup_of(level, settings.cells) else { return };
    info!(
        "shore: {} cells {:.1} m at ({:.1}, {:.1}), rim {:.2} m deep, far {:.2} m",
        level.name, setup.frame.size, shore.at.x, shore.at.y, setup.placement.shelf, setup.placement.far
    );
    app.add_plugins((ShorePlugin, sf_audio_bevy::surf::SurfAudioPlugin { playback: true }));
    let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
    app.insert_resource(ShoreRim(Arc::new(targets.clone())));
    app.world_mut().insert_resource(ShoreRimTargets { targets, with_network: false });
    app.insert_resource(ShoreGround { level: Arc::clone(level), ws: crate::level::worldspace(&level.name) });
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
    app.add_systems(Update, (rebuild_on_cells, sync_enabled, build_rim_targets).chain());
    app.add_systems(Update, sync_query_level);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sf_tunables_bevy::sf_tunables::{SetBy, Tunables as Store};

    /// The beach lab has a shore; its setup comes from its own land and objects at the tunable cell count.
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::cast_possible_wrap)]
    fn the_beach_labs_shore_builds_from_its_level() {
        let level = crate::level::find("beach-lab").expect("the lab parses").1;
        assert!(level.shore.is_some(), "beach-lab has a shore line");
        let setup = setup_of(&level, 256).expect("the shore builds");
        assert_eq!(setup.cells, 256);
        assert!((setup.frame.size - 72.0).abs() < 1e-4);
        assert!((setup.frame.at - Vec2::new(-12.0, 46.0)).length() < 1e-4);
        assert!((setup.placement.shelf - 2.4).abs() < 0.6, "{:?}", setup.placement);
        // The pier deck is over the square (z 45 within the rim at z 82) and is free: (top, -1000, -bottom,
        // bottom) at a cell under the deck.
        let dx = setup.dx;
        let x = 3.0f32; // just west of the square's middle, on the pier deck (x -32..4, z 43.7..46.3)
        let z = 45.0f32;
        let local = setup.frame.to_local(Vec2::new(x, z));
        let (lx, lz) = (local.x, local.y);
        let i = ((lx / dx + 0.5 * setup.cells as f32 - 0.5).round() as i32).clamp(0, setup.cells as i32 - 1) as usize;
        let j = ((lz / dx + 0.5 * setup.cells as f32 - 0.5).round() as i32).clamp(0, setup.cells as i32 - 1) as usize;
        let at = ((j * setup.cells as usize + i) * 4) as usize;
        let decode = |h: u16| -> f32 {
            let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
            let exp = i32::from((h >> 10) & 0x1F);
            let frac = f32::from(h & 0x3FF);
            sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15)
        };
        let solid = &setup.solids.pixels[at..at + 4];
        assert!((decode(solid[0]) - 2.65).abs() < 0.01, "the pier deck's top at ({lx:.1}, {lz:.1}): {solid:?}");
        assert!(decode(solid[1]) < -999.0, "held: no resting top: {solid:?}");
        assert!((decode(solid[3]) - 2.4).abs() < 0.01, "held: bottom 2.4 m: {solid:?}");
    }

    /// The panel's "pinned / follows you" switch (`shore.window.follow`) swaps the level's pinned square (and its
    /// host rim) for the moving window over the same coast, and back.
    #[test]
    fn the_follow_switch_swaps_the_pinned_square_for_the_moving_window() {
        let level = crate::level::find("swash-lab").expect("the lab parses").1;
        let mut app = App::new();
        app.add_systems(Update, sync_enabled);
        let mut tunables = Tunables(Store::default());
        for d in sf_shore::TUNABLES {
            tunables.0.register_any(*d).expect("registers");
        }
        let follow = |app: &mut App, on: bool| {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::WINDOW_FOLLOW).expect("registered");
            t.write(id, on, SetBy::User).expect("in range");
        };
        app.insert_resource(tunables);
        let setup = setup_of(&level, 64).expect("the shore builds");
        let settings = ShoreSettings::read(&mut app.world_mut().resource_mut::<Tunables>().0).expect("reads");
        let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
        app.insert_resource(ShoreRim(Arc::new(targets.clone())))
            .insert_resource(ShoreRimTargets { targets, with_network: false })
            .insert_resource(ShoreCoastCache(LevelCoast::from_level(&level).expect("a sea")))
            .insert_resource(ShoreSquare::new(setup.clone()))
            .insert_resource(ShoreSetupCache(setup));
        app.update();
        assert!(app.world().contains_resource::<ShoreSquare>(), "pinned by default");
        assert!(!app.world().contains_resource::<ShoreCoast>());
        follow(&mut app, true);
        app.update();
        assert!(!app.world().contains_resource::<ShoreSquare>(), "following drops the pinned square");
        assert!(!app.world().contains_resource::<ShoreRim>(), "and its host rim");
        assert!(app.world().contains_resource::<ShoreCoast>(), "the moving window takes over");
        follow(&mut app, false);
        app.update();
        assert!(app.world().contains_resource::<ShoreSquare>(), "pinned again");
        assert!(app.world().contains_resource::<ShoreRim>(), "with its rim");
        assert!(!app.world().contains_resource::<ShoreCoast>());
    }

    /// The panel's `shore.enabled` toggle adds and removes the square live.
    #[test]
    fn the_panel_toggle_adds_and_removes_the_shore_square() {
        let level = crate::level::find("beach-lab").expect("the lab parses").1;
        let mut app = App::new();
        app.init_resource::<Tunables>().add_systems(Update, sync_enabled);
        let mut tunables = Tunables(Store::default());
        for d in sf_shore::TUNABLES {
            tunables.0.register_any(*d).expect("registers");
        }
        app.insert_resource(tunables);
        let setup = setup_of(&level, 64).expect("the shore builds");
        app.insert_resource(ShoreSetupCache(setup));
        app.insert_resource(ShoreSquare::new(app.world().resource::<ShoreSetupCache>().0.clone()));
        assert!(app.world().contains_resource::<ShoreSquare>());
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
            t.write(id, false, SetBy::User).expect("in range");
        }
        app.update();
        assert!(!app.world().contains_resource::<ShoreSquare>(), "off removes the square");
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
            t.write(id, true, SetBy::User).expect("in range");
        }
        app.update();
        assert!(app.world().contains_resource::<ShoreSquare>(), "on puts it back");
    }

    /// `shore.cells` set after the level was added (the scene's command line, the options menu) rebuilds the square at
    /// that size: owner run 4 started 1024² under `--set shore.cells=1536`.
    #[test]
    fn a_shore_cells_override_after_start_rebuilds_the_square_at_that_size() {
        let level = Arc::new(crate::level::find("beach-lab").expect("the lab parses").1);
        let mut app = App::new();
        let mut tunables = Tunables(Store::default());
        for d in sf_shore::TUNABLES {
            tunables.0.register_any(*d).expect("registers");
        }
        app.insert_resource(tunables).add_systems(Update, (rebuild_on_cells, sync_enabled, build_rim_targets).chain());
        let setup = setup_of(&level, 256).expect("the shore builds");
        let settings = ShoreSettings::read(&mut app.world_mut().resource_mut::<Tunables>().0).expect("reads");
        let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
        app.insert_resource(ShoreRimTargets { targets: targets.clone(), with_network: false })
            .insert_resource(ShoreRim(Arc::new(targets)))
            .insert_resource(ShoreGround { level: Arc::clone(&level), ws: crate::level::worldspace(&level.name) })
            .insert_resource(ShoreSquare::new(setup.clone()))
            .insert_resource(ShoreSetupCache(setup));
        let first = Arc::clone(&app.world().resource::<ShoreSquare>().0);
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::CELLS).expect("registered");
            t.write(id, 256_u32, SetBy::User).expect("in range");
        }
        app.update();
        assert!(Arc::ptr_eq(&first, &app.world().resource::<ShoreSquare>().0), "the same size keeps the square");
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::CELLS).expect("registered");
            t.write(id, 512_u32, SetBy::CommandLine).expect("in range");
        }
        app.update();
        let square = &app.world().resource::<ShoreSquare>().0;
        assert_eq!(square.cells, 512, "the square runs at the overridden size");
        assert_eq!(app.world().resource::<ShoreSetupCache>().0.cells, 512);
        assert_eq!(app.world().resource::<ShoreRim>().0.cells, 512, "its rim targets follow");
        // Off, a change only updates the cache; on again, the square comes back at that size.
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
            t.write(id, false, SetBy::User).expect("in range");
        }
        app.update();
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::CELLS).expect("registered");
            t.write(id, 300_u32, SetBy::CommandLine).expect("in range");
        }
        app.update();
        app.update();
        assert_eq!(app.world().resource::<ShoreSetupCache>().0.cells, 304, "rounded up to a multiple of 8");
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
            t.write(id, true, SetBy::User).expect("in range");
        }
        app.update();
        assert_eq!(app.world().resource::<ShoreSquare>().0.cells, 304, "back on at the new size");
        assert_eq!(app.world().resource::<ShoreRim>().0.cells, 304, "with a rim of the same grid (the solver refuses another)");
    }

    /// S3c: the surface read back from the GPU reaches the CPU water query inside the square; the old sea answers
    /// outside, and again inside once the readback is gone.
    #[test]
    fn the_sim_surface_readback_reaches_the_cpu_water_query() {
        use bevy::math::{DVec2, IVec3, Vec2, Vec3};
        use sf_coords::WorldPos;
        use sf_water::{SimSurface, WaterBody, WaterQuery, WaterWorld, WorldspaceWater};
        let id = crate::level::worldspace("beach-lab");
        let frame = sf_shore::ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
        let cells = 16u32;
        let side = sf_shore::readback_side(cells, 0);
        let row = sf_shore::readback_row_bytes(side) as usize;
        let single = usize::try_from(sf_shore::readback_bytes(side)).expect("the readback fits in memory");
        let mut bytes = vec![0u8; single * 2 + sf_shore::READBACK_FRAME_BYTES];
        let f16 = sf_shore::solids::f16_bits;
        for j in 0..side as usize {
            for i in 0..side as usize {
                let off = j * row + i * 8;
                bytes[off..off + 4].copy_from_slice(&0.5f32.to_le_bytes());
                bytes[off + 4..off + 8].copy_from_slice(&2.0f32.to_le_bytes());
                // B1: a uniform 0.5 m/s current along the square's local +x (world -Z here).
                let flow = single + off;
                bytes[flow..flow + 2].copy_from_slice(&f16(0.5).to_le_bytes());
                bytes[flow + 2..flow + 4].copy_from_slice(&f16(0.0).to_le_bytes());
            }
        }
        bytes[2 * single..].copy_from_slice(&sf_shore::encode_readback_frame(&frame));
        let surface = sf_shore::ShoreSurface::from_readback(1.5, 0, cells, &bytes).expect("decodes");
        assert_eq!(surface.frame, frame, "the buffer carries its own frame");
        assert!(SimSurface::sample(&surface, DVec2::new(f64::from(frame.at.x), f64::from(frame.at.y))).is_some());
        let mut space = sf_world::Worldspace::new("beach-lab");
        space.has_terrain = true;
        space.sea_level = Some(0.0);
        let ws = WorldspaceWater::new(vec![WaterBody::from_worldspace(&id, &space).expect("the ocean body")]);
        let mut world = WaterWorld::new();
        world.insert(id.clone(), ws);
        let mut app = App::new();
        app.insert_resource(SeaPlace { worldspace: id.clone(), level: 0.0 })
            .insert_resource(ShoreLevel { surface: Some(Arc::new(surface)), reads: 1 })
            .insert_resource(Water { world, time: 0.0 })
            .add_systems(Update, sync_query_level);
        app.update();
        let at = |x: f32, z: f32| WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z));
        let inside = frame.to_world(Vec2::ZERO);
        let s = app.world().resource::<Water>().world.sample(&id, at(inside.x, inside.y)).expect("sim water");
        assert!((s.height - 2.0).abs() < 1e-4, "sim height {}", s.height);
        assert!((s.depth - 2.0).abs() < 1e-4, "sim depth {}", s.depth);
        // B1: the flow read back beside the surface reaches the query's velocity, turned to world XZ.
        assert!((s.velocity - Vec3::new(0.0, 0.0, -0.5)).length() < 0.02, "sim velocity {:?}", s.velocity);
        let outside = frame.to_world(Vec2::new(46.0, 0.0));
        let o = app.world().resource::<Water>().world.sample(&id, at(outside.x, outside.y)).expect("sea outside");
        assert!(o.height.abs() < 1e-5 && o.depth.is_infinite(), "outside the square: {o:?}");
        // Without a readback (square off) the sea answers inside again.
        app.world_mut().resource_mut::<ShoreLevel>().surface = None;
        app.update();
        let back = app.world().resource::<Water>().world.sample(&id, at(inside.x, inside.y)).expect("sea again");
        assert!(back.height.abs() < 1e-5 && back.depth.is_infinite(), "without the readback: {back:?}");
    }

    /// S3b: the local swell published by the shore reaches the CPU water query: `sea_at` around the square, fading
    /// over its 150 m ramp, and gone when the square (its resource) is.
    #[test]
    fn the_local_swell_around_the_square_reaches_the_cpu_water_query() {
        use bevy::math::{DVec2, IVec3, Vec2, Vec3};
        use sf_coords::WorldPos;
        use sf_water::{LocalSwell, WaterBody, WaterQuery, WaterWorld, WorldspaceWater};
        let id = crate::level::worldspace("beach-lab");
        let frame = sf_shore::ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
        let mut wave = [[0.0f32; 4]; 12];
        let mut amp = [[0.0f32; 4]; 12];
        wave[0] = [0.06, 0.02, 0.8, 0.4];
        amp[0] = [0.4, 0.3, 0.8, 0.6];
        let local = sf_water_bevy::WaterLocalSwell {
            swell: LocalSwell {
                at: frame.at,
                ex: frame.ex,
                ez: frame.ez,
                domain: frame.size,
                shelf: 2.4,
                far: 9.9,
                reach: 0.0,
                wave,
                amp,
                heading: [0.8, 0.6],
                even: false,
            },
            dt: 1.0 / 60.0,
        };
        let mut space = sf_world::Worldspace::new("beach-lab");
        space.has_terrain = true;
        space.sea_level = Some(0.0);
        let mut ws = WorldspaceWater::new(vec![WaterBody::from_worldspace(&id, &space).expect("the ocean body")]);
        ws.set_local_swell(Some(Arc::new(local.swell.clone())));
        let mut world = WaterWorld::new();
        world.insert(id.clone(), ws);
        let mut app = App::new();
        app.insert_resource(SeaPlace { worldspace: id.clone(), level: 0.0 })
            .insert_resource(ShoreLevel::default())
            .insert_resource(local.clone())
            .insert_resource(Water { world, time: 0.0 })
            .add_systems(Update, sync_query_level);
        app.update();
        let at = |x: f32, z: f32| WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z));
        let sample = |app: &App, x: f32, z: f32| app.world().resource::<Water>().world.sample(&id, at(x, z)).expect("sea");
        // Inside the square (no sim readback yet): the local swell at full weight, normal and velocity from it.
        let inside_w = frame.to_world(Vec2::ZERO);
        let want = local.swell.sea_at(DVec2::new(f64::from(inside_w.x), f64::from(inside_w.y)), 0.0);
        let s = sample(&app, inside_w.x, inside_w.y);
        assert!((s.height - f64::from(want.height)).abs() < 1e-4, "height {} vs {}", s.height, want.height);
        let n = Vec3::new(-want.slope[0], 1.0, -want.slope[1]).normalize();
        assert!((s.normal - n).length() < 1e-4, "normal {:?} vs {n:?}", s.normal);
        assert!((s.velocity - Vec3::new(want.velocity[0], 0.0, want.velocity[1])).length() < 1e-4, "velocity {:?}", s.velocity);
        // Half way over the ramp: half the swell (no FFT twin in this world, so nothing else lifts the sea).
        let mid_w = frame.to_world(Vec2::new(0.5 * frame.size + 75.0, 0.0));
        let mid = DVec2::new(f64::from(mid_w.x), f64::from(mid_w.y));
        let want_mid = local.swell.sea_at(mid, 0.0);
        assert!((local.swell.weight(mid) - 0.5).abs() < 1e-3);
        let m = sample(&app, mid_w.x, mid_w.y);
        assert!((m.height - 0.5 * f64::from(want_mid.height)).abs() < 1e-4, "mid {} vs {}", m.height, want_mid.height);
        // Beyond the 150 m ramp the old sea answers (flat: no twin here).
        let far_w = frame.to_world(Vec2::new(0.5 * frame.size + 160.0, 0.0));
        assert!(sample(&app, far_w.x, far_w.y).height.abs() < 1e-5);
        // Without the resource (the square is off) the local swell is gone from the query.
        app.world_mut().remove_resource::<sf_water_bevy::WaterLocalSwell>();
        app.update();
        assert!(sample(&app, inside_w.x, inside_w.y).height.abs() < 1e-5, "the swell left with the square");
    }

    /// J2 (`water-seams.md` "Slices"): the coast lab's shore square takes the river at its inland rim (the network's
    /// rest level and current), the sea at its seaward rim and dry land between; `S` is 1 at the sea rim and 0 at
    /// the river rim; the `shore.join.river_rim` override narrows the band; the system builds them once the
    /// network rests.
    #[test]
    #[allow(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        clippy::float_cmp,
        clippy::many_single_char_names
    )] // one solve, every rim property asked of it
    fn the_coast_labs_rim_targets_take_the_river_and_the_sea() {
        use std::time::Duration;
        use sf_shore::rim::{DRY, HELD, SEA};
        use sf_tunables_bevy::sf_tunables::{SetBy, Tunables as Store};
        let level = Arc::new(crate::level::find("coast-lab").expect("the coast lab parses").1);
        let ws = crate::level::worldspace("coast-lab");
        let dir = tempfile::tempdir().expect("a folder");
        let store = sf_bake::Store::open(dir.path()).expect("a store");
        let setup = setup_of(&level, 64).expect("the shore builds");
        let mut tunables = Tunables(Store::default());
        let settings = ShoreSettings::read(&mut tunables.0).expect("settings");
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_resource::<sf_world_bevy::WorldspaceRegistry>()
            .insert_resource(Water { world: sf_water::WaterWorld::new(), time: 0.0 });
        crate::level::land::add(&mut app, &level, &ws, &store);
        sf_world_bevy::WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
        app.insert_resource(ShoreSetupCache(setup.clone()));
        app.insert_resource(ShoreRimTargets { targets: RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim), with_network: false });
        app.insert_resource(ShoreGround { level: Arc::clone(&level), ws: ws.clone() });
        app.add_systems(Update, build_rim_targets);
        app.update();
        let status = |app: &App| app.world().resource::<WaterNetworks>().iter().next().map(|(_, s)| s.rest.is_some());
        let mut frames = 0;
        while status(&app) != Some(true) {
            app.update();
            std::thread::sleep(Duration::from_millis(20));
            frames += 1;
            assert!(frames < 60_000 && app.world().resource::<WaterNetworks>().iter().all(|(_, s)| s.failed.is_none()), "{:?}", app.world().resource::<WaterNetworks>().iter().next().map(|(_, s)| s.failed.clone()));
        }
        app.update();
        let rim = app.world().resource::<ShoreRimTargets>();
        assert!(rim.with_network, "the rim targets were rebuilt with the rested network");
        let targets = rim.targets.clone();
        let frame = setup.frame;
        let n = setup.cells as f32;
        let local = |i: u32, j: u32| Vec2::new((i as f32 + 0.5 - 0.5 * n) * setup.dx, (j as f32 + 0.5 - 0.5 * n) * setup.dx);
        let sea_level = level.sea.expect("a sea").level;
        let world = &app.world().resource::<Water>().world;
        let ws_water = world.get(&ws).expect("the level's water");
        // Inland rim crossing the river: held, with the network's rest level and current to 1e-3.
        let mut held = 0;
        for j in 0..setup.cells {
            for i in 0..setup.cells {
                if targets.kind(i, j) != HELD {
                    continue;
                }
                let p = local(i, j);
                assert!(p.y > 24.0, "held water only on the inland rim: {p:?}");
                let w = frame.to_world(p);
                let s = ws_water.network_sample(DVec2::new(f64::from(w.x), f64::from(w.y))).expect("the network is there");
                let t = targets.texel(i, j);
                assert!((f64::from(t[0]) - (s.level - sea_level)).abs() < 1e-3, "level {} vs {}", t[0], s.level - sea_level);
                let want = frame.dir_to_local(Vec2::new(s.current.x as f32, s.current.y as f32));
                assert!((t[1] - want.x).abs() < 1e-3 && (t[2] - want.y).abs() < 1e-3, "current ({}, {}) vs {want:?}", t[1], t[2]);
                held += 1;
            }
        }
        assert!(held >= 3, "the river crosses the inland rim: {held} held cells");
        assert!((5.0..=16.0).contains(&targets.river_width), "river width {} m", targets.river_width);
        // Seaward rim: the sea all along the outer row (the beach profile lies under the sea there).
        for i in 0..setup.cells {
            assert_eq!(targets.kind(i, 0), SEA, "sea at ({i}, 0)");
        }
        // Inland rim beside the river: dry land.
        for i in [0, 4, 60, 63] {
            assert_eq!(targets.kind(i, 63), DRY, "dry land at ({i}, 63)");
        }
        // The sea's share S: 1 at the sea rim, 0 at the river rim.
        let reach = settings.join.reach_widths * targets.river_width;
        let s = targets.sea_share(&setup.bed, reach);
        for i in 0..setup.cells {
            assert!((s[i as usize] - 1.0).abs() < 1e-5, "S at the sea rim ({i}, 0): {}", s[i as usize]);
        }
        for j in 0..setup.cells {
            for i in 0..setup.cells {
                if targets.kind(i, j) == HELD {
                    assert_eq!(s[j as usize * setup.cells as usize + i as usize], 0.0, "S at the river rim ({i}, {j})");
                }
            }
        }
        // The `shore.join.river_rim` override narrows the band: a held cell of the inner band (7..11 m inside the
        // edge) is held with 12 m and dry with 4 m.
        let half = 0.5 * frame.size;
        let inner = (0..setup.cells)
            .flat_map(|j| (0..setup.cells).map(move |i| (i, j)))
            .find(|&(i, j)| {
                let p = local(i, j);
                let e = half - p.x.abs().max(p.y.abs());
                targets.kind(i, j) == HELD && (7.0..11.0).contains(&e)
            })
            .expect("a held cell in the inner band");
        let id = tunables.0.id_of(&sf_shore::tunables::JOIN_RIVER_RIM).expect("registered");
        tunables.0.write(id, 4.0, SetBy::User).expect("in range");
        let narrow = ShoreSettings::read(&mut tunables.0).expect("reads");
        assert!((narrow.join.river_rim - 4.0).abs() < 1e-6);
        let narrow_targets = rim_targets_of(&level, &setup, Some(world), &ws, &narrow);
        assert_eq!(targets.kind(inner.0, inner.1), HELD, "inside the 12 m band");
        assert_eq!(narrow_targets.kind(inner.0, inner.1), DRY, "outside the 4 m band");
    }
}
