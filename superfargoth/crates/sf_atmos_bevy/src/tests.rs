//! The fog's ambient input (WE-9): the fog's fill takes the camera's ambient light, the very
//! value that lights the surfaces, not a copy of it.

use bevy_app::App;
use bevy_camera::Camera;
use bevy::color::Color;
use bevy_ecs::system::RunSystemOnce;
use bevy_light::{AmbientLight, GlobalAmbientLight};
use bevy_math::Vec3;
use bevy_time::Time;
use bevy_transform::components::GlobalTransform;
use sf_atmos::{CloudSettings, CloudTemporal, FogSettings, FroxelSettings, VIEW_AMBIENT_IN_FOG};
use sf_sky_bevy::sf_sky::SkyState;
use sf_sky_bevy::SkyRenderOptions;

use super::*;

/// An app with [`drive`]'s resources and nothing else (no renderer).
fn app(fog_scale: f32) -> App {
    let mut app = App::new();
    app.init_resource::<Time>()
        .insert_resource(Clouds { settings: CloudSettings::default(), enabled: false, shadows: false, glows: [Vec4::ZERO; GLOWS], temporal: CloudTemporal::default() })
        .insert_resource(Fog { settings: FogSettings::default(), enabled: true, froxels: Some(FroxelSettings::high()), view_ambient: fog_scale })
        .init_resource::<CloudsOrigin>()
        .init_resource::<GlowReach>()
        .init_resource::<CloudImages>()
        .init_resource::<Scroll>()
        .init_resource::<Slicer>()
        .init_resource::<Drift>()
        .init_resource::<CloudFrame>()
        .init_resource::<FogBankEdges>()
        .init_resource::<FogCloudSplit>()
        .init_resource::<CloudEdgeStable>()
        .init_resource::<CloudNearEdges>().init_resource::<crate::EnvClouds>()
        .init_resource::<CumulonimbusShape>()
        .init_resource::<FarStormShape>()
        .init_resource::<FogShadowHeights>()
        .init_resource::<FarShadowShape>()
        .init_resource::<FroxelVolume>()
        .init_resource::<FroxelsEnabled>()
        .init_resource::<TranslucentMedia>().init_resource::<FogLightScale>()
        .init_resource::<CloudNoise2>()
        .init_resource::<Noise2State>()
        .init_resource::<CloudShape2>()
        .init_resource::<CloudLight2>()
        .init_resource::<CloudForms>()
        .init_resource::<FormsState>();
    app
}

/// CL-2: the v2 density never runs before its textures are generated and bound, even with
/// `sky.clouds.noise.v2` on; the frame carries the snapped v2 knobs either way.
#[test]
fn noise_v2_waits_for_its_textures() {
    let mut app = app(1.0);
    app.world_mut().resource_mut::<CloudNoise2>().enabled = true;
    app.world_mut().run_system_once(drive).unwrap();
    let frame = app.world().resource::<CloudFrame>();
    assert!(!frame.noise_v2 && frame.curl.is_none(), "no v2 images yet");
    let s = frame.shape2.expect("v2 knobs");
    assert!((s.mid_tile_m - 16_384.0 / 9.0).abs() < 1e-3 && (s.fine_tile_m - 16_384.0 / 39.0).abs() < 1e-3, "tiles snapped: {s:?}");
}

fn fog_ambient(app: &mut App) -> Vec3 {
    app.world_mut().run_system_once(drive).unwrap();
    app.world().resource::<CloudFrame>().fog_ambient
}

