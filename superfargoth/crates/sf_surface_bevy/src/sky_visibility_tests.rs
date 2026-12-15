//! Sky visibility (gi.md O1): the switch and the tunables headless, the picture's brightness on a GPU.

use std::sync::{Arc, Mutex};

use bevy::camera::{Exposure, RenderTarget};
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use sf_sky_bevy::sun_view::{Capture, SunViewReport};
use sf_render_order_bevy::{REFRACTIVE_DEF, RefractivePlane, RefractivePlanes};
use sf_surface::view::NEAR_LEVEL;
use sf_tunables::{AnyDef, SetBy, Value};
use sf_tunables_bevy::{Tunables, TunablesPlugin};

use crate::exposure::ExposureFrame;
use crate::shelter::{CanopyFrame, ShelterFrame, UndersideFrame};
use crate::sky_visibility::{MAX_PLANES, PARAM_SLOTS, SKY_BLUR_TOLERANCE, SKY_ENABLED, SKY_FLOOR, SKY_LIFT_TEXELS, SKY_NEAR_SHARE, SKY_TERRAIN_FIRST_M, SKY_WALL_SAMPLES, SKY_WALL_STEP_M, params};
use crate::{NoSurfaceShelter, SurfaceDebug, SkyVisibilitySettings, SkyVisibilityWanted, SurfaceStats, SurfaceUniform, SurfaceWeatherCamera, SurfaceWeatherPlugin};

fn set(app: &mut App, def: &dyn AnyDef, value: Value) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(def.name()).expect("registered by the plugin");
    tunables.set_by(id, value, SetBy::Console).expect("in range");
}

/// In clear weather the switch alone turns the shelter maps on and off, the weather flags stay 0, and an
/// override of a tunable reaches the uniform.
#[test]
fn switch_and_override_change_the_uniform_in_clear_weather() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::default(), DepthPrepass, Msaa::Off));
    app.finish();
    set(&mut app, &SKY_ENABLED, Value::Bool(true));
    app.update();
    app.update();
    let u = *app.world().resource::<SurfaceUniform>();
    assert!(app.world().resource::<SkyVisibilityWanted>().0 && u.sky.x > 0.0 && u.flags == 0, "{u:?}");
    assert!(app.world().resource::<SurfaceStats>().shelter_redraws > 0, "the maps run in clear weather");
    set(&mut app, &SKY_FLOOR, Value::Float(0.5));
    app.update();
    app.update();
    assert!((app.world().resource::<SurfaceUniform>().sky.y - 0.5).abs() < 1e-6, "the override reaches the shader");
    set(&mut app, &SKY_ENABLED, Value::Bool(false));
    app.update();
    app.update();
    let u = *app.world().resource::<SurfaceUniform>();
    assert!(u.sky == Vec4::ZERO && u.shelter.x == 0.0, "off: no pass and no maps: {u:?}");
}

/// The march's and the blur's own tunables reach the passes' parameters.
#[test]
fn overrides_reach_the_pass_parameters() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    app.finish();
    for (def, v) in [(&SKY_NEAR_SHARE, 0.5), (&SKY_TERRAIN_FIRST_M, 3.0), (&SKY_LIFT_TEXELS, 2.5), (&SKY_BLUR_TOLERANCE, 0.25), (&SKY_WALL_STEP_M, 0.5)] {
        set(&mut app, def, Value::Float(v));
    }
    set(&mut app, &SKY_WALL_SAMPLES, Value::Int(5));
    app.update();
    app.update();
    // Two water bodies: the sea (no bounds) and a lake; the march gets their levels and rectangles.
    let planes = [RefractivePlane { level: 2.0, bounds: None }, RefractivePlane { level: -1.0, bounds: Some([Vec2::new(1.0, 2.0), Vec2::new(3.0, 4.0)]) }];
    let bytes = params(app.world().resource::<SkyVisibilitySettings>(), app.world().resource::<SurfaceUniform>(), false, &planes);
    assert_eq!(bytes.len(), PARAM_SLOTS * 16);
    let floats: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    assert_eq!(floats[46..52], [0.5, 3.0, 2.5, 0.25, 0.5, 5.0]);
    assert_eq!(floats[52].to_bits(), 2.0_f32.to_bits(), "plane count");
    assert_eq!(floats[56..61], [-1.0e30, -1.0e30, 1.0e30, 1.0e30, 2.0]);
    assert_eq!(floats[64..69], [1.0, 2.0, 3.0, 4.0, -1.0]);
    let many = vec![RefractivePlane { level: 0.0, bounds: None }; MAX_PLANES + 3];
    let bytes = params(app.world().resource::<SkyVisibilitySettings>(), app.world().resource::<SurfaceUniform>(), false, &many);
    assert_eq!(bytes.len(), PARAM_SLOTS * 16, "planes past the capacity are left out");
}

