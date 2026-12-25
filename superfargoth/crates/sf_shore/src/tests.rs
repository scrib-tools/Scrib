use glam::Vec2;
use sf_tunables::{SetBy, Tunables};

use crate::sea::{SeaShape, sea_at, swell_shape as gpu_shape};
use crate::step::{StepInput, TimeStep};
use crate::swell::{LongWaves, SWELL_COUNT, Swell, swell_shape, wavenumber};
use crate::tunables::{SWELL_HEIGHT, ShoreSettings};
use crate::{GRAVITY, ShoreFrame, ShorePlacement, ShorePlanner};

const SHELF: f64 = 2.2;

#[test]
fn wavenumber_solves_the_dispersion_relation() {
    for (omega, depth) in [(0.816, 2.2), (2.0, 0.5), (0.5, 11.2)] {
        let k: f64 = wavenumber(omega, depth);
        assert!((GRAVITY * k * (k * depth).tanh() - omega * omega).abs() < 1e-9, "{omega} {depth}");
    }
}

#[test]
fn the_gpu_profile_matches_swash_cpu_profile() {
    for (h, k, d) in [(0.42, 0.37, 2.2), (0.9, 0.3, 2.2), (0.1, 0.8, 1.0)] {
        let cpu = swell_shape(h, k, d);
        let odd: f64 = cpu.iter().step_by(2).sum();
        assert!((odd - 1.0).abs() < 1e-12);
        let (a, b) = gpu_shape(h as f32, k as f32, d as f32);
        for (g, c) in a.iter().chain(&b).zip(cpu) {
            assert!((f64::from(*g) - c).abs() < 1e-4, "{g} vs {c}");
        }
    }
}

#[test]
fn swash_defaults_give_its_twelve_components() {
    let waves = LongWaves::new(Swell::default(), SHELF);
    assert_eq!(waves.components.len(), SWELL_COUNT);
    let g = waves.components[0];
    assert!((g[4] - 0.42 / 4.0 * 1.8f64.sqrt()).abs() < 1e-12, "groundswell amplitude");
    assert!((g[2] - 2.0 * std::f64::consts::PI / 7.7).abs() < 1e-12);
    // Every component within LIMIT (45 degrees) of the normal.
    for c in &waves.components {
        assert!((c[7].atan2(c[6]) - std::f64::consts::FRAC_PI_2).abs() <= std::f64::consts::FRAC_PI_4 + 1e-9);
    }
}

