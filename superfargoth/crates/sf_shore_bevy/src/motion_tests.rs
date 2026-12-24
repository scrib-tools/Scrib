//! The drawn water moves (audit 2026-12-20 "Root cause of the flat water"): on the 1:20 synthetic beach of
//! `gpu_tests::beach_setup` the solver runs Swash's groundswell (0.42 m, 7.7 s; `shore.swell.*` defaults) and the
//! shore window is composed into the water level map every frame, as the render world does (`shore_level_map.wesl`
//! `compose_shore`, the same input the water material reads). A transect up the beach reads the map's A texels
//! (level, ground, weight) and the solver's own surface readback (`ShoreSurface`). Proven: the map's offshore level
//! swings with the swell, its wet edge runs up and down the beach, and it equals the solver's surface where wet.

#![allow(clippy::too_many_lines)]

use std::borrow::Cow;
use std::fmt::Write as _;

use glam::{DVec2, IVec3};
use sf_shore::ShoreSettings;
use sf_tunables::Tunables;
use sf_water_bevy::{LevelMapFrame, uniform_for};

use crate::gpu_tests::{Sim, beach_setup};
use crate::join_tests::{MAP_LEVELS, MAP_TEXELS, bytes, map_texture, read_map, texel_at, uniform_buf};

/// Depth over which a map texel counts as wet, m (the brief's wet-edge rule).
const WET: f32 = 0.005; // tunables: const (test threshold)

