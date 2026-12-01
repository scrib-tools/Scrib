//! Per-phase play rate (AN34, combat.md "Moveset sheet" per-phase rate): a monotone
//! piecewise-linear map between **move time** (the action clock, what windows and the fixed tick see) and **clip time**
//! (the slot chain's own seconds: root tracks, slot progress). Each phase starts at a clip time and plays at its own
//! rate (clip s per move s), so an attack can hurry its wind-up and keep its strike, the way shipped action games
//! retime one take per phase instead of authoring a new clip.
//!
//! One phase is the old scalar `rate`, computed the same way (`m * rate`, `clip / rate`), bit for bit. `Copy`, fixed
//! capacity ([`MAX_PHASES`]): it lives inside [`crate::Owner::Clip`]. Authored (serde) as the phase list
//! `[(clip_start_s, rate), ...]`, the first at 0.

use serde::{Deserialize, Serialize};

use crate::ids::ClockTime;

/// Phases a warp holds (a capacity: a keyed swing uses four, anticipation, charge, strike, recovery).
// tunables: const (capacity of a Copy array inside Owner::Clip, not a feel or cost knob)
pub const MAX_PHASES: usize = 8;

/// Move time <-> clip time, piecewise linear and increasing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<(f32, f32)>", into = "Vec<(f32, f32)>")]
pub struct TimeWarp {
    n: u8,
    /// `(move start s, clip start s, rate)`; the last phase runs on past the end.
    segs: [(f32, f32, f32); MAX_PHASES],
}

impl Default for TimeWarp {
    fn default() -> Self {
        Self::uniform(1.0)
    }
}

impl TimeWarp {
    /// One rate throughout (the old scalar `rate`).
    pub const fn uniform(rate: f32) -> Self {
        let mut segs = [(0.0, 0.0, 1.0); MAX_PHASES];
        segs[0].2 = rate;
        Self { n: 1, segs }
    }

    /// From phases `(clip start s, rate)`, each rate x `scale` (a sheet's move `rate`). Empty = [`Self::uniform`]
    /// (`scale`).
    ///
    /// # Errors
    /// The first phase doesn't start at 0, starts don't increase, a rate (after `scale`) isn't finite and > 0, or
    /// more than [`MAX_PHASES`] phases.
    pub fn from_phases(phases: &[(f32, f32)], scale: f32) -> Result<Self, String> {
        if phases.is_empty() {
            let w = Self::uniform(scale);
            return if w.is_valid() { Ok(w) } else { Err(format!("rate {scale} must be finite and > 0")) };
        }
        if phases.len() > MAX_PHASES {
            return Err(format!("{} phases, at most {MAX_PHASES}", phases.len()));
        }
        if phases[0].0.abs() > 0.0 {
            return Err(format!("the first phase starts at clip {} s, not 0", phases[0].0));
        }
        let mut w = Self { n: 0, segs: [(0.0, 0.0, 1.0); MAX_PHASES] };
        let mut move_t = 0.0_f32;
        for (i, &(clip, rate)) in phases.iter().enumerate() {
            let r = rate * scale;
            if !(r.is_finite() && r > 0.0 && clip.is_finite()) {
                return Err(format!("phase {i}: rate {rate} x {scale} must be finite and > 0"));
            }
            if i > 0 {
                let (m0, c0, r0) = w.segs[i - 1];
                if clip <= c0 {
                    return Err(format!("phase {i} starts at clip {clip} s, not after {c0} s"));
                }
                move_t = m0 + (clip - c0) / r0;
            }
            w.segs[i] = (move_t, clip, r);
            w.n += 1;
        }
        Ok(w)
    }

    /// The phases as authored: `(clip start s, rate)`, rates after the scale.
    pub fn phases(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.segs[..usize::from(self.n)].iter().map(|&(_, c, r)| (c, r))
    }

    /// One phase (the old scalar rate path).
    pub const fn is_uniform(&self) -> bool {
        self.n == 1
    }

    /// The first phase's rate (the move's rate when uniform).
    pub const fn first_rate(&self) -> f32 {
        self.segs[0].2
    }

    /// At least one phase, every rate finite and > 0, starts increasing.
    pub fn is_valid(&self) -> bool {
        let segs = &self.segs[..usize::from(self.n)];
        !segs.is_empty()
            && segs.iter().all(|&(m, c, r)| r.is_finite() && r > 0.0 && m.is_finite() && c.is_finite())
            && segs.windows(2).all(|p| p[1].0 > p[0].0 && p[1].1 > p[0].1)
    }

    /// The index of the phase holding `t`, by move time (`of_clip` false) or clip time.
    fn seg_at(&self, t: f32, of_clip: bool) -> usize {
        let n = usize::from(self.n).max(1);
        (1..n).rev().find(|&i| if of_clip { self.segs[i].1 <= t } else { self.segs[i].0 <= t }).unwrap_or(0)
    }

    /// Clip seconds at move second `m`.
    pub fn clip_at(&self, m: f32) -> f32 {
        let (ms, cs, r) = self.segs[self.seg_at(m, false)];
        cs + (m - ms) * r
    }

    /// Move seconds at clip second `c`.
    pub fn move_at(&self, c: f32) -> f32 {
        let (ms, cs, r) = self.segs[self.seg_at(c, true)];
        ms + (c - cs) / r
    }

