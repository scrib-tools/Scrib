//! The waterline drive (`water-underwater.md` U4d) in the app: the near plane's gaps against the
//! body's band, the band from the sea's wave height, and that height from the uploaded `h0` layers.
#![allow(clippy::float_cmp)]

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Vec3};
use bevy_transform::components::GlobalTransform;
use sf_water::waterline::Drive;
use sf_water::{Cascades, MediumState, SpectrumParams, WaterKind, WaterSample, H0};

use crate::{WaterCamera, WaterMedium, WaterMediumCue, WaterMediumSettings, WaterMediumUniform, WaterMediums, WaterRegionsInput, WaterWaveHeight};

#[derive(Resource)]
struct Body(WaterKind);

/// A flat body of the resource's kind at y = 0 everywhere.
fn medium(body: Res<Body>, mut media: WaterMediums) {
    let kind = body.0;
    media.update(IVec3::ZERO, |_| Some(WaterSample { body: "sea".into(), kind, height: 0.0, normal: Vec3::Y, velocity: Vec3::ZERO, depth: f32::INFINITY }));
}

/// A camera without a projection (its near plane is the eye) at height `y` over a body of `kind`
/// whose sea has wave height `hs`: its CPU state and its drive.
fn run(y: f32, kind: WaterKind, hs: f32) -> (MediumState, Drive) {
    let mut app = App::new();
    app.init_resource::<WaterMediumSettings>()
        .init_resource::<WaterRegionsInput>()
        .insert_resource(WaterWaveHeight { hs, shore_amp: 0.25 })
        .insert_resource(Body(kind))
        .add_message::<WaterMediumCue>()
        .add_systems(Update, medium);
    let cam = app.world_mut().spawn((WaterCamera, GlobalTransform::from_translation(Vec3::new(0.0, y, 0.0)))).id();
    app.update();
    let m = app.world().get::<WaterMedium>(cam).expect("required by WaterCamera");
    assert_eq!(WaterMediumUniform::from(m).state, m.drive.as_u32(), "the uniform carries the drive");
    (m.state(), m.drive)
}

/// Calm sea: the band is the margin (0.1 m) plus the shore amplitude (0.25 m) on the ocean, the
/// margin alone on a lake. Waves (Hs 1 m, `crest_hs` 1): the ocean's band is 1.35 m, so a camera the
/// CPU puts above or under the line still runs the waterline post.
#[test]
fn drive_follows_the_band_not_the_cpu_state() {
    assert_eq!(run(0.5, WaterKind::Ocean, 0.0), (MediumState::Above, Drive::Off));
    assert_eq!(run(0.3, WaterKind::Ocean, 0.0), (MediumState::Above, Drive::Waterline), "shore waves reach 0.35 m");
    assert_eq!(run(-0.5, WaterKind::Ocean, 0.0), (MediumState::Under, Drive::Deep));
    assert_eq!(run(1.0, WaterKind::Ocean, 1.0), (MediumState::Above, Drive::Waterline), "a crest may reach the lens");
    assert_eq!(run(-1.0, WaterKind::Ocean, 1.0), (MediumState::Under, Drive::Waterline), "a trough may open the lens");
    assert_eq!(run(1.5, WaterKind::Ocean, 1.0), (MediumState::Above, Drive::Off));
    assert_eq!(run(-1.5, WaterKind::Ocean, 1.0), (MediumState::Under, Drive::Deep));
    assert_eq!(run(0.3, WaterKind::Lake, 1.0), (MediumState::Above, Drive::Off), "a flat body: the margin alone");
    assert_eq!(run(-0.3, WaterKind::Lake, 1.0), (MediumState::Under, Drive::Deep));
    assert_eq!(run(0.05, WaterKind::Lake, 1.0), (MediumState::Above, Drive::Waterline));
}

/// The wave height the upload computes is the cascades' realized variance read back from the very
/// bytes the GPU gets (`H0::gpu_texels` layout), so CPU and GPU drive from one sea.
#[test]
fn wave_height_is_the_uploaded_cascades_variance() {
    let spectrum = crate::OceanSpectrum { params: SpectrumParams { wind: sf_water::WindInput { speed: 12.0, toward: bevy_math::Vec2::X }, ..SpectrumParams::default() }, cascades: Cascades::default(), seed: 7, transition: None };
    let n = 64;
    let bytes = crate::H0Key::of(&spectrum, spectrum.params, n).generate();
    let expect: f64 = (0..spectrum.cascades.len().min(crate::MAX_CASCADES)).map(|c| H0::generate(&spectrum.params, &spectrum.cascades, c, n, spectrum.seed).realized_variance()).sum();
    let got = crate::texel_variance(&bytes);
    // (`realized_variance` squares in f32, the upload's read in f64: equal to f32 precision.)
    assert!(expect > 0.0 && ((got - expect) / expect).abs() < 1e-6, "{got} vs {expect}");
    let hs = sf_water::waterline::significant_height(got);
    assert!(hs > 0.0 && hs.is_finite(), "a 12 m/s sea has waves: {hs}");
}

