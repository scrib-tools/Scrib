//! What each weather's deck, fog and ground really measure (exposure-tonemap.md "2e"): the light budget's CPU model
//! (`mw_environment_bevy` `light_budget_tests`) has no drawn clouds and no fog.

use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::post_process::auto_exposure::AutoExposurePlugin;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use mw_environment_bevy::weather::WeatherSetup;
use mw_weather::{MwWeather, WeatherType};
use sf_records::{RecordDb, RecordId};
use sf_sky_bevy::sf_sky::SkySettings;
use sf_sky_bevy::{CurrentSky, ExposureCut, ExposureReadout, GameClock, SkyCamera, SkyPlugin};
use sf_weather_bevy::{WeatherPlugin, WeatherSite};

/// The region whose climate [`WeatherSetup`] falls back to.
const REGION: &str = "Bitter Coast Region";

/// The weather records as the game loads them, for one region.
fn records() -> RecordDb {
    let mut db = RecordDb::new();
    db.register::<tes3::esp::Region>("REGN").expect("new db");
    db.register::<tes3::esp::Cell>("CELL").expect("new db");
    let esm = db.add_source("Test.esm", &[]);
    let region = tes3::esp::Region { id: REGION.to_owned(), name: REGION.to_owned(), ..default() };
    db.define(esm, RecordId::new(REGION), region).expect("one region");
    let source = MwWeather::build(&db, None).define_into(&mut db, &[esm]).expect("weather records");
    let patches = mw_base::GAME.text(mw_weather::EXTRA_PRESET_RECORDS);
    let applied = sf_records::apply_record_file(&mut db, source, &patches, sf_records::RecordFormat::Ron).expect("the shipped patches");
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

/// `ty`'s record with `set` patched in, as a mod would.
fn patch(db: &mut RecordDb, ty: WeatherType, set: &str) {
    let source = db.add_source("patch", &[]);
    let file = format!("[patch(kind: \"weather.preset\", id: \"{}\", set: {{ {set} }})]", ty.preset_id());
    let applied = sf_records::apply_record_file(db, source, &file, sf_records::RecordFormat::Ron).expect("a record file");
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
}

struct Lab {
    app: App,
    target: Handle<Image>,
    /// Nothing rendered yet: pipelines to compile.
    cold: bool,
    /// Where the eye settled in the last frame read.
    camera_ev100: f32,
}

/// `ty` held at `hour`: the game's sky, clouds, fog and precipitation over level ground, with dark walls 25 to 140 m away,
/// as a town has.
fn lab(ty: WeatherType, hour: f64, edit: impl FnOnce(&mut RecordDb)) -> Lab {
    let mut settings = SkySettings::default();
    mw_assets::LightCalibration::default().apply_sky(&mut settings);
    mw_environment_bevy::night_sky::apply(&mut settings);
    let mut clock = GameClock::at(172.0, hour, settings.calendar.day_ms());
    clock.paused = true;
    let mut db = records();
    edit(&mut db);
    let weather = WeatherSetup::build(&db, glam::DVec3::ZERO, clock.now.hours(), Some(&ty.preset_id()), 0);
    let climate = weather.fallback.expect("the region's climate");
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((AutoExposurePlugin, sf_tunables_bevy::TunablesPlugin, SkyPlugin { settings, clock, ..default() }))
    .add_plugins((WeatherPlugin { book: weather.book, state: weather.state }, sf_wind_bevy::WindPlugin::default(), sf_weather_bevy::sf_precip_bevy::PrecipPlugin))
    .add_plugins(sf_atmos_bevy::CloudsPlugin { settings: crate::exterior::cloud_settings(0.0), fog: default(), seed: 0x5EED_C10D })
    .insert_resource(WeatherSite { climates: [(climate, 1.0)].into_iter().collect(), altitude: 0.0 })
    .add_systems(Update, crate::exterior::cloud_shadow_light);
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(320, 180, TextureFormat::Rgba8UnormSrgb, None));
    let mut matte = |albedo: f32| app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::linear_rgb(albedo, albedo, albedo), perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
    let (ground, wall) = (matte(0.2), matte(0.1));
    let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
    let (plane, house) = (meshes.add(Plane3d::default().mesh().size(20_000.0, 20_000.0)), meshes.add(Cuboid::new(14.0, 12.0, 14.0)));
    app.world_mut().spawn((Mesh3d(plane), MeshMaterial3d(ground)));
    for i in 0..24_u8 {
        let (angle, away) = (f32::from(i) * 15.0_f32.to_radians(), [25.0, 80.0, 45.0, 140.0][usize::from(i % 4)]);
        app.world_mut().spawn((Mesh3d(house.clone()), MeshMaterial3d(wall.clone()), Transform::from_xyz(angle.sin() * away, 6.0, angle.cos() * away)));
    }
    // The game's own exposure values.
    let _other_systems = mw_environment_bevy::shadow_tunables::apply_mod_records(&mut app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>(), mw_environment_bevy::shadow_tunables::base_records());
    app.finish();
    app.cleanup();
    Lab { app, target, cold: true, camera_ev100: 0.0 }
}

