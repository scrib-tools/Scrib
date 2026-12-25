//! Shaped prints (foot-shapes.md) in the app and on the GPU, with made-up shapes.
#![allow(clippy::float_cmp, clippy::cast_possible_wrap, clippy::items_after_statements, clippy::too_many_lines, clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small grids

use bevy_camera::Camera;
use bevy_math::{IVec2, IVec4, Vec2, Vec3, Vec4};
use bevy_transform::components::GlobalTransform;
use sf_records::RecordId;
use sf_surface::print::{Held, Look, MAX_MARKS, Memory, PICTURE_SIZE, PRINT_PARAM_SLOTS, PRINT_RING_SIZE, Part, Picture, PrintShape, print_window_min};
use sf_surface::trail::FOOT_HALF_M;
use sf_tunables::{AnyDef, SetBy, Value};
use sf_tunables_bevy::{Tunables, TunablesPlugin};

use crate::prints::{PRINTS_ENABLED, PRINTS_MEMORY, PRINTS_RELIEF, PRINTS_SCALE, PrintFrame, PrintMark, PrintSettings, PrintShapes};
use crate::{SurfaceOrigin, SurfaceUniform, SurfaceWeatherCamera};

fn set(app: &mut bevy_app::App, def: &dyn AnyDef, value: Value) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(def.name()).expect("registered");
    tunables.set_by(id, value, SetBy::Console).expect("in range");
}

fn hook() -> PrintShape {
    PrintShape {
        half_m: [0.12, 0.07],
        relief_m: 0.02,
        melt: 0.5,
        parts: vec![
            Part::Ellipse { at: [-0.4, 0.0], half: [0.5, 0.8], turn: 0.0, press: 1.0 },
            Part::Box { at: [0.5, 0.5], half: [0.4, 0.2], turn: 20.0, press: 0.6 },
            Part::Capsule { from: [0.1, -0.4], to: [0.8, -0.6], radius: 0.2, press: 1.0 },
        ],
    }
}

/// Off (the default) nothing is remembered or placed; on, a mark with a known shape places the
/// ring; the sliders reach what is pressed; filled prints and the switch take the ring away.
#[test]
fn switch_and_sliders_drive_the_ring() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::default()));
    app.finish();
    app.world_mut().resource_mut::<SurfaceUniform>().cover[0] = Vec4::new(0.25, 0.15, 1.0, 1.0);
    let id = RecordId::new("test.hook");
    let none = PrintShape { parts: vec![], ..hook() };
    let empty = app.world_mut().resource_mut::<PrintShapes>().set([(id.clone(), &hook()), (RecordId::new("test.none"), &none)]);
    assert_eq!(empty, [RecordId::new("test.none")]);
    let origin = app.world().resource::<SurfaceOrigin>().0;
    let mark = |shape: &str| PrintMark {
        at: origin.offset(Vec3::new(1.0, 0.0, 2.0)),
        forward: Vec2::Y,
        half_m: FOOT_HALF_M,
        scale: 1.0,
        depth: 1.0,
        shape: RecordId::new(shape),
        left: false,
    };
    let placed = |app: &bevy_app::App| {
        let u = app.world().resource::<SurfaceUniform>();
        (u.print, u.print_cells)
    };
    assert!(!app.world().resource::<PrintSettings>().on, "off in the game");
    app.world_mut().write_message(mark("test.hook"));
    app.update();
    assert_eq!(placed(&app), (Vec4::ZERO, IVec4::ZERO));
    assert!(app.world().resource::<PrintFrame>().memory.is_empty());
    set(&mut app, &PRINTS_ENABLED, Value::Bool(true));
    set(&mut app, &PRINTS_MEMORY, Value::Int(64));
    set(&mut app, &PRINTS_RELIEF, Value::Float(0.5));
    set(&mut app, &PRINTS_SCALE, Value::Float(1.5));
    app.update();
    assert_eq!(placed(&app).0, Vec4::ZERO, "on, but no print yet");
    app.world_mut().write_message(mark("test.unknown"));
    app.update();
    assert_eq!(placed(&app).0, Vec4::ZERO, "a shape nobody wrote leaves the oval");
    app.world_mut().write_message(mark("test.hook"));
    app.update();
    let (place, cells) = placed(&app);
    assert_eq!((place.z, cells.z), (64.0, PRINT_RING_SIZE));
    let s = *app.world().resource::<PrintSettings>();
    assert_eq!((s.on, s.memory), (true, 64));
    assert!((s.relief - 0.5).abs() < 1e-6 && (s.scale - 1.5).abs() < 1e-6);
    for _ in 0..100 {
        app.world_mut().write_message(mark("test.hook"));
    }
    app.update();
    assert_eq!(app.world().resource::<PrintFrame>().memory.len(), 64, "the memory's limit is live");
    set(&mut app, &PRINTS_ENABLED, Value::Bool(false));
    app.update();
    app.update();
    assert_eq!(placed(&app), (Vec4::ZERO, IVec4::ZERO));
}

#[test]
fn a_saved_shape_keeps_its_index() {
    let mut shapes = PrintShapes::default();
    let (a, b) = (RecordId::new("test.a"), RecordId::new("test.b"));
    shapes.set([(a.clone(), &hook()), (b.clone(), &hook())]);
    let wide = PrintShape { half_m: [0.2, 0.1], ..hook() };
    shapes.set([(b.clone(), &wide)]);
    assert_eq!((shapes.index(&a), shapes.index(&b), shapes.len()), (Some(0), Some(1), 2));
}

