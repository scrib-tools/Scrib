//! What one mesh pipeline costs to compile on a cold driver cache, and which shader features make
//! it cost that (pipeline-warmup.md §6, BG-230). A measurement, not a pass/fail check: run with
//! `cargo_turn.sh test -p sf_world_bevy --lib pipeline_cost_tests -- --ignored --nocapture`.
//!
//! **Cold on purpose.** The NVIDIA driver keeps one shader cache per executable name, so the test
//! copies its own binary to a fresh name under the temp folder and runs the measurement there: every
//! pipeline it creates is a driver cache miss, as on a player's first launch. (Variants that differ in
//! their shader defs compose to different SPIR-V, so they miss within one run too.)
//!
//! It specialises `StandardMaterial`'s main-pass pipeline with the view keys the game logged
//! (`precache missed` / `view key changed` lines, owner run 2026-12-06), then queues copies of that
//! descriptor with one fragment shader def removed at a time, one compile at a time, and prints per
//! variant the composed fragment WGSL (lines, functions, loops), the SPIR-V naga writes for it, and
//! the front-end and driver milliseconds the pipeline cache measured (vendored `bevy_render` W0
//! timing; "driver" is wgpu's `create_render_pipeline`: naga's SPIR-V write plus the driver).

#![allow(clippy::cast_precision_loss, clippy::too_many_lines)] // measurement printout: counts and ms, one long table

use core::any::TypeId;
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::pbr::precache::{main_pass_mesh_key, material_pipeline_key, EntityKeyFlags};
use bevy::pbr::{MeshPipelineKey, PreparedMaterial};
use bevy::prelude::*;
use bevy::render::erased_render_asset::ErasedRenderAssets;
use bevy::render::mesh::RenderMesh;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    CachedPipelineState, CachedRenderPipelineId, Extent3d, PipelineCache, RenderPipelineDescriptor,
    TextureDimension, TextureFormat,
};
use bevy::render::settings::{Backends, PowerPreference, WgpuSettings};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::shader::{ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal, ValidateShader};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

/// The test's name under the crate (the child run's filter).
const NAME: &str = "pipeline_cost_tests::pbr_main_pass_cost_per_shader_feature";
/// Marks the child run (the copy under a fresh exe name).
const CHILD: &str = "SF_PIPECOST_CHILD";

/// The camera view key at the start of the owner's run 2026-12-06 (`view key changed: 0x1eb0013000d2c`,
/// Medium preset, inside): prepasses, SSAO, TAA jitter, transmission texture, contact shadows, point
/// shadow atlas with hardware 2x2, temporal shadow filter, perspective, packed fields.
const INTERIOR_VIEW_KEY: u64 = 0x0001_eb00_1300_0d2c;

/// The exterior look without `SURFACE_WEATHER`: its WESL module comes from `sf_surface_bevy`'s plugin,
/// which this app does not build (the game adds it).
fn exterior_view_key() -> MeshPipelineKey {
    MeshPipelineKey::from_bits_retain(INTERIOR_VIEW_KEY) | MeshPipelineKey::ENVIRONMENT_MAP | MeshPipelineKey::ATMOSPHERE
}

/// Defs that shape the interface between stages or the bindings, never a lighting feature: kept.
const STRUCTURAL: &[&str] = &["MESH_PIPELINE", "VERTEX_", "VIEW_PROJECTION_", "MATERIAL_BIND_GROUP", "BINDLESS", "MULTISAMPLED", "WEBGL2"];

#[test]
#[ignore = "measurement: cold driver compile time of the PBR main-pass pipeline per shader feature (needs a GPU)"]
fn pbr_main_pass_cost_per_shader_feature() {
    if std::env::var_os(CHILD).is_none() {
        run_as_fresh_exe(NAME);
        return;
    }
    measure();
}

