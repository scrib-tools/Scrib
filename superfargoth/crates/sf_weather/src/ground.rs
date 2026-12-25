//! What the shape of the land does to the patches that drift over it (weather/patches.md "The land"): they grow where the wind
//! climbs a slope, break up behind the ridge, lose strength on their way inland, and fog keeps to the valleys.
//!
//! One number per place, wind and kind of patch, a factor on the patch's weight ([`crate::LivePatch::weight_at`]), kept as bytes
//! for eight winds per square of the raster: the map's shader reads the very same bytes.
//!
//! After Smith and Barstad, "A linear theory of orographic precipitation" (JAS 2004), as PISM has it
//! (`OrographicPrecipitationSerial.cc`): rain follows the rise of the ground along the wind, comes down some way behind it, and
//! is taken away where the air sinks. Theirs is a Fourier transform per wind; here a walk against the wind finds the
//! lowest ground the air came from and the ridge it lies behind, as Winstral's shelter index does (SMRF `maxus`).

use glam::{DVec2, Vec2};

use crate::map::ClimateRaster;
use crate::moving::{GroundEffect, LandScale};

/// Winds a square has a factor for, from +X toward +Z.
pub(crate) const WINDS: usize = 8; // tunables: const (the table's layout; map.wgsl has it too)
/// The byte that means "as it is".
const ONE: f32 = 128.0; // tunables: const (the table's format; map.wgsl has it too)
/// Steps of a walk against the wind.
const STEPS: u32 = 12; // tunables: const (sample count)

/// The factors of every kind of patch over one raster.
#[derive(Debug, PartialEq)]
pub struct GroundTable {
    origin: DVec2,
    cell_m: f64,
    width: i32,
    height: i32,
    /// Kind by kind, square by square (row-major), wind by wind.
    gains: Vec<u8>,
}

impl GroundTable {
    /// `None`: the raster has no heights, or no kind heeds them.
    pub(crate) fn new<'a>(raster: &ClimateRaster, scale: &LandScale, kinds: impl Iterator<Item = &'a GroundEffect> + Clone) -> Option<Self> {
        let land = Land { raster, heights: raster.heights()?, scale };
        if kinds.clone().all(|k| *k == GroundEffect::default()) {
            return None;
        }
        let (w, h) = raster.squares();
        let squares = (w * h) as usize;
        let mut gains = vec![0; squares * WINDS * kinds.clone().count()];
        for i in 0..w * h {
            let p = raster.square_min(i) + 0.5 * raster.cell_m();
            let valley = land.valley(p);
            for wind in 0..WINDS {
                let (climbed, sheltered, inland) = land.against(p, wind);
                for (k, effect) in kinds.clone().enumerate() {
                    let over = 1.0 + effect.climb * climbed - effect.shadow * sheltered + effect.valley * valley;
                    let gain = over.max(0.0) * (1.0 - effect.inland * inland).max(0.0);
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let byte = (gain * ONE).round().clamp(0.0, 255.0) as u8;
                    gains[(k * squares + i as usize) * WINDS + wind] = byte;
                }
            }
        }
        #[allow(clippy::cast_possible_wrap)]
        Some(Self { origin: raster.square_min(0), cell_m: raster.cell_m(), width: w as i32, height: h as i32, gains })
    }

    /// The factor on a patch of kind `kind` at world X, Z `p`, in a wind that blows to `wind` eighths of a turn.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
    pub(crate) fn gain(&self, kind: u32, wind: f32, p: DVec2) -> f32 {
        let l = ((p - self.origin) / self.cell_m - 0.5).as_vec2();
        let last = Vec2::new((self.width - 1) as f32, (self.height - 1) as f32);
        let l = l.clamp(Vec2::ZERO, last);
        let (low, f) = (l.floor().as_ivec2(), l - l.floor());
        let from = wind.floor();
        let turn = wind - from;
        let winds = [from as usize % WINDS, (from as usize + 1) % WINDS];
        let squares = (self.width * self.height) as usize;
        let at = |dx: i32, dz: i32| {
            let (x, z) = ((low.x + dx).min(self.width - 1), (low.y + dz).min(self.height - 1));
            let first = (kind as usize * squares + (x + z * self.width) as usize) * WINDS;
            let [a, b] = winds.map(|w| f32::from(self.gains[first + w]));
            a + (b - a) * turn
        };
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        mix(mix(at(0, 0), at(1, 0), f.x), mix(at(0, 1), at(1, 1), f.x), f.y) / ONE
    }

    /// The table for the resolve pass, four bytes to a word.
    pub fn gpu_words(&self) -> Vec<u32> {
        self.gains.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
    }

    /// Where kind `kind` begins in [`GroundTable::gpu_words`].
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn gpu_first(&self, kind: u32) -> u32 {
        kind * (self.width * self.height) as u32 * (WINDS / 4) as u32
    }
}

