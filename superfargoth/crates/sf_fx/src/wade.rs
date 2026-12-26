//! What a leg does to the water it goes through (field `wade` of the record [`WATER_KIND`](crate::WATER_KIND)): it splashes as it
//! goes in, throws water ahead of it while it is pushed through, splashes as it comes out and then drips for a while.
//!
//! **How hard** is the limb's own speed, never the water's: a wave that runs over a standing foot is no step, and a foot that carries
//! the body stands still in the water and does nothing. **How large.** Water thrown at `v` rises `v^2 / 2g`, and an effect of size `s`
//! throws at `s` times its file's speeds; so the size a step asks for is `speed / from_mps`, 1 at the speed its file was drawn for.
//!
//! [`WadingLimb`] is one foot. It takes the foot's drawn place, which comes from an animation that far away moves only every other
//! frame, so speeds are taken over [`SAMPLE_S`] at least.

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::NOTHING;
use crate::water::above_0;

/// The shortest time a speed is measured over, seconds.
pub(crate) const SAMPLE_S: f32 = 1.0 / 30.0; // tunables: const (maths: two frames of an animation that is updated every other one)
/// A foot faster than this was put there, m/s.
pub(crate) const PUT_MPS: f32 = 40.0; // tunables: const (maths: a sprinter's foot reaches 20)

/// What legs in water show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wade {
    /// Farther from the eye than this nobody's legs are looked at, metres.
    #[serde(deserialize_with = "above_0")]
    pub reach_m: f32,
    /// A foot goes in.
    pub goes_in: Vec<SpeedStep>,
    /// It is pushed through.
    pub pushes: Push,
    /// It comes out.
    pub comes_out: Vec<SpeedStep>,
    /// And then, if it came out fast enough for `comes_out`.
    #[serde(default)]
    pub drips: Option<Drip>,
    /// No effect is larger than so many times what its file says.
    #[serde(deserialize_with = "above_0")]
    pub max_size: f32,
}

/// One effect and the speed it takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeedStep {
    /// From this speed of the limb on, m/s; at it the effect is as large as its file says.
    #[serde(deserialize_with = "above_0")]
    pub from_mps: f32,
    /// The id of a `sf.fx.effect` record, or [`NOTHING`].
    pub effect: RecordId,
}

/// Water thrown ahead of a leg.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Push {
    /// Once for so many metres of way.
    #[serde(deserialize_with = "above_0")]
    pub every_m: f32,
    /// A foot deeper than this throws nothing up, metres.
    #[serde(deserialize_with = "above_0")]
    pub to_depth_m: f32,
    /// How much it goes up for one metre ahead.
    pub up: f32,
    pub steps: Vec<SpeedStep>,
}

/// Water running off a leg.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drip {
    pub effect: RecordId,
    /// The first ones follow so many seconds after each other, the later ones ever slower.
    #[serde(deserialize_with = "above_0")]
    pub every_s: f32,
    /// Until it is dry, seconds.
    #[serde(deserialize_with = "above_0")]
    pub for_s: f32,
}

/// The effect a limb at `mps` plays, and its size. `None`: nothing.
pub(crate) fn step_at(steps: &[SpeedStep], mps: f32, max_size: f32) -> Option<(&RecordId, f32)> {
    let reached = steps.iter().filter(|s| s.from_mps > 0.0 && s.from_mps <= mps);
    // Of two steps at one speed the effect's name decides, not their place in the file.
    let step = reached.max_by(|a, b| a.from_mps.total_cmp(&b.from_mps).then_with(|| a.effect.cmp(&b.effect)))?;
    (step.effect.as_str() != NOTHING).then(|| (&step.effect, (mps / step.from_mps).min(max_size)))
}

/// One effect asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WadeCue<'a> {
    pub effect: &'a RecordId,
    pub size: f32,
    /// World, metres: at the surface, a drip at the foot.
    pub at: [f64; 3],
    /// Where the effect's +Y points (unit).
    pub dir: [f32; 3],
}

/// A foot as last measured.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    at: [f64; 3],
    wet: bool,
}

/// One foot between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WadingLimb {
    last: Option<Seen>,
    /// Since `last`, seconds.
    waited: f32,
    /// Way under water since the last push, metres.
    pushed: f32,
    /// Seconds out of the water; `None`: not dripping.
    drying: Option<f32>,
    /// Seconds to the next drip.
    drip_in: f32,
}

