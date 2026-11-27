//! WA-11 reachability (`superfargoth/docs/specs/water-underwater.md` U4d, U2): at the `wa-waterline`
//! scene's camera on the real Seyda Neen coast, the CPU waterline drive (`sf_water::waterline::drive`,
//! as `sf_water_bevy::WaterMediums::update` runs it) says Waterline for the calm (clear) and the
//! thunderstorm sea, so the owner check sees the split picture and not the plain or the deep post.
//!
//! Over the installed game: the scene's camera string from the built-in registry, its "+h" height
//! over the ground or the sea (`parse_exterior_camera`, `ground_m`) on the installed `LAND`; the
//! weathers' mean 10 m wind from the records and ini (`mw_weather::MwWeather`, the frame's
//! `wind_mid_speed`), through the sea state curve and fetch (`mw_water::sea_state`) to the spectrum;
//! the wave height as `upload_spectrum` takes it (Hs of the High tier's cascades) plus the shore
//! trains' offshore amplitude; the CPU surface = the game's wave twin (cascade 0, same seed) over
//! two minutes of waves. The near plane is the exterior camera's (70 degrees, 0.1 m, 16:9;
//! `mw_exterior_bevy` exterior.rs). Not covered: the shore field's lift near the beach (the band
//! carries its amplitude), the transition between the two sea states.
//! Ignored: needs a Morrowind install (skips with a line without one).

use glam::{DVec3, Vec2, Vec3};
use mw_environment_bevy::quality_tunables::WaterQuality;
use mw_weather::WeatherType;
use sf_coords::WorldPos;
use sf_water::waterline::{CREST_HS, Drive, MARGIN_M, band, drive, significant_height};
use sf_water::{CameraMedium, H0, NearPlane, ShoreWaves, WaterKind, WaterQuery, WaterSource, WaterWorld, WaveTwin, WindInput, WorldspaceWater};

const SCENE: &str = "wa-waterline";
/// The exterior camera's projection (`mw_exterior_bevy/src/exterior.rs`, `fov`, `near`) and the
/// owner's 1440p screen.
const FOV_DEG: f32 = 70.0;
const NEAR_M: f32 = 0.1;
const ASPECT: f32 = 16.0 / 9.0;
/// Two minutes of waves at 10 Hz.
const FRAMES: u32 = 1200;
const DT_S: f64 = 0.1;
/// The camera must float over open water, not stand on the sand: the bed at least this deep, m.
const MIN_COLUMN_M: f64 = 0.5;