/// Logic: at night the fog's ambient input is exactly the surfaces' ambient, the camera's
/// `AmbientLight` as `sf_sky_bevy` writes it (the night floor × the weather's tint), and not the
/// leftover global ambient; the A/B's 0 takes it out.
#[test]
fn fog_ambient_is_the_surfaces_ambient() {
    // The sky at night: a 4-nit floor tinted grey-blue by the weather (`SkyState::ambient`,
    // `ambient_tint`), the colour as `sf_sky_bevy`'s `apply_cameras` sets it on the camera.
    let night = SkyState { ambient: 4.0, ambient_tint: Some(Vec3::new(0.8, 0.95, 1.2)), ..SkyState::default() };
    let surfaces = AmbientLight { color: sf_sky_bevy::ambient_color(&night, &SkyRenderOptions::default()), brightness: night.ambient, affects_lightmapped_meshes: true };
    let c = surfaces.color.to_linear();
    let expected = Vec3::new(c.red, c.green, c.blue) * surfaces.brightness;

    let mut app = app(VIEW_AMBIENT_IN_FOG);
    // A global ambient the camera's own overrides (an interior's, say): ignored, as Bevy does.
    app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 300.0, ..GlobalAmbientLight::default() });
    let camera = app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default(), surfaces.clone())).id();
    assert_eq!(fog_ambient(&mut app), expected);
    assert_eq!(view_ambient(Some(&surfaces), None), expected);

    // No ambient on the camera: the global one lights the surfaces, and the fog.
    app.world_mut().entity_mut(camera).remove::<AmbientLight>();
    assert_eq!(fog_ambient(&mut app), Vec3::splat(300.0));

    // The A/B off (`flip fog_night_light`): the sky-only fill.
    app.world_mut().resource_mut::<Fog>().view_ambient = 0.0;
    assert_eq!(fog_ambient(&mut app), Vec3::ZERO);
}

/// Logic: the depth-aware fog bank (FOG-BANK) is on by default and its switch reaches the
/// render world's frame (`--off fogbank` sets it false).
#[test]
fn fog_bank_edges_reach_the_frame() {
    let mut app = app(VIEW_AMBIENT_IN_FOG);
    app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default()));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<FogBankEdges>().0);
    assert!(app.world().resource::<CloudFrame>().fog_bank_edges);
    app.insert_resource(FogBankEdges(false));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(!app.world().resource::<CloudFrame>().fog_bank_edges);
}

/// Logic: the fog split at the cloud's depth (WE12-FIX) is on by default and its switch reaches
/// the render world's frame (`--off cloudfog` sets it false).
#[test]
fn fog_cloud_split_reaches_the_frame() {
    let mut app = app(VIEW_AMBIENT_IN_FOG);
    app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default()));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<FogCloudSplit>().0);
    assert!(app.world().resource::<CloudFrame>().fog_cloud_split);
    app.insert_resource(FogCloudSplit(false));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(!app.world().resource::<CloudFrame>().fog_cloud_split);
}

/// Logic: stable cloud silhouettes (S1) are on by default and the switch reaches the render
/// world's frame (`--off cloudedge` sets it false).
#[test]
fn cloud_edge_stable_reaches_the_frame() {
    let mut app = app(VIEW_AMBIENT_IN_FOG);
    app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default()));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<CloudEdgeStable>().0);
    assert!(app.world().resource::<CloudFrame>().cloud_edge_stable);
    app.insert_resource(CloudEdgeStable(false));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(!app.world().resource::<CloudFrame>().cloud_edge_stable);
}

/// The storm shape (CW-1) is on by default and reaches the render world's frame with the game's
/// metres (`--off stormshape` turns it off).
#[test]
fn storm_shape_reaches_the_frame() {
    let mut app = app(VIEW_AMBIENT_IN_FOG);
    app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default()));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<CloudFrame>().storm_shape.enabled);
    let game = sf_atmos::StormShape { enabled: false, edge_m: 40.0, ..sf_atmos::StormShape::default() };
    app.insert_resource(FarStormShape(game));
    app.world_mut().run_system_once(drive).unwrap();
    assert_eq!(app.world().resource::<CloudFrame>().storm_shape, game);
}

