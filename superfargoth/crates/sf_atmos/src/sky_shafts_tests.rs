//! Sky shafts instrument (aerial-shadow.md "Sky shafts", FG-13 round 2): the CPU twin of the chain
//! from a cloud deck's shadow to a row of pixels toward a low sun, printed per arm. Not a GPU
//! render: it covers the march ([`march`], 16 jittered samples at `reach · x²`, the history as an
//! exponential mean of frames), the cloud term ([`cloud_term`], the map's edge fade), the mask rule
//! (`total − (1 − V) · key`) and which pixels are masked (sky pixels vs cloud pixels). It does not
//! cover Bevy's LUT resolution, multiple scattering (modelled as one isotropic bounce), the
//! resolve's 3×3 clip, the half-resolution upsample or the real cloud shapes (a hard-edged
//! synthetic deck).
//!
//! The world is flat (y up), the camera at the origin's `cam_h`, the sun toward +x. Single
//! scattering of the sun (Rayleigh + Mie g 0.8, Bevy's Earth constants, Mie × `haze`), sun
//! transmittance by the flat slant column.

#![allow(
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "a measurement instrument over small pixel and cell indices, written in the maths' own names"
)]

use crate::sun_visibility::{cloud_term, jitter, march, mask_cloud_front, March, Medium};

/// Bevy's Earth medium (`sf_sky` `earth()`): Rayleigh scattering (channel mean) and scale height,
/// Mie scattering and absorption at sea level and scale height.
const RAYLEIGH: f32 = (5.802e-6 + 13.558e-6 + 33.1e-6) / 3.0;
const RAYLEIGH_H: f32 = 8000.0;
const MIE_S: f32 = 3.996e-6;
const MIE_A: f32 = 0.444e-6;
const MIE_H: f32 = 1200.0;
const MIE_G: f32 = 0.8;
/// The cloud shadow map's half extent (16 km map), m.
const MAP_HALF: f32 = 8000.0;
/// Where the cloud trace stops (`CloudSettings::far`), m.
const CLOUD_FAR: f32 = 50_000.0;
/// Where the dense integration stops (the air above is thin), m.
const SKY_END: f32 = 100_000.0;

#[derive(Clone, Copy, Debug)]
enum Field {
    /// An overcast deck with one round gap at (x, z) of this radius.
    Gap { x: f32, z: f32, r: f32 },
    /// Round clouds on a jittered grid (cumulus): spacing and radius.
    Cells { spacing: f32, r: f32 },
}

#[derive(Clone, Copy, Debug)]
struct Scene {
    cam_h: f32,
    sun_el_deg: f32,
    base: f32,
    top: f32,
    /// Mie multiplier (weather haze × morning haze).
    haze: f32,
    field: Field,
    /// `CloudLook::shadow_strength`.
    strength: f32,
    /// The cloud underside's radiance, per unit of the sun's irradiance reaching the base.
    underside: f32,
}

