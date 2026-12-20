//! The river / shore-square seam at the game's sizes (`docs/reviews/river-seam-diagnosis-2026-12-20.md`, slice
//! "J5-look"): the synthetic coast of `join_tests` (a lake draining down a 12 m river into the sea, solved by the water
//! network) under a following shore square at the game's grid (`shore.cells` 1536 over 72 m), its rim built as
//! `render.rs` `grid_rim` builds it (bed rim + the network's held water), 60 s of solver, then the square composed into
//! a water level map at the game's layout (`water.level_map.*`: 512 texels, 0.05 m finest, 10 levels) around an eye.
//! Outside the square the map holds the river's rest body as `rest_level_map.wesl` writes it (the network's level,
//! mesh share 1); the square's texels are read back from the real compose kernel.
//!
//! The draw is evaluated on the CPU from the map with the shaders' own rules (`water_common.wesl` `map_owner`: one
//! owner per pixel by the bilinear mesh share; the clipmap's thin-film discard, `water_thin_film.wesl`), along lines
//! that cross the square's inland edge over the river every 1 cm. Printed, not asserted (a measurement): pixels the
//! river should cover that no surface draws, the height step between the two owners where they share pixels, the
//! largest step of the drawn height from one 1 cm sample to the next, the sea share `S`, flow and foam on both sides,
//! and the square's river depth against the network's inside the square.
//!
//! `cargo test -p sf_shore_bevy --lib seam_probe_tests -- --ignored --nocapture` (a GPU adapter; ~2 min per placement).

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::many_single_char_names)]

use std::borrow::Cow;

use glam::{DVec2, IVec3, Vec2};
use sf_shore::{RimTargets, ShoreSettings, ShoreSetup};
use sf_tunables::Tunables;
use sf_water::network::Network;
use sf_water::{LevelMapLayout, film_cover, film_shows};
use sf_water_bevy::{LevelMapFrame, uniform_for};

use crate::gpu_tests::Sim;
use crate::join_tests::{WINDOW_AT, bytes, coast_grid_at, river_network, uniform_buf};

/// The map channels read back (A f32, B f16 as f32), one `Vec` per level of `texels`² texels.
struct Map {
    layout: LevelMapLayout,
    eye: DVec2,
    a: Vec<Vec<[f32; 4]>>,
    b: Vec<Vec<[f32; 4]>>,
}

impl Map {
    /// The finest level whose window holds `p` (`map_holds`), and the continuous local texel coordinate there.
    fn level_of(&self, p: DVec2) -> Option<(u32, DVec2)> {
        let n = f64::from(self.layout.texels);
        (0..self.layout.levels).find_map(|l| {
            let q = (p - self.layout.low_corner(l, self.eye)) / self.layout.texel_size(l) - DVec2::splat(0.5);
            (q.x >= 0.0 && q.y >= 0.0 && q.x <= n - 1.0 && q.y <= n - 1.0).then_some((l, q))
        })
    }

    /// Bilinear A and B at `p` on the finest level that holds it (the hardware filter of `map_texel`).
    fn at(&self, p: DVec2) -> Option<([f32; 4], [f32; 4])> {
        let (l, q) = self.level_of(p)?;
        let n = self.layout.texels as usize;
        let (i, j) = (q.x.floor() as usize, q.y.floor() as usize);
        let (fx, fz) = ((q.x - i as f64) as f32, (q.y - j as f64) as f32);
        let (i1, j1) = ((i + 1).min(n - 1), (j + 1).min(n - 1));
        let mix = |c: &Vec<[f32; 4]>| -> [f32; 4] {
            std::array::from_fn(|k| {
                let top = c[j * n + i][k] * (1.0 - fx) + c[j * n + i1][k] * fx;
                let bottom = c[j1 * n + i][k] * (1.0 - fx) + c[j1 * n + i1][k] * fx;
                top * (1.0 - fz) + bottom * fz
            })
        };
        Some((mix(&self.a[l as usize]), mix(&self.b[l as usize])))
    }
}

