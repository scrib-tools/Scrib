//! Ways that are known at the ticks of the fixed step, told in frames.
//!
//! A flight and a blow move in the fixed step and are drawn between its last two ticks, so a frame shows a part of a tick's way, or parts
//! of several. A [`Track`] keeps where a thing was at which time; [`Tracks::tell`] gives each frame the way between what the last
//! frame showed and what this one shows. So a cloth is pushed when and as fast as the thing is seen to pass, at any frame rate, and the
//! last piece, up to where it struck, is told too although nothing flies any more.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

use sf_cloth_bevy::ClothPush;
use sf_coords::WorldPos;

/// The two ends of a thing's middle line; alike for a ball.
type Ends = [WorldPos; 2];

#[derive(Clone, Debug)]
struct Track {
    /// Where it was at which time (s of the fixed clock), the oldest first.
    keys: VecDeque<(f64, Ends)>,
    /// Told up to this time.
    told: f64,
    radius: f32,
    firmness: f32,
}

impl Track {
    fn at(&self, time: f64) -> Ends {
        let after = self.keys.iter().position(|(t, _)| *t > time);
        match after {
            Some(0) => self.keys[0].1,
            Some(i) => {
                let ((t0, a), (t1, b)) = (self.keys[i - 1], self.keys[i]);
                #[allow(clippy::cast_possible_truncation)] // a share of a tick
                let share = ((time - t0) / (t1 - t0)) as f32;
                [0, 1].map(|k| a[k].offset(a[k].delta_f32(b[k]) * share))
            }
            None => self.keys.back().expect("never empty").1,
        }
    }

    fn end(&self) -> f64 {
        self.keys.back().expect("never empty").0
    }
}

/// Everything under way, by a name of its own.
#[derive(Clone, Debug)]
pub(crate) struct Tracks<K>(HashMap<K, Track>);

impl<K> Default for Tracks<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Eq + Hash> Tracks<K> {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// The last place of one that is under way.
    pub(crate) fn end(&mut self, key: &K, time: f64, ends: Ends) {
        if let Some(track) = self.0.get_mut(key).filter(|t| time > t.end()) {
            track.keys.push_back((time, ends));
        }
    }

    /// `key` is at `ends` at `time`; times that do not go on are left out. Its first place is where its way begins.
    pub(crate) fn note(&mut self, key: K, time: f64, ends: Ends, (radius, firmness): (f32, f32)) {
        let track = self.0.entry(key).or_insert_with(|| Track { keys: VecDeque::from([(time, ends)]), told: time, radius, firmness });
        (track.radius, track.firmness) = (radius, firmness);
        if time > track.end() {
            track.keys.push_back((time, ends));
        }
    }

    /// The ways from what was told last up to `shown`. What has ended by then is forgotten.
    pub(crate) fn tell(&mut self, shown: f64, out: &mut Vec<ClothPush>) {
        self.0.retain(|_, track| {
            let to = shown.min(track.end());
            if to > track.told {
                let (was, now) = (track.at(track.told), track.at(to));
                out.push(ClothPush { was, now, radius: track.radius, firmness: track.firmness, layers: None });
                track.told = to;
                while track.keys.get(1).is_some_and(|(t, _)| *t <= to) {
                    track.keys.pop_front();
                }
            }
            shown < track.end()
        });
    }
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec3;

    use super::*;

    /// Whole nanoseconds, as the engine's clocks count.
    const TICK_NS: u32 = 16_666_667;

    fn seconds(ns: u32) -> f64 {
        f64::from(ns) * 1e-9
    }

    fn at(x: f32) -> Ends {
        [WorldPos::ORIGIN.offset(Vec3::X * x); 2]
    }

    fn x(ends: Ends) -> f32 {
        WorldPos::ORIGIN.delta_f32(ends[0]).x
    }

    /// Ten ticks of 60 m/s, then it stops half a tick on: at any frame rate the pieces join, add up to the whole, and none is faster.
    #[test]
    fn the_pieces_make_the_whole_way() {
        for frame_ns in [TICK_NS / 4, TICK_NS / 10 * 7, TICK_NS, TICK_NS / 10 * 26] {
            let (mut tracks, mut told, mut tick, mut now) = (Tracks::default(), Vec::new(), 0_u8, 0);
            tracks.note(1, 0.0, at(0.0), (0.02, 1.0));
            for _ in 0..90 {
                now += frame_ns;
                while tick < 11 && u32::from(tick + 1) * TICK_NS <= now {
                    tick += 1;
                    tracks.note(1, seconds(u32::from(tick) * TICK_NS), at(if tick == 11 { 10.5 } else { f32::from(tick) }), (0.02, 1.0));
                }
                // Drawn between the last two ticks.
                tracks.tell(seconds(now) - seconds(TICK_NS), &mut told);
            }
            assert!(tracks.is_empty() && x(told[0].was) == 0.0, "{frame_ns}");
            assert!((x(told.last().unwrap().now) - 10.5).abs() < 1e-3);
            for pair in told.windows(2) {
                assert!((x(pair[0].now) - x(pair[1].was)).abs() < 1e-3, "{frame_ns}: {} then {}", x(pair[0].now), x(pair[1].was));
            }
            #[allow(clippy::cast_possible_truncation)]
            let most = (60.0 * seconds(frame_ns)) as f32 + 1e-3;
            assert!(told.iter().all(|p| x(p.now) - x(p.was) <= most), "{frame_ns}: faster than it flew");
        }
    }

    #[test]
    fn one_place_is_no_way() {
        let (mut tracks, mut told) = (Tracks::default(), Vec::new());
        tracks.note(1, 1.0, at(3.0), (0.1, 1.0));
        tracks.tell(0.5, &mut told);
        assert!(told.is_empty() && !tracks.is_empty(), "not shown yet");
        tracks.tell(1.0, &mut told);
        assert!(told.is_empty() && tracks.is_empty());
    }
}