fn hash(i: i32, j: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

impl Scene {
    fn sun(&self) -> [f32; 3] {
        let e = self.sun_el_deg.to_radians();
        [e.cos(), e.sin(), 0.0]
    }

    fn cover(&self, x: f32, z: f32) -> bool {
        match self.field {
            Field::Gap { x: gx, z: gz, r } => (x - gx).hypot(z - gz) > r,
            Field::Cells { spacing, r } => {
                let (i, j) = ((x / spacing).floor() as i32, (z / spacing).floor() as i32);
                // The nearest centres of the 3×3 neighbouring cells, each jittered in its cell.
                (-1..=1).any(|di| {
                    (-1..=1).any(|dj| {
                        let (ci, cj) = (i + di, j + dj);
                        let cx = (ci as f32 + 0.2 + 0.6 * hash(ci, cj)) * spacing;
                        let cz = (cj as f32 + 0.2 + 0.6 * hash(cj, ci + 7)) * spacing;
                        (x - cx).hypot(z - cz) < r
                    })
                })
            }
        }
    }

    fn mean_cover(&self) -> f32 {
        match self.field {
            Field::Gap { .. } => 1.0,
            Field::Cells { spacing, r } => (std::f32::consts::PI * r * r / (spacing * spacing)).min(1.0),
        }
    }

    fn scattering(&self, h: f32) -> (f32, f32) {
        let h = h.max(0.0);
        (RAYLEIGH * (-h / RAYLEIGH_H).exp(), MIE_S * self.haze * (-h / MIE_H).exp())
    }

    fn extinction(&self, h: f32) -> f32 {
        let (r, m) = self.scattering(h);
        r + m * (MIE_S + MIE_A) / MIE_S
    }

    /// The sun's transmittance down to height `h` (flat slant column).
    fn sun_t(&self, h: f32) -> f32 {
        let h = h.max(0.0);
        let col = RAYLEIGH * RAYLEIGH_H * (-h / RAYLEIGH_H).exp() + (MIE_S + MIE_A) * self.haze * MIE_H * (-h / MIE_H).exp();
        (-col / self.sun_el_deg.to_radians().sin()).exp()
    }

    /// The shadow map's value at `p` and the sample's edge (`cloud_shadow.wesl`: the column's
    /// transmission, faded to the average from 0.75 of the half extent), then [`cloud_term`].
    fn cloud_vis(&self, p: [f32; 3]) -> f32 {
        let l = self.sun();
        let s = (self.base - p[1]) / l[1];
        let q = [p[0] + l[0] * s, p[2] + l[2] * s];
        let lit = if self.cover(q[0], q[1]) { 1.0 - self.strength } else { 1.0 };
        // Light-plane offset from the camera (camera at x = z = 0, height cam_h).
        let o = [p[0], p[1] - self.cam_h, p[2]];
        let along = o[0] * l[0] + o[1] * l[1];
        let perp = [o[0] - along * l[0], o[1] - along * l[1], o[2]];
        let up_in_plane = (perp[0] * perp[0] + perp[1] * perp[1]).sqrt();
        let edge = up_in_plane.max(perp[2].abs()) / MAP_HALF;
        let average = 1.0 - self.mean_cover() * self.strength * 0.6;
        let f = ((edge - 0.75) / 0.25).clamp(0.0, 1.0);
        let ramp = f * f * (3.0 - 2.0 * f);
        let map = lit + (average - lit) * ramp;
        cloud_term(map, edge, p[1], self.base, self.top, average)
    }
}

fn hg(c: f32, g: f32) -> f32 {
    (1.0 - g * g) / (4.0 * std::f32::consts::PI * (1.0 + g * g - 2.0 * g * c).powf(1.5))
}

fn rayleigh_phase(c: f32) -> f32 {
    3.0 / (16.0 * std::f32::consts::PI) * (1.0 + c * c)
}

/// One pixel's ray: what each arm draws.
#[derive(Clone, Copy, Debug, Default)]
struct Pixel {
    cloud: bool,
    off: f32,
    /// Built before this round: sky pixels masked over `sky_reach` by the 16-sample march; cloud
    /// pixels unmasked.
    on: f32,
    /// As `on` with the exact (dense) visibility: the sampling's share of the loss.
    on_dense: f32,
    /// Cloud pixels too: the haze in front of the cloud masked by a march to the cloud.
    fix: f32,
    /// As `fix` with the sky ray's V (to `sky_reach`) instead of a march to the cloud: the fix as
    /// built (`cloud_composite.wesl`).
    fix_sky_v: f32,
    /// The physical answer of the model: every meter shadowed exactly.
    exact: f32,
}

struct Arms {
    samples: u32,
    sky_reach: f32,
    history: f32,
}

fn temporal_v(scene: &Scene, d: [f32; 3], reach: f32, arms: &Arms, px: [u32; 2]) -> f32 {
    let cam = [0.0, scene.cam_h, 0.0];
    let vis = |t: f32| scene.cloud_vis([cam[0] + d[0] * t, cam[1] + d[1] * t, cam[2] + d[2] * t]);
    let atmo = |t: f32| {
        let h = cam[1] + d[1] * t;
        let (r, m) = scene.scattering(h);
        Medium { scattering: r + m, absorption: scene.extinction(h) - r - m }
    };
    // The resolve's exponential mean over frames (no clip: a still camera and sky).
    let (mut sum, mut wsum, mut w) = (0.0, 0.0, 1.0 - arms.history);
    for frame in 0..64 {
        let m = March { samples: arms.samples, reach, end: reach, fog_start: 0.0, jitter: jitter(px, frame), atmo_scale: 1.0, atmo_remainder: false };
        sum += w * march(&m, vis, atmo, None).0;
        wsum += w;
        w *= arms.history;
    }
    sum / wsum
}

fn pixel(scene: &Scene, el_deg: f32, az_deg: f32, arms: &Arms, px: [u32; 2]) -> Pixel {
    let (e, a) = (el_deg.to_radians(), az_deg.to_radians());
    let d = [e.cos() * a.cos(), e.sin(), e.cos() * a.sin()];
    let l = scene.sun();
    let c = d[0] * l[0] + d[1] * l[1] + d[2] * l[2];
    let cam_h = scene.cam_h;
    let t_base = if d[1] > 0.0 { (scene.base - cam_h) / d[1] } else { f32::INFINITY };
    let cloud = t_base < CLOUD_FAR && scene.cover(d[0] * t_base, d[2] * t_base);
    let end = if cloud { t_base } else { SKY_END };
    // Dense integration: lit key single scattering (to the end, and its first `sky_reach`),
    // shadowed key, multiple scattering (one isotropic bounce), transmittance.
    let n = 4000;
    let dt = end / n as f32;
    let (mut t_view, mut key, mut key_reach, mut key_sh, mut key_sh_reach, mut ms) = (1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut v_reach_w, mut v_reach_s, mut v_end_w, mut v_end_s) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let t = (i as f32 + 0.5) * dt;
        let p = [d[0] * t, cam_h + d[1] * t, d[2] * t];
        let (r, m) = scene.scattering(p[1]);
        let sun = scene.sun_t(p[1]);
        let k = (r * rayleigh_phase(c) + m * hg(c, MIE_G)) * t_view * sun * dt;
        let v = scene.cloud_vis(p);
        key += k;
        key_sh += k * v;
        ms += (r + m) / (4.0 * std::f32::consts::PI) * t_view * sun * dt;
        let wv = (r + m) * t_view * dt;
        if t < arms.sky_reach {
            key_reach += k;
            key_sh_reach += k * v;
            v_reach_w += wv;
            v_reach_s += wv * v;
        }
        v_end_w += wv;
        v_end_s += wv * v;
        t_view *= (-scene.extinction(p[1]) * dt).exp();
    }
    let _ = key_sh_reach;
    let underside = if cloud { scene.underside * scene.sun_t(scene.base) * t_view } else { 0.0 };
    let total = key + ms + underside;
    let mask = |v: f32, k: f32| total - (1.0 - v) * k.min(total);
    let mut p = Pixel { cloud, off: total, exact: key_sh + ms + underside, ..Pixel::default() };
    if cloud {
        p.on = total;
        p.on_dense = total;
        // The composite's cloud-front mask (`mask_cloud_front`, the twin of `cloud_composite.wesl`):
        // an opaque cloud, its colour `total`, the haze in front of it `key + ms`.
        let front = key + ms;
        p.fix = mask_cloud_front(total, 1.0, temporal_v(scene, d, t_base, arms, px), key, front);
        // As built (round 2): the sky ray's own V (to `sky_reach`, through and past the deck).
        p.fix_sky_v = mask_cloud_front(total, 1.0, temporal_v(scene, d, arms.sky_reach, arms, px), key, front);
        let _ = (v_end_w, v_end_s);
    } else {
        p.on = mask(temporal_v(scene, d, arms.sky_reach, arms, px), key_reach);
        p.on_dense = mask(v_reach_s / v_reach_w.max(1e-20), key_reach);
        p.fix = p.on;
        p.fix_sky_v = p.on;
    }
    p
}

