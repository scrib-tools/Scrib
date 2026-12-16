//! The river ripples' texture and its two-phase blend (exact maths; no look).
#![allow(clippy::many_single_char_names, clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::float_cmp)] // grid sums; exact values

use crate::flow_normals::{FLOW_SEED, FLOW_SLOPE_SIGMAS, FLOW_TEXELS, FlowNormals, correlation, current_share, flow_normals, gain, heading, headings, offset, weights};

fn texture() -> FlowNormals {
    flow_normals(FLOW_SEED, FLOW_TEXELS)
}

fn slope(t: &FlowNormals, x: usize, y: usize) -> [f32; 2] {
    let n = t.px as usize;
    let v = t.data[y % n * n + x % n];
    [f32::from(v[0]) / 127.0, f32::from(v[1]) / 127.0]
}

/// Same seed, same bytes; full mip chain; mean slope 0; the encoding's scale; a mask that is neither empty nor full.
#[test]
fn the_texture_is_deterministic_level_and_scaled() {
    let t = texture();
    assert_eq!(t, texture());
    assert_ne!(t.data, flow_normals(FLOW_SEED + 1, FLOW_TEXELS).data);
    assert_eq!((t.px, t.mips), (256, 9));
    assert_eq!(t.data.len(), (0..9).map(|m| (256usize >> m).pow(2)).sum::<usize>());
    let base = &t.data[..256 * 256];
    let n = base.len() as f32;
    for c in 0..2 {
        let mean = base.iter().map(|v| f32::from(v[c]) / 127.0).sum::<f32>() / n;
        let rms = (base.iter().map(|v| (f32::from(v[c]) / 127.0).powi(2)).sum::<f32>() / n).sqrt();
        assert!(mean.abs() < 1.0 / 127.0, "channel {c}: mean slope {mean}");
        assert!((rms * FLOW_SLOPE_SIGMAS - 1.0).abs() < 0.02, "channel {c}: rms {rms}");
    }
    let mask = base.iter().map(|v| f32::from(v[2]) / 127.0).sum::<f32>() / n;
    assert!(base.iter().all(|v| v[2] >= 0) && (0.1..0.5).contains(&mask), "mask mean {mask}");
}

/// The tile's edges meet: the step across them is like any other step inside.
#[test]
fn the_texture_tiles() {
    let t = texture();
    let n = t.px as usize;
    let step = |x: usize, horizontal: bool| -> f32 {
        (0..n)
            .map(|i| {
                let (a, b) = if horizontal { (slope(&t, x, i), slope(&t, x + 1, i)) } else { (slope(&t, i, x), slope(&t, i, x + 1)) };
                (a[0] - b[0]).abs() + (a[1] - b[1]).abs()
            })
            .sum()
    };
    for horizontal in [true, false] {
        let inside = (0..n - 1).map(|x| step(x, horizontal)).fold(0.0, f32::max);
        assert!(step(n - 1, horizontal) <= inside * 1.05, "a seam (horizontal {horizontal})");
    }
}

/// R is the slope along U and G along V of one height: ∂R/∂v = ∂G/∂u (R and G swapped would not agree).
#[test]
fn the_slopes_belong_to_one_height() {
    let t = texture();
    let n = t.px as usize;
    let (mut same, mut size) = (0.0, 0.0);
    for y in 0..n {
        for x in 0..n {
            let dv = slope(&t, x, y + 1)[0] - slope(&t, x, y + n - 1)[0];
            let du = slope(&t, x + 1, y)[1] - slope(&t, x + n - 1, y)[1];
            same += dv * du;
            size += (dv * dv).midpoint(du * du);
        }
    }
    assert!(same / size > 0.95, "{}", same / size);
}

/// [`correlation`] is the pattern's own, along both axes.
#[test]
fn the_correlation_is_the_patterns() {
    let t = texture();
    let n = t.px as usize;
    let measured = |shift: usize| -> f32 {
        let (mut top, mut bottom) = (0.0, 0.0);
        for y in 0..n {
            for x in 0..n {
                let (a, u, v) = (slope(&t, x, y), slope(&t, x + shift, y), slope(&t, x, y + shift));
                top += a[0] * u[0] + a[1] * u[1] + a[0] * v[0] + a[1] * v[1];
                bottom += 2.0 * (a[0] * a[0] + a[1] * a[1]);
            }
        }
        top / bottom
    };
    for shift in [0, 2, 4, 8, 12, 16, 24, 32, 64, 128] {
        // (Beyond the correlation length a random field dips a little under 0.)
        let (m, c) = (measured(shift), correlation(shift as f32 / n as f32));
        println!("separation {:.4} tiles: measured {m:.3}, used {c:.3}", shift as f32 / n as f32);
        assert!((m - c).abs() < 0.2, "{shift} texels: measured {m}, used {c}");
    }
}

