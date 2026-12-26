//! The soft edge of cloth (`StandardMaterial::sheen_color`, vendored `render/pbr_sheen.wesl`) as numbers: its CPU twin, and drawn by the
//! real renderer against it (ignored without an adapter: `test -p sf_cloth_bevy --lib -- --ignored sheen`).
#![expect(clippy::many_single_char_names, reason = "the paper's letters")]

use std::f32::consts::{PI, TAU};

use bevy::camera::Exposure;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;

use crate::render_tests::{settle, shoot, stage};

/// `sheen_albedo`: the share of the light the fuzz takes, seen at `x` = N.V.
fn albedo(x: f32, y: f32) -> f32 {
    let s = y * (0.020_660_7 + 1.584_91 * y) / (0.037_942_4 + y * (1.322_27 + y));
    let m = y * (-0.193_854 + y * (-1.148_85 + y * (1.7932 - 0.959_43 * y * y))) / (0.046_391 + y);
    let o = y * (0.000_654_023 + (-0.020_781_8 + 0.119_681 * y) * y) / (1.262_64 + y * (-1.920_21 + y));
    let t = (x - m) / s;
    ((-0.5 * t * t).exp() * TAU.sqrt().recip() / s + o).clamp(0.0, 1.0)
}

/// `sheen_lobe` with the surface's normal +Z: toward `light`, its cosine in it.
fn lobe(eye: Vec3, light: Vec3, y: f32) -> f32 {
    let x = eye.z;
    let a = (2.581_26 * x + 0.813_703 * y) * y / (1.0 + 0.310_327 * x * x + 2.609_94 * x * y);
    let b = (1.0 - x).sqrt() * (y - 1.0) * y * y * y / (0.000_025_405_3 + 1.712_28 * x - 1.715_06 * x * y + 1.341_74 * y * y);
    let along = (eye - Vec3::Z * x).try_normalize().unwrap_or(Vec3::X);
    let w = Vec3::new(light.dot(along), light.dot(Vec3::Z.cross(along)), light.z);
    let o = Vec3::new(a * w.x + b * w.z, a * w.y, w.z);
    o.z.max(0.0) / PI * (a / o.length_squared()).powi(2)
}

fn tilted(degrees: f32) -> Vec3 {
    let a = degrees.to_radians();
    Vec3::new(a.sin(), 0.0, a.cos())
}

/// The lobe gives away as much light as it takes, and it takes most at the rim: the edge.
#[test]
fn the_lobe_keeps_its_light_and_the_edge_is_brightest() {
    for y in [0.2_f32, 0.3, 0.5, 0.8] {
        for degrees in [5.0, 45.0, 75.0_f32] {
            let mut sum = 0.0;
            let (rings, spokes) = (400_u16, 400_u16);
            for i in 0..rings {
                let z = (f32::from(i) + 0.5) / f32::from(rings);
                for j in 0..spokes {
                    let turn = (f32::from(j) + 0.5) / f32::from(spokes) * TAU;
                    let flat = (1.0 - z * z).sqrt();
                    sum += lobe(tilted(degrees), Vec3::new(flat * turn.cos(), flat * turn.sin(), z), y);
                }
            }
            let whole = sum * TAU / (f32::from(rings) * f32::from(spokes));
            assert!((whole - 1.0).abs() < 0.03, "roughness {y}, {degrees} deg: {whole}");
        }
        assert!(albedo(0.1, y) > 3.0 * albedo(1.0, y), "roughness {y}");
        assert!((0..=100_u8).all(|x| (0.0..=1.0).contains(&albedo(f32::from(x) / 100.0, y))));
    }
}

/// A black sheet with nothing but the fuzz on it, at three slants, lit by a sun from the side: each is as bright as the twin says. One of a
/// matt colour below loses what the fuzz covers. Without a sheen colour it is black.
#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn the_sheen_is_drawn_as_the_twin_has_it() {
    let (mut app, target, camera) = stage();
    app.world_mut().entity_mut(camera).insert((Tonemapping::None, DebandDither::Disabled));
    let sun = Vec3::new(0.4, 0.3, 1.0).normalize();
    let bright = 4.0 / Exposure::default().exposure();
    let world = app.world_mut();
    world.spawn((DirectionalLight { illuminance: bright, ..default() }, Transform::default().looking_to(-sun, Vec3::Y)));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(Rectangle::new(1.0, 1.0));
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::BLACK, reflectance: 0.0, ..default() });
    world.insert_resource(GlobalAmbientLight::NONE);
    let sheet = world.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone()), Transform::default())).id();
    app.finish();
    app.cleanup();
    settle(&mut app);
    for roughness in [0.5, 0.8] {
        for degrees in [60.0, 70.0, 78.0_f32] {
            let turn = Quat::from_rotation_y(degrees.to_radians());
            app.world_mut().get_mut::<Transform>(sheet).expect("the sheet").rotation = turn;
            // Eye and sun as the sheet has them.
            let (eye, light) = (turn.inverse() * Vec3::Z, turn.inverse() * sun);
            let mut middle = |sheen: Color, base: Color| {
                let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
                let mut m = materials.get_mut(&material).expect("the sheet's");
                (m.sheen_color, m.sheen_roughness, m.base_color) = (sheen, roughness, base);
                drop(m);
                settle(&mut app);
                let [r, g, b, _] = shoot(&mut app, &target)[128 * 320 + 160];
                Color::srgb_u8(r, g, b).to_linear().to_vec3()
            };
            let fuzz = middle(Color::linear_rgb(1.0, 0.5, 0.0), Color::BLACK);
            let share = albedo(eye.z, roughness);
            let one = 4.0 * share * lobe(eye, light, roughness);
            assert!(one > 0.05 && one < 0.98, "a brightness the picture can hold: {one}");
            eprintln!("roughness {roughness}, {degrees} deg: drawn {fuzz}, the twin {one}");
            assert!((fuzz - Vec3::new(one, 0.5 * one, 0.0)).abs().max_element() < 0.01, "{fuzz}, not {one}");
            let matt = middle(Color::BLACK, Color::linear_rgb(0.0, 0.0, 0.8)).z;
            let both = middle(Color::linear_rgb(1.0, 0.0, 0.0), Color::linear_rgb(0.0, 0.0, 0.8));
            assert!((both.z - matt * (1.0 - share)).abs() < 0.015, "under the fuzz: {} of {matt}, covered {share}", both.z);
            assert_eq!(middle(Color::BLACK, Color::BLACK), Vec3::ZERO);
        }
    }
}