/// Runs this test again from a copy of the binary under a fresh name (an empty driver cache).
fn run_as_fresh_exe(name: &str) {
    let exe = std::env::current_exe().expect("test exe");
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let copy = std::env::temp_dir().join(format!("sf-pipecost-{stamp}{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&exe, &copy).expect("copy the test exe");
    println!("pipecost: cold run as {} (fresh exe name: the NVIDIA driver cache, kept per exe name, starts empty)", copy.display());
    let status = std::process::Command::new(&copy)
        .args([name, "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .status()
        .expect("run the copy");
    let _ = std::fs::remove_file(&copy);
    assert!(status.success(), "measurement run failed: {status}");
}

/// One headless app on the real GPU (Vulkan, as the game), a lit cube with a textured, normal-mapped
/// `StandardMaterial` (opaque) and one blended, a camera rendering to an image.
fn app() -> (App, AssetId<Mesh>, [AssetId<StandardMaterial>; 2]) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin {
                render_creation: WgpuSettings {
                    backends: Some(Backends::VULKAN),
                    power_preference: PowerPreference::HighPerformance,
                    ..default()
                }
                .into(),
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    );
    let world = app.world_mut();
    let pixel = |format| Image::new_fill(Extent3d { width: 4, height: 4, depth_or_array_layers: 1 }, TextureDimension::D2, &[128, 128, 255, 255], format, RenderAssetUsages::default());
    let (albedo, normal) = {
        let mut images = world.resource_mut::<Assets<Image>>();
        (images.add(pixel(TextureFormat::Rgba8UnormSrgb)), images.add(pixel(TextureFormat::Rgba8Unorm)))
    };
    let target = world.resource_mut::<Assets<Image>>().add(Image::new_target_texture(320, 180, TextureFormat::Rgba8UnormSrgb, None));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(Cuboid::default().mesh().build().with_generated_tangents().expect("tangents"));
    let materials = {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        // As a cooked wall with every companion map (base, normal, ORM, depth with relief mapping:
        // `mw_assets` `cooked.rs`, parallax preset High = 32 layers, relief 5 steps).
        let opaque = StandardMaterial {
            base_color_texture: Some(albedo.clone()),
            normal_map_texture: Some(normal.clone()),
            metallic_roughness_texture: Some(normal.clone()),
            depth_map: Some(normal.clone()),
            parallax_mapping_method: ParallaxMappingMethod::Relief { max_steps: 5 },
            max_parallax_layer_count: 32.0,
            ..default()
        };
        let blend = StandardMaterial { alpha_mode: AlphaMode::Blend, base_color_texture: Some(albedo.clone()), normal_map_texture: Some(normal.clone()), ..default() };
        [materials.add(opaque), materials.add(blend)]
    };
    for (i, m) in materials.iter().enumerate() {
        world.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), Transform::from_xyz(i as f32 * 2.0, 0.0, 0.0)));
    }
    world.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(3.0, 5.0, 2.0).looking_at(Vec3::ZERO, Vec3::Y)));
    world.spawn((Camera3d::default(), RenderTarget::Image(target.into()), Transform::from_xyz(0.0, 2.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app.finish();
    app.cleanup();
    (app, mesh.id(), [materials[0].id(), materials[1].id()])
}

/// Updates until `done` holds, at most `limit`.
fn update_until(app: &mut App, limit: Duration, mut done: impl FnMut(&mut App) -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        app.update();
        if done(app) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    false
}

fn idle(app: &mut App) -> bool {
    app.sub_app(RenderApp).world().resource::<PipelineCache>().waiting_pipelines().count() == 0
}

/// The composed WGSL of a stage, as Bevy's shader cache links it.
#[allow(clippy::trivially_copy_pass_by_ref, clippy::unnecessary_wraps)] // `ShaderCache`'s `load_module` signature
fn capture(_: &(), source: ShaderCacheSource, _: &ValidateShader) -> Result<String, ShaderCacheError> {
    Ok(match source {
        ShaderCacheSource::Wgsl(wgsl) => wgsl,
        ShaderCacheSource::SpirV(_) => String::new(),
    })
}

/// Size of a composed fragment stage: WGSL lines, naga functions, loops, SPIR-V words and the time
/// naga takes to write them (part of the "driver" column).
struct Size {
    lines: usize,
    functions: usize,
    loops: usize,
    spirv_words: usize,
    spirv_ms: f64,
}

fn size_of(wgsl: &str, entry: &str) -> Option<Size> {
    let module = naga::front::wgsl::parse_str(wgsl).ok()?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).ok()?;
    let started = Instant::now();
    let pipeline = naga::back::spv::PipelineOptions { shader_stage: naga::ShaderStage::Fragment, entry_point: entry.to_string() };
    let words = naga::back::spv::write_vec(&module, &info, &naga::back::spv::Options::default(), Some(&pipeline)).ok()?;
    let spirv_ms = started.elapsed().as_secs_f64() * 1e3;
    let loops = wgsl.matches("loop {").count() + wgsl.matches("for (").count() + wgsl.matches("while ").count();
    Some(Size { lines: wgsl.lines().count(), functions: module.functions.len(), loops, spirv_words: words.len(), spirv_ms })
}

fn def_name(def: &ShaderDefVal) -> &str {
    match def {
        ShaderDefVal::Bool(name, _) | ShaderDefVal::Int(name, _) | ShaderDefVal::UInt(name, _) => name,
    }
}

/// Queues `descriptor` and waits for it alone: (front ms, driver ms), or the error.
fn compile_alone(app: &mut App, descriptor: RenderPipelineDescriptor) -> Result<(f64, f64), String> {
    let id: CachedRenderPipelineId = app.sub_app(RenderApp).world().resource::<PipelineCache>().queue_render_pipeline(descriptor);
    let mut outcome = None;
    update_until(app, Duration::from_secs(120), |app| {
        let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
        match cache.get_render_pipeline_state(id) {
            CachedPipelineState::Ok(_) => outcome = Some(Ok(())),
            CachedPipelineState::Err(e) => outcome = Some(Err(format!("{e}"))),
            _ => {}
        }
        outcome.is_some()
    });
    let timings = app.sub_app(RenderApp).world().resource::<PipelineCache>().take_compile_timings();
    match outcome {
        Some(Ok(())) => {
            let t = timings.iter().find(|t| t.id == id.id()).ok_or("no timing")?;
            Ok((t.front.as_secs_f64() * 1e3, t.driver.as_secs_f64() * 1e3))
        }
        Some(Err(e)) => Err(e.lines().next().unwrap_or("error").to_string()),
        None => Err("timed out".into()),
    }
}

fn measure() {
    let (mut app, mesh, materials) = app();
    let ready = update_until(&mut app, Duration::from_secs(120), |app| {
        let render = app.sub_app(RenderApp).world();
        let mesh_ready = render.resource::<RenderAssets<RenderMesh>>().get(mesh).is_some();
        let materials_ready = materials.iter().all(|m| render.resource::<ErasedRenderAssets<PreparedMaterial>>().get(m.untyped()).is_some());
        mesh_ready && materials_ready && idle(app)
    });
    assert!(ready, "scene never prepared");
    let adapter = app.sub_app(RenderApp).world().resource::<bevy::render::renderer::RenderAdapterInfo>().clone();
    println!("pipecost: adapter {} ({:?}, driver {} {})", adapter.name, adapter.backend, adapter.driver, adapter.driver_info);
    app.sub_app(RenderApp).world().resource::<PipelineCache>().record_compile_timings();
    let _ = app.sub_app(RenderApp).world().resource::<PipelineCache>().take_compile_timings();

    // Composition outside the pipeline cache, from the app's own shaders.
    let mut shaders = ShaderCache::<String, ()>::new((), capture);
    for (id, shader) in app.world().resource::<Assets<Shader>>().iter() {
        shaders.set_shader(id, shader.clone());
    }

    let looks = [("interior", MeshPipelineKey::from_bits_retain(INTERIOR_VIEW_KEY)), ("exterior", exterior_view_key())];
    let kinds = [("opaque", materials[0]), ("blend", materials[1])];
    for (kind, material) in kinds {
        for (look, view_key) in looks {
            let descriptor = {
                let render = app.sub_app_mut(RenderApp).world_mut();
                let mesh = render.resource::<RenderAssets<RenderMesh>>().get(mesh).expect("mesh");
                let (key_bits, layout) = (mesh.key_bits.clone(), mesh.layout.clone());
                let properties = render.resource::<ErasedRenderAssets<PreparedMaterial>>().get(material.untyped()).expect("material").properties.clone();
                let key = main_pass_mesh_key(view_key, &key_bits, &properties, EntityKeyFlags::empty());
                let erased = material_pipeline_key(TypeId::of::<StandardMaterial>(), key, &properties);
                let specialize = properties.base_specialize.expect("main pass");
                specialize(render, erased, &layout, &properties).expect("specialize")
            };
            let full_id = descriptor;
            // The specialised pipeline is the cold `full` variant: the first compile of its SPIR-V here.
            update_until(&mut app, Duration::from_secs(120), idle);
            let descriptor = app.sub_app(RenderApp).world().resource::<PipelineCache>().get_render_pipeline_descriptor(full_id).clone();
            let full_timing = app
                .sub_app(RenderApp)
                .world()
                .resource::<PipelineCache>()
                .take_compile_timings()
                .into_iter()
                .find(|t| t.id == full_id.id())
                .map(|t| (t.front.as_secs_f64() * 1e3, t.driver.as_secs_f64() * 1e3))
                .ok_or_else(|| "no timing".to_string());
            let fragment = descriptor.fragment.as_ref().expect("fragment");
            let entry = fragment.entry_point.as_deref().unwrap_or("fragment").to_string();
            let defs: Vec<ShaderDefVal> = fragment.shader_defs.clone();
            println!("\npipecost: {kind} {look}: {} fragment defs: {}", defs.len(), defs.iter().map(def_name).collect::<Vec<_>>().join(" "));
            println!("pipecost: {:<44} {:>6} {:>5} {:>5} {:>8} {:>8} {:>9} {:>9}", "variant", "lines", "fns", "loops", "spv words", "spv ms", "front ms", "driver ms");

            let mut variants: Vec<(String, Vec<ShaderDefVal>)> = vec![("full".into(), defs.clone())];
            for def in &defs {
                let name = def_name(def);
                if matches!(def, ShaderDefVal::Bool(_, true)) && !STRUCTURAL.iter().any(|s| name.starts_with(s)) {
                    variants.push((format!("-{name}"), defs.iter().filter(|d| def_name(d) != name).cloned().collect()));
                }
            }
            let mut full_driver = None;
            let mut full_wgsl = None;
            for (i, (variant, variant_defs)) in variants.into_iter().enumerate() {
                let wgsl = shaders.get(1_000_000 + i, fragment.shader.id(), &variant_defs);
                if i == 0 {
                    full_wgsl = wgsl.as_ref().ok().cloned();
                } else if let (Ok(w), Some(full)) = (&wgsl, &full_wgsl)
                    && **w == **full
                {
                    println!("pipecost: {variant:<44} same WGSL as full (the def changes nothing in this stage)");
                    continue;
                }
                let size = wgsl.as_ref().ok().and_then(|w| size_of(w, &entry));
                let timing = if i == 0 {
                    full_timing.clone()
                } else {
                    let mut d = descriptor.clone();
                    d.label = Some(format!("pipecost {kind} {look} {variant}").into());
                    d.fragment.as_mut().expect("fragment").shader_defs = variant_defs;
                    compile_alone(&mut app, d)
                };
                let (sz, ms) = match (&size, &timing) {
                    (Some(s), Ok((front, driver))) => (
                        format!("{:>6} {:>5} {:>5} {:>8} {:>8.1}", s.lines, s.functions, s.loops, s.spirv_words, s.spirv_ms),
                        format!("{front:>9.0} {driver:>9.0}"),
                    ),
                    (_, Err(e)) => (String::new(), format!("error: {e}")),
                    (None, Ok((front, driver))) => ("  (not composed)".into(), format!("{front:>9.0} {driver:>9.0}")),
                };
                if i == 0 {
                    full_driver = timing.as_ref().ok().map(|t| t.1);
                }
                let delta = match (full_driver, &timing) {
                    (Some(full), Ok((_, driver))) if i > 0 => format!("  {:+.0} ms", driver - full),
                    _ => String::new(),
                };
                println!("pipecost: {variant:<44} {sz} {ms}{delta}");
            }
            // Same shader modules, one fixed-function state changed (depth write, then cull mode):
            // does the driver compile the program again? (clockwork `compileUnit`: "depth writes
            // stay: NVIDIA compiles them apart".)
            for (variant, edit) in [
                ("state: depth write flipped", (|d: &mut RenderPipelineDescriptor| {
                    if let Some(ds) = d.depth_stencil.as_mut() {
                        ds.depth_write_enabled = Some(!ds.depth_write_enabled.unwrap_or(true));
                    }
                }) as fn(&mut RenderPipelineDescriptor)),
                ("state: cull mode flipped", |d: &mut RenderPipelineDescriptor| {
                    d.primitive.cull_mode = if d.primitive.cull_mode.is_some() { None } else { Some(bevy::render::render_resource::Face::Back) };
                }),
            ] {
                let mut d = descriptor.clone();
                d.label = Some(format!("pipecost {kind} {look} {variant}").into());
                edit(&mut d);
                match compile_alone(&mut app, d) {
                    Ok((front, driver)) => println!("pipecost: {variant:<44} {:>38} {front:>9.0} {driver:>9.0}", "(same modules)"),
                    Err(e) => println!("pipecost: {variant:<44} error: {e}"),
                }
            }
        }
    }
}

/// The interior opaque game pipeline's descriptor (cold compile included, waited for).
fn game_descriptor(app: &mut App, mesh: AssetId<Mesh>, material: AssetId<StandardMaterial>, view_key: MeshPipelineKey) -> RenderPipelineDescriptor {
    let id = {
        let render = app.sub_app_mut(RenderApp).world_mut();
        let mesh = render.resource::<RenderAssets<RenderMesh>>().get(mesh).expect("mesh");
        let (key_bits, layout) = (mesh.key_bits.clone(), mesh.layout.clone());
        let properties = render.resource::<ErasedRenderAssets<PreparedMaterial>>().get(material.untyped()).expect("material").properties.clone();
        let key = main_pass_mesh_key(view_key, &key_bits, &properties, EntityKeyFlags::empty());
        let erased = material_pipeline_key(TypeId::of::<StandardMaterial>(), key, &properties);
        (properties.base_specialize.expect("main pass"))(render, erased, &layout, &properties).expect("specialize")
    };
    update_until(app, Duration::from_secs(120), idle);
    app.sub_app(RenderApp).world().resource::<PipelineCache>().get_render_pipeline_descriptor(id).clone()
}

/// Name of the throughput test (the child run's filter).
const THROUGHPUT: &str = "pipeline_cost_tests::pbr_cold_compile_throughput_per_thread_count";

/// Fragment defs whose removal changes the composed WGSL (measured by the test above): every subset
/// of them is a distinct SPIR-V, so every pipeline below is a cold driver compile.
const DISTINCT: [&str; 10] = [
    "CONTACT_SHADOWS", "DEPTH_PREPASS", "PCSS_SAMPLERS_AVAILABLE", "LIGHT_TEXTURES", "DFG_LUT",
    "STANDARD_MATERIAL_NORMAL_MAP", "POINT_SHADOW_ATLAS", "SCREEN_SPACE_AMBIENT_OCCLUSION",
    "SHADOW_FILTER_METHOD_TEMPORAL", "POINT_SPOT_SHADOW_FILTER_HARDWARE_2X2",
];

/// Cold driver compiles per second with N pipelines in flight on the W2b compile pool: does the
/// driver scale with threads, and what does each compile cost when N run at once (the game's
/// "driver" column is per-task wall time, so contention shows up there)?
#[test]
#[ignore = "measurement: cold PBR compile throughput per number of compiles in flight (needs a GPU)"]
fn pbr_cold_compile_throughput_per_thread_count() {
    if std::env::var_os(CHILD).is_none() {
        run_as_fresh_exe(THROUGHPUT);
        return;
    }
    let pool = bevy::tasks::available_parallelism().saturating_sub(2).max(4);
    let installed = bevy::render::render_resource::install_pipeline_compile_pool(
        bevy::tasks::TaskPoolBuilder::new().num_threads(pool).thread_name("Pipeline Compile".into()).build(),
    );
    assert!(installed, "fresh process");
    bevy::render::render_resource::set_pipeline_compile_boost(true);
    let (mut app, mesh, materials) = app();
    update_until(&mut app, Duration::from_secs(120), |app| {
        let render = app.sub_app(RenderApp).world();
        render.resource::<RenderAssets<RenderMesh>>().get(mesh).is_some()
            && render.resource::<ErasedRenderAssets<PreparedMaterial>>().get(materials[0].untyped()).is_some()
            && idle(app)
    });
    let descriptor = game_descriptor(&mut app, mesh, materials[0], MeshPipelineKey::from_bits_retain(INTERIOR_VIEW_KEY));
    app.sub_app(RenderApp).world().resource::<PipelineCache>().record_compile_timings();
    let _ = app.sub_app(RenderApp).world().resource::<PipelineCache>().take_compile_timings();
    let defs = descriptor.fragment.as_ref().expect("fragment").shader_defs.clone();
    let mut next_mask = 1u32;
    println!("pipecost: throughput, interior opaque PBR, pool {pool} threads, logical cores {}", bevy::tasks::available_parallelism());
    println!("pipecost: {:>9} {:>9} {:>9} {:>12} {:>14} {:>14}", "in flight", "compiles", "wall s", "compiles/s", "driver ms mean", "driver ms max");
    for in_flight in [1usize, 2, 4, 8, pool] {
        let total = (in_flight * 3).max(6);
        let mut queued = 0usize;
        let mut live: Vec<CachedRenderPipelineId> = Vec::new();
        let mut done = 0usize;
        let mut driver = Vec::new();
        let started = Instant::now();
        while done < total && started.elapsed() < Duration::from_secs(600) {
            while live.len() < in_flight && queued < total {
                let mask = next_mask;
                next_mask += 1;
                let mut d = descriptor.clone();
                d.label = Some(format!("pipecost throughput {mask}").into());
                d.fragment.as_mut().expect("fragment").shader_defs =
                    defs.iter().filter(|def| !DISTINCT.iter().enumerate().any(|(b, n)| mask & (1 << b) != 0 && def_name(def) == *n)).cloned().collect();
                live.push(app.sub_app(RenderApp).world().resource::<PipelineCache>().queue_render_pipeline(d));
                queued += 1;
            }
            app.update();
            let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
            live.retain(|id| {
                let finished = matches!(cache.get_render_pipeline_state(*id), CachedPipelineState::Ok(_) | CachedPipelineState::Err(_));
                done += usize::from(finished);
                !finished
            });
            driver.extend(cache.take_compile_timings().into_iter().map(|t| t.driver.as_secs_f64() * 1e3));
            std::thread::sleep(Duration::from_millis(1));
        }
        let wall = started.elapsed().as_secs_f64();
        let mean = driver.iter().sum::<f64>() / driver.len().max(1) as f64;
        let max = driver.iter().copied().fold(0.0, f64::max);
        println!("pipecost: {in_flight:>9} {done:>9} {wall:>9.2} {:>12.2} {mean:>14.0} {max:>14.0}", done as f64 / wall);
    }
}
