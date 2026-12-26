//! Lights seen through a sheet (`StandardMaterial::through_*`, vendored `render/pbr_through.wesl`) as numbers: its CPU twin, and drawn by the
//! real renderer against it (ignored without an adapter: `test -p sf_cloth_bevy --lib -- --ignored through`).

use std::f32::consts::{LN_2, PI, TAU};

use bevy::camera::Exposure;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::light::SunDisk;
use bevy::prelude::*;

use crate::render_tests::{settle, shoot, stage};

/// The glow `off` radians from straight on, half as bright at `half`: over all directions it comes to 1.
fn lobe(off: f32, half: f32) -> f32 {
    let k = LN_2 / (1.0 - half.cos());
    k / (TAU * (1.0 - (-2.0 * k).exp())) * (k * (off.cos() - 1.0)).exp()
}

/// What a slant lets through of `share`.
fn slant(share: f32, cos: f32) -> f32 {
    cos.powf((-0.5 * share.max(0.01).ln()).max(0.35))
}

#[test]
fn the_glow_is_all_the_light_it_took_and_half_at_its_width() {
    for degrees in [5.0, 25.0, 45.0, 90.0_f32] {
        let half = degrees.to_radians();
        let steps = 20_000_u16;
        let whole: f64 = (0..steps)
            .map(|i| {
                let off = (f32::from(i) + 0.5) / f32::from(steps) * PI;
                f64::from(lobe(off, half) * off.sin() * TAU * PI / f32::from(steps))
            })
            .sum();
        assert!((whole - 1.0).abs() < 1e-3, "{degrees} deg: {whole}");
        assert!((lobe(half, half) / lobe(0.0, half) - 0.5).abs() < 1e-3);
    }
    // Seen head on nothing is lost, from the side everything; a closed weave loses it sooner.
    assert!((slant(0.2, 1.0) - 1.0).abs() < 1e-6 && slant(0.2, 0.0) < 1e-6 && slant(0.02, 0.5) < slant(0.3, 0.5));
}

/// A sheet seen head on with a sun behind it at several angles: glow, even light and disc are each as bright as the twin says; the disc is
/// there only where the sun is, and only of a light that has one (a moon has none). A lamp gives a glow and no disc.
#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn what_is_seen_through_is_drawn_as_the_twin_has_it() {
    const LIGHT: f32 = 4.0;
    const SIZE: f32 = 0.1;
    let (mut app, target, camera) = stage();
    app.world_mut().entity_mut(camera).insert((Tonemapping::None, DebandDither::Disabled));
    let bright = LIGHT / Exposure::default().exposure();
    let world = app.world_mut();
    let sun = world.spawn((DirectionalLight { illuminance: bright, ..default() }, SunDisk { angular_size: SIZE, intensity: 1.0 }, Transform::default())).id();
    let mesh = world.resource_mut::<Assets<Mesh>>().add(Rectangle::new(1.0, 1.0));
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { reflectance: 0.0, ..default() });
    world.insert_resource(GlobalAmbientLight::NONE);
    world.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone()), Transform::default()));
    app.finish();
    app.cleanup();
    settle(&mut app);
    // The middle of the sheet for a material of `color` that lets `t` through.
    let middle = |app: &mut App, color: f32, t: f32, gaps: f32, glow: f32, half: f32| {
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let mut m = materials.get_mut(&material).expect("the sheet's");
        m.base_color = Color::linear_rgb(color, 0.5 * color, 0.0);
        (m.diffuse_transmission, m.through_gaps, m.through_glow, m.through_glow_angle) = (t, gaps, glow, half);
        drop(m);
        settle(app);
        let [r, g, b, _] = shoot(app, &target)[128 * 320 + 160];
        Color::srgb_u8(r, g, b).to_linear().to_vec3()
    };
    // The eye looks along -Z, the sun stands `off` from there.
    let place = |app: &mut App, off: f32| {
        let to_sun = Vec3::new(off.sin(), 0.0, -off.cos());
        *app.world_mut().get_mut::<Transform>(sun).expect("the sun") = Transform::default().looking_to(-to_sun, Vec3::Y);
    };
    let near = |got: Vec3, want: Vec3, what: &str| {
        eprintln!("{what}: drawn {got}, the twin {want}");
        assert!((got - want).abs().max_element() < 0.012, "{what}: {got}, not {want}");
    };
    let half = 25.0_f32.to_radians();
    for degrees in [0.0, 15.0, 40.0_f32] {
        let off = degrees.to_radians();
        place(&mut app, off);
        let glow = LIGHT * 0.4 * 0.4 * slant(0.4, off.cos()) * lobe(off, half);
        assert!(glow < 0.98, "a brightness the picture can hold: {glow}");
        near(middle(&mut app, 0.4, 0.4, 0.0, 1.0, half), Vec3::new(glow, 0.5 * glow, 0.0), "all of it in the glow");
        let even = middle(&mut app, 0.4, 0.4, 0.0, 0.0, half);
        assert!(even.x > 0.05, "{even}");
        near(middle(&mut app, 0.4, 0.4, 0.0, 0.5, half), 0.5 * (even + Vec3::new(glow, 0.5 * glow, 0.0)), "half of it");
    }
    // Black cloth: only the gaps are left, and what comes through them has no colour of the cloth.
    let gaps = 0.001;
    for (off, there) in [(0.0, true), (0.04, true), (0.06, false), (0.5, false)] {
        place(&mut app, off);
        let disc = if there { LIGHT * gaps * slant(gaps, off.cos()) / (PI * 0.25 * SIZE * SIZE) } else { 0.0 };
        near(middle(&mut app, 0.0, 0.4, gaps, 0.0, half), Vec3::splat(disc), "the disc");
    }
    place(&mut app, 0.0);
    app.world_mut().get_mut::<SunDisk>(sun).expect("its disc").intensity = 0.0;
    near(middle(&mut app, 0.0, 0.4, gaps, 0.0, half), Vec3::ZERO, "a moon");
    // From the lit side there is nothing of it.
    app.world_mut().get_mut::<SunDisk>(sun).expect("its disc").intensity = 1.0;
    place(&mut app, PI);
    near(middle(&mut app, 0.0, 0.4, gaps, 1.0, half), Vec3::ZERO, "the lit side");
    // A lamp 2 m behind the sheet.
    app.world_mut().despawn(sun);
    app.world_mut().spawn((PointLight { intensity: bright * 4.0 * 4.0 * PI, range: 1000.0, ..default() }, Transform::from_xyz(0.0, 0.0, -2.0)));
    near(middle(&mut app, 0.0, 0.4, 0.4, 0.0, half), Vec3::ZERO, "a lamp has no disc");
    let glow = LIGHT * 0.4 * 0.4 * lobe(0.0, half);
    near(middle(&mut app, 0.4, 0.4, 0.0, 1.0, half), Vec3::new(glow, 0.5 * glow, 0.0), "a lamp's glow");
}