#[test]
fn the_composed_map_moves_with_the_solver_and_runs_up_the_beach() {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    assert!((settings.swell.height - 0.42).abs() < 1e-6 && (settings.swell.period - 7.7).abs() < 1e-6, "Swash's swell is the default");
    // S3: the game's warm-up (`shore.warmup`, Swash's 24 s, `App.ts:71`) grows the swell over Swash's 6 s ramp before
    // the square shows; without it the swell needs ~15 s to cross the shelf to the waterline and the run-up stays flat
    // that long (measured 2026-12-20). Here the warm-up runs first, as the game does, and the first drawn frame is the
    // one after it: the wet edge must move within its first 5 s.
    let warmup = settings.warmup;
    let setup = beach_setup();
    let Some(mut sim) = Sim::new(setup.clone(), settings) else { return };
    let warm_frames = (f64::from(warmup) * 30.0).ceil() as usize; // the harness steps at 1/30 s
    for _ in 0..warm_frames {
        sim.step();
    }

    let layout = sf_water::LevelMapLayout { levels: MAP_LEVELS, texels: MAP_TEXELS, finest: f64::from(setup.frame.size / 128.0) };
    let map_frame = LevelMapFrame { layout, eye: DVec2::ZERO, origin_cell: IVec3::ZERO, sea_level: 0.0 };
    let map_uniform = uniform_for(layout, map_frame.eye, map_frame.origin_cell, map_frame.sea_level);
    let window = crate::level_map::ShoreMapWindow { at: setup.frame.at, ex: setup.frame.ex, ez: setup.frame.ez, domain: setup.frame.size, sea_level: 0.0, fade: 1.0 };
    let window_uniform = crate::level_map::shore_level_uniform(&window, &map_frame);
    let wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_level_map", &[]).expect("shore_level_map links");
    let module = sim.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_level_map"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let pipeline = sim.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("shore_level_map"),
        layout: None,
        module: &module,
        entry_point: Some("compose_shore"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let (map_a, map_a_view) = map_texture(&sim.device, wgpu::TextureFormat::Rgba32Float);
    let (_map_b, map_b_view) = map_texture(&sim.device, wgpu::TextureFormat::Rgba16Float);
    let sampler = sim.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("motion_level_map"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..wgpu::SamplerDescriptor::default()
    });
    let map_buf = uniform_buf(&sim.device, &bytes(&map_uniform));
    let window_buf = uniform_buf(&sim.device, &bytes(&window_uniform));

    // The transect: the map column through world x 0, seaward rim (world z -36) to the landward rim (+36).
    let t = layout.texel_size(0);
    let o = map_uniform.origins[0];
    let column = ((0.0 - f64::from(o.x)) / t).floor() as u32;
    let rows: Vec<(u32, f64)> = (0..MAP_TEXELS)
        .map(|j| (j, f64::from(o.y) + (f64::from(j) + 0.5) * t))
        .filter(|&(_, z)| z.abs() < 32.0)
        .collect();
    let x = f64::from(o.x) + (f64::from(column) + 0.5) * t;
    let offshore = rows.iter().min_by(|a, b| (a.1 + 28.0).abs().total_cmp(&(b.1 + 28.0).abs())).expect("rows").0;

    let frames = 900; // 30 s at the harness's 1/30 s: the swell crosses 48 m of shelf to the waterline in ~15 s
    let (mut offshore_levels, mut edges) = (Vec::new(), Vec::new());
    let (mut compared, mut worst) = (0usize, 0.0f64);
    let mut cover_checked = (0usize, 0usize);
    let mut trace = String::new();
    let (mut es, mut ss, mut over_cm) = (0.0f64, 0.0f64, 0usize);
    for frame in 0..frames {
        sim.step();
        let surface_view = sim.solver.surface.create_view(&wgpu::TextureViewDescriptor::default());
        let foam = &sim.solver.foam_views[sim.solver.foam_read_index()];
        let group = sim.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("motion_level_map"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: window_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&surface_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&sim.solver.flow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(foam) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&map_a_view) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&map_b_view) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(foam) },
                wgpu::BindGroupEntry { binding: 9, resource: uniform_buf(&sim.device, &[0u8; 16]).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&sim.solver.rim_view) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&sim.solver.river_share_view) },
            ],
        });
        let mut encoder = sim.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(MAP_TEXELS.div_ceil(8), MAP_TEXELS.div_ceil(8), MAP_LEVELS);
        }
        sim.queue.submit([encoder.finish()]);
        if frame % 4 != 0 {
            continue;
        }
        let a = map_uniform.local_order(&read_map(&sim.device, &sim.queue, &map_a, 16), 16);
        let solver = sim.read_query_surface(&setup, 128);
        let texel = |j: u32| texel_at(&a, 0, column, j, true);
        offshore_levels.push(f64::from(texel(offshore)[0]));
        // The wet edge: the landward end of the wet run that starts at the seaward side.
        let mut edge = rows[0].1;
        for &(j, z) in &rows {
            let [level, ground, weight, _] = texel(j);
            assert!(level.is_finite() && ground.is_finite(), "map texel at z {z:.2} frame {frame}: {:?}", texel(j));
            assert!((weight - 1.0).abs() < 1e-4, "inside the window the map weight is 1 at z {z:.2}: {weight}");
            if level - ground > WET {
                edge = z;
            } else {
                break;
            }
        }
        edges.push(edge);
        if frame % 60 == 0 {
            let _ = write!(trace, " {}s:{edge:.1}/{:.2}", frame / 30, texel(offshore)[0]);
        }
        for &(j, z) in &rows {
            let [level, ground, ..] = texel(j);
            let depth = level - ground;
            // The water draw's thin-film cover (`water_thin_film.wesl`, Swash `water.wgsl:167`) along the transect: 0 on
            // the dry beach (depth 0), 1 in the water.
            if depth <= 0.0 {
                assert_eq!(sf_water::film_cover(depth), 0.0);
                cover_checked.0 += 1;
            } else if depth > 0.01 {
                assert_eq!(sf_water::film_cover(depth), 1.0);
                cover_checked.1 += 1;
            }
            let Some(s) = solver.at(DVec2::new(x, z)) else { continue };
            let wet_around = [-1.0, 1.0].iter().all(|d| solver.at(DVec2::new(x, z + d * t)).is_some_and(|q| q.depth > 0.05));
            if s.depth > 0.05 && wet_around {
                let slope = (solver.at(DVec2::new(x, z + 0.1)).map_or(s.height, |q| q.height) - solver.at(DVec2::new(x, z - 0.1)).map_or(s.height, |q| q.height)) / 0.2;
                es += (f64::from(level) - s.height) * slope;
                ss += slope * slope;
                let err = (f64::from(level) - s.height).abs();
                worst = worst.max(err);
                compared += 1;
                over_cm += usize::from(err >= 0.01);
                assert!(err < 0.03, "map level {level} vs solver surface {} at z {z:.2} frame {frame}", s.height);
            }
        }
    }
    let n = offshore_levels.len() as f64;
    let mean = offshore_levels.iter().sum::<f64>() / n;
    let std = (offshore_levels.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / n).sqrt();
    let (lo, hi) = edges.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &e| (a.min(e), b.max(e)));
    println!(
        "motion: offshore level std {std:.3} m (mean {mean:.3}, z {:.1}); wet edge z {lo:.2}..{hi:.2} m ({:.2} m); {compared} wet texels map vs solver, worst {worst:.4} m; cover 0 at {} dry, 1 at {} wet",
        rows.iter().find(|r| r.0 == offshore).map_or(0.0, |r| r.1),
        hi - lo,
        cover_checked.0,
        cover_checked.1
    );
    println!("motion: wet edge z / offshore level by second:{trace}");
    // The first 5 s after the first drawn frame (every 4th frame at 1/30 s is sampled: 38 samples).
    let early = &edges[..=(5 * 30 / 4)];
    let (elo, ehi) = early.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &e| (a.min(e), b.max(e)));
    println!("motion: after the {warmup} s warm-up, wet edge in the first 5 s z {elo:.2}..{ehi:.2} m ({:.2} m)", ehi - elo);
    assert!(warmup >= 20.0, "the game's warm-up is Swash's 24 s: {warmup}");
    assert!(ehi - elo >= 0.5, "the wet edge moves within the first 5 s after the warm-up: {elo}..{ehi} m");
    let offset = es / ss.max(1e-12);
    println!("motion: map sample offset along z fitted {offset:.3} m; {over_cm} of {compared} wet texels off by >= 1 cm");
    // The map draws Swash's B-spline smoothed level (`shore_level_map.wesl` `sample_smooth`, Swash `water_level_at`), the
    // query the bilinear texel: on the sharpest bore crests they part by up to ~2 cm, with no shift along the transect.
    // After the warm-up the bores run on the beach the whole 30 s (before S3 the first 15 s were flat): 2.7 % of wet
    // texels part by >= 1 cm (1.6 % without the warm-up), the worst still ~2.2 cm (the 3 cm bound above).
    assert!(offset.abs() < 0.02, "the map samples the solver shifted along the transect: {offset} m");
    assert!(over_cm * 20 < compared, "map = solver within 1 cm on 95 % of wet texels: {over_cm} of {compared} off");
    assert!(std > 0.05, "the map's offshore level does not swing with the swell: std {std} m");
    assert!(hi - lo >= 1.0, "the map's wet edge does not run up the beach: {lo}..{hi} m");
    assert!(compared > 500, "enough wet texels compared: {compared}");
    assert!(cover_checked.0 > 0 && cover_checked.1 > 0, "the transect crosses dry and wet texels: {cover_checked:?}");
}