/// The square composed into a map of `layout` around `eye` by the real kernel (`shore_level_map.wesl`), over the
/// river's rest body (the network's level, ground, flow, weight 1, mesh share 1, sea share 0 where it is wet) and
/// the sea default elsewhere. `river_share`: the square's river share texture (binding 11), when the kernel has it.
fn compose_game_map(sim: &Sim, setup: &ShoreSetup, network: &Network, layout: LevelMapLayout, eye: DVec2, river_share: Option<&wgpu::TextureView>) -> Map {
    let map_frame = LevelMapFrame { layout, eye, origin_cell: IVec3::ZERO, sea_level: 0.0 };
    let map_uniform = uniform_for(layout, eye, IVec3::ZERO, 0.0);
    let window = crate::level_map::ShoreMapWindow { at: setup.frame.at, ex: setup.frame.ex, ez: setup.frame.ez, domain: setup.frame.size, sea_level: 0.0, fade: 1.0 };
    let window_uniform = crate::level_map::shore_level_uniform(&window, &map_frame);
    let wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_level_map", &[]).expect("shore_level_map links");
    let device = &sim.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_level_map"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("shore_level_map"),
        layout: None,
        module: &module,
        entry_point: Some("compose_shore"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let (n, levels) = (layout.texels, layout.levels);
    let make = |format: wgpu::TextureFormat| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("seam_probe_map"),
            size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: levels },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        (texture, view)
    };
    let (map_a, map_a_view) = make(wgpu::TextureFormat::Rgba32Float);
    let (map_b, map_b_view) = make(wgpu::TextureFormat::Rgba16Float);
    // Sentinel A.w = -1: the kernel writes A.w = 0 wherever it writes, so an untouched texel keeps -1.
    let texels = (n * n * levels) as usize;
    let default_a: Vec<u8> = [0.0f32, -2.0, 0.0, -1.0].iter().flat_map(|v| v.to_le_bytes()).cycle().take(texels * 16).collect();
    let default_b: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0].iter().flat_map(|v| sf_shore::solids::f16_bits(*v).to_le_bytes()).cycle().take(texels * 8).collect();
    for (texture, data, bpt) in [(&map_a, &default_a, 16), (&map_b, &default_b, 8)] {
        sim.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * bpt), rows_per_image: Some(n) },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: levels },
        );
    }
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("seam_probe"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..wgpu::SamplerDescriptor::default()
    });
    let surface_view = sim.solver.surface.create_view(&wgpu::TextureViewDescriptor::default());
    let foam = &sim.solver.foam_views[sim.solver.foam_read_index()];
    let map_buf = uniform_buf(device, &bytes(&map_uniform));
    let window_buf = uniform_buf(device, &bytes(&window_uniform));
    let side = uniform_buf(device, &[0u8; 16]);
    let mut entries = vec![
        wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 1, resource: window_buf.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&surface_view) },
        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&sim.solver.flow_view) },
        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(foam) },
        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sampler) },
        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&map_a_view) },
        wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&map_b_view) },
        wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(foam) },
        wgpu::BindGroupEntry { binding: 9, resource: side.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&sim.solver.rim_view) },
    ];
    if let Some(view) = river_share {
        entries.push(wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(view) });
    }
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shore_level_map"), layout: &pipeline.get_bind_group_layout(0), entries: &entries });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(n.div_ceil(8), n.div_ceil(8), levels);
    }
    sim.queue.submit([encoder.finish()]);
    let read = |texture: &wgpu::Texture, bpt: u32| -> Vec<u8> {
        let row = n * bpt;
        let staging = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * n * levels), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut e = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        e.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &staging, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(n) } },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: levels },
        );
        sim.queue.submit([e.finish()]);
        staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = staging.get_mapped_range(..).expect("mapped");
        mapped.to_vec()
    };
    let a_bytes = read(&map_a, 16);
    let b_bytes = read(&map_b, 8);
    let per = (n * n) as usize;
    let mut a = vec![vec![[0.0f32; 4]; per]; levels as usize];
    let mut b = vec![vec![[0.0f32; 4]; per]; levels as usize];
    for l in 0..levels as usize {
        let t = layout.texel_size(l as u32);
        let low = layout.low_corner(l as u32, eye);
        for k in 0..per {
            let o = (l * per + k) * 16;
            let ta: [f32; 4] = std::array::from_fn(|c| f32::from_le_bytes(a_bytes[o + 4 * c..o + 4 * c + 4].try_into().expect("4")));
            let o = (l * per + k) * 8;
            let tb: [f32; 4] = std::array::from_fn(|c| sf_shore::f16_to_f32(u16::from_le_bytes(b_bytes[o + 2 * c..o + 2 * c + 2].try_into().expect("2"))));
            if ta[3] >= -0.5 {
                // The square wrote it.
                a[l][k] = ta;
                b[l][k] = tb;
                continue;
            }
            // The rest input's texel: the network's water at the texel centre, drawn by its own mesh.
            let c = low + (DVec2::new((k % n as usize) as f64, (k / n as usize) as f64) + 0.5) * t;
            match network.sample(c).filter(|s| s.depth > 0.0) {
                Some(s) => {
                    a[l][k] = [s.level as f32, (s.level - s.depth) as f32, 1.0, 1.0];
                    b[l][k] = [s.current.x as f32, s.current.y as f32, 0.0, 0.0];
                }
                None => {
                    a[l][k] = [0.0, -2.0, 0.0, 0.0];
                    b[l][k] = [0.0, 0.0, 0.0, 1.0];
                }
            }
        }
    }
    Map { layout, eye, a, b }
}