/// Structure of a row: the mean absolute step between neighbouring pixels over the mean.
fn structure(v: &[f32]) -> f32 {
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let steps: f32 = v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / (v.len() - 1) as f32;
    steps / mean.max(1e-20)
}

fn row(scene: &Scene, el: f32, arms: &Arms, verbose: bool) -> [f32; 7] {
    let px: Vec<Pixel> = (0..=80).map(|i| pixel(scene, el, -40.0 + i as f32, arms, [i, (el * 10.0) as u32])).collect();
    let get = |f: fn(&Pixel) -> f32| px.iter().map(f).collect::<Vec<f32>>();
    let arms_v = [get(|p| p.off), get(|p| p.on), get(|p| p.on_dense), get(|p| p.fix), get(|p| p.exact), get(|p| p.fix_sky_v)];
    let cloud_share = px.iter().filter(|p| p.cloud).count() as f32 / px.len() as f32;
    if verbose {
        let norm = arms_v[0].iter().copied().fold(f32::MIN, f32::max);
        println!("    az  cloud    off     on  on_dn    fix  exact   (÷ the row's brightest off pixel)");
        for (i, p) in px.iter().enumerate().step_by(2) {
            println!(
                "   {:+4}  {}   {:.3}  {:.3}  {:.3}  {:.3}  {:.3}",
                -40 + i as i32,
                if p.cloud { "C" } else { "." },
                p.off / norm,
                p.on / norm,
                p.on_dense / norm,
                p.fix / norm,
                p.exact / norm
            );
        }
    }
    if let Field::Gap { x, z, .. } = scene.field {
        // The shaft: the row's largest excess over the same arm with the gap closed (the
        // shadowed neighbours at the same pixel).
        let closed = Scene { field: Field::Gap { x, z, r: 0.0 }, ..*scene };
        let shut: Vec<Pixel> = (0..=80).map(|i| pixel(&closed, el, -40.0 + i as f32, arms, [i, (el * 10.0) as u32])).collect();
        let excess = |f: fn(&Pixel) -> f32| px.iter().zip(&shut).map(|(a, b)| f(a) / f(b).max(1e-20) - 1.0).fold(f32::MIN, f32::max);
        return [excess(|p| p.off), excess(|p| p.on), excess(|p| p.on_dense), excess(|p| p.fix), excess(|p| p.exact), cloud_share, excess(|p| p.fix_sky_v)];
    }
    // A field of gaps: each arm's error against the exact answer, and the exact row's structure.
    let exact_mean = arms_v[4].iter().sum::<f32>() / arms_v[4].len() as f32;
    let err = |v: &[f32]| v.iter().zip(&arms_v[4]).map(|(a, b)| (a - b).abs()).sum::<f32>() / v.len() as f32 / exact_mean.max(1e-20);
    [err(&arms_v[0]), err(&arms_v[1]), err(&arms_v[2]), err(&arms_v[3]), structure(&arms_v[4]), cloud_share, err(&arms_v[5])]
}