impl Lab {
    /// Mean luminance, nits, of a frame looking `pitch` degrees up and `yaw` around, once the sky, the probe and the cloud
    /// history settled. The meter's bins are 0.22 stops wide: an even frame reads to half of that.
    fn nits(&mut self, pitch: f32, yaw: f32) -> f32 {
        self.nits_at(1.8, pitch, yaw)
    }

    fn nits_at(&mut self, height: f32, pitch: f32, yaw: f32) -> f32 {
        let at = Transform::from_xyz(0.0, height, 0.0).with_rotation(Quat::from_euler(EulerRot::YXZ, yaw.to_radians(), pitch.to_radians(), 0.0));
        let camera = self.app.world_mut().spawn((SkyCamera::default(), sf_atmos_bevy::CloudCamera, RenderTarget::Image(self.target.clone().into()), Msaa::Off, at)).id();
        let start = Instant::now();
        let mut frames = 0;
        let settle = Duration::from_millis(if std::mem::take(&mut self.cold) { 4000 } else { 1200 });
        while frames < 120 || start.elapsed() < settle {
            self.app.update();
            frames += 1;
            std::thread::sleep(Duration::from_millis(2));
        }
        self.app.world_mut().resource_mut::<ExposureCut>().0 = true;
        for _ in 0..20 {
            self.app.update();
            std::thread::sleep(Duration::from_millis(5));
        }
        let readout = *self.app.world().get::<ExposureReadout>(camera).expect("readout");
        let metered = readout.metered_ev100.expect("metered");
        self.camera_ev100 = readout.camera_ev100;
        self.app.world_mut().despawn(camera);
        (metered - 3.0).exp2()
    }

    /// What the meter reads in the street, EV100, and that over the camera's once the eye settled: the mean of four level
    /// views.
    fn street(&mut self) -> (f32, f32) {
        let mut sum = (0.0, 0.0);
        for yaw in [0.0, 90.0, 180.0, 270.0] {
            let ev100 = self.nits(0.0, yaw).log2() + 3.0;
            sum = (sum.0 + ev100, sum.1 + ev100 - self.camera_ev100);
        }
        (sum.0 / 4.0, sum.1 / 4.0)
    }

    fn street_ev100(&mut self) -> f32 {
        self.street().0
    }
}

/// All the day's light on the fog (`sky.fog_light` 1): the street as drawn, then without what falls, then also with the fog lit by the sky and the sun but not by the deck's flat
/// light, then without fog; and the deck and the ground alone.
#[test]
#[ignore = "measurement: needs a GPU adapter; what each weather's deck, ground, fog and rain meter at noon"]
fn print_weather_light() {
    println!("| weather | street EV100 | nothing falls | and the fog without the deck's light | and no fog | deck nits | ground nits | sun lx | deck light nits |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for ty in [WeatherType::Clear, WeatherType::Overcast, WeatherType::Rain, WeatherType::Thunderstorm, WeatherType::Ashstorm, WeatherType::Blight, WeatherType::Blizzard] {
        let mut lab = lab(ty, 12.0, |db| patch(db, ty, "\"sky.fog_light\": 1.0"));
        let drawn = lab.street_ev100();
        lab.app.world_mut().resource_mut::<sf_weather_bevy::sf_precip_bevy::Precip>().enabled = false;
        let dry = lab.street_ev100();
        let (deck, ground) = (lab.nits(35.0, 0.0), lab.nits(-60.0, 0.0));
        lab.app.world_mut().resource_mut::<sf_atmos_bevy::Fog>().view_ambient = 0.0;
        let unlit = lab.street_ev100();
        lab.app.world_mut().resource_mut::<sf_atmos_bevy::Fog>().enabled = false;
        let bare = lab.street_ev100();
        let sky = lab.app.world().resource::<CurrentSky>().0;
        println!("| {ty:?} | {drawn:.2} | {dry:.2} | {unlit:.2} | {bare:.2} | {deck:.0} | {ground:.0} | {:.0} | {:.0} |", sky.sun.illuminance, sky.cloud_ambient);
    }
}

