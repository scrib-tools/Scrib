//! J6 (`water-seams.md` "5. Query", "Design 5"): the CPU query across the joins and underwater, in one headless
//! GPU run of a synthetic coast. A lake at the top of a 1:... slope drains down a 12 m river solved by the water
//! network (`sf_water::network`); the river crosses the inland rim of a pinned 72 m shore window whose held rim
//! targets are the network's rest level and current (J2-J3); the window holds the last 26 m of river, the mouth and
//! the sea, and its readback (`ShoreSurface`, B1) is the query's `SimSurface` (S3c); outside the window the network
//! answers upstream and the sea body downstream. A swimmer walks the whole path at 1 m/s (60 Hz): the surface height
//! steps < 1 cm, the current steps < 5 cm/s, the kind changes once (river -> ocean); a floater drifting with the
//! current changes velocity < 0.2 m/s per step; a camera floating on the surface stays split (the waterline drive
//! stays on) and a diver stays under with no cues, across both joins; and the shore window's map input read back from
//! the water level map equals the CPU query within 5 mm on level, ground and flow (the window's flow is turned
//! from the square's local axes to world XZ, as `ShoreSurface` turns it).

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::many_single_char_names)]

use std::borrow::Cow;
use std::sync::Arc;

use glam::{DVec2, IVec3, Quat, Vec2};
use sf_coords::WorldPos;
use sf_shore::{CLEAR, Outside, RimTargets, ShoreFrame, ShorePlacement, ShoreSetup, ShoreSettings, SolidMap};
use sf_tunables::Tunables;
use sf_water::network::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet};
use sf_water::waterline::{Drive, drive};
use sf_water::{
    CameraMedium, MediumState, NearPlane, RecordId, SimSurface, WaterBody, WaterKind, WaterShape, WaveTerms, WorldspaceId, WorldspaceWater,
};
use sf_water_bevy::{LevelMapFrame, MAX_LEVELS, uniform_for};
use sf_world::Worldspace;
use wgpu::util::DeviceExt as _;

use crate::gpu_tests::{CELLS, Sim};

const LAKE_X: f64 = 120.0;
/// Half-width of the river's bottom (its rounded sides rise 1 m per 4 m by `rise`).
const HALF_W: f64 = 6.0;
/// Side of the synthetic shore window, m; its centre sits at world x -10, so its inland rim is x 26, seaward x -46.
pub(crate) const WINDOW_AT: f32 = -10.0;
const WINDOW_SIDE: f32 = 72.0;

/// The shore's `rise` (`sf_level::LandShape::Course`): a parabola into the bank's slope.
fn rise(d: f64, half: f64, bank: f64) -> f64 {
    if d < half {
        bank * d * d / (2.0 * half)
    } else {
        bank * (d - 0.5 * half)
    }
}

/// The synthetic coast, world Y relative to the still sea (0): sea floor to the west rising onto a beach and a plain
/// inland, a river channel along z = 0 whose bed drops to -0.5 m at the coast, and a lake bowl at x 120.
pub(crate) fn terrain(x: f64, z: f64) -> f64 {
    let base = 0.3 + if x >= 0.0 { 0.04 * x } else { 0.05 * x };
    let bed = -0.5 + 0.002 * x + 0.00008 * x * x;
    let channel = bed + rise(z.abs(), HALF_W, 0.25);
    let lake_bed = -0.5 + 0.002 * LAKE_X + 0.00008 * LAKE_X * LAKE_X - 1.2;
    let dl = ((x - LAKE_X).powi(2) + z * z).sqrt();
    let lake = lake_bed + rise(dl, 8.0, 0.2);
    base.min(channel).min(lake)
}

/// The lake and river network: a 1.5 m3/s spring in the lake, the channel flowing west to an outlet at the coast
/// held at the sea's level 0. `ground` ends at the sea (x 0) and behind the lake.
pub(crate) fn river_network() -> Network {
    let ground = |p: DVec2| (p.x > 0.0 && p.x < 134.0 && p.y.abs() < 24.0).then(|| terrain(p.x, p.y));
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::new(LAKE_X, 0.0), radius: 5.0 }, discharge: 1.5 }];
    let outlets = [Outlet { area: Area::Band { from: DVec2::new(1.0, -8.0), to: DVec2::new(1.0, 8.0), half_width: 1.5 }, level: Some(0.0) }];
    Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings::default()).expect("a lake and a river to the sea")
}