fn report(name: &str, scene: &Scene, arms: &Arms, rows: &[f32], verbose_el: Option<f32>) -> Vec<[f32; 7]> {
    let metric = if matches!(scene.field, Field::Gap { .. }) { "shaft contrast: max (gap / gap closed) - 1" } else { "error vs exact: mean |arm - exact| / mean exact (exact column: its structure, mean |step| / mean)" };
    println!("{name}: sun {}°, camera {} m, deck {}-{} m, haze ×{}, {metric}", scene.sun_el_deg, scene.cam_h, scene.base, scene.top, scene.haze);
    println!("  el   cloud px   off     on   on_dense  fix   exact  fix_sky_v");
    rows.iter()
        .map(|&el| {
            if verbose_el == Some(el) {
                println!("  row at {el}°:");
            }
            let r = row(scene, el, arms, verbose_el == Some(el));
            println!("  {el:>4}°  {:>5.0} %   {:.3}  {:.3}  {:.3}  {:.3}  {:.3}  {:.3}", r[5] * 100.0, r[0], r[1], r[2], r[3], r[4], r[6]);
            r
        })
        .collect()
}

/// The cloud lab's gap scene ([`sky_shaft_profiles`]).
fn gap_lab() -> Scene {
    Scene {
        cam_h: 300.0,
        sun_el_deg: 8.0,
        base: 1500.0,
        top: 4400.0,
        haze: 34.5,
        field: Field::Gap { x: 12_000.0, z: 3000.0, r: 600.0 },
        strength: 0.9,
        underside: 0.05,
    }
}