/// A direction, radians from +X toward +Z, in eighths of a turn: `0..8`.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn wind_of(angle: f64) -> f32 {
    let turns = (angle / std::f64::consts::TAU).rem_euclid(1.0) as f32 * WINDS as f32;
    // A hair under a whole turn rounds up to it.
    if turns >= WINDS as f32 { 0.0 } else { turns }
}

struct Land<'a> {
    raster: &'a ClimateRaster,
    heights: &'a [f32],
    scale: &'a LandScale,
}

impl Land<'_> {
    /// The height of the square at `p`; `None` past the raster, which is open sea.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
    fn height(&self, p: DVec2) -> Option<f32> {
        let g = ((p - self.raster.square_min(0)) / self.raster.cell_m()).floor().as_ivec2();
        let (w, h) = self.raster.squares();
        ((0..w as i32).contains(&g.x) && (0..h as i32).contains(&g.y)).then(|| self.heights[(g.x + g.y * w as i32) as usize])
    }

    /// Against `wind` from `p`: how far the air has climbed to it, how deep it lies behind a ridge, and how much of
    /// the way in from the sea is land; each 0..1. What is farther off counts less, so nothing ends at a line.
    #[allow(clippy::cast_precision_loss)]
    fn against(&self, p: DVec2, wind: usize) -> (f32, f32, f32) {
        let from = -DVec2::from_angle(wind as f64 / WINDS as f64 * std::f64::consts::TAU);
        let here = self.height(p).unwrap_or(0.0);
        let (mut climbed, mut sheltered, mut dry) = (0.0_f32, 0.0_f32, 0.0);
        for i in 1..=STEPS {
            let part = i as f32 / STEPS as f32;
            let there = self.height(p + from * f64::from(part * self.scale.reach_m)).unwrap_or(0.0);
            let near = 1.0 - (i - 1) as f32 / STEPS as f32;
            climbed = climbed.max((here - there) * near);
            sheltered = sheltered.max((there - here) * near);
            let sea = self.height(p + from * f64::from((part - 0.5 / STEPS as f32) * self.scale.inland_m)).unwrap_or(0.0) <= 0.0;
            dry += if sea { 0.0 } else { 1.0 / STEPS as f32 };
        }
        let full = self.scale.climb_m.max(1.0);
        ((climbed / full).min(1.0), (sheltered / full).min(1.0), dry)
    }

    /// How far `p` lies under the land around it (1: a deep valley) or over it (-1: a summit). The open sea is neither.
    #[allow(clippy::cast_precision_loss)]
    fn valley(&self, p: DVec2) -> f32 {
        let here = self.height(p).unwrap_or(0.0);
        if here <= 0.0 {
            return 0.0;
        }
        let around = (0..2 * WINDS).map(|i| {
            let far = if i % 2 == 0 { 1.0 } else { 0.5 };
            let way = DVec2::from_angle(i as f64 / (2 * WINDS) as f64 * std::f64::consts::TAU);
            self.height(p + way * f64::from(self.scale.valley_reach_m) * far).unwrap_or(0.0)
        });
        ((around.sum::<f32>() / (2 * WINDS) as f32 - here) / self.scale.valley_m.max(1.0)).clamp(-1.0, 1.0)
    }
}
