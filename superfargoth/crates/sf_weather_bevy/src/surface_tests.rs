//! The surface state at rest: `WorldSurface` is marked changed when something in it is, and only then.

use bevy_app::App;
use bevy_math::DVec2;
use sf_records::RecordId;
use sf_sky_bevy::sf_ids::clock::hours_ms;
use sf_sky_bevy::{GameClock, GameInstant};
use sf_surface::{CellGrid, WeatherRates};
use sf_weather::ClimateRaster;

use crate::tests::storm_app;
use crate::*;

fn set_hours(app: &mut App, hours: f64) {
    app.world_mut().resource_mut::<GameClock>().now = GameInstant(hours_ms(hours));
}

fn map(app: &mut App, worldspace: &str) {
    let land = app.world().resource::<WeatherRecords>().0.climate(&RecordId::new("land"));
    let raster = ClimateRaster::new(DVec2::ZERO, 128.0, 2, 2, &[land; 4], 256.0).unwrap();
    app.insert_resource(WorldWeatherMap::new(raster).with_worldspace(RecordId::new(worldspace)));
}

/// One frame at `hours`: whether it marked the state as changed.
fn marks(app: &mut App, hours: f64) -> bool {
    set_hours(app, hours);
    let before = app.world().resource_ref::<WorldSurface>().last_changed();
    app.update();
    app.world().resource_ref::<WorldSurface>().last_changed() != before
}

#[test]
fn a_frame_without_a_step_leaves_the_surface_unmarked() {
    let mut app = storm_app();
    assert!(marks(&mut app, 100.0), "the first frame warms up");
    // The clock runs, a hundred frames inside one step of ten minutes.
    let idle = |app: &mut App, from: f64| (1..=100).filter(|&i| marks(app, from + f64::from(i) * 0.0003)).count();
    assert_eq!(idle(&mut app, 100.0), 0);
    assert!(marks(&mut app, 100.2), "a step");
    assert_eq!(idle(&mut app, 100.2), 0);
    // A map with a worldspace: new cells, though no step is due.
    map(&mut app, "ws");
    assert!(marks(&mut app, 100.3) && app.world().resource::<WorldSurface>().grid().is_some());
    assert_eq!(idle(&mut app, 100.3), 0);
    map(&mut app, "ws");
    assert!(!marks(&mut app, 100.33), "the same worldspace: the grid stays");
    // Set back: no step and no new generation, but the time is written again.
    let generation = app.world().resource::<WorldSurface>().generation();
    assert!(marks(&mut app, 50.0));
    let surface = app.world().resource::<WorldSurface>();
    assert!((surface.state.t_h - 50.0).abs() < 1e-9 && surface.generation() == generation);
    assert_eq!(idle(&mut app, 50.0), 0);
    // Emptied (a save from before surface weather): warms up again in the next frame.
    app.world_mut().resource_mut::<WorldSurface>().restore(None, &WeatherBook::default());
    assert!(marks(&mut app, 50.1) && app.world().resource::<WorldSurface>().state.started());
    assert_eq!(idle(&mut app, 50.0), 0);
}

/// Days forward, back and over, new grids and lost states: the same state and generation as when every frame wrote it, and an
/// unmarked frame has the state of the one before.
#[test]
fn the_state_is_the_same_as_when_every_frame_wrote_it() {
    let mut app = storm_app();
    let (mut state, mut grid, mut generation) = (sf_surface::SurfaceState::default(), None::<CellGrid>, 0_u64);
    let mut dice = 0x9E37_79B9_7F4A_7C15_u64;
    let mut roll = |n: u32| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        u32::try_from(dice % u64::from(n)).unwrap()
    };
    let (mut hours, mut quiet) = (100.0, 0);
    for i in 0..3_000 {
        hours += f64::from(roll(100)) * 0.0005;
        match roll(200) {
            0..4 => hours += f64::from(roll(60)),
            4..7 => hours = (hours - f64::from(roll(300)) * 0.01).max(1.0),
            7..9 => map(&mut app, if roll(2) == 0 { "ws" } else { "other" }),
            9 => {
                app.world_mut().resource_mut::<WorldSurface>().restore(None, &WeatherBook::default());
                (state, generation) = (sf_surface::SurfaceState::default(), generation + 1);
            }
            _ => {}
        }
        let before = (state.clone(), generation);
        let marked = marks(&mut app, hours);
        // What the system did every frame.
        let world = app.world();
        if let Some(m) = world.get_resource::<WorldWeatherMap>()
            && let Some(ws) = &m.worldspace
            && grid.as_ref().is_none_or(|g| g.worldspace() != ws)
        {
            grid = Some(CellGrid::new(ws.clone(), m.map.raster()));
            generation += 1;
        }
        let surface = world.resource::<WorldSurface>();
        let rates = WeatherRates { book: &world.resource::<WeatherRecords>().0, state: &world.resource::<WorldWeather>().0 };
        let grids: Vec<&CellGrid> = grid.iter().collect();
        let now = world.resource::<GameClock>().now.hours();
        generation += u64::from(sf_surface::advance(&mut state, now, &rates, &grids, &surface.tuning) > 0);
        assert_eq!((&surface.state, surface.generation()), (&state, generation), "frame {i}");
        assert_eq!(surface.grid().map(CellGrid::worldspace), grid.as_ref().map(CellGrid::worldspace));
        assert_eq!(marked, before != (state.clone(), generation), "frame {i}");
        quiet += u32::from(!marked);
    }
    assert!((300..2_900).contains(&quiet), "{quiet}: both kinds of frames");
}
