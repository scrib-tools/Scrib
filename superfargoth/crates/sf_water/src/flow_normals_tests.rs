//! The river ripples' texture and its two-phase blend (exact maths; no look).
#![allow(clippy::many_single_char_names, clippy::cast_precision_loss, clippy::float_cmp)] // grid sums; exact values

use crate::flow_normals::{FLOW_SEED, FLOW_SLOPE_SIGMAS, FLOW_TEXELS, FlowNormals, correlation, flow_normals, gain, offset, weights};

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