#[test]
fn sea_at_inside_the_square_is_swash_elevation() {
    let waves = LongWaves::new(Swell::default(), SHELF);
    let shape = SeaShape { domain: 72.0, shelf: SHELF as f32, far: 11.2 };
    for t in [0.0, 3.3, 61.0] {
        let state = waves.pack(t, 1.0);
        for xz in [[0.0, 0.0], [-20.0, -33.0], [30.0, 10.0]] {
            let gpu = sea_at(&state, &shape, xz, 0.0).height;
            let cpu = waves.elevation(f64::from(xz[0]), f64::from(xz[1]), t);
            assert!((f64::from(gpu) - cpu).abs() < 2e-4, "t {t} at {xz:?}: {gpu} vs {cpu}");
            assert!(gpu.is_finite());
        }
        let far = sea_at(&state, &shape, [5.0, -300.0], 2.0);
        assert!(far.height.is_finite() && far.velocity.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn the_time_step_is_swash_numbers() {
    // Sim map 1.2 (Swash Water.ts:348-356): default swell, tide 0, at 1/60 s: low 8.41 ms / 2, high 4.20 ms / 4.
    for (n, dt_ms, steps) in [(768.0, 8.41, 2), (1536.0, 4.20, 4)] {
        let s = TimeStep::plan(StepInput { frame_dt: 1.0 / 60.0, dx: 72.0 / n, shelf: SHELF, sea_level: 0.0, swell_height: 0.42, measured: 0.0, fastest: 0.0, rise: 0.0, max_steps: 20 });
        assert!((s.deepest - 2.878).abs() < 1e-9);
        assert!((s.dt_max * 1000.0 - dt_ms).abs() < 0.01, "{}", s.dt_max);
        assert_eq!(s.steps, steps);
    }
}

#[test]
fn the_frame_turns_and_the_rim_depth_is_measured() {
    // A 1:20 beach rising to the east, open sea to the west (the beach lab's).
    let frame = ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
    let local = frame.to_local(Vec2::new(-48.0, 46.0));
    assert!((local - Vec2::new(0.0, -36.0)).length() < 1e-4, "the seaward rim is local -Z: {local}");
    assert!((frame.to_world(frame.to_local(Vec2::new(3.0, 7.0))) - Vec2::new(3.0, 7.0)).length() < 1e-4);
    let placed = ShorePlacement::measure(&frame, |p| -3.0 + (p.x + 60.0) * 0.05);
    assert!((placed.shelf - 2.4).abs() < 1e-4, "{placed:?}");
    assert!((placed.far - 9.9).abs() < 1e-4, "{placed:?}");
}

#[test]
fn an_override_changes_the_swell() {
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    let id = store.id_of(&SWELL_HEIGHT).expect("registered");
    store.write(id, 0.8, SetBy::User).expect("in range");
    let raised = ShoreSettings::read(&mut store).expect("reads");
    let amp = |s: &ShoreSettings| LongWaves::new(s.swell, SHELF).components[0][4];
    assert!(amp(&raised) > 1.9 * amp(&base), "{} vs {}", amp(&raised), amp(&base));
}

/// `shore.audio` is on by default and its override reaches [`ShoreSettings`] (S9).
#[test]
fn the_audio_switch_override_reaches_the_settings() {
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    assert!(base.audio, "surf sound on by default");
    let id = store.id_of(&crate::tunables::AUDIO).expect("registered");
    store.write(id, false, SetBy::User).expect("in range");
    let off = ShoreSettings::read(&mut store).expect("reads");
    assert!(!off.audio);
}

// ---- S1b: params, solids, level setup, plan ----

#[test]
fn gpu_uniforms_have_swash_offsets_and_sizes() {
    use crate::params::{SWELL_PARAMS_SIZE, WATER_PARAMS_SIZE, WaterParams};
    let p = WaterParams {
        dt: 1.0, dx: 2.0, time: 3.0, frame_dt: 4.0, sea_level: 5.0, g: 9.81, manning: 0.021, calm: 0.01,
        rim: 6.0, swell_gain: 0.5, foam_gain: 1.0, foam_life: 5.5, drift_reset: 3, reset: 1, drift_cycle: 7.0, seep: 1.0,
        river_rim: 12.0, damp_wet: 13.0, damp_film: 14.0, damp_spread: 15.0, damp_film_time: 16.0, damp_dry: 17.0, front_reach: 18.0,
    };
    let b = p.to_bytes();
    assert_eq!(b.len(), WATER_PARAMS_SIZE);
    assert_eq!(WATER_PARAMS_SIZE, 96);
    assert_eq!(f32::from_le_bytes(b[68..72].try_into().unwrap()), 13.0, "damp_wet follows river_rim");
    assert_eq!(f32::from_le_bytes(b[88..92].try_into().unwrap()), 18.0, "front_reach is the last field");
    assert_eq!(f32::from_le_bytes(b[0..4].try_into().unwrap()), 1.0);
    assert_eq!(f32::from_le_bytes(b[44..48].try_into().unwrap()), 5.5);
    assert_eq!(u32::from_le_bytes(b[48..52].try_into().unwrap()), 3);
    assert_eq!(u32::from_le_bytes(b[52..56].try_into().unwrap()), 1);
    assert_eq!(f32::from_le_bytes(b[60..64].try_into().unwrap()), 1.0);
    assert_eq!(f32::from_le_bytes(b[64..68].try_into().unwrap()), 12.0);
    assert_eq!(&b[92..96], &[0u8; 4]);
    let waves = LongWaves::new(Swell::default(), 2.4);
    let state = waves.pack(1.5, 0.5);
    let shape = SeaShape { domain: 72.0, shelf: 2.4, far: 9.9 };
    let s = crate::params::SwellParams::new(&state, shape);
    let bytes = s.to_bytes();
    assert_eq!(bytes.len(), SWELL_PARAMS_SIZE);
    assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), state.wave[0][0]);
    assert_eq!(f32::from_le_bytes(bytes[192..196].try_into().unwrap()), state.amp[0][0]);
    assert_eq!(f32::from_le_bytes(bytes[384..388].try_into().unwrap()), state.heading[0]);
    assert_eq!(f32::from_le_bytes(bytes[400..404].try_into().unwrap()), 72.0);
    assert_eq!(f32::from_le_bytes(bytes[404..408].try_into().unwrap()), 2.4);
    assert_eq!(f32::from_le_bytes(bytes[408..412].try_into().unwrap()), 9.9);
}

const S1B_LEVEL: &str = r#"
(
    name: "s1b",
    cameras: [(name: "c", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))],
    sea: Some((level: 0, wind: 5, toward: (1, 0), cell: 1)),
    shore: Some((at: (0, 0))),
    objects: [
        (name: "box", shape: Box(size: (4.0, 2.0, 4.0)), at: (0, -0.5, 0)),
        (name: "deck", shape: Box(size: (2.0, 0.2, 2.0)), at: (10, 2.0, 0)),
    ],
    land: (at: (0, 0), size: (100, 100), height: -0.5, cell: 1.0),
)
"#;