/// RF-3: the blend's variance is one patch's at every moment of the cycle, for patches that are alike or not.
#[test]
fn the_gain_keeps_the_contrast_even() {
    for rho in [0.0, 0.3, 1.0] {
        for i in 0..200 {
            let w = weights(i as f32 / 200.0);
            assert!((w[0] + w[1] - 1.0).abs() < 1e-6);
            let variance = (w[0] * w[0] + w[1] * w[1] + 2.0 * w[0] * w[1] * rho) * gain(w, rho).powi(2);
            assert!((variance - 1.0).abs() < 1e-4, "rho {rho}, step {i}: {variance}");
        }
    }
    assert_eq!(weights(0.0), [0.0, 1.0]);
    assert!((gain(weights(0.3), 1.0) - 1.0).abs() < 1e-6, "one patch read twice keeps its contrast");
}

/// RF-3: within a cycle the pattern moves with the water whatever the drift; at a reset it lands elsewhere.
#[test]
fn ripples_move_with_the_water_and_never_replay() {
    let (cycle, speed, dt) = (2.0, 1.3, 0.01);
    for drift in [0.0, 0.7, 1.3] {
        let read = |t: f32| offset(t, (t / cycle).fract(), cycle, speed, drift);
        let carried = (read(0.6) - read(0.6 + dt)) / dt;
        assert!((carried - speed).abs() < 1e-3, "drift {drift}: ripples move at {carried} m/s in a {speed} m/s current");
        // The same moment of two successive cycles.
        let moved = (read(0.6) - read(0.6 + cycle)).abs();
        assert!((moved - drift * cycle).abs() < 1e-4, "drift {drift}: the pattern's middle moved {moved} m");
    }
}

/// The owner's ripples (WA-27): tile, cycle, the pattern's speed over the water's, drift.
const TILE_M: f32 = 20.0;
const CYCLE_S: f32 = 2.0;
const ADVECT: f32 = 4.0;
const DRIFT: f32 = 0.8;
const DIRECTIONS: u32 = 24;