/// The fix as built goes through the twin (`mask_cloud_front`) and gives the instrument's recorded
/// round-2 numbers (ledger 2026-12-14): one gap in the overcast deck, the row at 3° above the
/// horizon. Built before the fix: no shaft (0.000); with the cloud-front mask: 0.172 (exact 0.182).
#[test]
fn the_cloud_front_mask_draws_the_gap_shaft() {
    let arms = Arms { samples: 16, sky_reach: 32_000.0, history: 0.9 };
    let r = row(&gap_lab(), 3.0, &arms, false);
    assert!((r[5] - 1.0).abs() < 1e-6, "every pixel of the row is cloud");
    assert!(r[1].abs() < 1e-4, "built before the fix: no shaft on cloud pixels ({})", r[1]);
    assert!((r[6] - 0.172).abs() < 5e-4, "fix_sky_v contrast {} (recorded 0.172)", r[6]);
    assert!((r[4] - 0.182).abs() < 5e-4, "exact contrast {} (recorded 0.182)", r[4]);
}

/// The gap scene and the cumulus scene of the cloud lab (deck 1.5-4.4 km, Cloudy haze × 34.5,
/// camera 300 m, a low sun), arms off / built / built with exact V / cloud pixels masked too /
/// the model's exact answer. Prints; one sanity assertion that the switch changes the row.
#[test]
#[ignore = "measurement: the sky shafts' contrast per arm (FG-13 round 2)"]
fn sky_shaft_profiles() {
    let arms = Arms { samples: 16, sky_reach: 32_000.0, history: 0.9 };
    let lab = gap_lab();
    let gap = report("one gap (12 km toward the sun, 3 km aside, r 600 m)", &lab, &arms, &[1.0, 2.0, 3.0, 4.0, 5.0], Some(3.0));
    assert!((gap[2][0] - gap[2][1]).abs() > 1e-4 || (gap[0][0] - gap[0][1]).abs() > 1e-4, "the switch changes the row");
    let cells = Scene { field: Field::Cells { spacing: 1500.0, r: 600.0 }, ..lab };
    report("cumulus (1.5 km cells, r 600 m, ~50 % cover)", &cells, &arms, &[1.0, 2.0, 3.0, 5.0, 8.0], Some(2.0));
    report("cumulus, big cells (5 km, r 2 km)", &Scene { field: Field::Cells { spacing: 5000.0, r: 2000.0 }, ..lab }, &arms, &[1.0, 2.0, 3.0, 5.0, 8.0], None);
    report("cumulus, clear haze (×1)", &Scene { haze: 1.0, ..cells }, &arms, &[1.0, 2.0, 3.0, 5.0, 8.0], None);
    report("cumulus, sun 15°", &Scene { sun_el_deg: 15.0, ..cells }, &arms, &[1.0, 2.0, 3.0, 5.0, 8.0], None);
    report("cumulus, 64 samples", &cells, &Arms { samples: 64, ..arms }, &[1.0, 2.0, 3.0, 5.0], None);
}
