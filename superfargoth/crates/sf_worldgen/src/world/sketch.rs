//! The recipe's drawing as fields: pure functions of a point and the seed, so any grid sees the same coast.

use super::WorldValues;
use super::recipe::{Bed, RegionLook, Trough, WorldRecipe};
use crate::perturb::value_noise;

/// Signed distance to a closed outline, m: above 0 inside.
fn inside_m(poly: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let (mut d2, mut inside) = (f64::INFINITY, false);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        d2 = d2.min(segment(a, b, p).0);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    if inside { d2.sqrt() } else { -d2.sqrt() }
}

/// Squared distance from `p` to the segment and where along it (0..1).
fn segment(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> (f64, f64) {
    let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = vx * vx + vy * vy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (dx, dy) = (p[0] - a[0] - t * vx, p[1] - a[1] - t * vy);
    (dx * dx + dy * dy, t)
}

pub(super) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The drawing.
pub struct Sketch<'a> {
    pub recipe: &'a WorldRecipe,
    pub v: &'a WorldValues,
    pub seed: u64,
}

impl Sketch<'_> {
    /// `p` moved by three octaves of noise, so no drawn line stays straight.
    fn warped(&self, p: [f64; 2], amp: f64, wave: f64, salt: u64) -> [f64; 2] {
        let mut q = p;
        for o in 0..3u32 {
            let k = 0.5f64.powi(o as i32);
            let s = self.seed ^ (salt + u64::from(o) * 2);
            q[0] += amp * k * value_noise(p, wave * k, s);
            q[1] += amp * k * value_noise(p, wave * k, s + 1);
        }
        q
    }

    /// Share of every region at `p` in paint order (last on top), and the region that holds it (0 = none, else index + 1).
    pub fn paint(&self, p: [f64; 2], mut f: impl FnMut(&RegionLook, f64)) -> u8 {
        let q = self.warped(p, self.v.region_warp_m, self.v.region_wave_m, 0x100);
        let mut hold = 0;
        for (i, r) in self.recipe.region.iter().enumerate() {
            let d = inside_m(&r.polygon, q);
            let w = smooth(d / r.blend_m.max(1e-6) + 0.5);
            if w > 0.0 {
                f(&r.look, w);
            }
            if w >= 0.5 {
                hold = (i + 1) as u8;
            }
        }
        hold
    }

    /// Extra uplift of the ridge lines at `p`, as a share of the ground's own.
    pub fn ridge_gain(&self, p: [f64; 2]) -> f64 {
        let q = self.warped(p, self.v.region_warp_m, self.v.region_wave_m, 0x200);
        let gain = |r: &super::recipe::Ridge| {
            let d2 = r.points.windows(2).map(|s| segment(s[0], s[1], q).0).fold(f64::INFINITY, f64::min);
            r.gain * (-d2 / (r.width_m * r.width_m)).exp()
        };
        self.recipe.ridge.iter().map(gain).sum()
    }

    /// Ground the sea lies on at `p`, m; `None` on land. A trough whose floor is under the sea is sea too.
    pub fn sea_bed_m(&self, p: [f64; 2]) -> Option<f64> {
        let sea = self.recipe.sea_level_m;
        let q = self.warped(p, self.v.coast_warp_m, self.v.coast_wave_m, 0x300);
        let d = self.recipe.coast.sea.iter().map(|s| inside_m(s, q)).fold(f64::NEG_INFINITY, f64::max);
        let open = (d > 0.0).then(|| sea - 0.5 - self.v.shelf_depth_m * (1.0 - (-d / self.v.shelf_width_m).exp()));
        let t = self.trough_m(p);
        match (open, t < sea - 0.5) {
            (Some(z), true) => Some(z.min(t)),
            (None, true) => Some(t),
            (z, false) => z,
        }
    }

    /// The trough surface at `p`, m (infinite far from every trough): `floor + wall (d / W)^b`.
    pub fn trough_m(&self, p: [f64; 2]) -> f64 {
        self.recipe.trough.iter().enumerate().map(|(i, t)| self.one_trough(i, t, p)).fold(f64::INFINITY, f64::min)
    }

    fn one_trough(&self, i: usize, t: &Trough, p: [f64; 2]) -> f64 {
        let widest = t.points.iter().map(|p| p[3]).fold(0.0, f64::max);
        let salt = 0x400 + 16 * i as u64;
        let q = self.warped(p, self.v.trough_wobble * widest, 4.0 * widest, salt);
        let mut best = (f64::INFINITY, 0.0, 1.0);
        for s in t.points.windows(2) {
            let (d2, k) = segment([s[0][0], s[0][1]], [s[1][0], s[1][1]], q);
            let at = |c: usize| s[0][c] + (s[1][c] - s[0][c]) * k;
            // The nearest wall relative to its own width wins, so a wide reach does not swallow a narrow one.
            let rel = d2.sqrt() / at(3);
            if rel < best.0 {
                best = (rel, at(2), at(3));
            }
        }
        let (rel, floor, half) = best;
        if rel > 4.0 {
            return f64::INFINITY;
        }
        let bars = self.v.trough_bar_m * value_noise(p, 4.0 * half, self.seed ^ (salt + 9));
        floor + bars + t.wall_m * rel.powf(t.exponent.unwrap_or(self.v.trough_exponent))
    }

    /// `h` after the hard beds: a monotone map of the height, so ground keeps its order. With `run = bed_run x cliff`:
    /// ground within `run` under the bed's top falls `cliff` instead, what lies under it is let down and joins again
    /// over `bed_fade x cliff`, and the first `cliff` of ground above the top is pressed flat.
    pub fn bedded_m(&self, p: [f64; 2], mut h: f64) -> f64 {
        let sea = self.recipe.sea_level_m;
        for (i, b) in self.recipe.bed.iter().enumerate() {
            let Bed { top_m, cliff_m, dip_deg, dip_azimuth_deg, .. } = *b;
            let (s, c) = dip_azimuth_deg.to_radians().sin_cos();
            let bend = self.v.bed_warp_m * value_noise(p, self.v.bed_wave_m, self.seed ^ (0x800 + i as u64));
            let top = top_m + bend - dip_deg.to_radians().tan() * (p[0] * s + p[1] * c);
            let run = self.v.bed_run * cliff_m;
            let under = top - h;
            let drop = if under < 0.0 {
                self.v.bed_flat * (-under).min(cliff_m)
            } else if under < run {
                under * (cliff_m / run - 1.0)
            } else {
                (cliff_m - run) * (1.0 - (under - run) / (self.v.bed_fade * cliff_m)).max(0.0)
            };
            // Never under this share of its own height, so dry ground stays dry and keeps its order beside the sea too
            // (the larger of two monotone maps is monotone).
            if h > sea {
                h = (h - drop).max(sea + (1.0 - self.v.bed_flat) * (h - sea));
            }
        }
        h
    }
}
