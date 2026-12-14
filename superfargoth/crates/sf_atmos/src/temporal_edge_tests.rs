//! How wide the cloud reconstruction makes a sharp cloud edge (owner 2026-12-14: "blurry / mushed out"; ledger
//! sky-weather 2026-12-14 "cloud contrast diagnosis"). A 1-D twin of `cloud_resolve.wesl` on one row of the
//! half-resolution history: the checkerboard trace (one texel in four fresh per frame, `sub_pixel`), the
//! jittered rays of TAA/DLSS (each frame's history is fetched a jitter difference away, `render.rs:966-971`),
//! the wind step, the bilinear history fetch (`cloud_resolve.wesl:186-215`, every frame, fresh or not), the 3-tap
//! neighbourhood clip (`clip_box`, `clip_toward_center`) and the exponential mix (`accumulate`). The edge is a
//! true step (cloud 1.0, sky 0.25), so the printed 10-90 % width is the reconstruction's own.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::needless_range_loop
)] // a small 1-D measurement twin: indices are tiny

use crate::temporal::{accumulate, clip_box, clip_toward_center, sub_pixel};

#[derive(Clone, Copy)]
struct Arm {
    name: &'static str,
    checker: bool,
    weight: f32,
    gamma: f32,
    jitter: bool,
    /// Half-resolution texels per frame.
    wind: f32,
    /// Standard deviation of a trace sample's march noise.
    noise: f32,
    /// Catmull-Rom history fetch instead of bilinear (UE's TAA history filter; not built in the resolve).
    cubic: bool,
}

fn halton2(mut i: u32) -> f32 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f *= 0.5;
        r += f * (i & 1) as f32;
        i >>= 1;
    }
    r
}