/// The pinned shore window (centre world (-10, 0), seaward -x: local +Z is world +x, local +X is world -z) over the
/// same terrain: its bed sampled at the cell centres.
fn coast_setup() -> ShoreSetup {
    coast_grid(CELLS, Vec2::new(-1.0, 0.0))
}

/// [`coast_setup`] at `cells` per side with the window's seaward axis `seaward` (a turned grid lies across the river).
fn coast_grid(cells: u32, seaward: Vec2) -> ShoreSetup {
    coast_grid_at(cells, seaward, Vec2::new(WINDOW_AT, 0.0))
}

/// [`coast_grid`] with the window's centre at world `at`.
pub(crate) fn coast_grid_at(cells: u32, seaward: Vec2, at: Vec2) -> ShoreSetup {
    let frame = ShoreFrame::new(at, WINDOW_SIDE, seaward);
    let placement = ShorePlacement::measure(&frame, |w| terrain(f64::from(w.x), f64::from(w.y)) as f32);
    let n = cells as usize;
    let dx = frame.size / cells as f32;
    let mut bed = vec![0.0f32; n * n];
    for j in 0..cells {
        for i in 0..cells {
            let local = Vec2::new((i as f32 + 0.5 - 0.5 * cells as f32) * dx, (j as f32 + 0.5 - 0.5 * cells as f32) * dx);
            let w = frame.to_world(local);
            bed[j as usize * n + i as usize] = terrain(f64::from(w.x), f64::from(w.y)) as f32;
        }
    }
    let clear: Vec<u16> = CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let mut setup = ShoreSetup {
        frame,
        placement,
        sea_level: 0.0,
        toward: -seaward,
        cells,
        dx,
        bed,
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    setup.fill_sand_from_bed();
    setup
}

pub(crate) const MAP_TEXELS: u32 = 256;
pub(crate) const MAP_LEVELS: u32 = 2;

pub(crate) fn bytes<T: bevy_render::render_resource::ShaderType + bevy_render::render_resource::encase::private::WriteInto>(v: &T) -> Vec<u8> {
    let mut b = bevy_render::render_resource::encase::UniformBuffer::new(Vec::<u8>::new());
    b.write(v).expect("uniform");
    b.into_inner()
}

pub(crate) fn uniform_buf(device: &wgpu::Device, data: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: data, usage: wgpu::BufferUsages::UNIFORM })
}

/// A 1 x 1 rim target texture of zeros (kind 0, no held rim) for map inputs composed without a solver.
pub(crate) fn no_rim(device: &wgpu::Device) -> wgpu::TextureView {
    crate::gpu::make_texture(device, "no_rim", 1, 1, wgpu::TextureFormat::Rgba32Float, wgpu::TextureUsages::TEXTURE_BINDING).1
}

/// A 1 x 1 river share texture of zeros (the sea's share everywhere, J5-look) for map inputs composed without a solver.
pub(crate) fn no_river(device: &wgpu::Device) -> wgpu::TextureView {
    crate::gpu::make_texture(device, "no_river", 1, 1, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING).1
}

pub(crate) fn map_texture(device: &wgpu::Device, format: wgpu::TextureFormat) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("join_level_map"),
        size: wgpu::Extent3d { width: MAP_TEXELS, height: MAP_TEXELS, depth_or_array_layers: MAP_LEVELS },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    (texture, view)
}

