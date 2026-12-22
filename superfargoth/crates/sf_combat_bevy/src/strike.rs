//! Which joint strikes (C6f; `bevyrrowind/docs/specs/combat-adapter.md` "Creature fighters: design"): a creature's
//! attack clip names no weapon, so the strike volume rides the joint that moves furthest, in root space, from the
//! clip's first frame to its hit, weighed by how much ahead of the body it is at the hit: the head for a bite, a
//! forelimb for a claw. A tail that swings along behind the body never strikes (BG-422): fighters face what they hit.

use sf_anim::{Clip, LocalPose, ModelPose, Skeleton};

/// The joint (never a root joint or the root-motion joint) whose root-space position at `hit_s` is furthest from its
/// position at the clip's first frame, times the cosine of its bearing at the hit (+Z ahead; behind the body = 0). Only
/// joints behind: the furthest moved. `None`: the skeleton has no such joint. Ties go to the lower index.
#[must_use]
pub fn strike_joint(skeleton: &Skeleton, clip: &Clip, hit_s: f32) -> Option<usize> {
    let n = skeleton.len();
    let (mut local, mut model) = (LocalPose::new(n), ModelPose::new(n));
    let mut at = |t: f32| -> Vec<bevy_math::Vec3> {
        clip.sample(t, &mut local, None);
        sf_anim::local_to_model(skeleton, &local, &mut model, &bevy_math::Affine3A::IDENTITY);
        (0..n).map(|j| model.translation(j)).collect()
    };
    let first = at(0.0);
    let hit = at(hit_s.clamp(0.0, clip.duration));
    let motion = skeleton.root_motion_joint();
    (0..n)
        .filter(|&j| skeleton.parent(j).is_some() && Some(j) != motion)
        .map(|j| (j, first[j].distance(hit[j]), hit[j]))
        .filter(|(_, d, at)| d.is_finite() && at.is_finite())
        .map(|(j, d, at)| (j, d * bevy_math::Vec2::new(at.x, at.z).normalize_or_zero().y.max(0.0), d))
        .fold(None::<(usize, f32, f32)>, |best, (j, ahead, d)| match best {
            Some((_, b, bd)) if (b, bd) >= (ahead, d) => best,
            _ => Some((j, ahead, d)),
        })
        .map(|(j, ..)| j)
}

/// Samples of the strike volume over a hit window (inclusive of both ends).
// tunables: const (resolution of the measurement, not a feel value)
pub const HIT_SAMPLES: u8 = 8;

/// A move's strike, measured from its clip: the strike joint, its socket track at `hz`, and (when the move has a hit
/// window) the reach for the picker (`combat-npc.md` "Baked reach").
#[derive(Clone, Debug)]
pub struct StrikeMeasure {
    pub joint: usize,
    pub track: sf_anim::SocketTrack,
    pub geometry: Option<sf_combat::npc::MoveGeometry>,
}

/// What [`measure_strike`] needs of a move besides its skeleton and clip.
#[derive(Clone, Copy, Debug)]
pub struct StrikeSpec {
    /// The hit time (clip s) that picks the strike joint.
    pub hit_s: f32,
    /// The hit window (clip s), if the move has one.
    pub window: Option<(f32, f32)>,
    /// The strike volume's segment in socket space, and its radius (m).
    pub segment: (bevy_math::Vec3, bevy_math::Vec3),
    pub radius_m: f32,
    /// The body radius of a target (m).
    pub target_m: f32,
    /// The move's baked root travel (m) and the startup turn rate (degrees per second).
    pub travel_m: f32,
    pub turn_deg_per_s: f32,
    /// The socket track's sampling rate.
    pub hz: f32,
}

