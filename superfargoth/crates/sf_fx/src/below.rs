//! What floats and rises under water (field `below` of the record [`WATER_KIND`](crate::WATER_KIND); `docs/specs/water-below-life.md`):
//! specks round the eye, the breath of who holds it, the air somebody takes down when they dive in and off their hands and feet as they
//! swim, and the column under a fall. All of them are effects that say `in_water`.
//!
//! [`Diver`] is one body that is in the water. It takes the drawn places of mouth and limbs, so its speeds are taken over
//! [`SAMPLE_S`] at least, as a wading foot's are ([`crate::WadingLimb`]).

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::wade::{PUT_MPS, SAMPLE_S, step_at};
use crate::water::above_0;
use crate::{NOTHING, SpeedStep};

/// What there is to see under water.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Below {
    /// Farther from the eye than this nobody and no fall is looked at, metres.
    #[serde(deserialize_with = "above_0")]
    pub reach_m: f32,
    /// Specks round the eye, in any order: the one with the highest `from_per_m` the water reaches plays.
    #[serde(default)]
    pub drift: Vec<DriftStep>,
    #[serde(default)]
    pub breath: Option<BreathFx>,
    #[serde(default)]
    pub plunge: Option<Plunge>,
    #[serde(default)]
    pub trail: Option<Trail>,
    #[serde(default)]
    pub plume: Option<Plume>,
}

/// One effect round the eye and how murky the water is for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriftStep {
    /// From this murk on: what the water takes of light a metre, the mean of its three colours.
    pub from_per_m: f32,
    /// The id of a `sf.fx.effect` record that follows the eye, or [`NOTHING`].
    pub effect: RecordId,
}

/// Bubbles from the mouth, in short strings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreathFx {
    /// One puff.
    pub effect: RecordId,
    /// Seconds from one string to the next, with full lungs.
    #[serde(deserialize_with = "above_0")]
    pub every_s: f32,
    /// And with none left: between them it goes evenly.
    #[serde(deserialize_with = "above_0")]
    pub empty_every_s: f32,
    /// Puffs of a string, and seconds between them.
    pub puffs: u32,
    #[serde(deserialize_with = "above_0")]
    pub gap_s: f32,
}

/// The air that goes down with who dives in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plunge {
    /// By how fast the mouth goes under.
    pub steps: Vec<SpeedStep>,
    /// An eye that follows only so many seconds later still sees it begin.
    pub waits_s: f32,
    #[serde(deserialize_with = "above_0")]
    pub max_size: f32,
}

/// The air that comes off hands and feet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trail {
    /// Once for so many metres of a limb's way.
    #[serde(deserialize_with = "above_0")]
    pub every_m: f32,
    /// By the limb's own speed.
    pub steps: Vec<SpeedStep>,
    #[serde(deserialize_with = "above_0")]
    pub max_size: f32,
}

/// The air a fall takes down with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plume {
    /// By how fast the water lands; streams that never end, for one metre of lip.
    pub steps: Vec<SpeedStep>,
    #[serde(deserialize_with = "above_0")]
    pub max_size: f32,
    /// A wide fall gives birth to so many times what the file says, never more.
    #[serde(deserialize_with = "above_0")]
    pub max_amount: f32,
}

impl Below {
    /// The effect round an eye in water that takes `per_m` of the light a metre.
    #[must_use]
    pub fn drift(&self, per_m: f32) -> Option<&RecordId> {
        let reached = self.drift.iter().filter(|s| s.from_per_m <= per_m);
        // Of two steps at one murk the effect's name decides, not their place in the file.
        let step = reached.max_by(|a, b| a.from_per_m.total_cmp(&b.from_per_m).then_with(|| a.effect.cmp(&b.effect)))?;
        (step.effect.as_str() != NOTHING).then_some(&step.effect)
    }
}

impl Plume {
    /// The effect under water that lands at `mps`, and its size.
    #[must_use]
    pub fn at(&self, mps: f32) -> Option<(&RecordId, f32)> {
        step_at(&self.steps, mps, self.max_size)
    }
}

/// A body in the water as it is drawn now: world places, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiverNow<'a> {
    pub mouth: [f64; 3],
    /// Hands and feet, in the same order every time.
    pub limbs: &'a [[f64; 3]],
    /// Height of the water over it.
    pub surface: f64,
    /// The share of its breath it has left, 0 to 1. `None`: it needs none, and breathes out nothing.
    pub air: Option<f32>,
}

/// Which part of [`Below`] a cue comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiveKind {
    Breath,
    Plunge,
    Trail,
}

