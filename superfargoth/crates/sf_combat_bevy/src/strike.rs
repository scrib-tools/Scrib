//! Which joint strikes (C6f; `bevyrrowind/docs/specs/combat-adapter.md` "Creature fighters: design"): a creature's
//! attack clip names no weapon, so the strike volume rides the joint that moves furthest, in root space, from the
//! clip's first frame to its hit: the head for a bite, a forelimb for a claw, the tail for a sweep.

use sf_anim::{Clip, LocalPose, ModelPose, Skeleton};

/// The joint (never a root joint or the root-motion joint) whose root-space position at `hit_s` is furthest from its
/// position at the clip's first frame. `None`: the skeleton has no such joint. Ties go to the lower index.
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
        .map(|j| (j, first[j].distance(hit[j])))
        .filter(|(_, d)| d.is_finite())
        .fold(None::<(usize, f32)>, |best, (j, d)| match best {
            Some((_, b)) if b >= d => best,
            _ => Some((j, d)),
        })
        .map(|(j, _)| j)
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
}
