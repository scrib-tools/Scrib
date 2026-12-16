//! The river surface's own ripples (water-bodies.md FL-2, water-river-flow.md RF-3): a tileable texture of ripple
//! slopes and a foam break-up mask that the current carries. The sea's cascades move on their own, so sliding them
//! along a river reads as still water; this pattern is frozen and only the flow moves it.
//!
//! - [`flow_normals`] builds it: a random-phase field with a power-law spectrum on the tile's own harmonics (so it
//!   tiles exactly and its mean slope is 0), slopes taken analytically, the mask the thin crooked lines where a second
//!   field crosses 0 (foam on moving water gathers in strands).
//! - [`weights`], [`correlation`] and [`gain`] blend its two advected copies (Vlachos 2010) at an even contrast: mixing two
//!   different patches lowers it, which reads as a pulse (Sierra Water, `src/water.js` `flowGain`, MIT; here with the
//!   patches' correlation instead of an eased amount, so the contrast is exact at any speed).
//! - [`offset`] is where a phase reads the pattern: carried by the flow within a cycle, around a steady background
//!   drift, so a reset never replays the same ripples (Sierra Water, `src/water.js` `shadeRiver`).
//!
//! - [`headings`] lays the pattern along a current of any direction without ribbon coordinates (RF-6b): turned point by point
//!   it would tear, so it is read along the two nearest of a fixed set of directions. The idea of uniform patches blended into each
//!   other is van Hoesel's ("Tiled Directional Flow", SIGGRAPH 2011 posters; read in Catlike Coding, "Directional Flow"), whose patches are
//!   squares of the map: four reads, a map of the flow, and a visible grid where they mix. Patches here are directions, so nothing has a
//!   place of its own on the water. Two independent Gaussian patterns mixed by `w` lose variance, given back by dividing by
//!   `sqrt(w0² + w1²)` (Heitz & Neyret 2018; formula read in Burley, "On Histogram-Preserving Blending", JCGT 8(4) 2019, eq. 2).
//!   [`current_share`] calms the pattern with the current.
//!
//! The fragment shader's twins are in `sf_water_bevy`'s `water_material.wesl`.

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::spectrum::{gaussian_pair, hash};
use crate::twin::inverse_2d;

/// Texels per side of the texture.
pub const FLOW_TEXELS: u32 = 256; // tunables: const (layout: the finest ripple, `FINEST_TEXELS` texels, is 5 cm on a 6 m tile)
/// The pattern's seed.
pub const FLOW_SEED: u32 = 0x5F10_77A5; // tunables: const (maths: any seed gives the same statistics)
/// Standard deviations of slope the texture's [-1, 1] holds (the rest is clamped: 1 texel in 16 000).
pub const FLOW_SLOPE_SIGMAS: f32 = 4.0; // tunables: const (format: the encoding's range)
/// The longest ripple: this many per tile.
const LONGEST_PER_TILE: f32 = 3.0; // tunables: const (maths: fewer shows the tile's repeat)
/// The shortest ripple, texels.
const FINEST_TEXELS: f32 = 4.0; // tunables: const (maths: twice the Nyquist wavelength, filters cleanly)
/// Height amplitude falls as `k^-SPECTRUM_POWER`: slopes a little stronger in the long ripples.
const SPECTRUM_POWER: f32 = 2.4; // tunables: const (maths: 2 = equal slope variance per octave; ripples' strength is `water.flow.ripple_slope`)
/// Half width of a foam strand, in standard deviations of its field.
const STRAND: f32 = 0.55; // tunables: const (maths: strands over about 40 % of the surface, fading to their edges)
/// Distance (in tiles) over which [`correlation`] falls to 1/e, fitted to the texture ([`flow_normals`]; tested).
pub const FLOW_CORRELATION: f32 = 0.05; // tunables: const (maths: measured on the pattern, checked by a test)

/// The texture: `Rgba8Snorm`, mips after each other from the full size down to 1 × 1.
/// R, G: the slope along U and V over [`FLOW_SLOPE_SIGMAS`] standard deviations; B: the foam mask 0-1; A: 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowNormals {
    pub px: u32,
    pub mips: u32,
    pub data: Vec<[i8; 4]>,
}

/// The pattern of `seed` at `px` texels per side (a power of two).
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::many_single_char_names)] // a texture's small grid
pub fn flow_normals(seed: u32, px: u32) -> FlowNormals {
    let n = px.next_power_of_two().max(16) as usize;
    let fft = FftPlanner::new().plan_fft_inverse(n);
    // Slopes: the two real fields ∂h/∂u and ∂h/∂v packed as one complex transform (hermitian spectra).
    let slopes = field(&*fft, seed, n, |k, h| {
        let i_h = Complex32::new(-h.im, h.re);
        i_h * k[0] + Complex32::new(0.0, 1.0) * i_h * k[1]
    });
    let strands = field(&*fft, hash(seed), n, |_, h| h);
    let rms = |v: &mut dyn Iterator<Item = f32>| (v.map(|x| x * x).sum::<f32>() / (n * n) as f32).sqrt().max(f32::MIN_POSITIVE);
    let (su, sv) = (rms(&mut slopes.iter().map(|c| c.re)), rms(&mut slopes.iter().map(|c| c.im)));
    let sg = rms(&mut strands.iter().map(|c| c.re));
    let mut level: Vec<[f32; 3]> = slopes
        .iter()
        .zip(&strands)
        .map(|(s, g)| {
            let t = (g.re.abs() / (sg * STRAND)).min(1.0);
            [s.re / (su * FLOW_SLOPE_SIGMAS), s.im / (sv * FLOW_SLOPE_SIGMAS), 1.0 - t * t * (3.0 - 2.0 * t)]
        })
        .collect();
    let mut data = Vec::with_capacity(n * n * 4 / 3 + 1);
    let (mut side, mut mips) = (n, 0);
    loop {
        data.extend(level.iter().map(|t| {
            let q = |x: f32| (x.clamp(-1.0, 1.0) * 127.0).round() as i8;
            [q(t[0]), q(t[1]), q(t[2]), 127]
        }));
        mips += 1;
        if side == 1 {
            break;
        }
        let half = side / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let at = |dx: usize, dy: usize| level[(y + dy) * side + x + dx];
                let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
                std::array::from_fn(|j| 0.25 * (a[j] + b[j] + c[j] + d[j]))
            })
            .collect();
        side = half;
    }
    FlowNormals { px: n as u32, mips, data }
}