fn decode_f16(h: u16) -> f32 {
    let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((h >> 10) & 0x1F);
    let frac = f32::from(h & 0x3FF);
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

fn pixel(solids: &crate::SolidMap, cells: u32, i: u32, j: u32) -> [f32; 4] {
    let at = ((j * cells + i) * 4) as usize;
    let mut o = [0.0; 4];
    for (k, v) in o.iter_mut().enumerate() {
        *v = decode_f16(solids.pixels[at + k]);
    }
    o
}

#[test]
fn solids_blend_colour_max_and_alpha_min_whatever_the_face_order() {
    let cells = 8u32;
    let dx = 1.0f32;
    let tri = |y: f32, second: bool| {
        if second { [[-2.0, -2.0, y], [2.0, 2.0, y], [-2.0, 2.0, y]] } else { [[-2.0, -2.0, y], [2.0, -2.0, y], [2.0, 2.0, y]] }
    };
    for order in [[2.0f32, -1.0], [-1.0, 2.0]] {
        let mut map = vec![crate::CLEAR; (cells * cells) as usize];
        for y in order {
            crate::solids::raster_triangle(&mut map, cells, dx, false, tri(y, false));
            crate::solids::raster_triangle(&mut map, cells, dx, false, tri(y, true));
        }
        let cell = map[(3 * cells + 3) as usize];
        assert!((cell[0] - 2.0).abs() < 1e-6 && (cell[1] + 1000.0).abs() < 1e-3 && (cell[2] - 1.0).abs() < 1e-6, "{order:?}: {cell:?}");
        assert!((cell[3] + 1.0).abs() < 1e-6, "alpha must be the minimum (the bottom), not {order:?}: {cell:?}");
    }
}

/// Swash 339d120 `SolidMap.ts:24-28`: a resting body keeps its underside in alpha (minimum), so a grounded foot
/// can still have open space above the sand under its projecting sides.
#[test]
fn solids_resting_body_keeps_its_underside_in_alpha() {
    let cells = 8u32;
    let dx = 1.0f32;
    let tri = |y: f32, second: bool| {
        if second { [[-2.0, -2.0, y], [2.0, 2.0, y], [-2.0, 2.0, y]] } else { [[-2.0, -2.0, y], [2.0, -2.0, y], [2.0, 2.0, y]] }
    };
    for order in [[2.0f32, -0.5], [-0.5, 2.0]] {
        let mut map = vec![crate::CLEAR; (cells * cells) as usize];
        for y in order {
            crate::solids::raster_triangle(&mut map, cells, dx, true, tri(y, false));
            crate::solids::raster_triangle(&mut map, cells, dx, true, tri(y, true));
        }
        let cell = map[(3 * cells + 3) as usize];
        assert!((cell[0] - 2.0).abs() < 1e-6 && (cell[1] - 2.0).abs() < 1e-6 && (cell[2] + 1000.0).abs() < 1e-3, "{order:?}: {cell:?}");
        assert!((cell[3] + 0.5).abs() < 1e-6, "resting alpha must be the underside (min), not {order:?}: {cell:?}");
    }
}

#[test]
fn f16_rounds_to_nearest_even() {
    assert_eq!(crate::solids::f16_bits(1.0), 0x3C00);
    assert_eq!(crate::solids::f16_bits(1.0 + 2f32.powi(-11)), 0x3C00, "exact tie to even stays");
    assert_eq!(crate::solids::f16_bits(1.0 + 2f32.powi(-11) + 2f32.powi(-23)), 0x3C01, "just above the tie rounds up");
    assert!((decode_f16(crate::solids::f16_bits(2.0)) - 2.0).abs() < 1e-6);
}

#[test]
fn solids_rasterise_resting_and_held_objects_by_swash_rule() {
    use sf_level::Level;
    let level = Level::parse(S1B_LEVEL).expect("level parses");
    let setup = crate::ShoreSetup::from_level(&level, 64).expect("has a shore");
    let s = &setup.solids;
    // Open clear cell: the map's clear value.
    assert_eq!(pixel(s, 64, 2, 2), [-1000.0, -1000.0, -1000.0, 1000.0]);
    // The resting box (top 1.5 over the sea, bottom -0.5 on the bed) writes (y, y, -1000, y): alpha takes the
    // lowest face, its underside.
    let rest = pixel(s, 64, 32, 32);
    assert!((rest[0] - 1.5).abs() < 1e-2 && (rest[1] - 1.5).abs() < 1e-2, "{rest:?}");
    assert!((rest[2] + 1000.0).abs() < 1e-3 && (rest[3] + 0.5).abs() < 1e-2, "{rest:?}");
    // The deck held at 2.0 m is free: (top, -1000, -bottom, bottom).
    let deck = pixel(s, 64, 31, 40);
    assert!((deck[0] - 2.2).abs() < 1e-2 && (deck[2] + 2.0).abs() < 1e-2 && (deck[3] - 2.0).abs() < 1e-2, "{deck:?}");
    assert_eq!(deck[1], -1000.0);
}

#[test]
fn shore_setup_measures_the_level_and_rounds_cells() {
    use sf_level::Level;
    let level = Level::parse(S1B_LEVEL).expect("level parses");
    let setup = crate::ShoreSetup::from_level(&level, 62).expect("has a shore");
    assert_eq!(setup.cells, 64);
    assert!((setup.dx - 72.0 / 64.0).abs() < 1e-6);
    assert!((setup.placement.shelf - 0.5).abs() < 1e-4, "{:?}", setup.placement);
    assert!(setup.bed.iter().all(|h| (h + 0.5).abs() < 1e-4));
    assert_eq!(setup.bed.len(), 64 * 64);
    assert_eq!(setup.shape().domain, 72.0);
}

#[test]
fn window_strip_fills_equal_a_fresh_setup_of_the_moved_grid() {
    use sf_level::Level;
    let level = Level::parse(S1B_LEVEL).expect("level parses");
    let cells = 64u32;
    let frame0 = ShoreFrame::new(Vec2::ZERO, 72.0, Vec2::new(1.0, 0.0));
    let dx = frame0.size / cells as f32;
    let shift = crate::Shift::new(4, -4);
    // Cell `i` of the new grid holds cell `i + shift` of the old one: the grid's centre moves by `shift * dx` along
    // the anchored local axes.
    let frame_new = ShoreFrame::new(frame0.at + frame0.ex * (shift.x as f32 * dx) + frame0.ez * (shift.y as f32 * dx), 72.0, Vec2::new(1.0, 0.0));
    let strip = crate::strip_fill(&level, &frame_new, cells, 0.0, shift);
    let fresh = crate::ShoreSetup::for_frame(&level, frame_new, 0.0, Vec2::new(1.0, 0.0), cells);
    let n = cells as usize;
    assert_eq!(strip.bed.len(), 2, "two entering strips (x and y)");
    for (rect, vals) in &strip.bed {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        assert_eq!(vals.len(), (w * h) as usize);
        for j in 0..h {
            for i in 0..w {
                let fresh_v = fresh.bed[((rect[1] + j) * cells + rect[0] + i) as usize];
                let v = vals[(j * w + i) as usize];
                assert!((v - fresh_v).abs() < 1e-5, "bed at {:?}: {v} vs {fresh_v}", [rect[0] + i, rect[1] + j]);
            }
        }
    }
    for (rect, vals) in &strip.solids {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        for j in 0..h {
            for i in 0..w {
                let fresh_at = (((rect[1] + j) * cells + rect[0] + i) * 4) as usize;
                let at = ((j * w + i) * 4) as usize;
                assert_eq!(&vals[at..at + 4], &fresh.solids.pixels[fresh_at..fresh_at + 4], "solids at {:?}", [rect[0] + i, rect[1] + j]);
            }
        }
    }
    let sand_cells = fresh.sand_cells;
    assert_eq!(strip.scene.len(), 2);
    for (rect, vals) in &strip.scene {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        for j in 0..h {
            for i in 0..w {
                let k = (rect[1] + j) * sand_cells + rect[0] + i;
                let fresh_h = fresh.sand_scene[2 * k as usize];
                let fresh_d = fresh.sand_scene[2 * k as usize + 1];
                let (v, d) = (vals[(j * w + i) as usize][0], vals[(j * w + i) as usize][1]);
                assert!((v - fresh_h).abs() < 1e-5, "scene height at {:?}: {v} vs {fresh_h}", [rect[0] + i, rect[1] + j]);
                assert!((d - fresh_d).abs() < 0.12 * fresh_d.abs().max(1.0) + 0.6, "scene distance near the fresh chamfer: {d} vs {fresh_d}");
            }
        }
    }
    let decode = |h: u16| -> f32 {
        let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
        let exp = i32::from((h >> 10) & 0x1F);
        let frac = f32::from(h & 0x3FF);
        if exp == 0 { sign * frac * 2f32.powi(-24) } else { sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15) }
    };
    for (rect, vals) in &strip.under {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        for j in 0..h {
            for i in 0..w {
                let fresh_at = ((rect[1] + j) * sand_cells + rect[0] + i) as usize;
                let (a, b) = (decode(vals[(j * w + i) as usize]), decode(fresh.sand_under[fresh_at]));
                assert!((a - b).abs() < 1e-2, "under at {:?}: {a} vs {b}", [rect[0] + i, rect[1] + j]);
            }
        }
    }
    for (rect, vals) in &strip.fixed {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        for j in 0..h {
            for i in 0..w {
                let fresh_at = ((rect[1] + j) * sand_cells + rect[0] + i) as usize;
                let (a, b) = (decode(vals[(j * w + i) as usize]), decode(fresh.sand_fixed[fresh_at]));
                assert!((a - b).abs() < 1e-2, "fixed at {:?}: {a} vs {b}", [rect[0] + i, rect[1] + j]);
            }
        }
    }
    assert!(strip.full_bed.is_none());
    let objects = crate::strip_fill_objects(&level, &frame_new, cells, 0.0, shift);
    // The objects-only fill (terrain levels) still carries the CPU twin of the bed: the host's rim and audio copy
    // rebuild from it after a move. It equals the land within 1 mm.
    assert_eq!(objects.bed.len(), strip.bed.len());
    for ((ra, va), (rb, vb)) in objects.bed.iter().zip(&strip.bed) {
        assert_eq!(ra, rb);
        assert_eq!(va.len(), vb.len(), "a CPU bed value per strip cell");
        assert!(va.iter().zip(vb).all(|(a, b)| (a - b).abs() < 1e-3), "the objects-only bed equals the land");
    }
    assert!(objects.scene.iter().all(|(_, v)| v.is_empty()), "no CPU scene on the objects-only fill");
    assert_eq!(objects.solids, strip.solids, "the solids raster is the same");
    assert_eq!(objects.under, strip.under);
    assert_eq!(objects.fixed, strip.fixed);
    let full = crate::StripFill::full_bed(&level, &frame_new, cells, 0.0);
    assert_eq!(full.len(), n * n);
    assert_eq!(full, fresh.bed, "the CPU copy of the moved bed matches");
}