/// The near map from below: only while the sky visibility is on, of the same casters and redraw as the
/// shelter map, and the redraw is taken in only once it too was drawn. A map the weather drew alone is drawn
/// again when the switch turns on.
#[test]
fn the_undersides_are_drawn_and_taken_in_with_the_shelter_map() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    let (top, leaf, below) = (SunViewReport::<ShelterFrame>::new(true), SunViewReport::<CanopyFrame>::new(true), SunViewReport::<UndersideFrame>::new(true));
    app.insert_resource(top.clone()).insert_resource(leaf.clone()).insert_resource(below.clone());
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::default(), DepthPrepass, Msaa::Off));
    app.world_mut().spawn((Mesh3d::default(), GlobalTransform::from_xyz(3.0, 4.0, 0.0), InheritedVisibility::VISIBLE));
    app.finish();
    // The switch starts off (on by default since e1d6921c): the debug view alone, then the switch turning on.
    set(&mut app, &SKY_ENABLED, Value::Bool(false));
    // A debug view alone asks for the maps, without undersides.
    app.world_mut().resource_mut::<SurfaceDebug>().0 = sf_surface::view::DebugView::Exposure;
    app.update();
    let serial = app.world().resource::<ShelterFrame>().0.as_ref().expect("the debug view draws the map").serial;
    assert!(app.world().resource::<UndersideFrame>().0.is_none());
    top.tell(serial, Capture::Drawn);
    leaf.tell(serial, Capture::Drawn);
    app.update();
    let frame = *app.world().resource::<ExposureFrame>();
    assert!(frame.pass.is_some() && !frame.underside, "taken in without undersides: {frame:?}");

    set(&mut app, &SKY_ENABLED, Value::Bool(true));
    let mut asked = None;
    for _ in 0..2 * NEAR_LEVEL.refresh_frames {
        app.update();
        asked = app.world().resource::<UndersideFrame>().0.clone();
        if asked.is_some() {
            break;
        }
    }
    let asked = asked.expect("the switch asks for a map with undersides");
    let shelter = app.world().resource::<ShelterFrame>().0.clone().expect("in the same redraw");
    assert_eq!((asked.serial, &asked.casters), (shelter.serial, &shelter.casters));
    assert!(asked.casters.len() == 1 && asked.image != shelter.image && asked.subview != shelter.subview);
    top.tell(asked.serial, Capture::Drawn);
    leaf.tell(asked.serial, Capture::Drawn);
    app.update();
    assert!(!app.world().resource::<ExposureFrame>().underside, "it waits for the map from below");
    below.tell(asked.serial, Capture::Drawn);
    app.update();
    assert!(app.world().resource::<ExposureFrame>().underside);
    for _ in 0..2 * NEAR_LEVEL.refresh_frames {
        app.update();
        assert!(app.world().resource::<UndersideFrame>().0.is_none(), "drawn once");
    }
}