#[test]
#[ignore = "needs a Morrowind install; proves the WA-11 waterline scene drives the waterline post"]
#[allow(clippy::cast_precision_loss, reason = "frame counts printed")]
fn wa_waterline_camera_drives_the_waterline_in_calm_and_storm() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let (_, content) = mw_boot_bevy::load(&install, false).expect("content loads");
    let db = &content.db;

    // The scene's camera, "+h" resolved on the installed terrain (or the sea) as `view` does.
    let scenes = super::parse(super::BUILT_IN, "built-in").expect("scenes.ron parses");
    let scene = scenes.iter().find(|s| s.name == SCENE).expect("the WA-11 scene is registered");
    assert!(scene.checks.iter().any(|c| c == "WA-11"), "{SCENE} names WA-11");
    let raw = scene.camera.as_deref().expect("the scene fixes its camera");
    let mut heights = mw_world::terrain::HeightSampler::new(db);
    let (eye, target) = crate::parse_exterior_camera(raw, &mut |x, z| crate::ground_m(&mut heights, x, z)).expect("camera parses");
    let u = mw_world::convert::UNIT_METERS_F64;
    #[allow(clippy::cast_possible_truncation, reason = "world metres to game units")]
    let bed = heights.height((eye.x / u) as f32, (-eye.z / u) as f32).map_or(f64::NEG_INFINITY, |h| f64::from(h) * u);
    eprintln!("{SCENE}: eye ({:.1}, {:.2}, {:.1}), bed {bed:.2} m", eye.x, eye.y, eye.z);
    assert!(bed < -MIN_COLUMN_M, "the eye is over the sand (bed {bed:.2} m), not the sea");

    // The near plane, as `WaterMediums::update` builds it from the camera's projection.
    let rotation = bevy::prelude::Transform::from_translation(eye.as_vec3()).looking_at(target.as_vec3(), Vec3::Y).rotation;
    let at = |p: DVec3| WorldPos::ORIGIN.offset(p.as_vec3());
    let plane = NearPlane::perspective(at(eye), rotation, NEAR_M, FOV_DEG.to_radians(), ASPECT);

    // The sea as the game builds it (`mw_environment_bevy` water.rs `add`).
    let exterior = mw_world::ids::exterior();
    let mut ws = sf_world::Worldspace::new("exterior");
    ws.has_terrain = true;
    ws.sea_level = Some(0.0);
    let source = mw_water::MwWaterSource;
    let mut bodies = Vec::new();
    source.bodies(&exterior, &ws, &mut bodies);
    let cascades = sf_water::Cascades::default();
    let quality = WaterQuality::High;
    let weather = mw_weather::MwWeather::build(db, install.ini.as_ref());
    let curve = mw_water::SeaStateCurve::default();

    for ty in [WeatherType::Clear, WeatherType::Thunderstorm] {
        let preset = &weather.presets[ty.index()].1;
        let mid = f32::midpoint(preset.wind.speed[0], preset.wind.speed[1]);
        let sea = curve.sea_wind(mid);
        let mut params = source.ocean_spectrum(&exterior);
        params.wind = WindInput { speed: sea, toward: Vec2::new(0.6, 0.8) };
        params.fetch = mw_water::SEA_FETCH_M.default_value();
        // `upload_spectrum`: Hs of every uploaded cascade's h0; the drive's shore term.
        let m0: f64 = (0..cascades.len().min(quality.cascades()))
            .map(|c| H0::generate(&params, &cascades, c, quality.resolution(), mw_environment_bevy::water::SEED).realized_variance())
            .sum();
        let hs = significant_height(m0);
        let shore_amp = ShoreWaves::new(&params, &cascades, &mw_water::shore_settings()).amplitude.max(0.0);
        let band = band(hs, shore_amp, CREST_HS.default_value(), MARGIN_M.default_value());

        let mut water = WorldspaceWater::new(bodies.clone());
        water.set_waves(Some(WaveTwin::new(&params, &cascades, mw_environment_bevy::water::SEED, 1, sf_water::TWIN_RESOLUTION)));
        let mut world = WaterWorld::new();
        world.insert(exterior.clone(), water);
        let mut medium = CameraMedium::default();
        let (mut counts, mut lo, mut hi) = ([0_u32; 3], f32::INFINITY, f32::NEG_INFINITY);
        for frame in 0..FRAMES {
            world.step(f64::from(frame) * DT_S);
            // The gaps the drive reads take no hysteresis (`CameraMedium::gap_lo`).
            medium.update(&plane, |p| world.sample(&exterior, p), 0.0);
            assert_eq!(medium.kind, Some(WaterKind::Ocean), "{ty:?}: the sea answers at the lens");
            lo = lo.min(medium.gap_lo);
            hi = hi.max(medium.gap_hi);
            let d = drive(medium.gap_lo, medium.gap_hi, band);
            counts[d.as_u32() as usize] += 1;
        }
        eprintln!(
            "{ty:?}: weather wind {mid:.1} m/s -> sea {sea:.1} m/s, Hs {hs:.2} m, shore {shore_amp:.2} m, band {band:.2} m; \
             near-plane gaps {lo:+.2}..{hi:+.2} m; {FRAMES} frames: off {}, waterline {}, deep {}",
            counts[0], counts[1], counts[2]
        );
        assert_eq!(counts[Drive::Waterline.as_u32() as usize], FRAMES, "{ty:?}: the drive leaves the waterline at the scene's camera");
    }
}
