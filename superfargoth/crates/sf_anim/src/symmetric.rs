//! [`ClipRules::symmetric`](crate::ClipRules::symmetric): a one-stride gait loop whose left and right steps are the
//! same, on its target rig at cook time.
//!
//! Generated running takes carry a side bias: Kimodo turns the chest to the runner's right in most of them (121 of 144
//! jog and sprint takes over three batches; the worst take's mean is 14 deg) and the body travels a few degrees off its facing
//! (BG-38, the run "goes sideways"). Heading keys hold the pelvis only, and turning the clip would trade one offset for
//! the other. A straight gait has no side, so the rule takes it out: every frame becomes the half-way pose between the
//! take and its own mirror image half a loop later (the other foot's step), and the root track is rebuilt from the same
//! averages of its steps. The mean facing of pelvis and chest, the lateral travel and the turn per loop are then zero
//! by construction, arm swing and step length match left to right, and the seam stays closed.
//!
//! One stride only: half a loop later must be the other foot's step ([`crate::LoopCutRules::max_strides`] 1). Runs
//! before the foot lock (the average of two steps moves a planted foot a little). Curves of mirrored joints (foot
//! contacts) are averaged the same way; joints off a limb without a counterpart (toes, fingers) keep the take's pose; events and markers keep the take's times.

// Frame counts and indices are small (seconds of animation at tens of Hz): the casts between them can't wrap.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::math::align_hemisphere;
use crate::mirror::{MirrorError, MirrorRules, mirror_frame_clip};
use crate::{FrameClip, RigProfile, Skeleton, Trs};

/// Make a gait loop symmetric (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Symmetric {}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SymmetricError {
    #[error(transparent)]
    Mirror(#[from] MirrorError),
    #[error("not a loop over its whole length")]
    NotALoop,
}

fn half(a: &Trs, b: &Trs) -> Trs {
    Trs {
        translation: a.translation.lerp(b.translation, 0.5),
        rotation: (a.rotation + align_hemisphere(b.rotation, a.rotation)).normalize(),
        scale: a.scale.lerp(b.scale, 0.5),
    }
}

/// The root's step from each frame to the next, in that frame's heading: ground move and height (m), turn (rad).
fn steps(track: &[[f32; 4]]) -> Vec<(Vec3, f32)> {
    track
        .windows(2)
        .map(|w| {
            let ([x0, y0, z0, a0], [x1, y1, z1, a1]) = (w[0], w[1]);
            (Quat::from_rotation_y(-a0) * Vec3::new(x1 - x0, y1 - y0, z1 - z0), a1 - a0)
        })
        .collect()
}

/// Per joint, whether it hangs off a limb without a counterpart of its own (toes, fingers and attachments: the profile
/// pairs the limb chains). Its mirror image stays on its own side while its parent's changes sides, so it keeps the take's
/// local pose.
fn hangs_unpaired(skeleton: &Skeleton, profile: &RigProfile) -> Vec<bool> {
    let mut paired = vec![false; skeleton.len()];
    for &(a, b) in &profile.mirror {
        paired[usize::from(a)] = true;
        paired[usize::from(b)] = true;
    }
    (0..skeleton.len()).map(|j| !paired[j] && std::iter::successors(skeleton.parent(j), |&p| skeleton.parent(p)).any(|p| paired[p])).collect()
}

/// Makes a [`FrameClip`] that loops over one stride symmetric (module docs).
pub fn symmetric_frame_clip(skeleton: &Skeleton, profile: &RigProfile, clip: &mut FrameClip) -> Result<(), SymmetricError> {
    if !clip.loops_whole() || clip.frame_count < 5 {
        return Err(SymmetricError::NotALoop);
    }
    let mut other = clip.clone();
    mirror_frame_clip(skeleton, profile, &MirrorRules::default(), &mut other)?;
    let (j, period) = (skeleton.len(), clip.frame_count - 1);
    let own = hangs_unpaired(skeleton, profile);
    // Half a loop on: between two frames when the loop has an odd number of them.
    let (lo, hi) = (period / 2, period.div_ceil(2));
    for f in 0..period {
        let (a, b) = ((f + lo) % period * j, (f + hi) % period * j);
        for k in (0..j).filter(|&k| !own[k]) {
            let late = half(&other.frames[a + k], &other.frames[b + k]);
            clip.frames[f * j + k] = half(&clip.frames[f * j + k], &late);
        }
    }
    clip.frames.copy_within(0..j, period * j);
    if let (Some(track), Some(mirrored)) = (&mut clip.root_motion, &other.root_motion) {
        let (own, late) = (steps(&track.frames), steps(&mirrored.frames));
        for f in 0..period {
            let ((d, turn), a, b) = (own[f], late[(f + lo) % period], late[(f + hi) % period]);
            let d = d * 0.5 + (a.0 + b.0) * 0.25;
            let [x, y, z, yaw] = track.frames[f];
            let p = Vec3::new(x, y, z) + Quat::from_rotation_y(yaw) * d;
            track.frames[f + 1] = [p.x, p.y, p.z, yaw + turn * 0.5 + (a.1 + b.1) * 0.25];
        }
    }
    for curve in &mut clip.curves {
        // Only a curve the mirror moved to the other side (the same name in `other` holds the other foot's values).
        let Some(m) = other.curves.iter().find(|m| m.name == curve.name) else { continue };
        if curve.values.len() != period + 1 || m.values == curve.values {
            continue;
        }
        let own = curve.values.clone();
        for (f, v) in curve.values.iter_mut().enumerate() {
            *v = own[f % period] * 0.5 + (m.values[(f + lo) % period] + m.values[(f + hi) % period]) * 0.25;
        }
    }
    let meta = &mut clip.meta;
    meta.average_velocity = meta.average_velocity.midpoint(other.meta.average_velocity);
    meta.stance_velocity = meta.stance_velocity.midpoint(other.meta.stance_velocity);
    meta.turn_rate = 0.0;
    Ok(())
}