/// Logic: the storm cloud shape (S3) is on by default and the switch reaches the render world's
/// frame (`--off cbshape` sets it false).
#[test]
fn cb_shape_reaches_the_frame() {
    let mut app = app(VIEW_AMBIENT_IN_FOG);
    app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default()));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<CumulonimbusShape>().0);
    assert!(app.world().resource::<CloudFrame>().cb_shape);
    app.insert_resource(CumulonimbusShape(false));
    app.world_mut().run_system_once(drive).unwrap();
    assert!(!app.world().resource::<CloudFrame>().cb_shape);
}

/// [`app`] with the tunables, the froxel switch ([`add_froxel_switch`], as `CloudsPlugin` adds it), a
/// camera, the noise in place and what [`transparent::update_volume`] needs (no renderer).
fn switch_app() -> App {
    let mut app = app(VIEW_AMBIENT_IN_FOG);
    app.add_plugins((bevy::MinimalPlugins, sf_tunables_bevy::TunablesPlugin));
    add_froxel_switch(&mut app);
    app.init_resource::<Assets<Image>>()
        .init_resource::<Assets<FroxelFogMaterial>>()
        .insert_resource(sf_render_order_bevy::TranslucentFog { volume: Handle::default(), params: sf_render_order_bevy::NO_FOG });
    app.world_mut().resource_mut::<CloudImages>().noise =
        Some(NoiseImages { shape: Handle::default(), detail: Handle::default(), weather: Handle::default(), blue_noise: Handle::default() });
    app.world_mut().spawn((CloudCamera, Camera::default(), GlobalTransform::default()));
    app
}

/// Sets `sky.froxels.enabled` at the console layer, then runs the frame's main-world side.
fn set_froxels(app: &mut App, on: bool) {
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("sky.froxels.enabled", if on { "true" } else { "false" }, sf_tunables_bevy::SetBy::Console));
    app.update();
    app.world_mut().run_system_once(transparent::update_volume).unwrap();
    app.world_mut().run_system_once(drive).unwrap();
}

/// FS-L2: `sky.froxels.enabled` off at the console layer takes the froxels out of the render world's
/// frame (no grid, no lamps lit into it) and shrinks the shared volume to its unwritten stand-in, while
/// the analytic fog stays on; on brings the grid and the volume back. The render world's skip (no
/// inject/integrate dispatch when the frame has no grid) needs a GPU: its history rule is
/// [`froxels_history_restarts_after_the_switch`].
#[test]
#[allow(clippy::float_cmp)] // `params.w` is a 0/1 flag
fn froxels_switch_off_keeps_the_fog() {
    let mut app = switch_app();
    let high = FroxelSettings::high();
    app.world_mut().spawn((PointLight { range: 20.0, ..PointLight::default() }, GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -5.0)), ViewVisibility::VISIBLE));
    app.world_mut().resource_mut::<Fog>().settings.height.density = 0.01;
    assert!(app.world().resource::<Fog>().settings.any(), "the test fog draws");
    set_froxels(&mut app, true);
    let store = app.world().resource::<sf_tunables_bevy::Tunables>();
    assert!(store.0.id("sky.froxels.enabled").is_some(), "registered");
    assert!(TUNABLES.iter().any(|d| d.name() == "sky.froxels.enabled"), "in the catalogue");
    assert_eq!(FROXELS.name(), "sky.froxels.enabled");
    let frame = app.world().resource::<CloudFrame>();
    assert_eq!(frame.froxels, Some(high));
    assert_eq!(frame.fog_lights.len(), 1, "the lamp lit into the volume");
    assert!(frame.fog.is_some());
    // The shared volume is the translucent media grid: the froxels' tiles, their slices continued to the reach.
    let grid = sf_atmos::translucent::TranslucentGrid::new(&high, TRANSLUCENT_FOG_REACH.default_value());
    assert!(grid.size[2] > high.size[2] && grid.size[..2] == high.size[..2], "{:?}", grid.size);
    assert_eq!(app.world().resource::<FroxelVolume>().size, grid.size);
    assert_eq!(app.world().resource::<FroxelVolume>().params, Vec4::from_array(grid.params(true)), "written");

    set_froxels(&mut app, false);
    assert!(!app.world().resource::<FroxelsEnabled>().0);
    let frame = app.world().resource::<CloudFrame>();
    assert_eq!(frame.froxels, None, "no froxel passes");
    assert!(frame.fog_lights.is_empty(), "no lamps lit into the volume");
    assert!(frame.fog.is_some(), "the analytic fog keeps drawing");
    // BG-16: the media volume keeps its grid and stays written (the analytic fog and the aerial
    // perspective still reach transparents); it used to shrink to an unwritten stand-in.
    let volume = app.world().resource::<FroxelVolume>();
    assert_eq!((volume.size, volume.params.w), (grid.size, 1.0), "transparents keep the far media");
    assert_eq!(app.world().resource::<Fog>().froxels, Some(high), "the settings survive the switch");

    set_froxels(&mut app, true);
    assert_eq!(app.world().resource::<CloudFrame>().froxels, Some(high));
    let volume = app.world().resource::<FroxelVolume>();
    assert_eq!((volume.size, volume.params.w), (grid.size, 1.0));
}

