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
    water::shore_tunables(&mut app, &mut shore);
    let _guide = worldgen_water::settings(&mut app);
    let _network = water_network::settings(&mut app, None);
    let _sheets = water_network::sheet_settings(&mut app);
    let _swamp = water::enclosed_below(&mut app);
    let _tier = water::bind_quality(&mut app);
    water::bind_gate(&mut app);
    water::bind_passes(&mut app);
    water::bind_medium(&mut app);
    water::bind_flow(&mut app);
    water::add_sea_state(&mut app, true);
    water::add_rain(&mut app);
    swim::add(&mut app, None);
    breath::add(&mut app, breath::BreathGmsts::default());
    // `float::add` adds the plugin only beside the physics world; the plugin is what registers.
    app.add_plugins(sf_buoyancy_bevy::BuoyancyPlugin::<water::Water>::default());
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
    water::shore_tunables(&mut app, &mut shore);
    assert_eq!((shore.surf_shape.height_gain, shore.foam_full_breaking, shore.surf_foam.bump_m), (2.0, 0.4, 0.05));
}