/// The strike of one move: [`strike_joint`] at `hit_s`, its socket track sampled at `hz`, and, given a hit window,
/// the reach measured by `MoveGeometry::measure` (startup turn = `turn_deg_per_s` times the window start).
/// `None`: the skeleton has no strike joint; no geometry: the strike lands nowhere ahead.
#[must_use]
pub fn measure_strike(skeleton: &Skeleton, clip: &Clip, spec: &StrikeSpec) -> Option<StrikeMeasure> {
    let StrikeSpec { hit_s, window, segment, radius_m, target_m, travel_m, turn_deg_per_s, hz } = *spec;
    let joint = strike_joint(skeleton, clip, hit_s)?;
    let track = sf_anim::sample_socket_track(skeleton, clip, joint, hz);
    let geometry = window.and_then(|(a, b)| {
        let b = b.max(a);
        let samples = (0..=HIT_SAMPLES).map(|i| a + (b - a) * f32::from(i) / f32::from(HIT_SAMPLES));
        let points: Vec<_> = samples.flat_map(|t| [track.point(t, segment.0), track.point(t, segment.1)]).collect();
        sf_combat::npc::MoveGeometry::measure(travel_m, points, radius_m, target_m, turn_deg_per_s * a)
    });
    Some(StrikeMeasure { joint, track, geometry })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_anim::{ClipRules, CookSettings, cook_clip, fixtures};

    #[test]
    fn the_joint_that_moves_furthest_to_the_hit_strikes() {
        let s = fixtures::biped();
        // Only the right leg swings (a kick): its foot is the striker; the left foot and hips are still.
        let src = fixtures::gait(&s, "kick", 1.0, 1.0, 0.5, 0.6, &[("thigh_r", "foot_r", 0.0)]);
        let clip = cook_clip(&s, &src, &ClipRules::default(), &CookSettings::default()).expect("cooks");
        let j = strike_joint(&s, &clip, 0.3).expect("a joint");
        assert!(s.is_ancestor(s.find("thigh_r").unwrap(), j) || j == s.find("thigh_r").unwrap(), "{}", s.name(j));
        assert_ne!(Some(j), s.root_motion_joint());
        // Hit time past the clip clamps; a zero-length hit moves nothing but still names a joint or none, never panics.
        let _ = strike_joint(&s, &clip, 99.0);
        let _ = strike_joint(&s, &clip, 0.0);
    }

    #[test]
    fn a_move_measures_its_strike_joint_track_and_reach() {
        let s = fixtures::biped();
        let src = fixtures::gait(&s, "kick", 1.0, 1.0, 0.5, 0.6, &[("thigh_r", "foot_r", 0.0)]);
        let clip = cook_clip(&s, &src, &ClipRules::default(), &CookSettings::default()).expect("cooks");
        let seg = (bevy_math::Vec3::ZERO, bevy_math::Vec3::ZERO);
        let m = measure_strike(&s, &clip, &StrikeSpec { hit_s: 0.3, window: Some((0.2, 0.4)), segment: seg, radius_m: 0.35, target_m: 0.3, travel_m: 0.9, turn_deg_per_s: 360.0, hz: 30.0 }).expect("a strike");
        assert_eq!(m.joint, strike_joint(&s, &clip, 0.3).unwrap());
        assert_eq!(m.track, sf_anim::sample_socket_track(&s, &clip, m.joint, 30.0));
        let g = m.geometry.expect("a window gives a reach");
        let pts: Vec<_> = (0..=HIT_SAMPLES).map(|i| m.track.point(0.2 + 0.2 * f32::from(i) / f32::from(HIT_SAMPLES), seg.0)).flat_map(|p| [p, p]).collect();
        assert_eq!(g, sf_combat::npc::MoveGeometry::measure(0.9, pts, 0.35, 0.3, 360.0 * 0.2).unwrap());
        assert!((g.travel_m - 0.9).abs() < 1e-6);
        assert!(measure_strike(&s, &clip, &StrikeSpec { hit_s: 0.3, window: None, segment: seg, radius_m: 0.35, target_m: 0.3, travel_m: 0.9, turn_deg_per_s: 360.0, hz: 30.0 }).unwrap().geometry.is_none());
    }
}