pub(crate) fn read_map(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, texel_bytes: u32) -> Vec<u8> {
    let row = MAP_TEXELS * texel_bytes;
    assert_eq!(row % 256, 0, "copy rows are 256-byte aligned");
    let size = u64::from(row * MAP_TEXELS * MAP_LEVELS);
    let staging = device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut e = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    e.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &staging, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(MAP_TEXELS) } },
        wgpu::Extent3d { width: MAP_TEXELS, height: MAP_TEXELS, depth_or_array_layers: MAP_LEVELS },
    );
    queue.submit([e.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = staging.get_mapped_range(..).expect("mapped");
    mapped.to_vec()
}

pub(crate) fn texel_at(map: &[u8], level: u32, i: u32, j: u32, as_f32: bool) -> [f32; 4] {
    let texel_bytes = if as_f32 { 16 } else { 8 };
    let layer = (MAP_TEXELS * MAP_TEXELS) as usize * texel_bytes;
    let o = layer * level as usize + ((j * MAP_TEXELS + i) as usize) * texel_bytes;
    if as_f32 {
        std::array::from_fn(|k| f32::from_le_bytes(map[o + 4 * k..o + 4 * k + 4].try_into().expect("4")))
    } else {
        std::array::from_fn(|k| sf_shore::f16_to_f32(u16::from_le_bytes(map[o + 2 * k..o + 2 * k + 2].try_into().expect("2"))))
    }
}

/// J6: the query and under water across the joins of lake -> river -> window -> sea, and the query against the map
/// readback.
#[test]
fn the_query_and_the_underwater_views_cross_the_joins_and_match_the_map_readback() {
    let network = river_network();
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    settings.ramp = 0.0;
    let setup = coast_setup();
    let targets = RimTargets::build(&setup, settings.rim, settings.join.river_rim, |p| {
        let xz = DVec2::new(f64::from(p.x), f64::from(p.y));
        if let Some(s) = network.sample(xz)
            && s.depth > 0.02
        {
            return Outside::Held { level: s.level as f32, current: Vec2::new(s.current.x as f32, s.current.y as f32) };
        }
        if terrain(xz.x, xz.y) < 0.0 { Outside::Sea } else { Outside::Dry }
    });
    assert!(targets.river_width > 2.0 && targets.river_level > 0.0, "the river crosses the inland rim: width {} m, level {} m", targets.river_width, targets.river_level);
    let Some(mut sim) = Sim::new(setup.clone(), settings) else { return };
    sim.upload_rim(&targets);
    // 60 s of solver time at 1/30 s frames: the window settles to the network's river and the still sea.
    for _ in 0..1800 {
        sim.step();
    }
    let state = sim.read_state();
    assert!(state.iter().all(|c| c.iter().all(|v| v.is_finite())), "no NaN in the solved window");
    let surface = sim.read_query_surface(&setup, 128);
    assert_eq!(surface.mip, 0, "128 readback texels read the solver's mip 0 at 128 cells");

    // The CPU water query: the sea body, the river network as a rest body, the window's readback as SimSurface.
    let ws = WorldspaceId::new("join");
    let mut space = Worldspace::new("join");
    space.has_terrain = true;
    space.sea_level = Some(0.0);
    let sea = WaterBody::from_worldspace(&ws, &space).expect("the ocean");
    let mut water = WorldspaceWater::new(vec![sea]);
    let river = WaterBody {
        id: RecordId::new("join#river"),
        worldspace: ws.clone(),
        kind: WaterKind::River,
        shape: WaterShape::Bounds,
        level: 0.0,
        priority: 0,
        optics: None,
        flow: None,
        waves: WaveTerms::for_kind(WaterKind::River),
    };
    water.add_network(river, Arc::new(network));
    water.set_sim_surface(Some(Arc::new(surface.clone())));
    let at = |x: f64, y: f64, z: f64| WorldPos::from_f64(glam::DVec3::new(x, y, z));
    let dt = 1.0 / 60.0;

    // 1. A swimmer along the river centreline from the lake to the open sea at 1 m/s, 60 Hz.
    let mut x = LAKE_X;
    let mut prev: Option<sf_water::WaterSample> = None;
    let mut kinds: Vec<WaterKind> = Vec::new();
    let mut changes = 0;
    let mut lake_speed = 0.0;
    let mut regimes = [false; 3];
    while x > -60.0 {
        let s = water.sample(at(x, 0.0, 0.0)).unwrap_or_else(|| panic!("water along the path at x {x:.3}"));
        if (x - LAKE_X).abs() < 1e-6 {
            lake_speed = s.velocity.length();
        }
        if (x - 50.0).abs() < 0.01 {
            assert!(SimSurface::sample(&surface, DVec2::new(x, 0.0)).is_none(), "outside the cut the network answers");
            assert_eq!(s.body.as_str(), "join#river");
            regimes[0] = true;
        }
        if (x + 10.0).abs() < 0.01 {
            let sim = SimSurface::sample(&surface, DVec2::new(x, 0.0)).expect("inside the cut");
            assert!((s.height - sim.height).abs() < 1e-9 && (s.velocity - sim.velocity).length() < 1e-6, "inside the window the query is the readback: {s:?} vs {sim:?}");
            regimes[1] = true;
        }
        if (x + 55.0).abs() < 0.01 {
            assert!(SimSurface::sample(&surface, DVec2::new(x, 0.0)).is_none(), "past the cut the sea answers");
            assert_eq!((s.kind, s.body.as_str()), (WaterKind::Ocean, "join#water"));
            regimes[2] = true;
        }
        if let Some(p) = &prev {
            assert!((s.height - p.height).abs() < 0.01, "height step at x {x:.3}: {} -> {}", p.height, s.height);
            assert!((s.velocity - p.velocity).length() < 0.05, "current step at x {x:.3}: {:?} -> {:?}", p.velocity, s.velocity);
            if s.kind != p.kind {
                changes += 1;
            }
        }
        if kinds.last() != Some(&s.kind) {
            kinds.push(s.kind);
        }
        prev = Some(s);
        x -= dt;
    }
    assert!(lake_speed < 0.3, "the lake stands still: {lake_speed} m/s");
    assert_eq!(kinds, vec![WaterKind::River, WaterKind::Ocean], "the kind changes once (lake and river are the network, the sea the ocean)");
    assert_eq!(changes, 1);
    assert!(regimes.iter().all(|&b| b), "the path crossed the network, the window and the sea: {regimes:?}");

    // 2. A floater drifting with the current from the river to the sea: its velocity changes < 0.2 m/s per step.
    let mut p = DVec2::new(60.0, 0.0);
    let mut v = water.sample(at(p.x, 0.0, p.y)).expect("wet").velocity;
    let mut crossed_rim = false;
    let mut reached_sea = false;
    for _ in 0..12_000 {
        let s = water.sample(at(p.x, 0.0, p.y)).unwrap_or_else(|| panic!("the floater is in water at ({:.2}, {:.2})", p.x, p.y));
        assert!((s.velocity - v).length() < 0.2, "floater velocity step at ({:.2}, {:.2}): {:?} -> {:?}", p.x, p.y, v, s.velocity);
        v = s.velocity;
        if p.x < 26.0 {
            crossed_rim = true;
        }
        if s.kind == WaterKind::Ocean {
            reached_sea = true;
        }
        p += DVec2::new(f64::from(v.x), f64::from(v.z)) * dt;
        if reached_sea && v.length() < 0.02 {
            break;
        }
    }
    assert!(crossed_rim, "the floater crossed the inland rim: {p:?}");
    assert!(reached_sea, "the floater reached the sea: {p:?} at {v:?}");

    // 3. Under water across the joins: a camera floating on the surface stays split (the waterline drive on), a diver
    //    0.25 m below stays under; neither gets a cue after the first step.
    let mut surface_med = CameraMedium::default();
    let mut diver_med = CameraMedium::default();
    let mut eye_y = water.sample(at(60.0, 0.0, 0.0)).expect("wet").height;
    let mut x = 60.0;
    let mut first = true;
    while x > -60.0 {
        let h = water.sample(at(x, 0.0, 0.0)).expect("water along the camera path").height;
        let plane_at = |y: f64| NearPlane::perspective(at(x, y, 0.0), Quat::IDENTITY, 0.1, 1.2, 1.6);
        let cues = surface_med.update(&plane_at(eye_y), |q| water.sample(q), 0.02);
        let dcues = diver_med.update(&plane_at(eye_y - 0.25), |q| water.sample(q), 0.02);
        assert_eq!(surface_med.state, MediumState::Split, "split on the surface at x {x:.2}: {surface_med:?}");
        assert_eq!(drive(surface_med.gap_lo, surface_med.gap_hi, 0.05), Drive::Waterline, "waterline drive at x {x:.2}");
        assert_eq!(diver_med.state, MediumState::Under, "under 0.25 m at x {x:.2}: {diver_med:?}");
        assert_eq!(drive(diver_med.gap_lo, diver_med.gap_hi, 0.05), Drive::Deep, "deep drive at x {x:.2}");
        if !first {
            assert!(cues.underwater.is_none() && cues.surface_break.is_none(), "surface cues at x {x:.2}: {cues:?}");
            assert!(dcues.underwater.is_none() && dcues.surface_break.is_none(), "diver cues at x {x:.2}: {dcues:?}");
        }
        first = false;
        eye_y = h;
        x -= dt;
    }

    // 4. The map readback: the shore window's input on the water level map, composed on a map whose finest texel is
    //    the readback texel (72 m / 128 = 0.5625 m), compared with the CPU query inside the window and with the sea
    //    outside it.
    let (a, b, origins, t) = compose_map(&sim, &setup);
    let o = origins[0];
    let (mut probes, mut outside, mut held) = (0, 0, 0);
    for j in 0..MAP_TEXELS {
        for i in 0..MAP_TEXELS {
            let xz = DVec2::new(f64::from(o.x) + (f64::from(i) + 0.5) * t, f64::from(o.y) + (f64::from(j) + 0.5) * t);
            let got_a = texel_at(&a, 0, i, j, true);
            let got_b = texel_at(&b, 0, i, j, false);
            let local = setup.frame.to_local(Vec2::new(xz.x as f32, xz.y as f32));
            let e = 0.5 * f64::from(WINDOW_SIDE) - f64::from(local.x.abs().max(local.y.abs()));
            if e > 3.5 {
                // The shore input's mask is 1 there: the map holds the sim's level, ground, flow; the query answers
                // from the same readback inside the window.
                let Some(s) = water.sample(at(xz.x, 0.0, xz.y)) else { continue };
                if s.depth <= 0.35 {
                    continue;
                }
                let wet_around = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].iter().all(|&(dx, dz)| {
                    water.sample(at(xz.x + dx * t, 0.0, xz.y + dz * t)).is_some_and(|q| q.depth > 0.3)
                });
                if !wet_around {
                    continue;
                }
                probes += 1;
                assert!((f64::from(got_a[0]) - s.height).abs() < 5e-3, "map level at {xz:?}: {} vs query {}", got_a[0], s.height);
                let ground = s.height - f64::from(s.depth);
                assert!((f64::from(got_a[1]) - ground).abs() < 5e-3, "map ground at {xz:?}: {} vs query {ground}", got_a[1]);
                assert!((got_a[2] - 1.0).abs() < 1e-4 && got_a[3].abs() < 1e-4, "map weight/mesh share 0 (the clipmap draws the window) at {xz:?}: {got_a:?}");
                let (vx, vz) = (f64::from(s.velocity.x), f64::from(s.velocity.z));
                assert!((f64::from(got_b[0]) - vx).abs() < 5e-3 && (f64::from(got_b[1]) - vz).abs() < 5e-3, "map flow (world XZ) at {xz:?}: ({}, {}) vs query ({vx}, {vz})", got_b[0], got_b[1]);
            } else if xz.x > 20.0 && e > 0.1 && xz.y.abs() < 3.0 {
                // BG-328: over the held (river) rim the map holds the river at weight 1, never the sea, where the mask
                // weighs in (past it the river is the map's rest body, J5 amended); its level is the query's (the network blended into the
                // readback by the mask) within 5 mm.
                let s = water.sample(at(xz.x, 0.0, xz.y)).expect("the river at the rim");
                held += 1;
                assert!((got_a[2] - 1.0).abs() < 1e-4, "held rim weight at {xz:?} (e {e:.2}): {got_a:?}");
                assert!((f64::from(got_a[0]) - s.height).abs() < 5e-3, "held rim level at {xz:?} (e {e:.2}): {} vs query {}", got_a[0], s.height);
            } else if xz.x < -50.0 {
                // Outside the window over the sea: the map's sea default against the query's sea body.
                outside += 1;
                assert!(got_a[0].abs() < 1e-4 && got_a[2].abs() < 1e-4 && got_a[3] < 0.0, "default A at {xz:?}: {got_a:?}");
                assert!(got_b[0].abs() < 1e-3 && got_b[1].abs() < 1e-3 && (got_b[3] - 1.0).abs() < 1e-3, "default B at {xz:?}: {got_b:?}");
                let s = water.sample(at(xz.x, 0.0, xz.y)).expect("the sea outside the window");
                assert!(s.height.abs() < 1e-6 && s.velocity.length() < 1e-6, "query sea at {xz:?}: {s:?}");
            }
        }
    }
    println!("J6 joins: {probes} window probes, {outside} sea probes, {held} held rim probes, kinds {kinds:?}");

    // 5. The seam between the river's own mesh and the clipmap is now one rule over the map's mesh share
    //    (`water_common.wesl` `map_owner`, J5 amended); its twin at the game's sizes with the rest body in the map is
    //    still to write (the twin that stood here tested the analytic window weight it replaced).
    assert!(probes > 100, "enough wet window texels compared: {probes}");
    assert!(outside > 100, "enough default sea texels compared: {outside}");
    assert!(held > 20, "enough held rim texels compared: {held}");
}

