//! CL-1: the v2 noise binds only while `sky.clouds.noise.v2` is on and its images exist.

use bevy_app::{App, Update};
use bevy_asset::{Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{update_noise2, CloudNoise2, Noise2Images, Noise2State};
use crate::{noise_image, CloudImages, NoiseImages};

fn tiny(images: &mut Assets<Image>) -> Handle<Image> {
    let size = Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
    images.add(noise_image(size, TextureDimension::D3, vec![0; 4], TextureFormat::Rgba8Unorm))
}

/// An app whose v2 images are already built for the default kinds (no generation thread).
fn app() -> (App, [Handle<Image>; 4]) {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>().init_resource::<CloudImages>().init_resource::<CloudNoise2>();
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let h: [Handle<Image>; 6] = std::array::from_fn(|_| tiny(&mut images));
    let want = CloudNoise2::default();
    let built = Noise2Images { shape: h[2].clone(), detail: h[3].clone(), curl: h[4].clone(), field: h[4].clone() };
    app.insert_resource(Noise2State { job: None, built: Some(((want.shape, want.detail), built)), v1: None });
    app.world_mut().resource_mut::<CloudImages>().noise =
        Some(NoiseImages { shape: h[0].clone(), detail: h[1].clone(), weather: h[5].clone(), blue_noise: Handle::default() });
    app.add_systems(Update, update_noise2);
    (app, [h[0].clone(), h[1].clone(), h[2].clone(), h[3].clone()])
}

fn bound(app: &App) -> (Handle<Image>, Handle<Image>) {
    let n = app.world().resource::<CloudImages>().noise.clone().expect("noise");
    (n.shape, n.detail)
}

fn set(app: &mut App, on: bool) {
    app.world_mut().resource_mut::<CloudNoise2>().enabled = on;
    app.update();
}

#[test]
fn v2_binds_while_on_and_v1_comes_back() {
    let (mut app, [s1, d1, s2, d2]) = app();
    app.update();
    assert_eq!(bound(&app), (s1.clone(), d1.clone()), "off by default: v1");
    set(&mut app, true);
    assert_eq!(bound(&app), (s2, d2), "on: the v2 shape and detail");
    assert!(app.world().resource::<Noise2State>().job.is_none(), "built kinds match: no regeneration");
    set(&mut app, false);
    assert_eq!(bound(&app), (s1, d1), "off again: v1");
}

#[test]
fn no_rebind_without_a_change() {
    let (mut app, _) = app();
    set(&mut app, true);
    let tick = app.world().resource_ref::<CloudImages>().last_changed();
    app.update();
    app.update();
    assert_eq!(app.world().resource_ref::<CloudImages>().last_changed(), tick, "CloudImages untouched while nothing changes");
}