/// A field on the `n × n` tile: `part(wave vector, height amplitude)` of a random-phase hermitian spectrum,
/// transformed (row-major, V the rows).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_sign_loss, clippy::many_single_char_names)]
fn field(fft: &dyn Fft<f32>, seed: u32, n: usize, part: impl Fn([f32; 2], Complex32) -> Complex32) -> Vec<Complex32> {
    let signed = |i: usize| if i < n / 2 { i as i32 } else { i as i32 - n as i32 };
    let shortest = n as f32 / FINEST_TEXELS;
    let mut spectrum = vec![Complex32::default(); n * n];
    for y in 0..n {
        for x in 0..n {
            let (kx, ky) = (signed(x), signed(y));
            let k = (kx as f32).hypot(ky as f32);
            if !(LONGEST_PER_TILE..=shortest).contains(&k) {
                continue;
            }
            // One deviate per ±k pair, conjugated on the other half: the height is real.
            let half = ky > 0 || (ky == 0 && kx > 0);
            let (hx, hy) = if half { (kx, ky) } else { (-kx, -ky) };
            let g = gaussian_pair(hash(seed ^ ((hx & 0xFFFF) as u32 | ((hy & 0xFFFF) as u32) << 16)));
            let a = k.powf(-SPECTRUM_POWER);
            let h = Complex32::new(g.x * a, if half { g.y * a } else { -g.y * a });
            // (`inverse_2d` hands the axes back swapped.)
            spectrum[x * n + y] = part([kx as f32, ky as f32], h);
        }
    }
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    inverse_2d(fft, &mut spectrum, &mut scratch, n);
    spectrum
}

/// The two copies' shares at cycle position `phase` of the first (the second runs half a cycle off): 0 where a
/// copy resets, smooth, summing to 1.
#[must_use]
pub fn weights(phase: f32) -> [f32; 2] {
    let p = phase - phase.floor();
    let x = 1.0 - (1.0 - 2.0 * p).abs();
    let a = x * x * (3.0 - 2.0 * x);
    [a, 1.0 - a]
}

/// How alike two patches of the pattern `separation` tiles apart are: 1 the same patch, 0 independent.
#[must_use]
pub fn correlation(separation: f32) -> f32 {
    (-separation.abs() / FLOW_CORRELATION).exp()
}

/// The contrast that blending two patches with `w` ([`weights`]) and `correlation` takes away, as a factor to
/// give it back: the blend keeps one patch's variance at every moment of the cycle.
#[must_use]
pub fn gain(w: [f32; 2], correlation: f32) -> f32 {
    (w[0] * w[0] + w[1] * w[1] + 2.0 * w[0] * w[1] * correlation).max(0.25).sqrt().recip()
}

/// Where a copy at `phase` (0-1 of its cycle) reads the pattern, as an offset (m) from the point along one axis:
/// the pattern moves downstream at `speed` within the cycle, while its middle moves at `drift`.
#[must_use]
pub fn offset(time: f32, phase: f32, cycle: f32, speed: f32, drift: f32) -> f32 {
    -drift * time - (speed - drift) * cycle * (phase - 0.5)
}

/// The two of `count` directions (evenly round the circle, 0 along `[1, 0]`) next to a current towards `flow` (any length), and
/// each one's share of the slopes: the squares sum to 1, so two independent patterns keep one's contrast; a direction's share is 0,
/// and leaves 0 smoothly, where the pair changes.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few directions
pub fn headings(flow: [f32; 2], count: u32) -> [(u32, f32); 2] {
    let count = count.max(1);
    let turn = flow[1].atan2(flow[0]) / std::f32::consts::TAU;
    let t = (turn - turn.floor()) * count as f32;
    let past = t - t.floor();
    let second = past * past * (3.0 - 2.0 * past);
    let first = 1.0 - second;
    let gain = (first * first + second * second).sqrt().recip();
    let k = t.floor() as u32 % count;
    [(k, first * gain), ((k + 1) % count, second * gain)]
}

/// Direction `k` of `count`: its unit vector, and where its pattern starts (tiles across and along it). Neighbours start far apart
/// (the R2 sequence, Roberts 2018), so their patterns are independent; direction 0 starts at 0.
#[must_use]
#[allow(clippy::cast_precision_loss)] // a few directions
pub fn heading(k: u32, count: u32) -> ([f32; 2], [f32; 2]) {
    let k = k as f32;
    let (sin, cos) = (std::f32::consts::TAU * k / count.max(1) as f32).sin_cos();
    ([cos, sin], [(k * 0.754_877_7).fract(), (k * 0.569_840_3).fract()])
}

/// How much of the surface's slopes is the current's at `speed`, and how much the wind's: none of the current's on still water, all
/// of it from `full` on. The squares sum to 1.
#[must_use]
pub fn current_share(speed: f32, full: f32) -> [f32; 2] {
    let x = (speed / full.max(1e-3)).clamp(0.0, 1.0);
    let own = x * x * (3.0 - 2.0 * x);
    [own, (1.0 - own * own).max(0.0).sqrt()]
}