#[test]
fn the_planner_runs_swashs_frame_and_resets_once() {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    let frame = ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
    let swell = crate::swell_for(&settings, &frame, Vec2::new(1.0, 0.0));
    // The sea runs east (+x world); local +Z is world +X (toward the beach), so the swell heads PI/2 plus the angle.
    let expected = std::f64::consts::FRAC_PI_2 + settings.swell.direction;
    assert!((swell.direction - expected).abs() < 1e-5, "{} vs {expected}", swell.direction);
    // S6 (audit 2026-12-20): the settings hold the OFFSET `shore.swell.angle` (-9 deg), not Swash's absolute
    // direction, so the default swell is Swash's `PI / 2 + swellAngle` (`App.ts:273`), 9 deg off the beach normal.
    let swash = std::f64::consts::FRAC_PI_2 + (-9.0_f64).to_radians();
    assert!((swell.direction - swash).abs() < 1e-6, "{} vs Swash {swash}", swell.direction);
    let mut planner = ShorePlanner::new(swell, 2.4);
    let shape = SeaShape { domain: 72.0, shelf: 2.4, far: 9.9 };
    let input = crate::PlanInput { frame_dt: 1.0 / 60.0, shape, sea_level: 0.0, cells: 128, dx: 72.0 / 128.0, grid_origin: [0.0, 0.0], settings: &settings };
    let first = planner.plan(&input);
    assert!(first.reset && first.params[0].reset == 1 && first.drift.reset == 3);
    assert_eq!(first.params.len() as u32, first.steps);
    assert_eq!(first.swells.len() as u32, first.steps);
    assert!((f64::from(first.swells[0].world[0]) - 72.0).abs() < 1e-6);
    assert!((f64::from(first.swell_gain) - (1.0 / 60.0 / f64::from(settings.ramp))).abs() < 1e-5);
    let t1 = f64::from(first.params[0].time);
    assert!((t1 - first.time_step.dt).abs() < 1e-6);
    let second = planner.plan(&input);
    assert!(!second.reset && second.params[0].reset == 0);
    assert!((f64::from(second.params[0].time) - (t1 + second.time_step.dt)).abs() < 1e-5);
}