/// One line's tallies.
#[derive(Default)]
struct Tally {
    /// Samples where the river should be (network at least 2 cm deep).
    river: usize,
    /// Of those, the summed share of pixels no surface draws, and the samples where over half of them are owner-less.
    lost: f64,
    lost_samples: usize,
    /// Samples where both owners share pixels (0 < mesh share < 1) and stand more than 1 cm apart; the largest gap.
    split: usize,
    split_max: f32,
    /// The largest change of the drawn height (owner mix) from one 1 cm sample to the next, and how many exceed 1 cm.
    step_max: f32,
    steps: usize,
}

/// The draw at world `p` from the map: (mesh share, mesh draws, clipmap draws, clipmap level, mesh level).
fn draw_at(map: &Map, network: &Network, p: DVec2) -> Option<(f32, bool, bool, f32, f32)> {
    let (a, b) = map.at(p)?;
    let share = a[3].clamp(0.0, 1.0);
    let net = network.sample(p);
    let mesh_draws = net.is_some_and(|s| s.depth > 0.0);
    let weight = a[2].clamp(0.0, 1.0);
    let clip_draws = weight > 0.0 && film_shows(film_cover(a[0] - a[1]), (b[2] * weight).max(0.0));
    Some((share, mesh_draws, clip_draws, a[0], net.map_or(f32::NAN, |s| s.level as f32)))
}

