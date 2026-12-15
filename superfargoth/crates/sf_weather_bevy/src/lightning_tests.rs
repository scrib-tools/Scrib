//! Lightning: a called strike reaches the drawn bolt, the light and the cloud glow; the flash limit; the ribbons.

use std::sync::Arc;

use bevy_app::App;
use bevy_asset::{AssetApp, AssetPlugin, Assets};
use bevy_camera::visibility::Visibility;
use bevy_camera::Camera;
use bevy_color::ColorToComponents;
use bevy_math::{DVec2, Vec3};
use bevy_mesh::{Mesh, VertexAttributeValues};
use bevy_pbr::MeshMaterial3d;
use bevy_transform::components::GlobalTransform;
use sf_atmos_bevy::{CloudCamera, FroxelFogMaterial};
use sf_weather::bolt::{BoltShape, generate};
use sf_weather::{StrikeLand, StrikePoint};

use crate::tests::storm_app;
use crate::*;

/// Flat land at 5 m with one tower.
struct Land;

const TOWER: DVec2 = DVec2::new(300.0, 40.0);

impl StrikeLand for Land {
    fn highest(&self, pos: DVec2, reach_m: f64) -> Option<StrikePoint> {
        Some(if TOWER.distance(pos) <= reach_m + 150.0 { StrikePoint { pos: TOWER, ground: 5.0, top: 80.0 } } else { StrikePoint { pos, ground: 5.0, top: 5.0 } })
    }
}

fn app() -> App {
    let mut app = storm_app();
    app.add_plugins(AssetPlugin::default()).init_asset::<Mesh>().init_asset::<FroxelFogMaterial>().insert_resource(StrikeGroundLand(Arc::new(Land)));
    app.world_mut().spawn((Camera::default(), GlobalTransform::default(), CloudCamera));
    app.world_mut().resource_mut::<WeatherOverrides>().cloud_base_lift_m = 500.0;
    // The pool, then its warm-up.
    for _ in 0..12 {
        app.update();
    }
    app
}

/// The shown bolt parts: branches or channel, brightest color component.
fn shown(app: &mut App) -> Vec<(bool, f32)> {
    let mut q = app.world_mut().query::<(&BoltPart, &MeshMaterial3d<FroxelFogMaterial>, &Visibility)>();
    let world = app.world();
    let materials = world.resource::<Assets<FroxelFogMaterial>>();
    let mut out: Vec<_> = q
        .iter(world)
        .filter(|(_, _, v)| **v != Visibility::Hidden)
        .map(|(p, m, _)| (p.branches, materials.get(m.id()).unwrap().base.base_color.to_linear().to_f32_array()[2]))
        .collect();
    out.sort_by_key(|(b, _)| *b);
    out
}

fn call(app: &mut App, seed: u64) {
    app.world_mut().write_message(CallLightning { at: DVec2::new(250.0, 0.0), altitude: None, seed });
    app.update();
}

#[test]
fn the_pool_warms_up_black_then_hides() {
    let mut app = storm_app();
    app.add_plugins(AssetPlugin::default()).init_asset::<Mesh>().init_asset::<FroxelFogMaterial>();
    app.world_mut().spawn((Camera::default(), GlobalTransform::default(), CloudCamera));
    app.update();
    app.update();
    assert_eq!(shown(&mut app), vec![(false, 0.0), (true, 0.0)], "drawn black: its pipeline is asked for");
    for _ in 0..12 {
        app.update();
    }
    assert!(shown(&mut app).is_empty(), "nothing is drawn without a strike");
}

#[test]
fn a_called_strike_draws_its_bolt_on_the_tower_and_lights_the_cloud_where_it_enters() {
    let mut app = app();
    call(&mut app, 7);
    let flash = app.world().resource::<LightningFlash>().clone();
    let live = flash.live.last().expect("a live strike");
    assert_eq!(live.strike.foot.map(|f| f.pos), Some(TOWER), "the tallest thing around");
    let look = *app.world().resource::<LightningLook>();
    let parts = shown(&mut app);
    assert_eq!(parts.len(), 2, "{parts:?}");
    assert!(parts.iter().all(|(_, b)| (*b - look.bolt_brightness).abs() < 1e-2), "{parts:?}: full at the stroke");
    assert!(flash.level > 0.9);
    // The bolt goes on into the cloud; the glow sits where it enters.
    let top = live.bolt.as_ref().unwrap().channels[0].points.last().unwrap().y + 5.0;
    assert!((top - live.strike.cloud_base_m - live.strike.bolt.into_cloud_m).abs() < 0.1, "{top}");
}