/// The texture between its texels, at `uv` tiles.
fn read(t: &FlowNormals, uv: [f32; 2]) -> [f32; 2] {
    let n = t.px as f32;
    let (x, y) = (uv[0].rem_euclid(1.0) * n - 0.5, uv[1].rem_euclid(1.0) * n - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: i32, dy: i32| slope(t, (x.floor() as i32 + dx).rem_euclid(t.px as i32) as usize, (y.floor() as i32 + dy).rem_euclid(t.px as i32) as usize);
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}

/// The shader's `ripple_layer` (the broad one): the slope across and along a river at ribbon point `at`, m.
fn layer(t: &FlowNormals, at: [f32; 2], time: f32, speed: f32) -> [f32; 2] {
    let phase = (time / CYCLE_S).fract();
    let w = weights(phase);
    let alike = correlation(0.5 * (speed * ADVECT - DRIFT) * CYCLE_S / TILE_M);
    let copy = |p: f32| read(t, [at[0] / TILE_M, (at[1] + offset(time, p, CYCLE_S, speed * ADVECT, DRIFT)) / TILE_M]);
    let (a, b) = (copy(phase), copy((phase + 0.5).fract()));
    std::array::from_fn(|i| gain(w, alike) * (w[0] * a[i] + w[1] * b[i]))
}

/// The shader's `heading_ripples`: the same along direction `k`, at `place` on the water, as a slope along the world's axes.
fn along_heading(t: &FlowNormals, k: u32, place: [f32; 2], time: f32, speed: f32) -> [f32; 2] {
    let (d, start) = heading(k, DIRECTIONS);
    let across = [-d[1], d[0]];
    let at = [place[0] * across[0] + place[1] * across[1] + start[0] * TILE_M, place[0] * d[0] + place[1] * d[1] + start[1] * TILE_M];
    let s = layer(t, at, time, speed);
    [across[0] * s[0] + d[0] * s[1], across[1] * s[0] + d[1] * s[1]]
}

/// A network's ripples where the water runs at `speed` towards `turn` (turns of the circle).
fn ripples(t: &FlowNormals, place: [f32; 2], time: f32, speed: f32, turn: f32) -> [f32; 2] {
    let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
    let mut sum = [0.0; 2];
    for (k, share) in headings([speed * cos, speed * sin], DIRECTIONS) {
        let s = along_heading(t, k, place, time, speed);
        sum = [sum[0] + share * s[0], sum[1] + share * s[1]];
    }
    sum
}

/// Places all over the pattern, no two in step with its texels.
fn places(n: usize) -> impl Iterator<Item = [f32; 2]> {
    (0..n).map(|i| [(i as f32 * 0.754_877_7).fract() * 400.0 - 200.0, (i as f32 * 0.569_840_3).fract() * 400.0 - 200.0])
}

/// RF-6b: where the current lies on one of the directions, the ripples are a straight river's, as its ribbon reads them.
#[test]
fn one_direction_is_the_ribbons_ripples() {
    let t = texture();
    // Towards +x: across is +z, along is +x, the ribbon's own start.
    for (i, p) in places(500).enumerate() {
        let time = i as f32 * 0.0173;
        let river = layer(&t, [p[1], p[0]], time, 0.6);
        let network = ripples(&t, p, time, 0.6, 0.0);
        assert!((network[0] - river[1]).abs() < 1e-5 && (network[1] - river[0]).abs() < 1e-5, "{p:?} at {time}: {network:?}, the ribbon {river:?}");
    }
    for k in 0..DIRECTIONS {
        // (A hair past the direction: the share of the next one is as good as 0.)
        let (sin, cos) = ((k as f32 + 1e-4) / DIRECTIONS as f32 * std::f32::consts::TAU).sin_cos();
        let [(one, a), (two, b)] = headings([3.0 * cos, 3.0 * sin], DIRECTIONS);
        assert_eq!((one, two), (k, (k + 1) % DIRECTIONS));
        assert!((a - 1.0).abs() < 1e-5 && b < 1e-5, "direction {k}: {a} {b}");
    }
}

/// RF-6b: the same contrast whatever way the water runs and whenever one looks.
#[test]
fn the_ripples_contrast_is_even_at_any_angle_and_phase() {
    let t = texture();
    let spread = |turn: f32, time: f32| {
        let n = 20_000;
        (places(n).map(|p| ripples(&t, p, time, 0.6, turn)).map(|s| s[0] * s[0] + s[1] * s[1]).sum::<f32>() / n as f32).sqrt()
    };
    let one = spread(0.0, 1.0);
    let (mut low, mut high) = (f32::MAX, 0.0_f32);
    for i in 0..24 {
        // Off the directions by every share of their step, over the circle and the cycle.
        let (turn, time) = (i as f32 * 0.047, 40.0 + i as f32 * 0.29);
        let r = spread(turn, time) / one;
        (low, high) = (low.min(r), high.max(r));
    }
    println!("contrast over one direction's: {low:.3} to {high:.3}");
    assert!(low > 0.93 && high < 1.07, "{low} to {high}");
    for i in 0..1000 {
        let a = i as f32 / 1000.0 * std::f32::consts::TAU;
        let [(_, a), (_, b)] = headings([a.cos(), a.sin()], DIRECTIONS);
        assert!((a * a + b * b - 1.0).abs() < 1e-5);
    }
}

/// RF-6b: no jump as the current turns through the full circle, past its start too.
#[test]
fn the_ripples_never_jump_as_the_current_turns() {
    let t = texture();
    let step = 1.0 / 72_000.0;
    let mut worst = 0.0_f32;
    for p in places(4) {
        let mut last = ripples(&t, p, 12.3, 0.6, -0.5);
        for i in 1..=72_000 {
            let now = ripples(&t, p, 12.3, 0.6, i as f32 * step - 0.5);
            worst = worst.max((now[0] - last[0]).hypot(now[1] - last[1]));
            last = now;
        }
    }
    // (One step of 24 mixes two slopes within [-1, 1] over 3000 steps of this; a jump would be of order 0.1.)
    println!("largest change in 1/200 of a degree: {worst:.5}");
    assert!(worst < 0.003, "{worst}");
}

/// RF-6b: still water has none of the current's ripples, fast water none of the wind's, the mix an even contrast.
#[test]
fn the_ripples_calm_down_with_the_current() {
    assert_eq!(current_share(0.0, 0.25), [0.0, 1.0]);
    assert_eq!(current_share(0.25, 0.25), [1.0, 0.0]);
    assert_eq!(current_share(9.0, 0.25), [1.0, 0.0]);
    assert!(current_share(0.02, 0.25)[0] < 0.02, "a lake's slow water: {:?}", current_share(0.02, 0.25));
    let mut last = 0.0;
    for i in 0..=100 {
        let [own, wind] = current_share(i as f32 / 400.0, 0.25);
        assert!(own >= last && (own * own + wind * wind - 1.0).abs() < 1e-5);
        last = own;
    }
}