// ---- S4a: sand solver CPU half ----

#[test]
fn sand_params_have_swash_offsets_and_sizes() {
    use crate::sand::{SAND_PARAMS_SIZE, SandParams};
    let p = SandParams {
        domain: 72.0, size: 1024.0, dx: 0.070_312_5, dt: 0.016, sea_level: 0.0, film_time: 6.0, transport: 1.0,
        levelling: 0.3, scour: 1.0, recovery: 900.0, pace: 1.0, reach: 0.28, wake: 0.9, frame: 7, wake_all: 1,
        map_x: 0.0, map_z: 0.0, map_half: 0.0, bodies: 1, mover_count: 0, excess_wide: 256, settle: 1,
        world: [10.0, -20.0, 0.6, 0.8, -0.8, 0.6],
    };
    let b = p.to_bytes();
    assert_eq!(b.len(), SAND_PARAMS_SIZE);
    assert_eq!(f32::from_le_bytes(b[0..4].try_into().unwrap()), 72.0);
    assert_eq!(f32::from_le_bytes(b[12..16].try_into().unwrap()), 0.016);
    assert_eq!(f32::from_le_bytes(b[36..40].try_into().unwrap()), 900.0);
    assert_eq!(f32::from_le_bytes(b[44..48].try_into().unwrap()), 0.28);
    assert_eq!(u32::from_le_bytes(b[52..56].try_into().unwrap()), 7);
    assert_eq!(u32::from_le_bytes(b[56..60].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(b[72..76].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(b[80..84].try_into().unwrap()), 256);
    assert_eq!(u32::from_le_bytes(b[84..88].try_into().unwrap()), 1);
    assert_eq!(f32::from_le_bytes(b[88..92].try_into().unwrap()), 10.0);
    assert_eq!(f32::from_le_bytes(b[108..112].try_into().unwrap()), 0.6);
    let reset = SandParams::reset(72.0, 1024, 0.0);
    assert_eq!(reset.dt, 0.0);
    assert_eq!(reset.size, 1024.0);
}

#[test]
fn sand_cells_follow_swashs_quality_table_and_transit_side() {
    use crate::sand::{sand_cells_for, transit_side};
    // quality.ts:58-62: low water 768 sand 1024; medium, high and ultra water 1024..2048 sand 2048.
    assert_eq!(sand_cells_for(768), 1024);
    assert_eq!(sand_cells_for(1024), 2048);
    assert_eq!(sand_cells_for(1536), 2048);
    assert_eq!(sand_cells_for(2048), 2048);
    assert_eq!(sand_cells_for(62), 1024, "a test grid never goes below 1024");
    // SandNext.ts:32: 2^floor(log2(size / 4)).
    assert_eq!(transit_side(1024), 256);
    assert_eq!(transit_side(2048), 512);
}

#[test]
fn the_planner_plans_the_sand_step_with_swashs_timing() {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    let frame = ShoreFrame::new(Vec2::ZERO, 72.0, Vec2::new(0.0, -1.0));
    let swell = crate::swell_for(&settings, &frame, Vec2::X);
    let mut planner = ShorePlanner::new(swell, 2.4);
    let shape = SeaShape { domain: 72.0, shelf: 2.4, far: 9.9 };
    let input = crate::PlanInput { frame_dt: 1.0 / 60.0, shape, sea_level: 0.0, cells: 128, dx: 72.0 / 128.0, grid_origin: [0.0, 0.0], settings: &settings };
    let first = planner.plan(&input);
    let s = first.sand;
    assert_eq!(s.size, 1024.0, "a 128-cell water grid runs sand at low quality");
    assert_eq!(s.frame, 1);
    assert_eq!(s.wake_all, 1, "the first step wakes every tile");
    assert_eq!(s.settle, 1);
    assert!((s.dt - 1.0 / 60.0).abs() < 1e-6);
    assert!((s.pace - 1.0).abs() < 1e-5);
    // 12 * 0.0703 m = 0.84 m and 26 * 0.0703 m = 1.83 m, both capped (`SandNext.ts:175`).
    assert!((s.reach - 0.28).abs() < 1e-5, "{}", s.reach);
    assert!((s.wake - 0.9).abs() < 1e-5, "{}", s.wake);
    assert_eq!(s.bodies, 1);
    assert_eq!(s.excess_wide, 256);
    assert_eq!((s.transport, s.levelling, s.scour, s.recovery, s.film_time), (1.0, 0.3, 1.0, 900.0, 6.0));
    let second = planner.plan(&input);
    assert_eq!(second.sand.frame, 2);
    assert_eq!(second.sand.wake_all, 0);
    assert_eq!(second.sand.settle, 0);
    // A frame held while the ledger is pending (dt 0): the sand's rates and pace are zero.
    let held = planner.plan(&crate::PlanInput { frame_dt: 0.0, ..input });
    assert_eq!(held.sand.dt, 0.0);
    assert_eq!(held.sand.pace, 0.0);
    assert_eq!(held.sand.frame, 3);
}

#[test]
fn the_sand_switch_and_settings_come_from_tunables() {
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    assert!(base.sand.enabled && base.sand.transport == 1.0 && base.sand.recovery == 900.0, "{:?}", base.sand);
    let id = store.id_of(&crate::tunables::SAND_TRANSPORT).expect("registered");
    store.write(id, 2.5, SetBy::User).expect("in range");
    let id = store.id_of(&crate::tunables::SAND).expect("registered");
    store.write(id, false, SetBy::User).expect("in range");
    let off = ShoreSettings::read(&mut store).expect("reads");
    assert!(!off.sand.enabled);
    assert!((off.sand.transport - 2.5).abs() < 1e-6);
    // The override reaches the frame's SandParams.
    let frame = ShoreFrame::new(Vec2::ZERO, 72.0, Vec2::new(0.0, -1.0));
    let swell = crate::swell_for(&off, &frame, Vec2::X);
    let mut planner = ShorePlanner::new(swell, 2.4);
    let shape = SeaShape { domain: 72.0, shelf: 2.4, far: 9.9 };
    let plan = planner.plan(&crate::PlanInput { frame_dt: 1.0 / 60.0, shape, sea_level: 0.0, cells: 128, dx: 72.0 / 128.0, grid_origin: [0.0, 0.0], settings: &off });
    assert!((plan.sand.transport - 2.5).abs() < 1e-6);
}

#[test]
fn signed_shore_distance_is_positive_inland_and_negative_at_sea() {
    let cells = 32u32;
    let size = 32.0f32;
    let mut h = vec![0.0f32; (cells * cells) as usize];
    for j in 0..cells as usize {
        for i in 0..cells as usize {
            let z = (j as f32 + 0.5 - 0.5 * cells as f32) * size / cells as f32;
            h[j * cells as usize + i] = z / 10.0;
        }
    }
    let d = crate::sand::signed_shore_distance(&h, cells, size);
    let at = |i: usize, j: usize| d[j * cells as usize + i];
    assert!(at(16, 24) > 0.0, "inland cell positive: {}", at(16, 24));
    assert!(at(16, 8) < 0.0, "sea cell negative: {}", at(16, 8));
    assert!((at(16, 24) - 8.0).abs() < 2.0, "8 m inland: {}", at(16, 24));
    let all_sea = crate::sand::signed_shore_distance(&vec![-1.0; (cells * cells) as usize], cells, size);
    assert!(all_sea.iter().all(|v| (*v + size).abs() < 1e-6));
}

#[test]
fn the_level_bakes_the_sand_scene_and_the_fixed_body_maps() {
    use sf_level::Level;
    let level = Level::parse(S1B_LEVEL).expect("level parses");
    let setup = crate::ShoreSetup::from_level(&level, 64).expect("has a shore");
    assert_eq!(setup.sand_cells, 1024);
    assert_eq!(setup.sand_scene.len(), 2 * 1024 * 1024);
    assert_eq!(setup.sand_under.len(), 1024 * 1024);
    let n = 1024usize;
    let at = |i: usize, j: usize| j * n + i;
    // Land is flat at -0.5 (below the sea): the scene is that everywhere and the shore distance is out of the square.
    assert!((setup.sand_scene[at(10, 10) * 2] + 0.5).abs() < 1e-4);
    assert!(setup.sand_scene[at(10, 10) * 2 + 1] < -70.0, "all sea: {}", setup.sand_scene[at(10, 10) * 2 + 1]);
    // The resting box at the centre (4 x 4 m, y -0.5..1.5): its underside is at the bed (0 above origin), its top 2 m
    // above it (fixed = -2). Far away the maps are empty.
    let c = at(512, 512);
    assert!((decode_f16(setup.sand_under[c]) - 0.0).abs() < 0.01, "under {}", decode_f16(setup.sand_under[c]));
    assert!((decode_f16(setup.sand_fixed[c]) + 2.0).abs() < 0.01, "fixed {}", decode_f16(setup.sand_fixed[c]));
    let far = at(100, 100);
    assert!((decode_f16(setup.sand_under[far]) - 1000.0).abs() < 1.0);
    assert!((decode_f16(setup.sand_fixed[far]) - 1000.0).abs() < 1.0);
    // The deck at world (10, 0, 0): local x 0, z 10 (the frame's +Z is world +X); box top 2.2, so fixed = -(2.2 + 0.5).
    let j = (((10.0f32 / (72.0 / 1024.0)) + 0.5 * 1024.0 - 0.5).round()) as usize;
    let deck = at(512, j);
    assert!((decode_f16(setup.sand_under[deck]) - 2.5).abs() < 0.02, "deck under {}", decode_f16(setup.sand_under[deck]));
    assert!((decode_f16(setup.sand_fixed[deck]) + 2.7).abs() < 0.02, "deck fixed {}", decode_f16(setup.sand_fixed[deck]));
}

#[test]
fn a_synthetic_setup_builds_its_sand_scene_from_the_bed() {
    use sf_level::Level;
    let level = Level::parse(S1B_LEVEL).expect("level parses");
    let mut setup = crate::ShoreSetup::from_level(&level, 64).expect("has a shore");
    setup.sand_scene.clear();
    setup.sand_under.clear();
    setup.sand_fixed.clear();
    setup.fill_sand_from_bed();
    assert_eq!(setup.sand_cells, 1024);
    let n = 1024usize;
    assert!((setup.sand_scene[(n / 2 * n + n / 2) * 2] + 0.5).abs() < 1e-4);
    assert_eq!(setup.sand_under.len(), n * n);
    assert!((decode_f16(setup.sand_under[0]) - 1000.0).abs() < 1.0);
}

/// The look, audio and spray values default to what the shaders and the synth used before they were declared, and an
/// override reaches the planner's uniform (`shore.stone.*`, `shore.front.reach`) or the settings (`shore.audio.*`).
#[test]
fn the_look_tunables_default_to_the_old_constants_and_reach_the_uniform() {
    use crate::tunables as t;
    use sf_tunables::{SetBy, Tunables};
    let mut store = Tunables::default();
    let s = ShoreSettings::read(&mut store).expect("registers");
    let l = s.look;
    assert_eq!((l.wet_depth, l.film, l.spread, l.film_time, l.dry_time, l.front_reach), (0.0001, 0.08, 0.45, 7.0, 300.0, 1.1));
    assert_eq!((l.spray_amount, l.spray_min_px, l.spray_phase_rays), (1.0, 0.62, 60_000));
    assert_eq!(t::AUDIO_SOFT_LIMIT.default_value(), 44);
    assert_eq!((t::AUDIO_CONTRAST.default_value(), t::AUDIO_DEEP_GAIN.default_value(), t::AUDIO_WIND_SCALE.default_value()), (1.5, 0.39, 0.00052));
    let id = store.id_of(&t::STONE_DRY_TIME).expect("registered");
    store.write(id, 120.0, SetBy::User).expect("in range");
    let id = store.id_of(&t::FRONT_REACH).expect("registered");
    assert!(store.write(id, 2.0, SetBy::User).is_err(), "wider than the spread kernel covers is refused");
    store.write(id, 0.8, SetBy::User).expect("in range");
    let s = ShoreSettings::read(&mut store).expect("reads");
    assert_eq!((s.look.dry_time, s.look.front_reach), (120.0, 0.8));
    let frame = ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
    let swell = crate::swell_for(&s, &frame, Vec2::new(1.0, 0.0));
    let mut planner = ShorePlanner::new(swell, 2.4);
    let shape = SeaShape { domain: 72.0, shelf: 2.4, far: 9.9 };
    let input = crate::PlanInput { frame_dt: 1.0 / 60.0, shape, sea_level: 0.0, cells: 128, dx: 72.0 / 128.0, grid_origin: [0.0, 0.0], settings: &s };
    let p = planner.plan(&input).params[0];
    assert_eq!((p.damp_dry, p.front_reach, p.damp_film, p.damp_wet), (120.0, 0.8, 0.08, 0.0001), "the uniform carries the store's values");
}
