//! Socket tracks from text, for a game (or a rig) without clips: per slot, a short list of timed points instead of the
//! track a bake samples from the skeleton (`sf_anim::sample_socket_track`).
//!
//! ```ron
//! { "attack.poke": [(t: 0.0, at: (-0.3, 1.2, 0.0)), (t: 0.2, at: (-0.3, 1.2, 0.8), turn: (30.0, 0.0, 0.0))] }
//! ```
//!
//! `at` is in root space (feet at the origin, +x left, +y up, +z ahead), m; `turn` is yaw (to the left), pitch (down) and
//! roll, degrees: a weapon along the socket's +z points ahead at zero. Straight lines between points; the first and last
//! hold to the slot's ends.

use std::collections::BTreeMap;

use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_action::{SlotKey, TICK_HZ};
use sf_anim::{SocketTrack, Trs};

use crate::step::SocketTracks;

/// One point of a slot's path (module docs).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathPoint {
    /// Seconds of clip time.
    pub t: f32,
    pub at: Vec3,
    #[serde(default)]
    pub turn: Vec3,
}

impl PathPoint {
    fn pose(&self) -> Trs {
        let t = self.turn;
        Trs { translation: self.at, rotation: Quat::from_euler(EulerRot::YXZ, t.x.to_radians(), t.y.to_radians(), t.z.to_radians()), scale: Vec3::ONE }
    }
}

fn pose(points: &[PathPoint], t: f32) -> Trs {
    let next = points.partition_point(|p| p.t <= t);
    let (a, b) = (&points[next.saturating_sub(1)], &points[next.min(points.len() - 1)]);
    let (p, q) = (a.pose(), b.pose());
    let f = if b.t > a.t { ((t - a.t) / (b.t - a.t)).clamp(0.0, 1.0) } else { 0.0 };
    Trs { translation: p.translation.lerp(q.translation, f), rotation: p.rotation.slerp(q.rotation, f), scale: Vec3::ONE }
}

impl SocketTracks {
    /// The tracks of a path file (module docs); `clip_len(slot)` is the slot's clip length, s.
    ///
    /// # Errors
    /// The text doesn't parse, or a path (named) is for a slot without a length, is empty, or has points out of order, past
    /// the slot's end or not numbers.
    pub fn from_ron(text: &str, clip_len: &dyn Fn(&str) -> Option<f32>) -> Result<Self, String> {
        let paths: BTreeMap<String, Vec<PathPoint>> = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut out = Self::default();
        for (slot, points) in &paths {
            let Some(len) = clip_len(slot) else { return Err(format!("path `{slot}`: no slot of that name has a length")) };
            if points.is_empty() {
                return Err(format!("path `{slot}`: no points"));
            }
            if let Some(p) = points.iter().find(|p| !(p.at.is_finite() && p.turn.is_finite() && (0.0..=len).contains(&p.t))) {
                return Err(format!("path `{slot}`: the point at {} s is not a number or outside the slot's {len} s", p.t));
            }
            if !points.is_sorted_by(|a, b| a.t < b.t) {
                return Err(format!("path `{slot}`: its points are not in order of time"));
            }
            #[allow(clippy::cast_precision_loss)]
            out.insert(SlotKey::of(slot), SocketTrack::from_fn(len, TICK_HZ as f32, |t| pose(points, t)));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SocketSource;

    fn len(slot: &str) -> Option<f32> {
        (slot == "attack.poke").then_some(1.0)
    }

    #[test]
    fn a_path_in_text_moves_the_socket_through_its_points() {
        let text = r#"{ "attack.poke": [(t: 0.2, at: (0.0, 1.0, 0.0)), (t: 0.6, at: (0.0, 1.0, 2.0), turn: (90.0, 0.0, 0.0))] }"#;
        let tracks = SocketTracks::from_ron(text, &len).expect("it loads");
        let track = tracks.socket(SlotKey::of("attack.poke")).expect("its slot has a track");
        let near = |a: Vec3, b: Vec3| assert!(a.distance(b) < 0.02, "{a} is not {b}");
        near(track.sample(0.0).translation, Vec3::new(0.0, 1.0, 0.0));
        near(track.sample(0.4).translation, Vec3::new(0.0, 1.0, 1.0));
        near(track.sample(1.0).translation, Vec3::new(0.0, 1.0, 2.0));
        // Ahead at first, a quarter turn to the left (+x) at the end.
        near(track.point(0.0, Vec3::Z), Vec3::new(0.0, 1.0, 1.0));
        near(track.point(1.0, Vec3::Z), Vec3::new(1.0, 1.0, 2.0));
        assert!(tracks.reach(SlotKey::of("attack.poke")).is_some_and(|r| (r - 2.0).abs() < 0.02));
    }

    #[test]
    fn a_wrong_path_is_refused_by_name() {
        for (name, points) in [
            ("attack.pokee", "[(t: 0.0, at: (0.0, 0.0, 0.0))]"),
            ("attack.poke", "[]"),
            ("attack.poke", "[(t: 1.5, at: (0.0, 0.0, 0.0))]"),
            ("attack.poke", "[(t: 0.5, at: (0.0, 0.0, 0.0)), (t: 0.2, at: (0.0, 0.0, 0.0))]"),
        ] {
            let e = SocketTracks::from_ron(&format!("{{ \"{name}\": {points} }}"), &len).expect_err(points);
            assert!(e.contains(&format!("`{name}`")), "{e}");
        }
    }
}