/// With `sky.fog_light` 1: the fog's own light (the frame with fog so dense that nothing else shows), next to the deck's that lights it, and how
/// much of it is the sun's. Then the town from 35 m up, as the game's start view.
#[test]
#[ignore = "measurement: needs a GPU adapter; the luminance of each weather's fog at noon, by the light that makes it"]
fn print_fog_light() {
    println!("| weather | deck nits, no fog | fog nits | without the deck's light | the sun's alone | from above EV100 | no fog |");
    println!("|---|---|---|---|---|---|---|");
    for ty in [WeatherType::Overcast, WeatherType::Rain, WeatherType::Thunderstorm, WeatherType::Ashstorm, WeatherType::Blizzard] {
        let thick = |lab: &mut Lab, on: bool| lab.app.world_mut().resource_mut::<sf_weather_bevy::WeatherOverrides>().fog_scale = on.then_some(2000.0);
        let mut sun_only = lab(ty, 12.0, |db| patch(db, ty, "\"fog.ambient\": 0.0"));
        thick(&mut sun_only, true);
        let sun = sun_only.nits(0.0, 0.0).midpoint(sun_only.nits(0.0, 180.0));
        drop(sun_only);
        let mut lab = lab(ty, 12.0, |db| patch(db, ty, "\"sky.fog_light\": 1.0"));
        let above = lab.nits_at(35.0, -30.0, 0.0).log2() + 3.0;
        thick(&mut lab, true);
        let fog = lab.nits(0.0, 0.0).midpoint(lab.nits(0.0, 180.0));
        lab.app.world_mut().resource_mut::<sf_atmos_bevy::Fog>().view_ambient = 0.0;
        let unlit = lab.nits(0.0, 0.0).midpoint(lab.nits(0.0, 180.0));
        lab.app.world_mut().resource_mut::<sf_atmos_bevy::Fog>().enabled = false;
        thick(&mut lab, false);
        let (deck, bare) = (lab.nits(35.0, 0.0), lab.nits_at(35.0, -30.0, 0.0).log2() + 3.0);
        println!("| {ty:?} | {deck:.0} | {fog:.0} | {unlit:.0} | {sun:.0} | {above:.2} | {bare:.2} |");
    }
}

/// Storms against Overcast and their own night: what the meter reads, and the picture's brightness once the eye settled
/// (metered minus the camera's EV100), in the street and from above. By day as shipped and with all the light on the fog.
#[test]
#[ignore = "measurement: needs a GPU adapter; storms against Overcast and the night, by the light their fog scatters"]
fn print_storm_fog() {
    use WeatherType as W;
    println!("> weather, hour, fog light: sun deg; street EV100, on screen; from above EV100, on screen");
    for ty in [W::Overcast, W::Thunderstorm, W::Ashstorm, W::Blight, W::Blizzard] {
        for hour in [12.0, 8.0, 18.0, 0.0] {
            let arms: &[&str] = if ty == W::Overcast || hour < 1.0 { &["shipped"] } else { &["shipped", "all"] };
            for arm in arms {
                let mut lab = lab(ty, hour, |db| {
                    if *arm == "all" {
                        patch(db, ty, "\"sky.fog_light\": 1.0");
                    }
                });
                let (street, shown) = lab.street();
                let above = lab.nits_at(35.0, -30.0, 0.0).log2() + 3.0;
                let sun = lab.app.world().resource::<CurrentSky>().0.celestial.sun.elevation_deg();
                println!("> {ty:?} {hour} {arm}: {sun:.0}; {street:.2} {shown:+.2}; {above:.2} {:+.2}", above - lab.camera_ev100);
            }
        }
    }
}