/// `sky.froxels.local_light_scale` at the console layer multiplies the lamps lit into the fog (their
/// colour, not their place or range) and leaves the lamp itself alone; 1 is the physical candela.
#[test]
fn local_light_scale_reaches_the_fog_lights() {
    let name = "sky.froxels.local_light_scale";
    let mut app = switch_app();
    let lamp = PointLight { range: 20.0, intensity: 4_000.0, ..PointLight::default() };
    let id = app.world_mut().spawn((lamp, GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -5.0)), ViewVisibility::VISIBLE)).id();
    app.world_mut().resource_mut::<Fog>().settings.height.density = 0.01;
    assert!(TUNABLES.iter().any(|d| d.name() == name), "in the catalogue");
    set_froxels(&mut app, true);
    let light = |app: &App| app.world().resource::<CloudFrame>().fog_lights[0];
    let physical = light(&app);
    let cd = 4_000.0 / (4.0 * std::f32::consts::PI);
    assert!((physical[1].x - cd).abs() < 1e-2, "default = the lamp's candela: {physical:?}");
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, "50", sf_tunables_bevy::SetBy::Console));
    set_froxels(&mut app, true);
    let scaled = light(&app);
    assert_eq!(scaled[0], physical[0], "place and range stay");
    assert!((scaled[1] - physical[1] * 50.0).abs().max_element() < 1.0, "{scaled:?} vs {physical:?}");
    assert!((app.world().get::<PointLight>(id).unwrap().intensity - 4_000.0).abs() < 1e-3, "surfaces keep the lamp");
}

