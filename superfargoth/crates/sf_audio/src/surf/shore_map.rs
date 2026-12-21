//! Signed distance to the waterline from the sand's origin grid: a port of Swash `ShoreMap` in `src/audio/bridge.ts`
//! (`3ff9796`, MIT), verbatim except that the domain size is a parameter (Swash's `DOMAIN` 72 m, `contracts.ts:7`).

const SIZE: usize = 256; // tunables: const (layout: cells per side, matches sf_shore_bevy MAP_SIZE)
/// The shoreline table: mean height per quarter metre of distance, from far out to the dunes.
const BIN: f64 = 0.25;
const NEAREST: f64 = -48.0; // tunables: const (layout: the shoreline table starts here, with BIN and FURTHEST)
const FURTHEST: f64 = 12.0;

/// The signed distance to the waterline, read from the sand's origin grid (`audio/bridge.ts:16-84`).
#[derive(Clone, Debug)]
pub struct ShoreMap {
    distance: Vec<f32>,
    profile: Vec<f64>,
    zero: f64,
    level: f64,
    shift: f64,
    domain: f64,
}

impl ShoreMap {
    /// `origin` holds `width` x `width` pairs, row by row: undisturbed sand height in metres, then distance to the mean
    /// shoreline, positive inland (`audio/bridge.ts:24-46`). `domain` is the grid's side in metres.
    ///
    /// # Panics
    /// When `width` is 0 or `origin` is shorter than `width * width * 2`.
    pub fn new(origin: &[f32], width: usize, domain: f64) -> Self {
        assert!(width > 0 && origin.len() >= width * width * 2, "ShoreMap: expected {width} x {width} texels of two floats");
        let bins = ((FURTHEST - NEAREST) / BIN).round() as usize;
        let mut sum = vec![0.0f64; bins];
        let mut count = vec![0.0f64; bins];
        let mut distance = vec![0.0f32; SIZE * SIZE];
        for j in 0..SIZE {
            let y0 = (j * width) / SIZE;
            let y1 = ((j + 1) * width / SIZE).max(y0 + 1);
            for i in 0..SIZE {
                let x0 = (i * width) / SIZE;
                let x1 = ((i + 1) * width / SIZE).max(x0 + 1);
                let (mut h, mut d, mut n) = (0.0f64, 0.0f64, 0.0f64);
                for y in y0..y1.min(width) {
                    for x in x0..x1.min(width) {
                        let k = (y * width + x) * 2;
                        h += f64::from(origin[k]);
                        d += f64::from(origin[k + 1]);
                        n += 1.0;
                    }
                }
                if n > 0.0 {
                    h /= n;
                    d /= n;
                } else if width > 0 {
                    let k = ((y0.min(width - 1)) * width + x0.min(width - 1)) * 2;
                    h = f64::from(origin[k]);
                    d = f64::from(origin[k + 1]);
                }
                distance[j * SIZE + i] = d as f32;
                if d.is_finite() {
                    let b = ((d - NEAREST) / BIN).floor();
                    if b >= 0.0 && (b as usize) < bins {
                        sum[b as usize] += h;
                        count[b as usize] += 1.0;
                    }
                }
            }
        }
        let profile: Vec<f64> = sum.iter().zip(&count).map(|(s, c)| if *c > 0.0 { s / c } else { f64::NAN }).collect();
        let mut map = Self { distance, profile, zero: 0.0, level: 0.0, shift: 0.0, domain };
        let zero = map.crossing(0.0);
        map.zero = zero;
        map
    }

    /// Metres from (x, z) to the waterline of a calm sea at `level`: positive inland, negative over water.
    pub fn at(&mut self, x: f64, z: f64, level: f64) -> f64 {
        let fx = ((x / self.domain + 0.5) * SIZE as f64 - 0.5).clamp(0.0, SIZE as f64 - 1.001);
        let fz = ((z / self.domain + 0.5) * SIZE as f64 - 0.5).clamp(0.0, SIZE as f64 - 1.001);
        let i = fx.floor() as usize;
        let j = fz.floor() as usize;
        let (u, v) = (fx - i as f64, fz - j as f64);
        let a = j * SIZE + i;
        let d = &self.distance;
        let d = (f64::from(d[a]) * (1.0 - u) + f64::from(d[a + 1]) * u) * (1.0 - v)
            + (f64::from(d[a + SIZE]) * (1.0 - u) + f64::from(d[a + SIZE + 1]) * u) * v;
        if level != self.level {
            self.level = level;
            // A higher sea moves the waterline up the beach; the baked distance is for the calm sea at 0.
            self.shift = if level == 0.0 { 0.0 } else { self.crossing(level) - self.zero };
        }
        d - self.shift
    }

    /// Distance at which the mean profile passes `level`, the crossing closest to the mean shoreline.
    fn crossing(&self, level: f64) -> f64 {
        let p = &self.profile;
        let mut best = 0.0;
        let mut nearest = f64::INFINITY;
        for b in 0..p.len().saturating_sub(1) {
            let lo = p[b] - level;
            let hi = p[b + 1] - level;
            if !(lo <= 0.0 && hi > 0.0) && !(lo >= 0.0 && hi < 0.0) {
                continue;
            }
            let d = NEAREST + (b as f64 + 0.5 + lo / (lo - hi)) * BIN;
            if d.abs() < nearest {
                nearest = d.abs();
                best = d;
            }
        }
        best
    }
}