/// Flat ambient only. From above: open ground is as bright as with the switch off, the bottom of an alley is
/// darker. From 2 m over the ground: under a roof without walls it is darker than in the open and
/// brighter than in a closed room or under a roof that has no underside (one-sided, as a house without a
/// floor), which are solid.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::too_many_lines)]
fn the_alley_is_darker_than_open_ground() {
    const SIZE: u32 = 256;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((TunablesPlugin, SurfaceWeatherPlugin))
    .insert_resource(GlobalAmbientLight { brightness: 1000.0, ..default() });
    let world = app.world_mut();
    let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    let (ground, wall) = (meshes.add(Plane3d::default().mesh().size(240.0, 240.0)), meshes.add(Cuboid::new(6.0, 8.0, 14.0)));
    let (roof, side, sheet) = (meshes.add(Cuboid::new(8.0, 0.3, 8.0)), meshes.add(Cuboid::new(8.0, 3.2, 0.3)), meshes.add(Plane3d::default().mesh().size(8.0, 8.0)));
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.5), ..default() });
    world.spawn((Mesh3d(ground), MeshMaterial3d(material.clone()), NoSurfaceShelter));
    // A 2 m wide alley at x = -8 (two blocks 8 m high).
    for x in [-12.0, -4.0] {
        world.spawn((Mesh3d(wall.clone()), MeshMaterial3d(material.clone()), Transform::from_xyz(x, 4.0, 0.0)));
    }
    // Three roofs of 8 x 8 m, 3 m up, 40 m apart: without walls, with four, and one-sided.
    let spots = [-40.0, 0.0, 40.0, 80.0].map(|x| Vec3::new(x, 0.0, 60.0));
    let mut put = |mesh: &Handle<Mesh>, at: Transform| {
        world.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), at));
    };
    put(&roof, Transform::from_translation(spots[0] + Vec3::Y * 3.15));
    put(&roof, Transform::from_translation(spots[1] + Vec3::Y * 3.15));
    for quarter in 0..4_u8 {
        let turn = Quat::from_rotation_y(f32::from(quarter) * core::f32::consts::FRAC_PI_2);
        put(&side, Transform::from_translation(spots[1] + turn * Vec3::new(0.0, 1.5, 3.85)).with_rotation(turn));
    }
    put(&sheet, Transform::from_translation(spots[2] + Vec3::Y * 3.0));
    let camera = world.spawn((
        Camera3d::default(),
        RenderTarget::Image(target.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: 0.8, ..default() }),
        Transform::from_xyz(-8.0, 50.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
        (Msaa::Off, DepthPrepass, Tonemapping::None, Exposure { ev100: 9.0 }, SurfaceWeatherCamera),
    )).id();
    let pixels = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out = pixels.clone();
    world.spawn(Readback::texture(target)).observe(move |read: On<ReadbackComplete>| out.lock().unwrap().clone_from(&read.data));
    app.finish();
    app.cleanup();
    let run = |app: &mut App, on: bool| {
        set(app, &SKY_ENABLED, Value::Bool(on));
        let mut look = |from: Vec3| {
            app.world_mut().get_mut::<Transform>(camera).unwrap().translation = from;
            for _ in 0..200 {
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let data = pixels.lock().unwrap();
            let at = |x: u32, y: u32| data[((y * SIZE + x) * 4) as usize];
            (at(SIZE / 2, SIZE / 2), at(SIZE - 12, SIZE / 2))
        };
        // 256 px over 2 x 50 m x tan(0.4) = 42 m at the ground: 6 px per m, the alley in the centre.
        let (alley, open) = look(Vec3::new(-8.0, 50.0, 0.0));
        let [under_roof, closed, one_sided, beside] = spots.map(|s| look(s + Vec3::Y * 2.0).0);
        [alley, open, under_roof, closed, one_sided, beside]
    };
    let off = run(&mut app, false);
    let on = run(&mut app, true);
    for (name, i) in ["alley", "open", "under the open roof", "closed room", "one-sided roof", "open, from 2 m"].iter().zip(0..) {
        println!("{name}: {} -> {}", off[i], on[i]);
    }
    let ([alley_off, open_off, ..], [alley, open, under_roof, closed, one_sided, beside]) = (off, on);
    assert!(open_off > 40 && alley_off.abs_diff(open_off) <= 2, "flat ambient alone");
    assert!(open.abs_diff(open_off) <= 12, "open ground sees the sky");
    assert!(f32::from(alley) < 0.8 * f32::from(open), "the alley is darker");
    assert!(beside.abs_diff(off[5]) <= 12, "open ground from close by");
    assert!(f32::from(under_roof) < 0.9 * f32::from(beside), "the roof blocks the sky above");
    for solid in [closed, one_sided] {
        assert!(f32::from(solid) < 0.9 * f32::from(under_roof), "light comes in under the open roof only");
    }
}