/// U2: the water draw's `below` slot carries the switch and, while on, the light the underwater
/// post in-scatters (`UnderwaterUniform`'s `sun + ambient`, the camera's own ambient first); off,
/// the slot is zero (the back face keeps the front shading).
#[test]
fn below_slot_carries_the_post_light_and_the_switch() {
    use bevy::color::Color;
    use bevy_light::{AmbientLight, DirectionalLight, GlobalAmbientLight};
    use bevy_math::{Quat, Vec4};
    let run = |below: bool| {
        let mut app = App::new();
        app.insert_resource(WaterMediumSettings { below, ..WaterMediumSettings::default() })
            .init_resource::<crate::WaterBelow>()
            .insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 99.0, ..GlobalAmbientLight::default() })
            .add_systems(Update, crate::medium::below_light);
        // The sun 30 deg up: its +Z (toward the light) at elevation 30 deg.
        let sun = GlobalTransform::from_rotation(Quat::from_rotation_x(-30f32.to_radians()));
        app.world_mut().spawn((DirectionalLight { illuminance: 1000.0, color: Color::WHITE, ..DirectionalLight::default() }, sun));
        app.world_mut().spawn((WaterCamera, AmbientLight { color: Color::WHITE, brightness: 2.0, ..AmbientLight::default() }, GlobalTransform::IDENTITY));
        app.update();
        *app.world().resource::<crate::WaterBelow>()
    };
    let on = run(true);
    let settings = WaterMediumSettings::default();
    let sun = sf_water::sun_term(Vec3::splat(1000.0), Quat::from_rotation_x(-30f32.to_radians()) * Vec3::Z);
    assert!(sun.x > 0.0, "the sun is up");
    let ambient = Vec3::splat(2.0);
    let post = crate::UnderwaterUniform::new(&WaterMedium::default(), &crate::WaterLook::default(), sun, ambient, &settings, 0.0);
    let expect = (post.sun + post.ambient).truncate();
    assert!(on.on && (on.light - expect).abs().max_element() < 1e-3, "{:?} vs {expect:?}", on.light);
    assert_eq!(crate::surface_light(sun, ambient, &settings), on.light);
    assert_eq!(on.slot(), on.light.extend(1.0));
    let off = run(false);
    assert_eq!(off.slot(), Vec4::ZERO, "off: no light, no flag");
}

/// U3-T: a light carrying the atmosphere's share ([`crate::WaterLightTransmittance`]) lights the
/// surface seen from below by that share: `ambient + sun × T × (1 + sky_fill)`.
#[test]
fn below_light_takes_the_atmosphere_share() {
    use bevy::color::Color;
    use bevy_light::{AmbientLight, DirectionalLight};
    use bevy_math::Quat;
    let through = Vec3::new(0.3, 0.2, 0.1);
    let mut app = App::new();
    let settings = WaterMediumSettings { below: true, ..WaterMediumSettings::default() };
    app.insert_resource(settings).init_resource::<crate::WaterBelow>().add_systems(Update, crate::medium::below_light);
    let to_sun = Quat::from_rotation_x(-30f32.to_radians());
    app.world_mut().spawn((DirectionalLight { illuminance: 1000.0, color: Color::WHITE, ..DirectionalLight::default() }, GlobalTransform::from_rotation(to_sun), crate::WaterLightTransmittance(through)));
    app.world_mut().spawn((WaterCamera, AmbientLight { color: Color::WHITE, brightness: 2.0, ..AmbientLight::default() }, GlobalTransform::IDENTITY));
    app.update();
    let got = app.world().resource::<crate::WaterBelow>().light;
    let sun = sf_water::sun_term(Vec3::splat(1000.0) * through, to_sun * Vec3::Z);
    let expect = crate::surface_light(sun, Vec3::splat(2.0), &settings);
    assert!((got - expect).abs().max_element() < 1e-3, "{got:?} vs {expect:?}");
}