    /// Move seconds a clip span `clip_start .. clip_start + clip_len` takes (inside one phase: `clip_len / rate`).
    pub fn move_len(&self, clip_start: f32, clip_len: f32) -> f32 {
        let i = self.seg_at(clip_start, true);
        if i == self.seg_at(clip_start + clip_len, true) {
            clip_len / self.segs[i].2
        } else {
            self.move_at(clip_start + clip_len) - self.move_at(clip_start)
        }
    }

    /// Clip seconds between move times `a` and `b` (inside one phase: `(b - a) * rate`, the difference taken on the
    /// integer clock first).
    pub fn clip_span(&self, a: ClockTime, b: ClockTime) -> f32 {
        let i = self.seg_at(a.secs(), false);
        if i == self.seg_at(b.secs(), false) {
            ClockTime(b.0.saturating_sub(a.0)).secs() * self.segs[i].2
        } else {
            self.clip_at(b.secs()) - self.clip_at(a.secs())
        }
    }
}

impl TryFrom<Vec<(f32, f32)>> for TimeWarp {
    type Error = String;

    fn try_from(phases: Vec<(f32, f32)>) -> Result<Self, String> {
        Self::from_phases(&phases, 1.0)
    }
}

impl From<TimeWarp> for Vec<(f32, f32)> {
    fn from(w: TimeWarp) -> Self {
        w.phases().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_phase_is_the_old_scalar_rate_bit_for_bit() {
        for rate in [1.0_f32, 1.6, 0.75, 1.3] {
            let w = TimeWarp::uniform(rate);
            for m in [0.0_f32, 0.016_666, 0.37, 1.234_5, 2.0] {
                assert_eq!(w.clip_at(m).to_bits(), (m * rate).to_bits(), "clip_at {m} at {rate}");
            }
            for (start, len) in [(0.0_f32, 0.37_f32), (0.37, 0.5), (1.1, 0.77)] {
                assert_eq!(w.move_len(start, len).to_bits(), (len / rate).to_bits());
            }
            let (a, b) = (ClockTime(12_345), ClockTime(40_000));
            assert_eq!(w.clip_span(a, b).to_bits(), (ClockTime(b.0 - a.0).secs() * rate).to_bits());
            assert_eq!(TimeWarp::from_phases(&[], rate).unwrap(), w);
        }
    }

    /// A four-phase swing (keys at 0.333, 0.467, 0.8 s): wind-up 1.2 from 0, charge 1.5, strike 1.5, recovery 1.0
    /// from the hit.
    fn slash() -> TimeWarp {
        TimeWarp::from_phases(&[(0.0, 1.2), (0.333, 1.5), (0.467, 1.5), (0.8, 1.0)], 1.0).unwrap()
    }

    #[test]
    fn phases_map_each_key_at_its_own_rate() {
        let w = slash();
        assert!((w.move_at(0.333) - 0.333 / 1.2).abs() < 1e-6);
        assert!((w.move_at(0.8) - 0.589).abs() < 5e-4, "{}", w.move_at(0.8));
        // Past the last phase: rate 1.
        assert!((w.move_at(1.0) - (w.move_at(0.8) + 0.2)).abs() < 1e-6);
        // A sheet rate scales every phase.
        let fast = TimeWarp::from_phases(&[(0.0, 1.2), (0.333, 1.5), (0.467, 1.5), (0.8, 1.0)], 2.0).unwrap();
        assert!((fast.move_at(0.8) - w.move_at(0.8) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn move_and_clip_time_round_trip_within_one_clock_unit() {
        let w = slash();
        for i in 0..=2000_u16 {
            let c = f32::from(i) * 0.001;
            let back = w.clip_at(ClockTime::from_secs(w.move_at(c)).secs());
            // One ClockTime unit of move time is at most 1.5 units of clip time here.
            assert!((back - c).abs() <= 1.5 / 60_000.0 + 1e-6, "clip {c} -> {back}");
            let m = f32::from(i) * 0.0007;
            assert!((w.move_at(w.clip_at(m)) - m).abs() < 1e-5, "move {m}");
        }
        // Spans across phases sum to the move times of their ends.
        assert!((w.move_len(0.2, 0.7) - (w.move_at(0.9) - w.move_at(0.2))).abs() < 1e-6);
        let (a, b) = (ClockTime::from_secs(0.1), ClockTime::from_secs(0.5));
        assert!((w.clip_span(a, b) - (w.clip_at(b.secs()) - w.clip_at(a.secs()))).abs() < 1e-6);
    }

    #[test]
    fn bad_phases_are_refused_and_good_ones_round_trip_through_serde() {
        assert!(TimeWarp::from_phases(&[(0.1, 1.0)], 1.0).is_err(), "first phase not at 0");
        assert!(TimeWarp::from_phases(&[(0.0, 1.0), (0.0, 2.0)], 1.0).is_err(), "starts must increase");
        assert!(TimeWarp::from_phases(&[(0.0, 0.0)], 1.0).is_err(), "rate 0");
        assert!(TimeWarp::from_phases(&[(0.0, 1.0)], f32::NAN).is_err());
        assert!(TimeWarp::from_phases(&[(0.0, 1.0); MAX_PHASES + 1], 1.0).is_err());
        let w = slash();
        assert!(w.is_valid() && !w.is_uniform());
        let ron = ron::to_string(&w).unwrap();
        assert_eq!(ron::from_str::<TimeWarp>(&ron).unwrap(), w, "{ron}");
        assert!(ron::from_str::<TimeWarp>("[(0.5, 1.0)]").is_err());
    }
}