/// The shore window's input composed on a two-level water level map whose finest texel is the readback texel
/// (72 m / 128 = 0.5625 m), over the sea default (level 0, ground -2, weight 0; flow 0, sea share 1): maps A and B
/// read back, level 0's origin and texel size.
fn compose_map(sim: &Sim, setup: &ShoreSetup) -> (Vec<u8>, Vec<u8>, [bevy_math::Vec4; MAX_LEVELS], f64) {
    let layout = sf_water::LevelMapLayout { levels: MAP_LEVELS, texels: MAP_TEXELS, finest: f64::from(WINDOW_SIDE / 128.0) };
    let map_frame = LevelMapFrame { layout, eye: DVec2::new(f64::from(WINDOW_AT), 0.0), origin_cell: IVec3::ZERO, sea_level: 0.0 };
    let map_uniform = uniform_for(layout, map_frame.eye, map_frame.origin_cell, map_frame.sea_level);
    let window = crate::level_map::ShoreMapWindow { at: Vec2::new(WINDOW_AT, 0.0), ex: setup.frame.ex, ez: setup.frame.ez, domain: WINDOW_SIDE, sea_level: 0.0, fade: 1.0 };
    let window_uniform = crate::level_map::shore_level_uniform(&window, &map_frame);
    let wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_level_map", &[]).expect("shore_level_map links");
    let module = sim.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_level_map"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl.clone())) });
    let pipeline = sim.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("shore_level_map"),
        layout: None,
        module: &module,
        entry_point: Some("compose_shore"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let (map_a, map_a_view) = map_texture(&sim.device, wgpu::TextureFormat::Rgba32Float);
    let (map_b, map_b_view) = map_texture(&sim.device, wgpu::TextureFormat::Rgba16Float);
    let layers = (MAP_TEXELS * MAP_TEXELS) as usize * MAP_LEVELS as usize;
    let default_a: Vec<u8> = [0.0f32, -2.0, 0.0, -1.0].iter().flat_map(|v| v.to_le_bytes()).cycle().take(layers * 16).collect();
    sim.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &map_a, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_a,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(MAP_TEXELS * 16), rows_per_image: Some(MAP_TEXELS) },
        wgpu::Extent3d { width: MAP_TEXELS, height: MAP_TEXELS, depth_or_array_layers: MAP_LEVELS },
    );
    let default_b: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0].iter().flat_map(|v| sf_shore::solids::f16_bits(*v).to_le_bytes()).cycle().take(layers * 8).collect();
    sim.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &map_b, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_b,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(MAP_TEXELS * 8), rows_per_image: Some(MAP_TEXELS) },
        wgpu::Extent3d { width: MAP_TEXELS, height: MAP_TEXELS, depth_or_array_layers: MAP_LEVELS },
    );
    let sampler = sim.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("join_level_map"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..wgpu::SamplerDescriptor::default()
    });
    let surface_view = sim.solver.surface.create_view(&wgpu::TextureViewDescriptor::default());
    let foam = &sim.solver.foam_views[sim.solver.foam_read_index()];
    let map_buf = uniform_buf(&sim.device, &bytes(&map_uniform));
    let window_buf = uniform_buf(&sim.device, &bytes(&window_uniform));
    let group = sim.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shore_level_map"),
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
    {
        let mut encoder = sim.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(MAP_TEXELS.div_ceil(8), MAP_TEXELS.div_ceil(8), MAP_LEVELS);
        drop(pass);
        sim.queue.submit([encoder.finish()]);
    }
    let a = map_uniform.local_order(&read_map(&sim.device, &sim.queue, &map_a, 16), 16);
    let b = map_uniform.local_order(&read_map(&sim.device, &sim.queue, &map_b, 8), 8);
    (a, b, map_uniform.origins, layout.texel_size(0))
}

