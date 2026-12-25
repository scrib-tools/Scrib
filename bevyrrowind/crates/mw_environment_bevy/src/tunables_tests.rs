//! TUN-W: every tunable of the water lane's lists (`sf_water`, `sf_water_bevy`, `sf_buoyancy_bevy`,
//! `mw_water`, this crate's swim, breath and generated water) is registered by the functions the
//! water setup ([`crate::water::add`]) calls, so the console and `--set` reach it. The full `add`
//! is not run here: it builds `WaterPlugin`'s material and shaders, which need the render plugins.

use bevy_app::App;
use sf_tunables_bevy::{Tunables, TunablesPlugin};

use crate::{breath, swim, water, water_network, worldgen_water};

#[test]
fn every_lane_tunable_is_registered_by_the_water_setup() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    let mut shore = mw_water::shore_settings();
    water::bind_shore(&mut app, &mut shore);
    let _guide = worldgen_water::settings(&mut app);
    let _network = water_network::settings(&mut app, None);
    let _sheets = water_network::sheet_settings(&mut app);
    let _swamp = water::enclosed_below(&mut app);
    let _tier = water::bind_quality(&mut app);
    water::bind_gate(&mut app);
    water::bind_passes(&mut app);
    water::bind_level_map(&mut app);
    water::bind_clipmap(&mut app);
    water::bind_medium(&mut app);
    water::bind_flow(&mut app);
    water::bind_spray(&mut app);
    sf_water_host_bevy::volumes::bind(&mut app);
    water::add_sea_state(&mut app, true);
    water::bind_sea_wind(&mut app, bevy_math::Vec2::X, None, None);
    water::add_rain(&mut app);
    swim::add(&mut app, None);
    breath::add(&mut app, breath::BreathGmsts::default());
    // `float::add` adds the plugin only beside the physics world; the plugin is what registers.
    app.add_plugins(sf_buoyancy_bevy::BuoyancyPlugin::<water::Water>::default());
    app.add_plugins(crate::water_fx::WaterFxPlugin(None));
    let tunables = app.world().resource::<Tunables>();
    let missing: Vec<String> = water::LANE_TUNABLES
        .iter()
        .flat_map(|(list, defs)| defs.iter().map(move |d| (*list, d.name())))
        .filter(|(_, name)| tunables.id(name).is_none())
        .map(|(list, name)| format!("{list}: {name}"))
        .collect();
    assert!(missing.is_empty(), "declared but never registered: {missing:?}");
}

/// The shore defs the setup reads into the baked settings land there (a set before the water loads
/// is what `--set` and the user file give).
#[test]
fn the_shore_settings_read_the_store() {
    use sf_tunables_bevy::SetBy;
    use sf_water::shore::{SHORE_FOAM_FULL_BREAKING, SURF_FOAM_BUMP_M, SURF_HEIGHT_GAIN};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    {
        let mut tunables = app.world_mut().get_resource_or_init::<Tunables>();
        for (def, v) in [(&SURF_HEIGHT_GAIN, 2.0), (&SHORE_FOAM_FULL_BREAKING, 0.4), (&SURF_FOAM_BUMP_M, 0.05)] {
            tunables.register_any(def).expect("registers");
            crate::shadow_tunables::set_layer(&mut tunables, def, v, SetBy::User, "test");
        }
    }
    let mut shore = mw_water::shore_settings();
    water::bind_shore(&mut app, &mut shore);
    assert_eq!((shore.surf_shape.height_gain, shore.foam_full_breaking, shore.surf_foam.bump_m), (2.0, 0.4, 0.05));
}

/// M2: an override of the water level map's layout lands in `LevelMapSettings` and changes its layout.
#[test]
fn an_override_of_the_level_map_layout_changes_the_settings() {
    use sf_tunables_bevy::SetBy;
    use sf_water::level_map::{FINEST_M, LEVELS, TEXELS};
    use sf_water_bevy::LevelMapSettings;
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    app.init_resource::<LevelMapSettings>();
    water::bind_level_map(&mut app);
    app.update();
    let before = *app.world().resource::<LevelMapSettings>();
    {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        crate::shadow_tunables::set_layer(&mut tunables, &LEVELS, 5, SetBy::User, "test");
        crate::shadow_tunables::set_layer(&mut tunables, &TEXELS, 256, SetBy::User, "test");
        crate::shadow_tunables::set_layer(&mut tunables, &FINEST_M, 0.25, SetBy::User, "test");
    }
    app.update();
    let after = *app.world().resource::<LevelMapSettings>();
    assert_eq!((before.levels, before.texels), (10, 512));
    assert_eq!((after.levels, after.texels), (5, 256));
    assert!((after.finest_m - 0.25).abs() < 1e-6);
    let layout = after.layout();
    assert_eq!((layout.levels, layout.texels), (5, 256));
    assert!((layout.finest - 0.25).abs() < 1e-9);
}

/// M4: an override of the clipmap's ring spacing and count lands in `ClipmapSettings` (High's 0.03125 m,
/// 10 rings by default; the finest ring reaches the window's cells).
#[test]
fn an_override_of_the_clipmap_reaches_the_settings() {
    use sf_tunables_bevy::SetBy;
    use sf_water_bevy::{ClipmapSettings, WATER_CLIPMAP_BASE_SPACING, WATER_CLIPMAP_RINGS};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    app.init_resource::<ClipmapSettings>();
    water::bind_clipmap(&mut app);
    app.update();
    let before = *app.world().resource::<ClipmapSettings>();
    assert!((before.base_spacing - 0.03125).abs() < 1e-9);
    assert_eq!(before.rings, 10);
    {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        crate::shadow_tunables::set_layer(&mut tunables, &WATER_CLIPMAP_BASE_SPACING, 0.0625, SetBy::User, "test");
        crate::shadow_tunables::set_layer(&mut tunables, &WATER_CLIPMAP_RINGS, 9, SetBy::User, "test");
    }
    app.update();
    let after = *app.world().resource::<ClipmapSettings>();
    assert!((after.base_spacing - 0.0625).abs() < 1e-9);
    assert_eq!(after.rings, 9);
}

/// BG-523: `water.cascades` overrides the quality tier's cascade count, 0 gives it back.
#[test]
fn an_override_of_the_cascades_changes_the_count() {
    use sf_tunables_bevy::SetBy;
    use sf_water_bevy::{WaterCascades, WaterQuality, WATER_CASCADES};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    app.init_resource::<WaterCascades>();
    let _tier = water::bind_quality(&mut app);
    let mut count = |asked: Option<u32>| {
        if let Some(asked) = asked {
            crate::shadow_tunables::set_layer(&mut app.world_mut().resource_mut::<Tunables>(), &WATER_CASCADES, asked, SetBy::User, "test");
        }
        app.update();
        app.world().resource::<WaterCascades>().count(WaterQuality::Medium, 4)
    };
    assert_eq!([count(None), count(Some(4)), count(Some(2)), count(Some(0))], [3, 4, 2, 3]);
}