/// The pass validates, and its uniform and constants are the twin's.
#[test]
fn prints_pass_compiles_and_matches_the_cpu_twin() {
    let src = include_str!("prints.wgsl");
    let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let params = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("PrintParams")).expect("PrintParams");
    let naga::TypeInner::Struct { span, .. } = params.1.inner else { panic!("PrintParams is a struct") };
    assert_eq!(span as usize, PRINT_PARAM_SLOTS * 16);
    assert!(src.contains(&format!("marks: array<Mark, {MAX_MARKS}>")));
    assert!(src.contains(&format!("const ZONE_FADE: f32 = {:?};", sf_surface::print::ZONE_FADE)));
    let layer = include_str!("layer.wesl");
    for (name, value) in [
        ("ZONE_GAIN", sf_surface::print::ZONE_GAIN),
        ("OPAQUE_M", sf_surface::print::PRINT_OPAQUE_M),
        ("MAX_SLOPE", sf_surface::print::PRINT_MAX_SLOPE),
    ] {
        assert!(layer.contains(&format!("const PRINT_{name}: f32 = {value:?};")), "{name}");
    }
    assert!(src.contains(&format!("const ZONE_GAIN: f32 = {:?};", sf_surface::print::ZONE_GAIN)));
}

/// The real pass on an adapter gives the CPU twin's ring: fresh marks, a move of the window with
/// one pressed again, and snow falling in between.
#[test]
#[ignore = "needs a GPU adapter (lavapipe will do)"]
fn the_gpu_ring_is_the_cpu_ring() {
    use bevy_math::DVec2;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = futures_lite::future::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("an adapter");
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    let pictures = [Picture::of(&hook()).unwrap(), Picture::of(&PrintShape { half_m: [0.2, 0.15], relief_m: 0.03, ..hook() }).unwrap()];
    let cam = DVec2::new(-300.0, 900.0);
    let look = Look { scale: 1.0, relief: 1.0, origin: DVec2::new(-290.0, 880.0) };
    let mut memory = Memory::default();
    for i in 0..30 {
        let a = f64::from(i);
        let at = cam + DVec2::new((a * 0.7).sin() * 7.9, (a * 0.31).cos() * 7.9);
        memory.add(at, Vec2::from_angle(i as f32), FOOT_HALF_M, 1.0, 1.0, (i % 2) as u32, i % 3 == 0, 64);
    }
    let start = print_window_min(cam);
    let mut held = Held::default();
    let mut passes = Vec::new();
    for shift in [IVec2::ZERO, IVec2::new(256, -128), IVec2::ZERO] {
        let (pass, next) = memory.pass(held, start + shift, 0.15, &look, &pictures).expect("work");
        passes.push(pass);
        held = next;
        memory.fill(0.03, 0.15);
    }
    assert!(passes[2].marks.iter().any(|m| m.again), "the way back presses some again");

    let n = PRINT_RING_SIZE as u32;
    let texture = |edge: u32, layers: u32, format, usage| {
        let size = wgpu::Extent3d { width: edge, height: edge, depth_or_array_layers: layers };
        device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
    };
    use wgpu::TextureUsages as U;
    let array = texture(PICTURE_SIZE as u32, 2, wgpu::TextureFormat::Rg8Unorm, U::TEXTURE_BINDING | U::COPY_DST);
    let bytes: Vec<u8> = pictures.iter().flat_map(|p| p.texels.iter().flatten().copied()).collect();
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2 * PICTURE_SIZE as u32), rows_per_image: Some(PICTURE_SIZE as u32) };
    queue.write_texture(array.as_image_copy(), &bytes, layout, array.size());
    let rings = [(); 2].map(|()| texture(n, 1, wgpu::TextureFormat::Rgba32Float, U::STORAGE_BINDING | U::TEXTURE_BINDING | U::COPY_SRC));
    // Full floats here, so that the comparison is exact to the maths, not to the half float.
    let source = include_str!("prints.wgsl").replace("rgba16float", "rgba32float");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(source.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let mut cpu = vec![[0.0_f32; 4]; (n * n) as usize];
    let (mut worst, mut set) = (0.0_f32, 0);
    for (i, pass) in passes.iter().enumerate() {
        let slots: Vec<u8> = pass.slots().iter().flatten().flat_map(|w| w.to_le_bytes()).collect();
        let params = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: slots.len() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        queue.write_buffer(&params, 0, &slots);
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (from, to, many) = (view(&rings[i % 2]), view(&rings[(i + 1) % 2]), view(&array));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&from) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&to) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&many) },
            ],
        });
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(n * n) * 16, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut p = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            p.set_pipeline(&pipeline);
            p.set_bind_group(0, &group, &[]);
            p.dispatch_workgroups(n / 8, n / 8, 1);
        }
        let out = wgpu::TexelCopyBufferInfo { buffer: &read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 16), rows_per_image: Some(n) } };
        encoder.copy_texture_to_buffer(rings[(i + 1) % 2].as_image_copy(), out, rings[0].size());
        queue.submit([encoder.finish()]);
        read.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("done");
        let bytes = read.get_mapped_range(..).expect("mapped").to_vec();
        for (at, texel) in cpu.iter_mut().enumerate() {
            let addr = IVec2::new((at as u32 % n) as i32, (at as u32 / n) as i32);
            *texel = pass.texel(addr, *texel, &pictures);
            for (k, v) in texel.iter().enumerate() {
                let g = f32::from_le_bytes(bytes[at * 16 + 4 * k..][..4].try_into().unwrap());
                worst = worst.max((g - v).abs());
            }
            set += usize::from(texel[3] > 0.0);
        }
    }
    println!("{set} texels set, worst difference {worst}");
    assert!(set > 5000);
    // One 8-bit step of the outline across its soft wall is ~4e-3 m of depth; the maths must agree far under it.
    assert!(worst < 1e-3, "{worst}");
}