/// The held rim's edge as the solver sees it: the deepest forced depth (held level minus bed) at a held cell beside a
/// cell that is not held although its bed lies under that level (the held water ends there on a block's edge, not at
/// its waterline), and how many such cells there are. Cells past the band (`band` m from the edge, `dx` m cells) are
/// not the rim's: the sponge ends there by design.
fn held_edge(targets: &RimTargets, bed: &[f32], cells: u32, dx: f32, band: f32) -> (f32, usize) {
    let n = cells as usize;
    let half = 0.5 * dx * cells as f32;
    let in_band = |k: usize| {
        let p = Vec2::new(((k % n) as f32 + 0.5) * dx - half, ((k / n) as f32 + 0.5) * dx - half);
        half - p.x.abs().max(p.y.abs()) < band
    };
    let (mut deepest, mut count) = (0.0f32, 0);
    for j in 1..n - 1 {
        for i in 1..n - 1 {
            let k = j * n + i;
            let t = targets.texel(i as u32, j as u32);
            if t[3] as u8 != sf_shore::HELD || t[0] <= bed[k] {
                continue;
            }
            let open = [k - 1, k + 1, k - n, k + n].into_iter().any(|b| in_band(b) && targets.texel((b % n) as u32, (b / n) as u32)[3] as u8 != sf_shore::HELD && bed[b] < t[0]);
            if open {
                deepest = deepest.max(t[0] - bed[k]);
                count += 1;
            }
        }
    }
    (deepest, count)
}