/// Walks `from` -> `to` every 1 cm.
fn walk(map: &Map, network: &Network, from: DVec2, to: DVec2) -> Tally {
    let mut t = Tally::default();
    let steps = ((to - from).length() / 0.01).ceil() as usize;
    let mut last: Option<f32> = None;
    for s in 0..=steps {
        let p = from + (to - from) * (s as f64 / steps as f64);
        let deep = network.sample(p).is_some_and(|n| n.depth >= 0.02);
        let Some((share, mesh, clip, clip_level, mesh_level)) = draw_at(map, network, p) else { continue };
        if !deep {
            last = None;
            continue;
        }
        t.river += 1;
        let lost = f64::from(share) * f64::from(u8::from(!mesh)) + f64::from(1.0 - share) * f64::from(u8::from(!clip));
        t.lost += lost;
        t.lost_samples += usize::from(lost > 0.5);
        if share > 0.0 && share < 1.0 && mesh && clip {
            let gap = (clip_level - mesh_level).abs();
            t.split += usize::from(gap > 0.01);
            t.split_max = t.split_max.max(gap);
        }
        let drawn = match (mesh, clip) {
            (true, true) => share * mesh_level + (1.0 - share) * clip_level,
            (true, false) => mesh_level,
            (false, true) => clip_level,
            (false, false) => f32::NAN,
        };
        if let (Some(prev), true) = (last, drawn.is_finite()) {
            let d = (drawn - prev).abs();
            t.step_max = t.step_max.max(d);
            t.steps += usize::from(d > 0.01);
        }
        last = drawn.is_finite().then_some(drawn);
    }
    t
}

/// The world x on the river's centreline (z = 0) where the square's inland edge crosses it.
fn cut_on_centreline(setup: &ShoreSetup) -> f64 {
    let half = 0.5 * setup.frame.size;
    let e = |x: f64| {
        let l = setup.frame.to_local(Vec2::new(x as f32, 0.0));
        half - l.x.abs().max(l.y.abs())
    };
    let (mut lo, mut hi) = (f64::from(setup.frame.at.x), f64::from(setup.frame.at.x) + f64::from(setup.frame.size));
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if e(mid) > 0.0 { lo = mid } else { hi = mid }
    }
    lo
}