impl WadingLimb {
    /// The lowest point of the foot is at `at` (world, metres), `surface` the height of the water there. What it plays, at most one
    /// thing. A foot first seen, put somewhere else or in no known place (a number that is none) plays nothing.
    #[allow(clippy::cast_possible_truncation)]
    pub fn step<'a>(&mut self, rules: &'a Wade, at: [f64; 3], surface: Option<f64>, dt: f32) -> Option<WadeCue<'a>> {
        self.waited += dt.max(0.0);
        if self.last.is_some() && self.waited < SAMPLE_S {
            return None;
        }
        let dt = std::mem::take(&mut self.waited);
        if !at.iter().all(|v| v.is_finite()) {
            *self = Self::default();
            return None;
        }
        let surface = surface.filter(|h| h.is_finite());
        let depth = surface.map_or(0.0, |h| (h - at[1]) as f32);
        let wet = depth > 0.0;
        let last = self.last.replace(Seen { at, wet })?;
        let way: [f32; 3] = std::array::from_fn(|i| (at[i] - last.at[i]) as f32);
        let mps = way.iter().map(|v| v * v).sum::<f32>().sqrt() / dt;
        if mps > PUT_MPS {
            *self = Self { last: self.last, ..Self::default() };
            return None;
        }
        // Where the leg cuts the surface; one that came out cut it last where the water still is.
        let top = [at[0], surface.unwrap_or(last.at[1]), at[2]];
        let up = [0.0, 1.0, 0.0];
        let cue = |steps, dir| step_at(steps, mps, rules.max_size).map(|(effect, size)| WadeCue { effect, size, at: top, dir });
        match (last.wet, wet) {
            (false, true) => {
                (self.pushed, self.drying) = (0.0, None);
                cue(&rules.goes_in, up)
            }
            (true, false) => {
                let out = cue(&rules.comes_out, up);
                self.drying = out.is_some().then_some(0.0);
                self.drip_in = rules.drips.as_ref().map_or(0.0, |d| d.every_s);
                out
            }
            (true, true) => {
                let flat = way[0].hypot(way[2]);
                self.pushed += flat;
                if depth > rules.pushes.to_depth_m || self.pushed < rules.pushes.every_m || flat <= 0.0 {
                    return None;
                }
                self.pushed = 0.0;
                let (x, y, z) = (way[0] / flat, rules.pushes.up, way[2] / flat);
                let n = (1.0 + y * y).sqrt();
                cue(&rules.pushes.steps, [x / n, y / n, z / n])
            }
            (false, false) => self.drip(rules.drips.as_ref()?, at, dt),
        }
    }

    fn drip<'a>(&mut self, drips: &'a Drip, at: [f64; 3], dt: f32) -> Option<WadeCue<'a>> {
        let since = self.drying? + dt;
        self.drying = (since < drips.for_s).then_some(since);
        let left = 1.0 - since / drips.for_s;
        self.drip_in -= dt;
        if self.drip_in > 0.0 || left <= 0.0 {
            return None;
        }
        self.drip_in = drips.every_s / left;
        (drips.effect.as_str() != NOTHING).then_some(WadeCue { effect: &drips.effect, size: 1.0, at, dir: [0.0, -1.0, 0.0] })
    }

    /// Nothing is left to follow: dry, and has been.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.drying.is_none() && !self.last.is_some_and(|l| l.wet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Wade {
        let steps = |effect: &str| vec![SpeedStep { from_mps: 1.0, effect: RecordId::new(effect) }];
        Wade {
            reach_m: 30.0,
            goes_in: steps("in"),
            pushes: Push { every_m: 0.25, to_depth_m: 1.0, up: 1.0, steps: steps("push") },
            comes_out: steps("out"),
            drips: Some(Drip { effect: RecordId::new("drip"), every_s: 0.1, for_s: 1.0 }),
            max_size: 2.0,
        }
    }

    /// The foot at `path(t)` for `secs` at `hz`, over water at `level(t)`: what it played, when and how large.
    fn play(path: impl Fn(f64) -> [f64; 3], level: impl Fn(f64) -> Option<f64>, secs: f64, hz: f64) -> Vec<(f64, String, f32, [f32; 3])> {
        let (rules, mut limb, mut out) = (rules(), WadingLimb::default(), Vec::new());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for i in 0..=(secs * hz) as u32 {
            let t = f64::from(i) / hz;
            #[allow(clippy::cast_possible_truncation)]
            if let Some(c) = limb.step(&rules, path(t), level(t), (1.0 / hz) as f32) {
                out.push((t, c.effect.as_str().to_owned(), c.size, c.dir));
            }
        }
        out
    }

    fn names(seen: &[(f64, String, f32, [f32; 3])]) -> Vec<&str> {
        seen.iter().map(|s| s.1.as_str()).collect()
    }

    /// Down at 1.5 m/s into 0.5 m of water, 1 m ahead at 2 m/s, up again, out and still.
    fn stride(t: f64) -> [f64; 3] {
        let x = (2.0 * (t - 0.5)).clamp(0.0, 1.0);
        let down = 0.5 - 1.5 * t.min(0.5);
        [x, if t < 1.0 { down } else { (down + 1.5 * (t - 1.0)).min(0.5) }, 0.0]
    }

    #[test]
    fn a_stride_goes_in_pushes_comes_out_and_drips_dry() {
        let seen = play(stride, |_| Some(0.0), 4.0, 60.0);
        let n = names(&seen);
        assert_eq!((n[0], n.iter().filter(|s| **s == "in").count(), n.iter().filter(|s| **s == "out").count()), ("in", 1, 1), "{seen:?}");
        let pushes: Vec<_> = seen.iter().filter(|s| s.1 == "push").collect();
        assert!((3..=4).contains(&pushes.len()), "one for each 0.25 m of one metre: {seen:?}");
        // 2 m/s, over the 1 m/s of its file; ahead and up alike.
        assert!(pushes.iter().all(|p| (p.2 - 2.0).abs() < 0.15 && p.3[0] > 0.7 && p.3[1] > 0.7), "{pushes:?}");
        assert!((seen[0].2 - 1.5).abs() < 0.1, "1.5 m/s: {}", seen[0].2);
        let drips: Vec<f64> = seen.iter().filter(|s| s.1 == "drip").map(|s| s.0).collect();
        assert!(drips.len() > 3 && drips.windows(3).all(|w| w[2] - w[1] >= w[1] - w[0] - 0.04), "ever slower: {drips:?}");
        assert!(drips.last().unwrap() - drips[0] < 1.0 && n.last() == Some(&"drip"), "dry after a second: {drips:?}");
    }

    #[test]
    fn a_wave_over_a_standing_foot_is_no_step() {
        let seen = play(|_| [0.0; 3], |t| Some(0.4 * (3.0 * t).sin()), 10.0, 60.0);
        assert!(seen.is_empty(), "{seen:?}");
    }

    #[test]
    fn the_frame_rate_changes_nothing_much() {
        let count = |hz| names(&play(stride, |_| Some(0.0), 1.45, hz)).iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let at_60 = count(60.0);
        for hz in [30.0, 144.0, 500.0] {
            let n = count(hz);
            assert!(n.len().abs_diff(at_60.len()) <= 1 && n[0] == "in", "{hz}: {n:?} against {at_60:?}");
        }
    }

    #[test]
    fn deep_slow_put_there_and_first_seen_play_nothing() {
        let run = |y: f64, v: f64| play(move |t| [v * t, y, 0.0], |_| Some(0.0), 2.0, 60.0);
        assert!(run(-1.5, 2.0).is_empty(), "too deep");
        assert!(run(-0.3, 0.5).is_empty(), "too slow");
        assert!(!run(-0.3, 2.0).is_empty());
        let put = play(|t| [0.0, if t < 1.0 { 5.0 } else { -0.3 }, 0.0], |_| Some(0.0), 2.0, 60.0);
        assert!(put.is_empty(), "{put:?}");
        assert!(play(stride, |_| None, 4.0, 60.0).is_empty(), "no water");
        assert!(play(|_| [f64::NAN; 3], |_| Some(0.0), 1.0, 60.0).is_empty());
    }

    #[test]
    fn faster_is_larger_up_to_the_most_and_none_is_silent() {
        let steps = [SpeedStep { from_mps: 1.0, effect: RecordId::new("a") }, SpeedStep { from_mps: 3.0, effect: RecordId::new(NOTHING) }];
        let of = |mps| step_at(&steps, mps, 1.8).map(|(e, s)| (e.as_str().to_owned(), s));
        assert_eq!(of(0.9), None);
        assert_eq!(of(1.5), Some(("a".to_owned(), 1.5)));
        assert_eq!(of(2.5), Some(("a".to_owned(), 1.8)));
        assert_eq!(of(3.5), None, "a step named none is silence");
        assert_eq!(of(f32::NAN), None);
    }
}