/// A flash is as strong on screen at night as at dusk, where it has its full light; by day nothing changes.
#[test]
fn a_flash_follows_the_cameras_exposure() {
    let lit = |ev100: f32| {
        let mut app = app();
        let camera = app.world_mut().query_filtered::<Entity, With<CloudCamera>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(camera).insert(sf_sky_bevy::ExposureReadout { camera_ev100: ev100, ..Default::default() });
        app.insert_resource(sf_atmos_bevy::Clouds {
            settings: sf_atmos_bevy::sf_atmos::CloudSettings::default(),
            enabled: true,
            shadows: false,
            glows: [bevy_math::Vec4::ZERO; sf_atmos_bevy::GLOWS],
            temporal: sf_atmos_bevy::sf_atmos::CloudTemporal::default(),
        });
        // The light spawns at the first strike.
        call(&mut app, 7);
        call(&mut app, 8);
        let level = app.world().resource::<LightningFlash>().level;
        let lux = app.world_mut().query_filtered::<&bevy_light::DirectionalLight, With<LightningLight>>().single(app.world()).unwrap().illuminance;
        let glow = app.world().resource::<sf_atmos_bevy::Clouds>().glows[0].w;
        (lux / level, glow)
    };
    let (night, dusk, day) = (lit(4.5), lit(12.3), lit(14.0));
    println!("night {night:?}, dusk {dusk:?}, day {day:?}");
    assert!((dusk.0 - LIGHTNING_LUX).abs() < 1.0 && (day.0 - LIGHTNING_LUX).abs() < 1.0, "{dusk:?} {day:?}");
    assert!((night.0 / white_lux(4.5) - FLASH_MAX.default_value()).abs() < 0.01, "{night:?}");
    assert!(dusk.1 > 0.0 && (night.1 / dusk.1 - night.0 / dusk.0).abs() < 1e-4, "the glow with it: {night:?} {dusk:?}");
}

/// The setting "reduced flashes" reaches every drawn value, and the flash limit.
#[test]
fn reduced_flashes_dim_the_bolt_and_the_flash_and_limit_them() {
    let mut app = app();
    app.world_mut().resource_mut::<LightningLook>().reduced = true;
    call(&mut app, 7);
    let look = *app.world().resource::<LightningLook>();
    let parts = shown(&mut app);
    assert!(!parts.is_empty() && parts.iter().all(|(_, b)| (*b - look.bolt_brightness * look.reduced_level).abs() < 1e-2), "{parts:?}");
    assert!(app.world().resource::<LightningFlash>().level <= look.reduced_level + 1e-6);
    assert_eq!(app.world().resource::<LightningFlash>().live[0].strokes.strokes.len(), 1, "one flash a second: no restrike");
    call(&mut app, 8);
    assert_eq!(app.world().resource::<LightningFlash>().live.len(), 1, "the second one only thunders");
}

#[test]
fn ribbons_keep_their_pixels_far_and_grow_near() {
    let bolt = generate(&BoltShape::default(), 3, Vec3::ZERO, 400.0);
    let width = |eye_x: f32| {
        let view = RibbonView { eye: Vec3::new(eye_x, 0.0, 0.0), pixel: 0.001, px: 4.0, near_m: 250.0, fade: [300.0, 400.0] };
        let mesh = ribbons(bolt.channels.iter().take(1), &view);
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
        let Some(VertexAttributeValues::Float32x4(c)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!("colors") };
        assert!(p.iter().flatten().chain(c.iter().flatten()).all(|v| v.is_finite()));
        assert_eq!((c[0][0], c[1][0], c[2][0]), (0.0, 1.0, 0.0), "bright in the middle");
        assert!(c[c.len() - 2][0].abs() < 1e-6, "gone inside the cloud");
        Vec3::from(p[0]).distance(Vec3::from(p[2])) / eye_x
    };
    assert!((width(2000.0) - width(1000.0)).abs() < 1e-5, "one thickness on the screen");
    assert!(width(50.0) > 4.0 * width(1000.0), "thicker when near");
    assert_ne!(bolt, generate(&BoltShape::default(), 4, Vec3::ZERO, 400.0), "another seed, another bolt");
}
