//! The view's one rhythm (`docs/specs/first-person-eye.md` "Round two" FR1): an evenly running clock over the two steps of a
//! stride, locked to the drawn feet on average, so that the step ([`crate::FeelRig`]) and what the eye leaves out of the head's
//! motion ([`crate::EyeRig`]) go by the same beat. Feet that plant unevenly, a change of clip and a change of pace bend its rate
//! and never its place.

/// Where the drawn stride is between two planted feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stride {
    /// 0 as a foot plants, 1 as the next one does.
    pub phase: f32,
    /// The planted foot: 1 the left, -1 the right, 0 unknown.
    pub side: f32,
    /// This step's share of the time of both, 0.5 when the feet plant evenly.
    pub share: f32,
}

impl Default for Stride {
    fn default() -> Self {
        Self { phase: 0.0, side: 0.0, share: EVEN }
    }
}

// tunables: const (two even steps)
const EVEN: f32 = 0.5;
/// A stride, in steps.
// tunables: const (maths: left and right)
const STEPS: f32 = 2.0;
/// A reading faster than this (steps/s) is another place in the stride, not a pace.
// tunables: const (no legs turn over this fast; guards the first reading)
const FASTEST: f32 = 12.0;

impl Stride {
    /// Its place in the stride by time, 0..2: the two steps run at one rate, and the left foot plants as far before 0 as the
    /// right one after 1.
    fn place(&self) -> f32 {
        let share = if self.share > 0.0 && self.share < 1.0 { self.share } else { EVEN };
        let phase = self.phase.clamp(0.0, 1.0);
        let left = if self.side < 0.0 { 1.0 - share } else { share };
        let gone = if self.side < 0.0 { left + phase * share } else { phase * share };
        (STEPS * gone + EVEN - left).rem_euclid(STEPS)
    }
}

/// The shortest way from 0 to `x` on a round of `round`.
fn around(x: f32, round: f32) -> f32 {
    (x + round * 0.5).rem_euclid(round) - round * 0.5
}

/// The clock: a phase-locked loop on the drawn stride.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrideClock {
    /// 0 as the left foot plants, 1 as the right one does, round at 2.
    at: f32,
    /// Steps per second; `None`: on no stride yet.
    rate: Option<f32>,
    /// The feet's own pace, and the last two readings it is taken from.
    pace: Option<f32>,
    reading: Option<f32>,
    seen: Option<f32>,
}

impl StrideClock {
    /// 0..2: the left foot plants about 0, the right about 1.
    pub fn at(&self) -> f32 {
        self.at
    }

    /// Seconds for both steps at the present rate.
    pub fn period(&self) -> Option<f32> {
        self.rate.filter(|r| *r > 0.0).map(|r| STEPS / r)
    }

    /// Off every stride: the next one is taken as it comes.
    pub fn reset(&mut self) {
        *self = Self { at: self.at, ..Self::default() };
    }

    /// One frame. `time`: the time constant of falling in with the feet, seconds. Without a stride it runs on.
    pub fn update(&mut self, stride: Option<Stride>, time: f32, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let Some(stride) = stride.filter(|s| s.phase.is_finite()) else {
            (self.seen, self.reading) = (None, None);
            self.at = (self.at + self.rate.unwrap_or(0.0) * dt).rem_euclid(STEPS);
            return;
        };
        // Feet without a side: either half of the stride will do.
        let round = if stride.side == 0.0 { STEPS * 0.5 } else { STEPS };
        let drawn = stride.place();
        let fresh = self.seen.replace(drawn).map(|last| around(drawn - last, round) / dt);
        // Another clip puts the feet elsewhere within one frame. Of two readings the one nearer the pace holds: that frame is
        // passed over, a new pace is taken a frame late.
        self.pace = match (self.pace, fresh) {
            (None, Some(now)) => (0.0..FASTEST).contains(&now).then_some(now),
            (Some(pace), Some(now)) => Some(self.reading.filter(|last| (last - pace).abs() < (now - pace).abs()).unwrap_or(now)),
            (pace, None) => pace,
        };
        self.reading = fresh;
        let Some(rate) = self.rate else {
            (self.at, self.rate) = (drawn, self.pace);
            return;
        };
        let pace = self.pace.unwrap_or(rate);
        // Critically damped about feet that keep their pace: exact, so the same at any frame rate.
        let w = time.max(1e-3).recip();
        let (ahead, faster) = (around(self.at - (drawn - pace * dt), round), rate - pace);
        let (j, decay) = (faster + w * ahead, (-w * dt).exp());
        self.at = (drawn + (ahead + j * dt) * decay).rem_euclid(STEPS);
        self.rate = Some((pace + (faster - w * j * dt) * decay).max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feet that plant unevenly (the left step lasts `left` of a stride of `period` seconds) at time `t`.
    fn feet(t: f32, period: f32, left: f32) -> Stride {
        let c = (t / period).rem_euclid(1.0);
        if c < left { Stride { phase: c / left, side: 1.0, share: left } } else { Stride { phase: (c - left) / (1.0 - left), side: -1.0, share: 1.0 - left } }
    }

    #[test]
    fn uneven_feet_give_an_even_clock_that_agrees_on_average() {
        let (period, left, dt) = (1.34, 0.465, 0.0077);
        let mut clock = StrideClock::default();
        let (mut t, mut rates, mut off) = (0.2, Vec::new(), [0.0f32; 2]);
        for _ in 0..800 {
            let was = feet(t, period, left);
            t += dt;
            let now = feet(t, period, left);
            clock.update(Some(now), 0.25, dt);
            rates.push(clock.rate.unwrap_or(1.5));
            if was.side.to_bits() != now.side.to_bits() {
                let foot = usize::from(now.side < 0.0);
                off[foot] = around(clock.at() - if foot == 0 { 0.0 } else { 1.0 }, 2.0);
            }
        }
        assert!(rates[5..].iter().all(|r| (r - 2.0 / period).abs() < 0.01), "one rate");
        assert!((off[0] + off[1]).abs() < 0.03 && off[0].abs() < 0.06, "the feet are off by as much before as after: {off:?}");
    }

    #[test]
    fn another_clip_bends_the_rate_and_never_the_place() {
        let dt = 0.0077;
        for jump in [0.1, 0.5, 0.9] {
            let mut clock = StrideClock::default();
            let (mut t, mut last, mut fastest) = (0.0, None::<(f32, f32)>, 0.0f32);
            for i in 0..600 {
                let period = if i < 300 { 1.34 } else { 0.7 };
                t += dt * 0.7 / period;
                let at = if i < 300 { t } else { t + jump * 0.35 };
                clock.update(Some(feet(at, 0.7, 0.5)), 0.25, dt);
                let (now, rate) = (clock.at(), clock.rate.unwrap_or(0.0));
                if let Some((was, before)) = last.filter(|_| i > 5) {
                    assert!(around(now - was, 2.0) >= 0.0 && around(now - was, 2.0) < 8.0 * dt, "{jump} {i}: it never goes back or jumps");
                    fastest = fastest.max((rate - before).abs());
                }
                last = Some((now, rate));
            }
            assert!(fastest < 0.25, "{jump}: the rate bends: {fastest}");
            let want = feet(t + jump * 0.35, 0.7, 0.5).place();
            assert!(around(clock.at() - want, 2.0).abs() < 0.02, "{jump}: and falls in");
        }
    }
}