/// Water walls in a solved state (`h, u, v, bed` per cell): the highest step from a wet cell's surface down to the bed
/// of a dry 4-neighbour inside the held rim's band (water standing over nothing: a wall the clipmap draws upright),
/// and how many wet cells stand more than 2 cm over a dry neighbour.
fn walls(state: &[[f32; 4]], cells: u32, dx: f32, band: f32) -> (f32, usize) {
    let n = cells as usize;
    let half = 0.5 * dx * cells as f32;
    let (mut highest, mut count) = (0.0f32, 0);
    for j in 1..n - 1 {
        for i in 1..n - 1 {
            let p = Vec2::new((i as f32 + 0.5) * dx - half, (j as f32 + 0.5) * dx - half);
            if half - p.x.abs().max(p.y.abs()) >= band {
                continue;
            }
            let a = state[j * n + i];
            if a[0] < 0.005 {
                continue;
            }
            let step = [j * n + i - 1, j * n + i + 1, (j - 1) * n + i, (j + 1) * n + i]
                .into_iter()
                .filter(|&b| state[b][0] < 0.0005)
                .map(|b| a[3] + a[0] - state[b][3])
                .fold(0.0f32, f32::max);
            highest = highest.max(step);
            count += usize::from(step > 0.02);
        }
    }
    (highest, count)
}