/// Builds the square at `at` (seaward axis turned `turn_deg` off -x), its rim as a following window's, runs 60 s and
/// prints the probe for an eye at the square's centre and one 6 m inside the cut.
fn probe(network: &Network, at: Vec2, turn_deg: f32, with_share: bool) {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    let cells = settings.cells;
    let turn = turn_deg.to_radians();
    let setup = coast_grid_at(cells, Vec2::new(-turn.cos(), turn.sin()), at);
    let min_depth = f64::from(settings.join.min_depth);
    let held = |p: Vec2| {
        let s = network.sample(DVec2::new(f64::from(p.x), f64::from(p.y))).filter(|s| s.depth > min_depth)?;
        Some((s.level as f32, Vec2::new(s.current.x as f32, s.current.y as f32)))
    };
    let targets = RimTargets::from_grid_bed(&setup.bed, cells, setup.frame.size, settings.rim, settings.join.river_rim).with_held(&setup.frame, &setup.bed, 1.0, held);
    let targets = probe_share(targets, &setup, &settings, with_share);
    println!("\n== square at ({:.1}, {:.1}) turned {turn_deg} deg, {cells} cells, river {:.2} m wide at the rim, share upload {with_share}", at.x, at.y, targets.river_width);
    let Some(mut sim) = Sim::new(setup.clone(), settings) else { return };
    sim.upload_rim(&targets);
    for _ in 0..1800 {
        sim.step();
    }
    let state = sim.read_state();
    assert!(state.iter().all(|c| c.iter().all(|v| v.is_finite())), "no NaN in the solved window");
    let cut = cut_on_centreline(&setup);
    // The sim's own river depth (state h) against the network's on the centreline inside the square.
    let n = cells as usize;
    let sim_depth = |p: DVec2| {
        let l = setup.frame.to_local(Vec2::new(p.x as f32, p.y as f32));
        let i = ((l.x / setup.dx + 0.5 * cells as f32).floor() as usize).min(n - 1);
        let j = ((l.y / setup.dx + 0.5 * cells as f32).floor() as usize).min(n - 1);
        state[j * n + i][0]
    };
    for d in [1.0, 3.0, 6.0, 12.0, 18.0, 24.0] {
        let p = DVec2::new(cut - d, 0.0);
        let net = network.sample(p).map_or(f64::NAN, |s| s.depth);
        println!("  depth {d:>4} m inside: sim {:.3} m, network {net:.3} m", sim_depth(p));
    }
    let layout = LevelMapLayout { levels: 10, texels: 512, finest: 0.05 };
    let share_view = Some(&sim.solver.river_share_view);
    for (name, eye) in [("eye at the square centre", DVec2::new(f64::from(at.x), f64::from(at.y))), ("eye 6 m inside the cut", DVec2::new(cut - 6.0, 0.0))] {
        let map = compose_game_map(&sim, &setup, network, layout, eye, share_view);
        let (l, _) = map.level_of(DVec2::new(cut, 0.0)).expect("the map holds the cut");
        println!("  -- {name}: the cut lies on map level {l} ({:.3} m texels)", layout.texel_size(l));
        let mut total = Tally::default();
        for z in [-4.0, -2.0, 0.0, 2.0, 4.0] {
            let t = walk(&map, network, DVec2::new(cut - 8.0, z), DVec2::new(cut + 3.0, z));
            total.river += t.river;
            total.lost += t.lost;
            total.lost_samples += t.lost_samples;
            total.split += t.split;
            total.split_max = total.split_max.max(t.split_max);
            total.step_max = total.step_max.max(t.step_max);
            total.steps += t.steps;
        }
        for x in [cut - 0.5, cut - 2.0, cut - 6.0] {
            let t = walk(&map, network, DVec2::new(x, -8.0), DVec2::new(x, 8.0));
            total.river += t.river;
            total.lost += t.lost;
            total.lost_samples += t.lost_samples;
            total.split += t.split;
            total.split_max = total.split_max.max(t.split_max);
            total.steps += t.steps;
            total.step_max = total.step_max.max(t.step_max);
        }
        println!(
            "     {} river samples (1 cm): owner-less pixel share {:.4} ({} samples > 50 %), owners > 1 cm apart at {} shared samples (max {:.3} m), drawn height steps > 1 cm: {} (max {:.3} m)",
            total.river,
            total.lost / total.river.max(1) as f64,
            total.lost_samples,
            total.split,
            total.split_max,
            total.steps,
            total.step_max
        );
        println!("     centreline   d(m)  mesh share  weight  S     flow map (m/s)    flow net (m/s)    foam   map depth  net depth");
        for d in [-1.0, -0.2, 0.2, 0.5, 1.0, 2.0, 3.0, 6.0, 12.0, 18.0, 24.0] {
            let p = DVec2::new(cut - d, 0.0);
            let Some((a, b)) = map.at(p) else { continue };
            let net = network.sample(p);
            let (nf, nd) = net.map_or((DVec2::ZERO, f64::NAN), |s| (s.current, s.depth));
            println!(
                "               {d:>5.1}  {:>9.2}  {:>6.2}  {:>4.2}  ({:>6.3}, {:>6.3})  ({:>6.3}, {:>6.3})  {:>5.3}  {:>8.3}  {:>8.3}",
                a[3], a[2], b[3], b[0], b[1], nf.x, nf.y, b[2], a[0] - a[1], nd
            );
        }
    }
}

/// The rim targets with the river share filled in (`RimTargets::with_river_share`) when `on`.
fn probe_share(targets: RimTargets, setup: &ShoreSetup, settings: &ShoreSettings, on: bool) -> RimTargets {
    if on { targets.with_river_share(&setup.bed, settings.join.reach_widths) } else { targets }
}

#[test]
#[ignore = "measurement: game-size shore grid and water level map on a GPU, ~4 min"]
fn the_river_seam_at_game_sizes() {
    let network = river_network();
    for (at, turn) in [(Vec2::new(WINDOW_AT, 0.0), 25.0), (Vec2::new(WINDOW_AT + 3.0, 2.0), 25.0)] {
        probe(&network, at, turn, true);
    }
}
