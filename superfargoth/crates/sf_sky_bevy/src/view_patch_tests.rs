//! Two patches of the vendored view as numbers: night vision (`ColorGradingGlobal::night_vision`) and steady highlights
//! (`SpecularAntialiasing`), each drawn by the real renderer against its CPU twin (ignored on the server, as the other drawn tests:
//! `test -p sf_sky_bevy --lib -- --ignored view_patch`). How they look is the owner's.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::{Exposure, Hdr, RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::view::{ColorGrading, SpecularAntialiasing};
use bevy::shader::ShaderCacheError;
use bevy::window::ExitCondition;

const SIZE: UVec2 = UVec2::new(128, 128);

/// `night_vision.wesl` `rod_light`: what the rods add to `light`, both in the model's unit.
fn rod_light(light: Vec3) -> Vec3 {
    let cones = Mat3::from_cols(Vec3::new(0.316_703_3, 0.702_993_45, 0.081_205_92), Vec3::new(0.101_290_85, 0.721_186_6, 0.120_410_39), Vec3::new(0.014_515_38, 0.056_430_31, 0.534_167_8)).transpose() * light;
    let gain = (cones + 1.0).map(|c| c.sqrt().recip());
    let shift = Mat3::from_cols(Vec3::new(4.578_296, -4.487_491, 0.315_548_48), Vec3::new(-0.633_423_6, 2.032_360_3, -0.361_833_03), Vec3::new(-0.057_493_94, -0.092_759_39, 1.901_720_9)).transpose() * gain;
    shift * Vec3::new(0.017_240_63, 0.601_474_64, 0.400_562_06).dot(light)
}

/// `night_vision.wesl` `night_share`.
fn night_share(exposure: f32, how: Vec4) -> f32 {
    let t = ((-exposure.log2() - 0.263_034_4 - how.z) / (how.w - how.z)).clamp(0.0, 1.0);
    how.x * (1.0 - t * t * (3.0 - 2.0 * t))
}

/// Grey turns blue and brighter, red stays red and near as dark as it was, bright light keeps its colour better, and the eye that is
/// set for a lit room sees none of it.
#[test]
fn the_rods_add_blue_to_grey_and_hardly_any_to_red() {
    let grey = rod_light(Vec3::ONE);
    assert!(grey.z > grey.y && grey.y > grey.x && grey.x > 0.0, "{grey}");
    let red = rod_light(Vec3::new(1.0, 0.0, 0.0));
    assert!(red.length() < 0.05 * grey.length(), "red {red}, grey {grey}");
    let bright = rod_light(Vec3::splat(1000.0)) / 1000.0;
    assert!(bright.length() < 0.1 * grey.length(), "{bright}");
    let how = Vec4::new(1.0, 1.0, 5.0, 7.0);
    let share = |ev: f32| night_share((ev.exp2() * 1.2).recip(), how);
    assert!((share(4.5) - 1.0).abs() < 1e-5 && share(7.0) < 1e-5 && (share(6.0) - 0.5).abs() < 1e-3);
}

fn half(bits: u16) -> f32 {
    let (exponent, rest) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    let size = match exponent {
        0 => rest * 2.0_f32.powi(-24),
        31 => f32::NAN,
        e => (1.0 + rest / 1024.0) * 2.0_f32.powi(e - 15),
    };
    if bits >> 15 == 1 { -size } else { size }
}

/// A camera without a window that sees 2 by 2 metres straight ahead, no tone curve, and what it draws into.
fn stage() -> (App, Handle<Image>, Entity) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .insert_resource(ClearColor(Color::BLACK));
    let world = app.world_mut();
    let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let camera = world
        .spawn((
            Camera3d::default(),
            Hdr,
            Projection::from(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: 2.0, height: 2.0 }, ..OrthographicProjection::default_3d() }),
            Tonemapping::Linear,
            DebandDither::Disabled,
            Msaa::Off,
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(0.0, 0.0, 10.0),
        ))
        .id();
    app.finish();
    app.cleanup();
    (app, target, camera)
}