/// BG-16: `sky.translucent_fog.reach_m` and `.far_media` set at the console layer change the
/// shared volume's grid and params and reach the render frame (the media pass's uniform), and
/// `TranslucentFog` (what every translucent material binds) follows the volume.
#[test]
#[allow(clippy::float_cmp)] // exact params
fn translucent_fog_tunables_reach_the_volume_and_the_frame() {
    let mut app = switch_app();
    for name in ["sky.translucent_fog.reach_m", "sky.translucent_fog.far_media", "sky.translucent_fog.depth_cut", "sky.far_weather.volume", "sky.clouds.near_edges"] {
        assert!(TUNABLES.iter().any(|d| d.name() == name), "{name} in the catalogue");
        assert!(app.world().resource::<sf_tunables_bevy::Tunables>().0.id(name).is_some(), "{name} registered");
    }
    assert_eq!(TRANSLUCENT_MEDIA.name(), "sky.translucent_fog.far_media");
    app.world_mut().resource_mut::<Fog>().settings.height.density = 0.01;
    set_froxels(&mut app, true);
    let high = FroxelSettings::high();
    let default_grid = sf_atmos::translucent::TranslucentGrid::new(&high, 32_000.0);
    let frame = app.world().resource::<CloudFrame>();
    assert!(frame.far_media && frame.media_depth_cut, "on by default");
    let (_, size, params) = frame.volume.clone().expect("the frame carries the volume");
    assert_eq!((size, params), (default_grid.size, Vec4::from_array(default_grid.params(true))));
    assert!(params.y >= 32_000.0 && params.x == high.near, "near {} reach {}", params.x, params.y);

    let set = |app: &mut App, name: &'static str, value: &'static str| {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
        app.update();
        app.world_mut().run_system_once(transparent::update_volume).unwrap();
        app.world_mut().run_system_once(drive).unwrap();
    };
    set(&mut app, "sky.translucent_fog.reach_m", "4000");
    let short = sf_atmos::translucent::TranslucentGrid::new(&high, 4_000.0);
    assert!(short.size[2] < default_grid.size[2], "fewer slices to 4 km");
    let volume = app.world().resource::<FroxelVolume>().clone();
    assert_eq!((volume.size, volume.params), (short.size, Vec4::from_array(short.params(true))));
    let fog = app.world().resource::<sf_render_order_bevy::TranslucentFog>();
    assert_eq!((fog.volume.id(), fog.params), (volume.image.id(), volume.params), "the materials' binding follows");
    assert_eq!(app.world().resource::<CloudFrame>().volume.as_ref().map(|v| (v.1, v.2)), Some((short.size, volume.params)));

    set(&mut app, "sky.translucent_fog.depth_cut", "false");
    assert!(!app.world().resource::<CloudFrame>().media_depth_cut, "its switch reaches the media pass");
    set(&mut app, "sky.translucent_fog.far_media", "false");
    assert!(!app.world().resource::<CloudFrame>().far_media, "the switch reaches the media pass");
    assert!(app.world().resource::<CloudFrame>().far_volume, "the far weather's volume is the default");
    set(&mut app, "sky.far_weather.volume", "false");
    assert!(!app.world().resource::<CloudFrame>().far_volume, "its switch reaches the frame");
    assert!(app.world().resource::<CloudFrame>().cloud_near_edges, "clouds reach a ridge's outline by default");
    set(&mut app, "sky.clouds.near_edges", "false");
    assert!(!app.world().resource::<CloudFrame>().cloud_near_edges, "its switch reaches the frame");
    assert_eq!(app.world().resource::<FroxelVolume>().size, short.size, "the grid stays: the pass writes the froxels alone");
}

/// `sky.clouds.checkerboard` off at the console layer makes the render frame trace every half-res pixel
/// (the trace target follows `quality.checkerboard`, `render.rs` `trace_size`); on brings the checkerboard back.
#[test]
fn cloud_checkerboard_tunable_reaches_the_frame() {
    let mut app = switch_app();
    assert!(TUNABLES.iter().any(|d| d.name() == "sky.clouds.checkerboard"), "in the catalogue");
    app.update();
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<CloudFrame>().settings.quality.checkerboard, "default: the checkerboard");
    for on in [false, true] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("sky.clouds.checkerboard", if on { "true" } else { "false" }, sf_tunables_bevy::SetBy::Console));
        app.update();
        app.world_mut().run_system_once(drive).unwrap();
        assert_eq!(app.world().resource::<Clouds>().settings.quality.checkerboard, on);
        assert_eq!(app.world().resource::<CloudFrame>().settings.quality.checkerboard, on, "the render frame follows");
    }
}