/// One effect asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct DiveCue {
    pub kind: DiveKind,
    pub effect: RecordId,
    pub size: f32,
    /// World, metres.
    pub at: [f64; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct LimbWay {
    at: [f64; 3],
    way: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mouth {
    at: [f64; 3],
    under: bool,
}

/// One body in the water between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diver {
    mouth: Option<Mouth>,
    limbs: Vec<LimbWay>,
    /// Since the last sample, seconds.
    waited: f32,
    /// How much of the way to the next string of puffs is done, 0 to 1.
    drawn: f32,
    /// Puffs left of this string, and seconds to the next.
    puffs: u32,
    next_s: f32,
}

#[allow(clippy::cast_possible_truncation)] // a step's way
fn way(from: [f64; 3], to: [f64; 3]) -> f32 {
    from.iter().zip(to).map(|(a, b)| (b - a) * (b - a)).sum::<f64>().sqrt() as f32
}

impl Diver {
    /// Its first string comes after `first` of the time between two, 0 to 1: so that not all who dive breathe as one.
    #[must_use]
    pub fn new(first: f32) -> Self {
        Self { drawn: 1.0 - first.clamp(0.0, 1.0), ..Self::default() }
    }

    /// What it plays now, into `out`. First seen, put somewhere else or in no known place: only breath.
    pub fn step(&mut self, rules: &Below, now: &DiverNow, dt: f32, out: &mut Vec<DiveCue>) {
        let dt = dt.max(0.0);
        if !now.surface.is_finite() || !now.mouth.iter().chain(now.limbs.iter().flatten()).all(|v| v.is_finite()) {
            self.mouth = None;
            return;
        }
        let under = now.mouth[1] < now.surface;
        self.breathe(rules, now, under, dt, out);
        self.waited += dt;
        if self.mouth.is_some() && self.waited < SAMPLE_S {
            return;
        }
        let dt = std::mem::take(&mut self.waited);
        let last = self.mouth.replace(Mouth { at: now.mouth, under });
        let whole = last.is_some_and(|l| way(l.at, now.mouth) <= PUT_MPS * dt) && self.limbs.len() == now.limbs.len() && dt > 0.0;
        let (Some(last), true) = (last, whole) else {
            self.limbs = now.limbs.iter().map(|at| LimbWay { at: *at, way: 0.0 }).collect();
            return;
        };
        if let Some(plunge) = &rules.plunge
            && under
            && !last.under
        {
            #[allow(clippy::cast_possible_truncation)]
            let down = (last.at[1] - now.mouth[1]) as f32 / dt;
            if let Some((effect, size)) = step_at(&plunge.steps, down, plunge.max_size) {
                out.push(DiveCue { kind: DiveKind::Plunge, effect: effect.clone(), size, at: now.mouth });
            }
        }
        for (limb, at) in self.limbs.iter_mut().zip(now.limbs) {
            let moved = way(limb.at, *at);
            limb.at = *at;
            let Some(trail) = rules.trail.as_ref().filter(|_| at[1] < now.surface) else {
                limb.way = 0.0;
                continue;
            };
            // Slow, it holds no air: only the fast part of its way counts.
            let Some((effect, size)) = step_at(&trail.steps, moved / dt, trail.max_size) else { continue };
            limb.way += moved;
            if limb.way >= trail.every_m {
                limb.way %= trail.every_m;
                out.push(DiveCue { kind: DiveKind::Trail, effect: effect.clone(), size, at: *at });
            }
        }
    }

    fn breathe(&mut self, rules: &Below, now: &DiverNow, under: bool, dt: f32, out: &mut Vec<DiveCue>) {
        let (Some(breath), Some(air), true) = (&rules.breath, now.air, under) else {
            self.puffs = 0;
            return;
        };
        let air = if air.is_finite() { air.clamp(0.0, 1.0) } else { 1.0 };
        self.drawn += dt / (breath.empty_every_s + (breath.every_s - breath.empty_every_s) * air);
        if self.drawn >= 1.0 {
            self.drawn = 0.0;
            (self.puffs, self.next_s) = (breath.puffs, 0.0);
        }
        if self.puffs == 0 {
            return;
        }
        self.next_s -= dt;
        if self.next_s <= 0.0 {
            self.puffs -= 1;
            self.next_s = breath.gap_s;
            if breath.effect.as_str() != NOTHING {
                out.push(DiveCue { kind: DiveKind::Breath, effect: breath.effect.clone(), size: 1.0, at: now.mouth });
            }
        }
    }
}

#[cfg(test)]
#[path = "below_tests.rs"]
mod tests;
