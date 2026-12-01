//! Key-pose sequences (`AN36`; animation.md "Key-pose sequences"): a short move authored as a few key poses with
//! eases and a root arc (Overgrowth, Rosen GDC 2014), cooked into a [`FrameClip`] and then an ordinary [`crate::Clip`]
//! by [`crate::cook_frames`]. A frame on a key's time is that key's pose and root, exactly.
//!
//! Eases are Bevy 0.20's formulas (`bevy_curve` 0.20.1 `src/easing.rs`: `cubic_in`, `cubic_out`, `cubic_in_out`,
//! `smoothstep`, `back_out`), restated here because this core stays Bevy-free.

use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::clip::{Event, RootMotionMode, RootMotionTrack};
use crate::cook::{FrameClip, frame_time};
use crate::{ClipMeta, Skeleton, Trs};

/// How a key is reached from the previous one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    #[default]
    Linear,
    /// Slow out of the previous key (cubic in).
    In,
    /// Slow into this key (cubic out).
    Out,
    /// Both (cubic in-out).
    InOut,
    /// Smoothstep.
    Smooth,
    /// Past the key and back (back out): a snap that settles.
    Overshoot,
    /// Holds the previous pose until the key.
    Step,
}

impl Ease {
    /// The eased fraction of `s` in `[0, 1]` (`Overshoot` leaves `[0, 1]` inside the segment).
    pub fn apply(self, s: f32) -> f32 {
        let s = s.clamp(0.0, 1.0);
        match self {
            Self::Linear => s,
            Self::In => s * s * s,
            Self::Out => 1.0 - (1.0 - s).powi(3),
            Self::InOut => {
                if s < 0.5 {
                    4.0 * s * s * s
                } else {
                    1.0 - (-2.0 * s + 2.0).powi(3) / 2.0
                }
            }
            Self::Smooth => (3.0 - 2.0 * s) * s * s,
            Self::Overshoot => {
                // tunables: const (the back-out easing formula's constant, bevy_curve easing.rs back_out)
                const C: f32 = 1.701_58;
                1.0 + (C + 1.0) * (s - 1.0).powi(3) + C * (s - 1.0).powi(2)
            }
            Self::Step => {
                if s >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// Where a key pose starts from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PoseBase {
    /// The skeleton's rest pose.
    #[default]
    Rest,
    /// Another clip's local pose at `at` seconds (resolved by the cook's caller).
    Clip { clip: String, at: f32 },
}

/// A key pose: a base plus per-joint rotation offsets.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyPose {
    #[serde(default)]
    pub from: PoseBase,
    /// `(joint, [x, y, z] degrees)`: XYZ Euler in the joint's local frame, applied after the base rotation.
    #[serde(default)]
    pub joints: Vec<(String, [f32; 3])>,
}

/// One key of the sequence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseKey {
    /// Seconds from the start.
    pub at: f32,
    /// How this key is reached from the previous one (ignored on the first).
    #[serde(default)]
    pub ease: Ease,
    pub pose: KeyPose,
}

/// One root key: position (m, model space at frame 0: +Y up) and heading (degrees about +Y).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootKey {
    pub at: f32,
    pub pos: [f32; 3],
    #[serde(default)]
    pub yaw: f32,
}

/// A point event (`end: None`) or a window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeqEvent {
    pub at: f32,
    #[serde(default)]
    pub end: Option<f32>,
    pub name: String,
}

/// A key-pose sequence asset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseSeq {
    pub name: String,
    /// Samples per second of the cooked frames.
    pub rate: f32,
    /// Time-sorted, the first at 0; the last one's time is the duration.
    pub keys: Vec<PoseKey>,
    /// The root arc (empty: in place). Time-sorted; held before the first and after the last.
    #[serde(default)]
    pub root: Vec<RootKey>,
    #[serde(default)]
    pub events: Vec<SeqEvent>,
}