/// `sky.clouds.history.cubic` (WE-23): on by default, the console's value reaches the render frame's
/// temporal settings (the resolve's `history_cubic`).
#[test]
fn cloud_history_cubic_tunable_reaches_the_frame() {
    let mut app = switch_app();
    assert!(TUNABLES.iter().any(|d| d.name() == "sky.clouds.history.cubic"), "in the catalogue");
    app.update();
    app.world_mut().run_system_once(drive).unwrap();
    assert!(app.world().resource::<CloudFrame>().temporal.cubic_history, "default: Catmull-Rom");
    for on in [false, true] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("sky.clouds.history.cubic", if on { "true" } else { "false" }, sf_tunables_bevy::SetBy::Console));
        app.update();
        app.world_mut().run_system_once(drive).unwrap();
        assert_eq!(app.world().resource::<Clouds>().temporal.cubic_history, on);
        assert_eq!(app.world().resource::<CloudFrame>().temporal.cubic_history, on, "the render frame follows");
    }
}

/// FS-L2: the render world records the grid each frame (`History::froxels`, `None` while the switch
/// is off), so the first frame back blends no stale history; the next one does.
#[test]
fn froxels_history_restarts_after_the_switch() {
    let high = Some(FroxelSettings::high());
    let mut recorded = None;
    let mut valid = Vec::new();
    for (frame, settings) in [(0, high), (1, high), (2, None), (3, high), (4, high)] {
        valid.push(render::froxel_history_valid(settings, recorded, frame));
        recorded = settings.map(|f| f.size);
    }
    assert_eq!(valid, [false, true, false, false, true]);
}

/// FS-2b: the switches `CloudsPlugin` registers (froxels, sun visibility, light shafts, aerial shadow)
/// are in `FeatureSwitches` after its build functions ran, and one follows a console-layer set.
#[test]
fn feature_switches_registered() {
    let mut app = App::new();
    app.add_plugins((bevy::MinimalPlugins, sf_tunables_bevy::TunablesPlugin)).init_resource::<FogShadowHeights>();
    add_froxel_switch(&mut app);
    aerial_shadow::build(&mut app);
    shafts::build(&mut app);
    sun_visibility::build(&mut app);
    app.finish();
    app.cleanup();
    app.update();
    let names = ["sky.froxels.enabled", "sky.sun_vis.enabled", "sky.shafts.enabled", "sky.aerial.shadow"];
    let running = |app: &App, name: &str| {
        let switches = app.world().resource::<sf_tunables_bevy::FeatureSwitches>();
        assert!(switches.get(name).is_some(), "{name} registered");
        switches.running(&app.world().resource::<sf_tunables_bevy::Tunables>().0, name)
    };
    let defaults: Vec<bool> = names.iter().map(|n| running(&app, n)).collect();
    assert_eq!(defaults, [true, true, false, false], "on as their tunables' defaults");
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("sky.sun_vis.enabled", "false", sf_tunables_bevy::SetBy::Console));
    app.update();
    assert!(!running(&app, "sky.sun_vis.enabled"), "off at the console layer");
    assert!(running(&app, "sky.froxels.enabled"), "the others untouched");
}

/// BG-233: a session that starts indoors has no camera in the sky and no weather fog yet: the fog
/// and froxel pipelines are planned from the switches, and not when those are off.
#[test]
fn the_froxels_are_planned_before_any_weather_has_fog() {
    let mut app = app(1.0);
    let planned = |app: &mut App| {
        app.world_mut().run_system_once(drive).unwrap();
        let f = app.world().resource::<CloudFrame>();
        assert!(f.froxels.is_none(), "nothing runs");
        (f.planned, f.planned_froxels)
    };
    assert!(!app.world().resource::<Fog>().settings.any(), "no fog yet");
    assert_eq!(planned(&mut app), (true, true));
    app.world_mut().resource_mut::<FroxelsEnabled>().0 = false;
    assert_eq!(planned(&mut app), (true, false), "sky.froxels.enabled off");
    app.world_mut().resource_mut::<FroxelsEnabled>().0 = true;
    app.world_mut().resource_mut::<Fog>().enabled = false;
    assert_eq!(planned(&mut app), (false, false), "no fog, no clouds");
}
