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
const WINDOW_AT: f32 = -10.0;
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
fn terrain(x: f64, z: f64) -> f64 {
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
fn river_network() -> Network {
    let ground = |p: DVec2| (p.x > 0.0 && p.x < 134.0 && p.y.abs() < 24.0).then(|| terrain(p.x, p.y));
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::new(LAKE_X, 0.0), radius: 5.0 }, discharge: 1.5 }];
    let outlets = [Outlet { area: Area::Band { from: DVec2::new(1.0, -8.0), to: DVec2::new(1.0, 8.0), half_width: 1.5 }, level: Some(0.0) }];
    Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings::default()).expect("a lake and a river to the sea")
}

/// The pinned shore window (centre world (-10, 0), seaward -x: local +Z is world +x, local +X is world -z) over the
/// same terrain: its bed sampled at the cell centres.
fn coast_setup() -> ShoreSetup {
    let frame = ShoreFrame::new(Vec2::new(WINDOW_AT, 0.0), WINDOW_SIDE, Vec2::new(-1.0, 0.0));
    let placement = ShorePlacement::measure(&frame, |w| terrain(f64::from(w.x), f64::from(w.y)) as f32);
    let n = CELLS as usize;
    let dx = frame.size / CELLS as f32;
    let mut bed = vec![0.0f32; n * n];
    for j in 0..CELLS {
        for i in 0..CELLS {
            let local = Vec2::new((i as f32 + 0.5 - 0.5 * CELLS as f32) * dx, (j as f32 + 0.5 - 0.5 * CELLS as f32) * dx);
            let w = frame.to_world(local);
            bed[j as usize * n + i as usize] = terrain(f64::from(w.x), f64::from(w.y)) as f32;
        }
    }
    let clear: Vec<u16> = CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells: CELLS, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let mut setup = ShoreSetup {
        frame,
        placement,
        sea_level: 0.0,
        toward: Vec2::new(1.0, 0.0),
        cells: CELLS,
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
                assert!((got_a[2] - 1.0).abs() < 1e-4 && (got_a[3] + 1.0).abs() < 1e-4, "map weight/body at {xz:?}: {got_a:?}");
                let (vx, vz) = (f64::from(s.velocity.x), f64::from(s.velocity.z));
                assert!((f64::from(got_b[0]) - vx).abs() < 5e-3 && (f64::from(got_b[1]) - vz).abs() < 5e-3, "map flow (world XZ) at {xz:?}: ({}, {}) vs query ({vx}, {vz})", got_b[0], got_b[1]);
            } else if xz.x > 20.0 && e > -0.5 * t && xz.y.abs() < 3.0 {
                // BG-328: over the held (river) rim the map holds the river at weight 1, never the sea, from a texel
                // past the edge through the mask's 3 m; its level is the query's (the network blended into the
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

    // 5. The seam at the held rim (J5, owner look 2026-12-20: "a gap along the square's inland rim"): along lines across
    //    the inland rim at 1 cm steps, every wet point of the river is drawn by exactly one surface, the river's own mesh
    //    where the window's analytic weight is 0 or the clipmap's map water (`water_material.wesl`'s join and film
    //    discards, CPU twins over the map readback) where it is above 0, and the two meet within 5 mm.
    //    The clipmap's rings put their vertices 1/16 m to 1/2 m apart around the rim, depending on the eye's distance
    //    (at 1 m the bank texels beside the held river, weight < 1, pull the cell's surface 2.5 cm down: BG line).
    //    This river meets the sea at the sea's level; the sea's height the clipmap falls back to where the map's weight
    //    is under 1 is also taken 1 m under the river, as where a river reaches the window above the sea (coast lab).
    //    The rings' grids lie anywhere against the window's edge: three shifts of each.
    let grids = [0.0625, 0.25, 0.5].into_iter().flat_map(|s| [0.0, 0.37, 0.71].map(move |f| (s, f * s)));
    for ((spacing, shift), ocean) in grids.flat_map(|g| [(g, 0.0), (g, -1.0)]) {
        let (gaps, doubles, worst_step, crossings) = seam_across_the_held_rim(&water, &setup, &a, &b, &origins, (spacing, shift), ocean);
        println!("J6 seam at {spacing} m vertices shifted {shift:.3} m, sea at {ocean} m: {crossings} rim crossings, {gaps} uncovered and {doubles} doubly drawn points, worst step {:.2} mm", worst_step * 1e3);
        assert!(crossings >= 10, "enough rim crossings at {spacing} m: {crossings}");
        assert_eq!((gaps, doubles), (0, 0), "every wet point along the held rim is drawn by exactly one water ({spacing} m vertices, sea at {ocean} m)");
        assert!(worst_step < 5e-3, "the river's mesh and the map water meet within 5 mm ({spacing} m vertices): {worst_step} m");
    }
    assert!(probes > 100, "enough wet window texels compared: {probes}");
    assert!(outside > 100, "enough default sea texels compared: {outside}");
    assert!(held > 20, "enough held rim texels compared: {held}");
}

/// The window's analytic weight at world `p` (`water_material.wesl` `window_weight`, fade 1): Swash's domain mask.
fn window_weight(setup: &ShoreSetup, p: DVec2) -> f32 {
    let local = setup.frame.to_local(Vec2::new(p.x as f32, p.y as f32));
    let e = 0.5 * setup.frame.size - local.x.abs().max(local.y.abs());
    let t = ((e - 0.1) / (3.0 - 0.1)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The map's bilinear tap of `level` at world `p` (`water_common.wesl` `map_texel`): (A, B).
fn map_tap(a: &[u8], b: &[u8], o: bevy_math::Vec4, level: u32, p: DVec2) -> ([f32; 4], [f32; 4]) {
    let q = (p - DVec2::new(f64::from(o.x), f64::from(o.y))) / f64::from(o.z) - 0.5;
    let (i, j) = (q.x.floor(), q.y.floor());
    let (fx, fz) = ((q.x - i) as f32, (q.y - j) as f32);
    let (i, j) = (i as u32, j as u32);
    let mix = |map: &[u8], as_f32: bool| -> [f32; 4] {
        let c = |di: u32, dj: u32| texel_at(map, level, i + di, j + dj, as_f32);
        let (c00, c10, c01, c11) = (c(0, 0), c(1, 0), c(0, 1), c(1, 1));
        std::array::from_fn(|k| {
            let lo = c00[k] + (c10[k] - c00[k]) * fx;
            let hi = c01[k] + (c11[k] - c01[k]) * fx;
            lo + (hi - lo) * fz
        })
    };
    (mix(a, true), mix(b, false))
}

/// The map at world `p` for `footprint` m (`water_common.wesl` `map_sample`: the levels around the footprint blended,
/// level 0 holds every point asked here): (A, B).
fn map_at(a: &[u8], b: &[u8], origins: &[bevy_math::Vec4], p: DVec2, footprint: f64) -> ([f32; 4], [f32; 4]) {
    let last = f64::from(MAP_LEVELS - 1);
    let lod = (footprint / f64::from(origins[0].z)).log2().clamp(0.0, last);
    let lo = lod.floor();
    let hi = (lo + 1.0).min(last);
    let t = (lod - lo) as f32;
    let w = t * t * (3.0 - 2.0 * t);
    let (a0, b0) = map_tap(a, b, origins[lo as usize], lo as u32, p);
    let (a1, b1) = map_tap(a, b, origins[hi as usize], hi as u32, p);
    (std::array::from_fn(|k| a0[k] + (a1[k] - a0[k]) * w), std::array::from_fn(|k| b0[k] + (b1[k] - b0[k]) * w))
}

/// The clipmap's drawn height at a vertex at world `v` whose ring has `spacing` m between vertices (`surface_at`'s
/// vertical mix: `mix(ocean, film_level(level, ground), weight)`).
fn vertex_height(a: &[u8], b: &[u8], origins: &[bevy_math::Vec4], v: DVec2, spacing: f64, ocean: f64) -> f64 {
    let (ma, _) = map_at(a, b, origins, v, spacing);
    let weight = f64::from(ma[2].clamp(0.0, 1.0));
    ocean * (1.0 - weight) + f64::from(sf_water::level_map::film_level(ma[0], ma[1])) * weight
}

/// Walks lines across the window's inland rim (world x 26) through the river at 1 cm steps and decides at every wet
/// point which surfaces show: the river's mesh (network wet there, window weight 0: `WaterParams.join.x`) and the
/// clipmap (the CPU twins of `water_material.wesl`'s discards over land: map weight > 0, the join's `join.y` past the
/// window, the thin film's cover), whose drawn height is interpolated between its vertices `spacing` m apart and must
/// lie above the ground there (else the terrain hides it). Returns (uncovered points, doubly drawn points, worst
/// height step where the draw changes hands, m, crossings).
#[allow(clippy::too_many_arguments)] // one twin, its inputs
fn seam_across_the_held_rim(water: &WorldspaceWater, setup: &ShoreSetup, a: &[u8], b: &[u8], origins: &[bevy_math::Vec4], grid: (f64, f64), ocean: f64) -> (u32, u32, f64, u32) {
    let (spacing, shift) = grid;
    let (mut gaps, mut doubles, mut worst, mut crossings) = (0u32, 0u32, 0.0f64, 0u32);
    let mut z = -HALF_W + 1.0;
    while z <= HALF_W - 1.0 {
        let mut x = 30.0;
        let mut last: Option<(bool, f64)> = None;
        while x > 20.0 {
            let p = DVec2::new(x, z);
            x -= 0.01;
            let Some(net) = water.network_sample(p).filter(|s| s.depth > 0.05) else { continue };
            let joined = window_weight(setup, p);
            let mesh = joined <= 0.0;
            // The pixel's own read of the map (a footprint well under a texel near the camera).
            let (ma, mb) = map_at(a, b, origins, p, 0.01);
            let (level, ground, weight) = (ma[0], ma[1], ma[2].clamp(0.0, 1.0));
            // The surface between the clipmap's vertices (bilinear over the grid cell holding `p`).
            let (qx, qz) = ((p.x - shift) / spacing, (p.y - shift) / spacing);
            let (gx, gz) = (qx.floor(), qz.floor());
            let (fx, fz) = (qx - gx, qz - gz);
            let corner = |di: f64, dj: f64| DVec2::new((gx + di) * spacing + shift, (gz + dj) * spacing + shift);
            // Only where the clipmap's whole cell lies in the river: at its banks the surface between vertices a
            // spacing apart meets the ground wherever the vertices put it, on either side of the rim alike.
            if [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().any(|&(di, dj)| water.network_sample(corner(di, dj)).is_none_or(|s| s.depth <= 0.05)) {
                last = None;
                continue;
            }
            let h = |di: f64, dj: f64| vertex_height(a, b, origins, corner(di, dj), spacing, ocean);
            let drawn = (h(0.0, 0.0) * (1.0 - fx) + h(1.0, 0.0) * fx) * (1.0 - fz) + (h(0.0, 1.0) * (1.0 - fx) + h(1.0, 1.0) * fx) * fz;
            // Over land the sea is not shaded where the map holds nothing (weight 0); past the window's mask (`join.y`)
            // the clipmap draws nothing over land; the map's water shows by its film cover, and above the ground.
            let clip = weight > 0.0
                && joined > 0.0
                && sf_water::level_map::film_shows(sf_water::level_map::film_cover(level - ground), (mb[2] * weight).clamp(0.0, 1.0))
                && drawn > terrain(p.x, p.y);
            let height = if mesh { net.level } else { drawn };
            match (mesh, clip) {
                (false, false) => gaps += 1,
                (true, true) => doubles += 1,
                _ => {}
            }
            if let Some((was_mesh, h)) = last
                && was_mesh != mesh
            {
                crossings += 1;
                worst = worst.max((height - h).abs());
            }
            last = Some((mesh, height));
        }
        z += 0.5;
    }
    (gaps, doubles, worst, crossings)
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
    let a = read_map(&sim.device, &sim.queue, &map_a, 16);
    let b = read_map(&sim.device, &sim.queue, &map_b, 8);
    (a, b, map_uniform.origins, layout.texel_size(0))
}