fn hash(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

const N: usize = 160;
const CLOUD: f32 = 1.0;
const SKY: f32 = 0.25;

/// The 10-90 % width of the resolved edge in half-resolution texels: the mean edge-relative profile over the last
/// 128 frames (march noise averages out of it).
fn edge_width(a: Arm) -> f32 {
    // Ray jitter in half-res texels (DLSS's Halton 2 offsets in render pixels, halved).
    let s = |t: u32| if a.jitter { (halton2(t % 32 + 1) - 0.5) * 0.5 } else { 0.0 };
    let edge = |t: u32| 60.3 + a.wind * t as f32;
    let signal = |u: f32, t: u32| if u < edge(t) { CLOUD } else { SKY };
    let mut hist = vec![0.0_f32; N];
    for (i, h) in hist.iter_mut().enumerate() {
        *h = signal(i as f32 + 0.5 + s(0), 0);
    }
    let frames = 640;
    let mut prof = vec![0.0_f32; 256];
    let mut prof_n = vec![0.0_f32; 256];
    for t in 1..frames {
        let sub = sub_pixel(t);
        // This frame's trace: one sample per block (checkerboard: at the block's sub-pixel of this frame).
        let blocks = if a.checker { N / 2 } else { N };
        let trace: Vec<f32> = (0..blocks)
            .map(|b| {
                let u = if a.checker { (2 * b) as f32 + sub[0] as f32 } else { b as f32 } + 0.5 + s(t);
                signal(u, t) + a.noise * (hash(b as u32, t) - 0.5) * 3.46
            })
            .collect();
        let mut out = vec![0.0_f32; N];
        for i in 0..N {
            let b = if a.checker { i / 2 } else { i };
            let fresh = !a.checker || (i % 2 == sub[0] as usize && sub[1] == 0);
            let taps: Vec<f32> = (b.saturating_sub(1)..=(b + 1).min(blocks - 1)).map(|q| trace[q]).collect();
            let n = taps.len() as f32;
            let lo = taps.iter().copied().fold(f32::MAX, f32::min);
            let hi = taps.iter().copied().fold(f32::MIN, f32::max);
            let sum: f32 = taps.iter().sum();
            let sq: f32 = taps.iter().map(|v| v * v).sum();
            let (lo4, hi4) = if a.gamma > 0.0 {
                clip_box([sum; 4], [sq; 4], n, [lo; 4], [hi; 4], a.gamma)
            } else {
                ([lo; 4], [hi; 4])
            };
            // Bilinear history at this ray's world point last frame (`cloud_resolve.wesl` `hpf`).
            let u = i as f32 + 0.5 + s(t);
            let k = u - a.wind - s(t - 1) - 0.5;
            let k0 = k.floor();
            let f = k - k0;
            let at = |q: f32| hist[(q as i32).clamp(0, N as i32 - 1) as usize];
            let h = if a.cubic {
                let w = [
                    f * (-0.5 + f * (1.0 - 0.5 * f)),
                    1.0 + f * f * (-2.5 + 1.5 * f),
                    f * (0.5 + f * (2.0 - 1.5 * f)),
                    f * f * (-0.5 + 0.5 * f),
                ];
                (0..4).map(|j| w[j] * at(k0 - 1.0 + j as f32)).sum()
            } else {
                at(k0) * (1.0 - f) + at(k0 + 1.0) * f
            };
            let h = clip_toward_center([h; 4], lo4, hi4)[0];
            out[i] = if fresh { accumulate(h, trace[b], a.weight) } else { h };
        }
        hist = out;
        if t >= frames - 128 {
            // The edge-relative profile (quarter-texel bins over ±32 texels), so march noise averages out.
            for (i, v) in hist.iter().enumerate() {
                let x = i as f32 + 0.5 + s(t) - edge(t);
                let bin = ((x + 32.0) * 4.0).floor();
                if (0.0..256.0).contains(&bin) {
                    prof[bin as usize] += v;
                    prof_n[bin as usize] += 1.0;
                }
            }
        }
    }
    // Filled bins only (bin centre in texels from the edge, mean value).
    let prof: Vec<(f32, f32)> =
        prof.iter().zip(&prof_n).enumerate().filter(|(_, (_, n))| **n > 0.0).map(|(i, (v, n))| ((i as f32 + 0.5) / 4.0 - 32.0, v / n)).collect();
    // 90 % and 10 % crossings nearest the true edge (x = 0).
    let cross = |p: f32| {
        let l = SKY + (CLOUD - SKY) * p;
        let mut best: Option<f32> = None;
        for w in prof.windows(2) {
            let ((x0, y0), (x1, y1)) = (w[0], w[1]);
            if y0 >= l && y1 < l {
                let x = x0 + (x1 - x0) * (y0 - l) / (y0 - y1);
                if best.is_none_or(|b| x.abs() < b.abs()) {
                    best = Some(x);
                }
            }
        }
        best.unwrap_or(f32::NAN)
    };
    cross(0.1) - cross(0.9)
}

#[test]
#[ignore = "measurement: prints the cloud edge width the reconstruction adds, per arm"]
fn print_cloud_edge_width() {
    let shipped = Arm { name: "shipped (checker, w 0.06, clip 1.5, DLSS jitter)", checker: true, weight: 0.06, gamma: 1.5, jitter: true, wind: 0.0, noise: 0.0, cubic: false };
    let arms = [
        shipped,
        Arm { name: "  + march noise 0.1", noise: 0.1, ..shipped },
        Arm { name: "  + wind 0.03 texel/frame", wind: 0.03, ..shipped },
        Arm { name: "  + noise + wind", noise: 0.1, wind: 0.03, ..shipped },
        Arm { name: "no jitter (still camera, no TAA/DLSS)", jitter: false, ..shipped },
        Arm { name: "  no jitter, camera turning 0.1 texel/frame", jitter: false, wind: 0.1, ..shipped },
        Arm { name: "Catmull-Rom history (not built)", cubic: true, ..shipped },
        Arm { name: "  + noise + wind", cubic: true, noise: 0.1, wind: 0.03, ..shipped },
        Arm { name: "Catmull-Rom + no jitter + noise + wind", cubic: true, jitter: false, noise: 0.1, wind: 0.03, ..shipped },
        Arm { name: "full trace (no checker)", checker: false, ..shipped },
        Arm { name: "full trace + noise + wind", checker: false, noise: 0.1, wind: 0.03, ..shipped },
        Arm { name: "weight 0.25 (checker)", weight: 0.25, ..shipped },
        Arm { name: "weight 0.25 + noise + wind", weight: 0.25, noise: 0.1, wind: 0.03, ..shipped },
        Arm { name: "legacy (w 0.5, min/max)", weight: 0.5, gamma: 0.0, ..shipped },
        Arm { name: "no history (w 1)", weight: 1.0, ..shipped },
    ];
    // Half-res texel -> output pixels at 1440p with DLSS Quality (render 1707 wide, half 853, output 2560).
    let out_px = 2560.0 / 853.0;
    println!("arm | 10-90 % edge width: half-res texels | 1440p output px (DLSS Quality)");
    for a in arms {
        let w = edge_width(a);
        println!("{} | {w:.2} | {:.1}", a.name, w * out_px);
    }
}
