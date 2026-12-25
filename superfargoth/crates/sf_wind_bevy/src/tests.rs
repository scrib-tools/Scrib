use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use sf_wind::WindSource;

use super::*;

fn burst_field() -> WindField {
    let mut field = WindField::new(Wind::default(), WindSettings::default());
    for i in 0..MAX_SOURCES {
        #[expect(clippy::cast_precision_loss, reason = "small index")]
        let x = i as f64 * 10.0;
        let source = WindSource::radial(WorldPos::from_f64(bevy::math::DVec3::new(x, 0.0, 5.0)), 8.0, 20.0)
            .with_lifetime(0.05, 1.5, 1.0);
        field.state.add_source(source).expect("capacity");
    }
    field.set_shelters((0..MAX_SHELTERS).map(|i| {
        #[expect(clippy::cast_precision_loss, reason = "small index")]
        let x = i as f64 * 10.0;
        tent(WorldPos::from_f64(bevy::math::DVec3::new(x, 0.0, 5.0)))
    }));
    field
}

fn tent(center: WorldPos) -> WindShelter {
    WindShelter { center, yaw: 0.4, half_extents: Vec3::new(4.0, 3.0, 2.0), factor: 0.1, edge: 1.5 }
}

#[test]
fn pack_layout_matches_wgsl() {
    let mut field = burst_field();
    field.step(0.1, WorldPos::default());
    field.step(0.1, WorldPos::default());
    let mut data = [[0.0; 4]; DATA_VEC4S];
    field.pack(&mut data);
    assert_eq!(DATA_BYTES, 4832);
    assert_eq!(data[..7], field.frame().params.to_array());
    assert_eq!(data[7..14], field.prev_frame().params.to_array());
    assert_eq!(data[14..17], field.frame().sources[0].to_array());
    let prev_sources = 14 + 3 * MAX_SOURCES;
    assert_eq!(data[prev_sources..prev_sources + 3], field.prev_frame().sources[0].to_array());
    let shelters = prev_sources + 3 * MAX_SOURCES;
    assert_eq!(data[shelters - 3..shelters], field.prev_frame().sources[MAX_SOURCES - 1].to_array());
    assert_eq!(data[shelters..shelters + 3], field.frame().shelters[0].to_array());
    let prev_shelters = shelters + 3 * MAX_SHELTERS;
    assert_eq!(data[prev_shelters..prev_shelters + 3], field.prev_frame().shelters[0].to_array());
    assert_eq!(data[DATA_VEC4S - 3..], field.prev_frame().shelters[MAX_SHELTERS - 1].to_array());
}

#[test]
fn prev_frame_is_last_frame_at_the_current_origin() {
    let mut field = burst_field();
    let origin = WorldPos::default();
    field.step(0.25, origin);
    let first = field.frame().clone();
    field.step(0.25, origin);
    assert_eq!(field.prev_frame(), &first);
    assert_ne!(field.frame(), &first);
    // An origin shift re-expresses last frame around the new origin.
    let shifted = WorldPos::from_f64(bevy::math::DVec3::new(256.0, 0.0, -512.0));
    let before = field.state.clone();
    field.step(0.25, shifted);
    assert_eq!(field.prev_frame(), &before.frame(&field.settings, shifted).with_shelters(field.shelters(), shifted));
}

/// Advance + frame both states + pack + buffer write, with all 32 sources
/// and 16 shelters live (the worst case), against the 0.02 ms budget (weather.md "Budget").
#[test]
fn upload_cost() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<ShaderBuffer>()
        .add_plugins(WindPlugin::default());
    let mut field = burst_field();
    field.settings = WindSettings::default();
    app.insert_resource(field);
    let frames = 2_000;
    let mut total = 0.0;
    for _ in 0..frames {
        app.update();
        total += app.world().resource::<WindStats>().last_ms;
    }
    let handle = app.world().resource::<WindBuffer>().0.clone();
    let buffers = app.world().resource::<Assets<ShaderBuffer>>();
    let gpu = buffers.get(&handle).expect("buffer");
    assert_eq!(gpu.buffer_size(), DATA_BYTES as u64);
    let mut expected = [[0.0; 4]; DATA_VEC4S];
    app.world().resource::<WindField>().pack(&mut expected);
    assert_eq!(gpu.cast_slice::<[f32; 4]>().expect("initialized"), &expected[..]);
    let mean = total / f32::from(u16::try_from(frames).expect("small"));
    println!("wind upload (32 sources, 16 shelters): mean {mean:.4} ms per frame");
    // Debug builds run ~10x slower than release; the gate is checked in release.
    assert!(mean < if cfg!(debug_assertions) { 0.2 } else { 0.02 }, "upload {mean} ms");
}