/// The mouth's staircase and upright rectangles (owner look of slice A, 2026-12-20): a moving window's held rim at the
/// game's grid (`shore.cells` 1536 over 72 m), turned 25 degrees across the river as a following square lies, built as
/// `render.rs` `grid_rim` builds it, then solved. Prints the held edge (CPU) and the water walls of the solved state.
#[test]
#[ignore = "measurement: game-size shore grid on a GPU, ~1 min"]
fn the_moving_windows_held_rim_follows_the_river_bank_at_game_size() {
    let network = river_network();
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    settings.ramp = 0.0;
    let cells = settings.cells;
    let turn = 25f32.to_radians();
    let setup = coast_grid(cells, Vec2::new(-turn.cos(), turn.sin()));
    let min_depth = f64::from(settings.join.min_depth);
    let held = |p: Vec2| {
        let s = network.sample(DVec2::new(f64::from(p.x), f64::from(p.y))).filter(|s| s.depth > min_depth)?;
        Some((s.level as f32, Vec2::new(s.current.x as f32, s.current.y as f32)))
    };
    let targets = RimTargets::from_grid_bed(&setup.bed, cells, setup.frame.size, settings.rim, settings.join.river_rim).with_held(&setup.frame, &setup.bed, 1.0, held);
    let (deepest, count) = held_edge(&targets, &setup.bed, cells, setup.dx, settings.join.river_rim);
    println!("held rim: {} cells, dx {:.4} m; river width {:.2} m at the rim; held edge: {count} cells forced beside an unheld wet bed, deepest {deepest:.3} m", cells, setup.dx, targets.river_width);
    let band = settings.join.river_rim;
    let dx = setup.dx;
    let Some(mut sim) = Sim::new(setup, settings) else { return };
    sim.upload_rim(&targets);
    for _ in 0..1200 {
        sim.step();
    }
    let state = sim.read_state();
    assert!(state.iter().all(|c| c.iter().all(|v| v.is_finite())), "no NaN in the solved window");
    let (highest, steps) = walls(&state, cells, dx, band);
    println!("solved 40 s: water walls in the {band} m band: {steps} wet cells > 2 cm over a dry neighbour, highest {highest:.3} m");
}
