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

/// WT-3b (`water-translucents.md` "Writer"): the extract writes the render world's `ViewMedium` for
/// the camera the post draws for: a camera 2 m under a flat pool → `MEDIUM_WHOLE`, the pool's level
/// (eye + depth) and `L∞` = the `sf_water` in-scatter at that depth; a waterline camera →
/// `MEDIUM_PLANE` at the same level; a camera above, or the switch off → `NO_MEDIUM`, written over
/// whatever the resource held.
#[test]
#[allow(clippy::cast_precision_loss)] // small mode codes
fn the_extract_writes_the_view_medium_of_the_post_camera() {
    use bevy::color::Color;
    use bevy_camera::Camera3d;
    use bevy_light::GlobalAmbientLight;
    use bevy_math::Vec4;
    use bevy_render::sync_world::RenderEntity;
    use bevy_render::MainWorld;
    use sf_render_order_bevy::{ViewMedium, MEDIUM_PLANE, MEDIUM_WHOLE, NO_MEDIUM};
    use sf_water::{CameraMedium, UnderwaterLight};

    const POOL: f32 = 0.0;
    let run = |drive: Drive, depth: f32, translucent_fog: bool| {
        let mut main = World::new();
        main.insert_resource(WaterMediumSettings { translucent_fog, ..WaterMediumSettings::default() });
        main.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 40.0, ..GlobalAmbientLight::default() });
        main.init_resource::<crate::WaterQuality>();
        main.init_resource::<crate::WaterLook>();
        main.init_resource::<WaterRegionsInput>();
        main.init_resource::<crate::WaterFrame>();
        let mut render = World::new();
        render.init_resource::<MainWorld>();
        // A stale value: the extract must overwrite it every frame.
        render.insert_resource(ViewMedium([Vec4::ONE; 3]));
        let extract = render.register_system(crate::medium::extract);
        let render_camera = render.spawn_empty().id();
        let state = if depth > 0.0 { MediumState::Under } else { MediumState::Above };
        let mut medium = WaterMedium { medium: CameraMedium::default(), optics: 0, drive };
        (medium.medium.state, medium.medium.kind, medium.medium.depth) = (state, Some(WaterKind::Lake), depth);
        let eye = Vec3::new(3.0, POOL - depth, -2.0);
        main.spawn((Camera3d::default(), WaterCamera, medium, GlobalTransform::from_translation(eye), RenderEntity::from(render_camera)));
        std::mem::swap(&mut main, &mut *render.resource_mut::<MainWorld>());
        render.run_system(extract).expect("extract runs");
        render.flush();
        (render.resource::<ViewMedium>().0, render.get::<crate::UnderwaterUniform>(render_camera).copied())
    };

    let (whole, uniform) = run(Drive::Deep, 2.0, true);
    let u = uniform.expect("the post draws for a deep camera");
    assert_eq!(whole[0].w, MEDIUM_WHOLE as f32);
    assert_eq!(whole[2].x, POOL, "level = eye + depth");
    assert_eq!(whole[0].truncate(), u.optics().extinction());
    // L∞ = what an infinitely long path through the medium shows (T = 0).
    let light = UnderwaterLight { sun: u.sun.truncate(), ambient: u.ambient.truncate() };
    let l_inf = sf_water::underwater_colour(Vec3::ZERO, f32::INFINITY, 2.0, &u.optics(), light);
    assert!(l_inf.min_element() > 0.0, "the ambient lights the pool: {l_inf}");
    assert!((whole[1].truncate() - l_inf).abs().max_element() <= 1e-6 * l_inf.max_element(), "{:?} vs {l_inf}", whole[1]);
    assert_eq!(whole, crate::view_medium_texels(&u));

    let (plane, _) = run(Drive::Waterline, 0.05, true);
    assert_eq!(plane[0].w, MEDIUM_PLANE as f32, "a waterline camera: the split path");
    assert_eq!(plane[2].x, POOL);

    let (above, uniform) = run(Drive::Off, -1.5, true);
    assert!(uniform.is_none() && above == NO_MEDIUM, "above the water: no medium");
    let (off, uniform) = run(Drive::Deep, 2.0, false);
    assert!(uniform.is_some() && off == NO_MEDIUM, "switch off: the post draws, translucents keep the air's fog");
}

/// What is drawn in the water by the CPU's word looks as the post's reference has it, at any way and depth, and is told only while the
/// eye is under.
#[test]
fn the_eye_is_told_its_water_while_it_is_under() {
    use bevy::color::Color;
    use bevy_camera::Camera3d;
    use bevy_light::GlobalAmbientLight;
    use sf_render_order_bevy::EyeMedium;
    use sf_water::UnderwaterLight;

    let mut app = App::new();
    app.init_resource::<WaterMediumSettings>()
        .init_resource::<WaterRegionsInput>()
        .init_resource::<crate::WaterLook>()
        .init_resource::<crate::WaterFrame>()
        .insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 40.0, ..GlobalAmbientLight::default() })
        .add_systems(Update, crate::medium::tell_eye);
    let medium = |depth: f32, drive: Drive| {
        let mut m = WaterMedium { medium: sf_water::CameraMedium::default(), optics: 0, drive };
        (m.medium.kind, m.medium.depth) = (Some(WaterKind::Lake), depth);
        m
    };
    let eye = app.world_mut().spawn((Camera3d::default(), WaterCamera, medium(2.0, Drive::Deep), GlobalTransform::IDENTITY)).id();
    app.update();
    let told = *app.world().resource::<EyeMedium>();
    assert_eq!(told.depth_m, 2.0);

    let (look, settings) = (*app.world().resource::<crate::WaterLook>(), WaterMediumSettings { kd_scale: 0.7, ..WaterMediumSettings::default() });
    let u = crate::UnderwaterUniform::new(&medium(2.0, Drive::Deep), &look, Vec3::new(3.0, 2.0, 1.0), Vec3::splat(0.5), &settings, 0.0);
    let (here, light) = (crate::eye_medium(&u), UnderwaterLight { sun: u.sun.truncate(), ambient: u.ambient.truncate() });
    for (way, depth) in [(0.0, 0.0), (3.0, 1.0), (25.0, 12.0)] {
        let colour = Vec3::new(1.0, 0.6, 0.3);
        let says = sf_water::underwater_colour(colour * u.optics().light_at_depth(depth), way, 2.0, &u.optics(), light);
        assert!((here.seen(colour, way, depth) - says).abs().max_element() < 1e-5, "{way} m away, {depth} m deep");
    }

    for (depth, drive) in [(-0.05, Drive::Waterline), (-3.0, Drive::Off)] {
        app.world_mut().entity_mut(eye).insert(medium(2.0, Drive::Deep));
        app.update();
        assert!(app.world().contains_resource::<EyeMedium>());
        app.world_mut().entity_mut(eye).insert(medium(depth, drive));
        app.update();
        assert!(!app.world().contains_resource::<EyeMedium>(), "{depth}");
    }
}
