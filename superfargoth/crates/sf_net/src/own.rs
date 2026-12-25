//! One's own body in somebody else's game. It moves at once, on the player's own command; the host moves it too, later, and says
//! where it got to and by which command ([`crate::Pose::ack`]). Compared at that command, the line's delay does not matter. Where
//! the two stay apart, the body and its whole way since are put over by the difference.
//!
//! Put over, not played again: a step cannot run several times for one body yet (net.md "Prediction", N3).

use std::collections::VecDeque;

use glam::Vec3;
use sf_action::Tick;
use sf_coords::WorldPos;

use crate::feed::after;
use crate::tunables::Settings;

/// Ticks of way remembered; a host that answers later than this is as good as gone.
const MOST: usize = 600; // tunables: const (ten seconds of memory)

/// What to do with one's own body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correction {
    pub shift: Vec3,
    /// Too far to glide there.
    pub jump: bool,
}

/// Where one's own feet were, tick by tick (module docs).
#[derive(Clone, Debug, Default)]
pub struct OwnPath {
    feet: VecDeque<(Tick, WorldPos)>,
    /// The tick since which the two are apart.
    apart: Option<Tick>,
}

impl OwnPath {
    /// The body ended `tick` at `feet`.
    pub fn walked(&mut self, tick: Tick, feet: WorldPos) {
        self.feet.push_back((tick, feet));
        if self.feet.len() > MOST {
            self.feet.pop_front();
        }
    }

    /// The host has the body at `feet` after this player's `tick`. What to change, if anything: the path is changed already.
    pub fn heard(&mut self, tick: Tick, feet: WorldPos, settings: &Settings) -> Option<Correction> {
        while self.feet.front().is_some_and(|(t, _)| after(tick, *t)) {
            self.feet.pop_front();
        }
        let &(_, had) = self.feet.front().filter(|(t, _)| *t == tick)?;
        let shift = had.delta_f32(feet);
        let far = shift.length();
        if far <= settings.tolerance {
            self.apart = None;
            return None;
        }
        let jump = far > settings.snap;
        let since = *self.apart.get_or_insert(tick);
        #[allow(clippy::cast_precision_loss)] // a moment
        let apart = tick.since(since) as f32 / sf_action::TICK_HZ as f32;
        if !jump && apart < settings.patience {
            return None;
        }
        self.apart = None;
        for (_, at) in &mut self.feet {
            *at = at.offset(shift);
        }
        Some(Correction { shift, jump })
    }

    /// Another body, or another place: what was walked does not count any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: fn() -> Settings = || Settings { tolerance: 0.1, patience: 0.1, snap: 3.0, ..Settings::default() };

    fn at(x: f32) -> WorldPos {
        WorldPos::ORIGIN.offset(Vec3::X * x)
    }

    /// Two metres a second to the east, for ticks 0..60.
    #[allow(clippy::cast_precision_loss)]
    fn way(tick: u32) -> f32 {
        tick as f32 / 30.0
    }

    fn walked() -> OwnPath {
        let mut path = OwnPath::default();
        for tick in 0..60 {
            path.walked(Tick(tick), at(way(tick)));
        }
        path
    }

    #[test]
    fn a_late_host_that_agrees_changes_nothing() {
        let mut path = walked();
        for tick in 0..40 {
            assert_eq!(path.heard(Tick(tick), at(way(tick) + 0.05), &SETTINGS()), None);
        }
        // Heard twice, and one never walked.
        assert_eq!(path.heard(Tick(3), at(50.0), &SETTINGS()), None);
        assert_eq!(path.heard(Tick(900), at(50.0), &SETTINGS()), None);
    }

    #[test]
    fn a_gap_that_stays_is_closed_once() {
        let mut path = walked();
        // From tick 10 on the host has it half a metre back.
        let all: Vec<_> = (0..60).filter_map(|t| Some((t, path.heard(Tick(t), at(way(t) - if t < 10 { 0.0 } else { 0.5 }), &SETTINGS())?))).collect();
        let [(tick, Correction { shift, jump })] = all[..] else { panic!("{all:?}") };
        assert_eq!((tick, jump), (16, false), "a tenth of a second later");
        assert!((shift - Vec3::X * -0.5).length() < 1e-4);
    }

    #[test]
    fn a_gap_that_closes_by_itself_is_left_alone() {
        let mut path = walked();
        for t in 0..60 {
            let off = if (10..15).contains(&(t % 20)) { 0.3 } else { 0.0 };
            assert_eq!(path.heard(Tick(t), at(way(t) - off), &SETTINGS()), None);
        }
    }

    #[test]
    fn a_far_place_is_taken_at_once() {
        let mut path = walked();
        let c = path.heard(Tick(5), at(way(5) + 20.0), &SETTINGS()).expect("it is far off");
        assert!(c.jump && (c.shift - Vec3::X * 20.0).length() < 1e-3);
        assert_eq!(path.heard(Tick(6), at(way(6) + 20.0), &SETTINGS()), None);
        path.forget();
        assert_eq!(path.heard(Tick(7), at(0.0), &SETTINGS()), None);
    }
}
