//! Stands for the host's particle effects (spec `docs/specs/test-levels.md`, "Effects"): every effect the host has loaded
//! gets one, in rows, so the level names none and one more effect is one more stand.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// A box per loaded effect, `per_row` in a row from the left, each row behind the last and higher. All are played again every
/// `every_s` seconds; one that never ends by itself plays the first half of that time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectStands {
    /// Middle of the front row, on the ground; the other rows are behind it, toward -z.
    #[serde(default)]
    pub at: Vec3,
    #[serde(default = "per_row")]
    pub per_row: u32,
    /// Metres from middle to middle: along a row, from row to row.
    #[serde(default = "spacing")]
    pub spacing: Vec2,
    /// A stand of the front row, metres.
    #[serde(default = "size")]
    pub size: Vec3,
    /// How much higher each row is than the one before it, metres.
    #[serde(default = "rise")]
    pub rise: f32,
    /// How far over its stand an effect plays, metres.
    #[serde(default = "lift")]
    pub lift: f32,
    /// Seconds from one play to the next.
    #[serde(default = "every_s")]
    pub every_s: f32,
    /// How fast an effect that needs a way to go is carried, m/s.
    #[serde(default = "speed")]
    pub speed: f32,
    /// Radius of the upright circle it is carried on, metres.
    #[serde(default = "circle")]
    pub circle: f32,
}

// tunables: const (format defaults, here and below; the level file sets its own)
fn per_row() -> u32 {
    5
}

fn spacing() -> Vec2 {
    Vec2::splat(3.0)
}

fn size() -> Vec3 {
    Vec3::splat(0.8)
}

fn rise() -> f32 {
    1.2
}

fn lift() -> f32 {
    0.3
}

fn every_s() -> f32 {
    2.5
}

fn speed() -> f32 {
    4.0
}

fn circle() -> f32 {
    0.7
}

impl EffectStands {
    /// Stand `i`: the middle of its foot, and its size.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // a few stands
    pub fn stand(&self, i: usize) -> (Vec3, Vec3) {
        let per_row = self.per_row.max(1) as usize;
        let (column, row) = ((i % per_row) as f32, (i / per_row) as f32);
        let foot = self.at + Vec3::new((column - 0.5 * (per_row as f32 - 1.0)) * self.spacing.x, 0.0, -row * self.spacing.y);
        (foot, self.size + Vec3::Y * row * self.rise)
    }

    /// Where stand `i`'s effect plays.
    #[must_use]
    pub fn place(&self, i: usize) -> Vec3 {
        let (foot, size) = self.stand(i);
        foot + Vec3::Y * (size.y + self.lift)
    }

    /// How far from its [`Self::place`] an effect is `t` seconds after it was carried off: round an upright circle that stands on
    /// the place, seen from the front.
    #[must_use]
    pub fn way(&self, t: f32) -> Vec3 {
        let (sin, cos) = (self.speed * t / self.circle).sin_cos();
        self.circle * Vec3::new(sin, 1.0 - cos, 0.0)
    }

    pub(crate) fn problem(&self) -> Option<String> {
        let positive = |v: f32| v.is_finite() && v > 0.0;
        if !(1..=64).contains(&self.per_row) {
            Some(format!("effects: per_row {} outside 1..=64", self.per_row))
        } else if ![self.size.x, self.size.y, self.size.z, self.every_s, self.speed, self.circle].into_iter().all(positive) {
            Some("effects: size, every_s, speed and circle must be > 0".into())
        } else if !(self.at.is_finite() && self.rise.is_finite() && self.rise >= 0.0 && self.lift.is_finite() && self.lift >= 0.0) {
            Some("effects: at must be finite, rise and lift 0 or more".into())
        } else if !(self.spacing.is_finite() && self.spacing.x > self.size.x && self.spacing.y > self.size.z) {
            Some("effects: spacing must be wider than a stand".into())
        } else {
            None
        }
    }
}

/// An effect that burns on in the level: a torch, a chimney's smoke; or a field of the same ([`Self::copies`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandingEffect {
    /// The host's name of it; with [`Self::as_model`] one of the emitters the host keeps beside the level.
    pub effect: String,
    pub at: Vec3,
    /// Its size against its file's.
    #[serde(default = "one")]
    pub size: f32,
    /// Played the way the emitters inside the host's own models are, to compare the two.
    #[serde(default)]
    pub as_model: bool,
    /// How many along x and along -z, `apart` metres from each other; `at` is the first.
    #[serde(default = "single")]
    pub copies: (u32, u32),
    #[serde(default = "apart")]
    pub apart: f32,
    /// A lamp in it that reaches so many metres (each copy its own); 0: none.
    #[serde(default)]
    pub lamp_m: f32,
}

impl StandingEffect {
    /// Where each copy is.
    pub fn places(&self) -> impl Iterator<Item = Vec3> + '_ {
        let step = |i: u32| f32::from(u16::try_from(i).unwrap_or(u16::MAX)) * self.apart;
        (0..self.copies.1).flat_map(move |z| (0..self.copies.0).map(move |x| self.at + Vec3::new(step(x), 0.0, -step(z))))
    }

    pub(crate) fn problem(&self) -> Option<String> {
        let positive = |v: f32| v.is_finite() && v > 0.0;
        let named = |what: &str| Some(format!("standing {:?}: {what}", self.effect));
        if self.effect.trim().is_empty() {
            named("no effect")
        } else if !self.at.is_finite() || ![self.size, self.apart].into_iter().all(positive) || !self.lamp_m.is_finite() || self.lamp_m < 0.0 {
            named("at must be finite, size and apart > 0, lamp_m 0 or more")
        } else if !(1..=64).contains(&self.copies.0) || !(1..=64).contains(&self.copies.1) {
            named("copies outside 1..=64")
        } else {
            None
        }
    }
}

fn one() -> f32 {
    1.0
}

fn single() -> (u32, u32) {
    (1, 1)
}

fn apart() -> f32 {
    2.0
}