/// A water-like draw: blended (so in no depth prepass, as the water), with the refractive def or not.
#[derive(Asset, TypePath, bevy::render::render_resource::AsBindGroup, Clone)]
#[bind_group_data(RefractiveKey)]
struct Refractive {
    on: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct RefractiveKey {
    on: bool,
}

impl From<&Refractive> for RefractiveKey {
    fn from(r: &Refractive) -> Self {
        Self { on: r.on }
    }
}

impl bevy::pbr::MaterialExtension for Refractive {
    fn specialize(
        _: &bevy::pbr::MaterialExtensionPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: bevy::pbr::MaterialExtensionKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        if key.bind_group_data.on
            && let Some(fragment) = descriptor.fragment.as_mut()
        {
            fragment.shader_defs.push(REFRACTIVE_DEF.into());
        }
        Ok(())
    }
}

type Water = bevy::pbr::ExtendedMaterial<StandardMaterial, Refractive>;

/// BG-279. Flat ambient only, water at y = 0 over ground 8 m down. Seen from above, water over a 2 m slot
/// between two blocks whose tops are at the water's level reads its own sky (as bright as open water) only
/// with the refractive layer; without it, it took the slot bottom's (the bed's) and was darker. From 2 m
/// over the water, water under a deck 3 m up is darker than open water.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::too_many_lines)]
fn water_takes_the_sky_of_its_own_surface() {
    const SIZE: u32 = 256;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((TunablesPlugin, SurfaceWeatherPlugin, MaterialPlugin::<Water>::default()))
    .insert_resource(GlobalAmbientLight { brightness: 1000.0, ..default() })
    .insert_resource(RefractivePlanes(vec![RefractivePlane { level: 0.0, bounds: None }]));
    let world = app.world_mut();
    let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    let (ground, block, deck, sheet) = (
        meshes.add(Plane3d::default().mesh().size(240.0, 240.0)),
        meshes.add(Cuboid::new(6.0, 8.0, 14.0)),
        meshes.add(Cuboid::new(8.0, 0.3, 8.0)),
        meshes.add(Plane3d::default().mesh().size(240.0, 240.0)),
    );
    let grey = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.5), ..default() });
    let base = StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.5), alpha_mode: AlphaMode::Blend, ..default() };
    let mut waters = world.resource_mut::<Assets<Water>>();
    let [own, behind] = [true, false].map(|on| waters.add(Water { base: base.clone(), extension: Refractive { on } }));
    world.spawn((Mesh3d(ground), MeshMaterial3d(grey.clone()), NoSurfaceShelter, Transform::from_xyz(0.0, -8.0, 0.0)));
    for x in [-12.0, -4.0] {
        world.spawn((Mesh3d(block.clone()), MeshMaterial3d(grey.clone()), Transform::from_xyz(x, -4.0, 0.0)));
    }
    world.spawn((Mesh3d(deck), MeshMaterial3d(grey), Transform::from_xyz(40.0, 3.15, 0.0)));
    let water = world.spawn((Mesh3d(sheet), MeshMaterial3d(own.clone()), bevy::light::NotShadowCaster)).id();
    let camera = world.spawn((
        Camera3d::default(),
        RenderTarget::Image(target.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: 0.8, ..default() }),
        Transform::from_xyz(-8.0, 50.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
        (Msaa::Off, DepthPrepass, Tonemapping::None, Exposure { ev100: 9.0 }, SurfaceWeatherCamera),
    )).id();
    let pixels = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out = pixels.clone();
    world.spawn(Readback::texture(target)).observe(move |read: On<ReadbackComplete>| out.lock().unwrap().clone_from(&read.data));
    app.finish();
    app.cleanup();
    let run = |app: &mut App, on: bool, material: &Handle<Water>| {
        set(app, &SKY_ENABLED, Value::Bool(on));
        app.world_mut().entity_mut(water).insert(MeshMaterial3d(material.clone()));
        let mut look = |from: Vec3| {
            app.world_mut().get_mut::<Transform>(camera).unwrap().translation = from;
            for _ in 0..200 {
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let data = pixels.lock().unwrap();
            let at = |x: u32, y: u32| data[((y * SIZE + x) * 4) as usize];
            (at(SIZE / 2, SIZE / 2), at(SIZE - 12, SIZE / 2))
        };
        let (over_slot, open) = look(Vec3::new(-8.0, 50.0, 0.0));
        let under_deck = look(Vec3::new(40.0, 2.0, 0.0)).0;
        let beside = look(Vec3::new(80.0, 2.0, 0.0)).0;
        [over_slot, open, under_deck, beside]
    };
    let off = run(&mut app, false, &own);
    let on = run(&mut app, true, &own);
    let bed = run(&mut app, true, &behind);
    for (name, i) in ["water over the slot", "open water", "water under the deck", "open water, from 2 m"].iter().zip(0..) {
        println!("{name}: off {} -> own layer {} (bed's layer {})", off[i], on[i], bed[i]);
    }
    assert!(off[1] > 40 && off[0].abs_diff(off[1]) <= 2, "flat ambient alone");
    assert!(on[0].abs_diff(on[1]) <= 12, "water over the slot sees its own sky");
    assert!(f32::from(bed[0]) < 0.8 * f32::from(bed[1]), "the bed's layer darkens it (the cause)");
    assert!(on[1].abs_diff(off[1]) <= 12 && on[3].abs_diff(off[3]) <= 12, "open water sees the sky");
    assert!(f32::from(on[2]) < 0.9 * f32::from(on[3]), "the deck blocks the water's sky");
}