#[test]
fn prev_frame_carries_the_previous_shelters() {
    let mut field = WindField::new(Wind::default(), WindSettings::default());
    let origin = WorldPos::default();
    let away = origin.offset(Vec3::X * 40.0);
    field.set_shelters([tent(origin)]);
    field.step(0.1, origin);
    field.set_shelters([tent(away)]);
    let shifted = origin.offset(Vec3::new(256.0, 0.0, -512.0));
    field.step(0.1, shifted);
    let (old, new) = (shifted.delta_f32(origin), shifted.delta_f32(away));
    let inside = |frame: &WindFrame, at: Vec3| (frame.shelter(at) - 0.1).abs() < 1e-5;
    assert!(inside(field.prev_frame(), old) && !inside(field.prev_frame(), new));
    assert!(inside(field.frame(), new) && !inside(field.frame(), old));
}

/// Boxes for more shelters than fit, a new pick after an origin shift: last
/// frame still carries last frame's pick.
#[test]
fn prev_frame_keeps_last_frames_pick() {
    let mut field = WindField::new(Wind::default(), WindSettings::default());
    let origin = WorldPos::default();
    let row = |i: u16| origin.offset(Vec3::X * 30.0 * f32::from(i));
    field.set_shelters((0..40).map(|i| tent(row(i))));
    field.step(0.1, origin);
    field.step(0.1, row(39));
    let at = row(39).delta_f32(origin);
    assert!((field.prev_frame().shelter(at) - 0.1).abs() < 1e-4);
    assert!((field.frame().shelter(at) - 1.0).abs() < 1e-6);
}

#[test]
fn shelter_volume_follows_its_entity() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin)).add_plugins(WindPlugin::default());
    app.update();
    assert!(app.world().resource::<WindField>().shelters().is_empty());

    let origin = WorldPos::from_f64(bevy::math::DVec3::new(51_200.0, 0.0, -2_560.0));
    app.world_mut().resource_mut::<WindOrigin>().0 = origin;
    let volume = WindShelterVolume { half_extents: Vec3::new(4.0, 3.0, 2.0), factor: 0.2, edge: 1.0 };
    let wagon = app.world_mut().spawn(Transform::from_xyz(10.0, 0.0, 0.0)).id();
    let tent = app
        .world_mut()
        .spawn((
            volume,
            ChildOf(wagon),
            Transform::from_xyz(0.0, 1.0, 5.0).with_rotation(Quat::from_rotation_y(0.7)).with_scale(Vec3::splat(2.0)),
        ))
        .id();
    app.update();
    let shelter = |app: &App| {
        let all = app.world().resource::<WindField>().shelters().to_vec();
        assert_eq!(all.len(), 1);
        all[0]
    };
    let at = shelter(&app);
    assert!((origin.delta_f32(at.center) - Vec3::new(10.0, 1.0, 5.0)).length() < 1e-4);
    assert!((at.yaw - 0.7).abs() < 1e-5 && (at.half_extents - volume.half_extents * 2.0).length() < 1e-4);
    let left = |app: &App, rel: Vec3| app.world().resource::<WindField>().frame().shelter(rel);
    assert!((left(&app, Vec3::new(10.0, 1.0, 5.0)) - 0.2).abs() < 1e-5);

    // The parent drives on: the box goes with it in the same frame.
    app.world_mut().get_mut::<Transform>(wagon).expect("wagon").translation.x = 60.0;
    app.update();
    assert!((left(&app, Vec3::new(60.0, 1.0, 5.0)) - 0.2).abs() < 1e-5);
    assert!((left(&app, Vec3::new(10.0, 1.0, 5.0)) - 1.0).abs() < 1e-6);

    app.world_mut().get_mut::<WindShelterVolume>(tent).expect("volume").factor = 0.0;
    app.update();
    assert!(left(&app, Vec3::new(60.0, 1.0, 5.0)) < 1e-6);

    // Gone with its entity.
    app.world_mut().despawn(tent);
    app.update();
    assert!(app.world().resource::<WindField>().shelters().is_empty());
    assert!((left(&app, Vec3::new(60.0, 1.0, 5.0)) - 1.0).abs() < 1e-6);
}