/// The picture, once every pipeline is there.
fn shoot(app: &mut App, target: &Handle<Image>) -> Vec<Vec3> {
    let begin = Instant::now();
    let mut quiet = 0;
    while quiet < 5 {
        app.update();
        let cache = app.sub_app(bevy::render::RenderApp).world().resource::<PipelineCache>();
        let ready = cache.pipelines().all(|p| match &p.state {
            CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => false,
            CachedPipelineState::Err(e) => panic!("{e}"),
            state => matches!(state, CachedPipelineState::Ok(_)),
        });
        quiet = if ready { quiet + 1 } else { 0 };
        assert!(begin.elapsed() < Duration::from_secs(120), "a pipeline that never came");
        std::thread::sleep(Duration::from_millis(2));
    }
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    let sink = got.clone();
    let reader = app.world_mut().spawn(Readback::texture(target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
    // The first answers may still be of an earlier frame.
    for _ in 0..12 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    app.world_mut().despawn(reader);
    let bytes = got.lock().unwrap().clone();
    let texel = |p: &[u8; 8]| Vec3::from_array([0, 2, 4].map(|i| half(u16::from_le_bytes([p[i], p[i + 1]]))));
    let picture: Vec<Vec3> = bytes.chunks_exact(bytes.len() / SIZE.y as usize).flat_map(|row| row.as_chunks::<8>().0[..SIZE.x as usize].iter().map(texel)).collect();
    assert!(picture.len() == (SIZE.x * SIZE.y) as usize && picture.iter().all(|v| v.is_finite()), "a pixel that is no number");
    picture
}

/// Three plain lights in the dark, the eye set for the night, then for a lit room: what is drawn is the twin's, and with the switch off
/// or the room lit it is the picture as it was.
#[test]
#[ignore = "draws on a graphics adapter; lavapipe will do"]
fn the_night_is_drawn_as_the_twin_has_it() {
    let (mut app, target, camera) = stage();
    let how = Vec4::new(1.0, 1.0, 5.0, 7.0);
    let nits = [Vec3::ONE, Vec3::new(2.0, 0.0, 0.0), Vec3::new(4.0, 8.0, 2.0)];
    for (i, ev) in [4.5_f32, 6.0, 9.0].into_iter().enumerate() {
        let exposure = (ev.exp2() * 1.2).recip();
        for light in nits {
            // The scene's light times the exposure is what stands in the picture.
            let before = light * exposure;
            app.world_mut().resource_mut::<ClearColor>().0 = Color::linear_rgb(before.x, before.y, before.z);
            app.world_mut().entity_mut(camera).insert(Exposure { ev100: ev });
            let mut drawn = [Vec3::ZERO; 2];
            for (on, drawn) in drawn.iter_mut().enumerate() {
                let mut grading = ColorGrading::default();
                grading.global.night_vision = if on == 1 { how } else { Vec4::ZERO };
                app.world_mut().entity_mut(camera).insert(grading);
                *drawn = shoot(&mut app, &target)[(SIZE.x * SIZE.y / 2 + SIZE.x / 2) as usize];
            }
            let expected = (before + rod_light(light) * exposure * night_share(exposure, how)).max(Vec3::ZERO);
            eprintln!("EV {ev}, {light} cd/m2: {} without, {} with, the twin {expected}", drawn[0], drawn[1]);
            let near = |a: Vec3, b: Vec3| (a - b).abs().max_element() < 0.01 * b.max_element();
            assert!(near(drawn[0], before), "off is the light itself: {} and {before}", drawn[0]);
            assert!(near(drawn[1], expected), "{} and {expected}", drawn[1]);
            assert!(i < 2 || drawn[0] == drawn[1], "a lit room keeps its colours, bit for bit");
        }
    }
}

/// A small shiny ball under one light, moved by parts of a pixel: its highlight falls between the pixels and flashes up on one by turns;
/// with the filter it is less bright and hardly changes. A large ball of the same roughness stays nearly as it was, and without the
/// component nothing is different.
#[test]
#[ignore = "draws on a graphics adapter; lavapipe will do"]
fn only_what_is_small_and_shiny_gets_a_calmer_highlight() {
    let (mut app, target, camera) = stage();
    let world = app.world_mut();
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::WHITE, metallic: 1.0, perceptual_roughness: 0.2, ..default() });
    let ball = world.resource_mut::<Assets<Mesh>>().add(Sphere::new(1.0).mesh().uv(256, 128));
    let ball = world.spawn((Mesh3d(ball), MeshMaterial3d(material), Transform::default())).id();
    world.spawn((DirectionalLight { illuminance: 1000.0, ..default() }, Transform::from_xyz(0.5, 0.5, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    // The brightest pixel, at its least and its most over the places.
    let mut peak = |radius: f32, aa: Option<SpecularAntialiasing>| {
        let mut camera = app.world_mut().entity_mut(camera);
        match aa {
            Some(aa) => camera.insert(aa),
            None => camera.remove::<SpecularAntialiasing>(),
        };
        let mut range = (f32::INFINITY, 0.0_f32);
        for (x, y) in (0..4_u8).flat_map(|x| (0..4_u8).map(move |y| (x, y))) {
            let part = Vec3::new(f32::from(x), f32::from(y), 0.0) / 4.0 * 2.0 / SIZE.as_vec2().extend(1.0);
            *app.world_mut().get_mut::<Transform>(ball).expect("the ball") = Transform::from_translation(part).with_scale(Vec3::splat(radius));
            let brightest = shoot(&mut app, &target).iter().map(|p| p.max_element()).fold(0.0, f32::max);
            range = (range.0.min(brightest), range.1.max(brightest));
        }
        range
    };
    // Eight pixels across, and nearly the whole picture.
    let (small, large) = (4.0 / 64.0, 0.9);
    let on = Some(SpecularAntialiasing::default());
    let [small_off, small_on, large_off, large_on] = [peak(small, None), peak(small, on), peak(large, None), peak(large, on)];
    eprintln!("brightest pixel, least and most, off and on: small {small_off:?} {small_on:?}, large {large_off:?} {large_on:?}");
    let flash = |(least, most): (f32, f32)| most / least;
    assert!(small_on.0 > 0.0 && small_on.1 < 0.5 * small_off.1, "small, at its brightest: {small_off:?} to {small_on:?}");
    assert!(flash(small_on) < 1.0 + 0.5 * (flash(small_off) - 1.0), "small, how much it changes: {small_off:?} to {small_on:?}");
    assert!((large_on.1 / large_off.1 - 1.0).abs() < 0.15, "large: {large_off:?} to {large_on:?}");
    assert_eq!(peak(small, Some(SpecularAntialiasing { variance: 0.0, threshold: 0.18 })), small_off, "variance 0 is off");
}