/// `surface.puddle.level_cap` reaches the uniform slot the shader reads (`misc.z`).
#[test]
fn puddle_level_cap_override_reaches_the_uniform() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    app.finish();
    app.update();
    let cap = |app: &App| f32::from_bits(app.world().resource::<SurfaceUniform>().slots()[crate::uniform::U_MISC][2]);
    assert!((cap(&app) - sf_surface::layer::PUDDLE_LEVEL_CAP).abs() < 1e-6, "default");
    set(&mut app, &crate::puddle::PUDDLE_LEVEL_CAP, Value::Float(1.5));
    app.update();
    assert!((cap(&app) - 1.5).abs() < 1e-6, "the override reaches the shader");
    // BG-296 P2: the `puddle` slot (x flood start, y filter, z ground film).
    for (i, def, v) in [(0, &crate::puddle::PUDDLE_FLOOD_START_M, 0.4_f32), (1, &crate::puddle::PUDDLE_FILTER_M, 0.25), (2, &crate::puddle::WET_GROUND_FILM, 1.0)] {
        set(&mut app, def, Value::Float(f64::from(v) as _));
        app.update();
        let got = f32::from_bits(app.world().resource::<SurfaceUniform>().slots()[crate::uniform::U_PUDDLE][i]);
        assert!((got - v).abs() < 1e-6, "slot {i}: {got}");
    }
}