/// Why a sequence doesn't cook.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PoseSeqError {
    #[error("pose seq {0}: no keys")]
    NoKeys(String),
    #[error("pose seq {0}: keys must start at 0 and increase, root keys increase")]
    Order(String),
    #[error("pose seq {0}: a number isn't finite (or the rate isn't > 0)")]
    NotFinite(String),
    #[error("pose seq {0}: joint {1:?} isn't in the skeleton")]
    Joint(String, String),
    #[error("pose seq {0}: base clip {1:?} at {2} s doesn't resolve to a pose of the skeleton")]
    Base(String, String, f32),
}

/// A frame within this of a key's time is that key, exactly (s).
// tunables: const (float tolerance matching frame times to key times, not a feel or cost knob)
const KEY_SNAP_S: f32 = 1e-5;

impl PoseSeq {
    /// The duration: the last key's time.
    pub fn duration(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.at)
    }

    /// Cooks the sequence for `skeleton` into frames (then [`crate::cook_frames`]). `base` resolves a
    /// [`PoseBase::Clip`] to the skeleton's local pose at that time.
    ///
    /// # Errors
    /// See [`PoseSeqError`].
    pub fn frames(&self, skeleton: &Skeleton, base: &dyn Fn(&str, f32) -> Option<Vec<Trs>>) -> Result<FrameClip, PoseSeqError> {
        let name = || self.name.clone();
        if self.keys.is_empty() {
            return Err(PoseSeqError::NoKeys(name()));
        }
        let finite = self.rate.is_finite()
            && self.rate > 0.0
            && self.keys.iter().all(|k| k.at.is_finite() && k.pose.joints.iter().all(|(_, e)| e.iter().all(|v| v.is_finite())))
            && self.root.iter().all(|r| r.at.is_finite() && r.yaw.is_finite() && r.pos.iter().all(|v| v.is_finite()))
            && self.events.iter().all(|e| e.at.is_finite() && e.end.is_none_or(f32::is_finite));
        if !finite {
            return Err(PoseSeqError::NotFinite(name()));
        }
        let increasing = |t: &[f32]| t.windows(2).all(|w| w[1] > w[0]);
        let times: Vec<f32> = self.keys.iter().map(|k| k.at).collect();
        let root_times: Vec<f32> = self.root.iter().map(|r| r.at).collect();
        if times[0].abs() > 0.0 || !increasing(&times) || !increasing(&root_times) {
            return Err(PoseSeqError::Order(name()));
        }
        let poses = self.keys.iter().map(|k| self.resolve(skeleton, &k.pose, base)).collect::<Result<Vec<_>, _>>()?;
        let j = skeleton.len();
        let rm = skeleton.root_motion_joint();
        let duration = self.duration();
        // Frames: the last lands on the duration.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = ((duration * self.rate).round() as usize + 1).max(1);
        let mut frames = Vec::with_capacity(n * j);
        let mut root = Vec::with_capacity(n);
        let origin = self.root_at(0.0);
        for f in 0..n {
            let t = frame_time(f, n, duration);
            let pose = self.pose_at(&poses, t, j);
            frames.extend(pose.iter().enumerate().map(|(i, p)| if Some(i) == rm { skeleton.rest()[i] } else { *p }));
            let (p, yaw) = self.root_at(t);
            let d = p - origin.0;
            root.push([d.x, d.y, d.z, yaw - origin.1]);
        }
        let moves = !self.root.is_empty();
        // The frames' own rate (the duration need not be a whole number of samples).
        #[allow(clippy::cast_precision_loss)]
        let rate = if n > 1 { (n - 1) as f32 / duration } else { self.rate };
        Ok(FrameClip {
            name: self.name.clone(),
            rate,
            duration,
            frame_count: n,
            frames,
            root_motion: moves.then_some(RootMotionTrack { frames: root, attitude: Vec::new() }),
            curves: Vec::new(),
            events: self.events.iter().map(|e| Event { time: e.at, end: e.end, name: e.name.clone(), payload: String::new() }).collect(),
            markers: Vec::new(),
            loop_range: None,
            meta: ClipMeta { root_motion_mode: if moves { RootMotionMode::Drive } else { RootMotionMode::Ignore }, ..ClipMeta::default() },
        })
    }

    fn resolve(&self, skeleton: &Skeleton, key: &KeyPose, base: &dyn Fn(&str, f32) -> Option<Vec<Trs>>) -> Result<Vec<Trs>, PoseSeqError> {
        let mut pose = match &key.from {
            PoseBase::Rest => skeleton.rest().to_vec(),
            PoseBase::Clip { clip, at } => base(clip, *at)
                .filter(|p| p.len() == skeleton.len())
                .ok_or_else(|| PoseSeqError::Base(self.name.clone(), clip.clone(), *at))?,
        };
        for (joint, [x, y, z]) in &key.joints {
            let i = skeleton.find(joint).ok_or_else(|| PoseSeqError::Joint(self.name.clone(), joint.clone()))?;
            let offset = Quat::from_euler(EulerRot::XYZ, x.to_radians(), y.to_radians(), z.to_radians());
            pose[i].rotation = (pose[i].rotation * offset).normalize();
        }
        Ok(pose)
    }

    /// The local pose at `t`: a key's own on its time, else the two keys around `t` blended at the later key's ease.
    fn pose_at(&self, poses: &[Vec<Trs>], t: f32, joints: usize) -> Vec<Trs> {
        if let Some(i) = self.keys.iter().position(|k| (k.at - t).abs() <= KEY_SNAP_S) {
            return poses[i].clone();
        }
        let next = self.keys.iter().position(|k| k.at > t).unwrap_or(self.keys.len() - 1).max(1);
        let (k0, k1) = (&self.keys[next - 1], &self.keys[next]);
        let s = k1.ease.apply((t - k0.at) / (k1.at - k0.at));
        (0..joints)
            .map(|i| {
                let (a, b) = (poses[next - 1][i], poses[next][i]);
                Trs { translation: a.translation.lerp(b.translation, s), rotation: a.rotation.slerp(b.rotation, s), scale: a.scale.lerp(b.scale, s) }
            })
            .collect()
    }

    /// Root position and yaw (radians) at `t`: a cubic Hermite through the root keys, Catmull-Rom tangents over the key
    /// times, zero velocity at both ends; held outside the keys.
    fn root_at(&self, t: f32) -> (Vec3, f32) {
        let k = &self.root;
        let value = |r: &RootKey| (Vec3::from(r.pos), r.yaw.to_radians());
        match k.len() {
            0 => return (Vec3::ZERO, 0.0),
            1 => return value(&k[0]),
            _ => {}
        }
        if t <= k[0].at {
            return value(&k[0]);
        }
        let last = k.len() - 1;
        if t >= k[last].at {
            return value(&k[last]);
        }
        let i = k.iter().position(|r| r.at > t).unwrap_or(last) - 1;
        let tangent = |j: usize| {
            if j == 0 || j == last {
                (Vec3::ZERO, 0.0)
            } else {
                let (p0, y0) = value(&k[j - 1]);
                let (p1, y1) = value(&k[j + 1]);
                let dt = k[j + 1].at - k[j - 1].at;
                ((p1 - p0) / dt, (y1 - y0) / dt)
            }
        };
        let h = k[i + 1].at - k[i].at;
        let s = (t - k[i].at) / h;
        let (s2, s3) = (s * s, s * s * s);
        let (h00, h10, h01, h11) = (2.0 * s3 - 3.0 * s2 + 1.0, s3 - 2.0 * s2 + s, -2.0 * s3 + 3.0 * s2, s3 - s2);
        let ((p0, y0), (p1, y1)) = (value(&k[i]), value(&k[i + 1]));
        let ((m0, n0), (m1, n1)) = (tangent(i), tangent(i + 1));
        (p0 * h00 + m0 * (h10 * h) + p1 * h01 + m1 * (h11 * h), y0 * h00 + n0 * h10 * h + y1 * h01 + n1 * h11 * h)
    }
}
