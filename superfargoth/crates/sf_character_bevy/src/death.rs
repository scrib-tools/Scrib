//! Deaths that last (save.md "Dead actors"): a dead actor placement stays dead across cell streaming and saves.
//!
//! - **The fact** ([`DeathFact`]) is the [`DEATH_STATE_OWNER`] state blob of the actor's placement in the world
//!   overlay, so the overlay's save section carries it and a cell that loads again reads it; an overlay (or a save)
//!   without it holds no dead actor, so older saves load as they did. The host writes it when its own death lands
//!   ([`record_death`]); the first death's time is kept.
//! - **Pinned**: recording a death clears the placement's reset stamp, so no cell reset brings the actor back alive.
//!   Corpse disposal and respawn (a game's corpse-clear and respawn delays, counted from the saved time of death)
//!   are a later rule that reads [`DeathFact::died_ms`].
//! - **Spawned dead** ([`mark_died_before`]): a character spawned from a placement whose overlay holds the fact gets
//!   [`DiedBefore`]; the host lays it out dead (its death pose, no AI), as `OpenMW` plays a loaded dead actor's death
//!   animation from its end (apps/openmw/mwmechanics/character.cpp 946-967 and 2438-2447, commit bbd200cd).
//!
//! - **The rest pose** ([`DeathPose`], owner 2026-12-20 "a reloaded corpse comes back exactly as it lay"): the
//!   [`DEATH_POSE_STATE_OWNER`] blob beside the fact holds the skeleton's local pose and the rig's scale as the body
//!   lay once it came to rest ([`record_death_pose`], written by the host when the physics layer marks the pose
//!   `PoseAtRest`, cleared when the body moves again). A placement spawned with it gets [`RestPoseBefore`]: the host
//!   shows that pose at once and hands the body to its physics layer lying still (no fall). Without it (an older save,
//!   a save taken while the body still fell) the host lays the body out as before.
//! - **What it had out** ([`DEATH_READINESS_STATE_OWNER`]): one that died with its weapon out has it out when spawned
//!   again ([`CharacterReadiness`]); without the blob (an older save, too) it has it put away.
//!
//! What `OpenMW` saves of a dead actor (components/esm3/creaturestats.hpp 55-88, cpp 233-285, commit bbd200cd): the
//! dead flags, the death animation's index and the time of death; health stays 0. Here: the fact and its time, and
//! the pose the ragdoll left (where the body lies is its placement, kept there by the host's pose writes).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_anim::Trs;
use sf_character::Readiness;
use sf_records::RecordId;
use sf_world::{PlacementId, PlacementOverlay, ResetClass};
use sf_world_bevy::WorldOverlay;

use crate::{CharacterPlacement, CharacterReadiness};

/// The overlay state blob of a dead actor ([`DeathFact`]).
pub const DEATH_STATE_OWNER: &str = "death";

/// The blob's layout version (a byte before the fields).
// tunables: const (format version)
const DEATH_BLOB_VERSION: u8 = 1;

/// A dead actor's saved fact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeathFact {
    /// The host's game milliseconds at the death (`sf_ids::GameInstant`'s).
    pub died_ms: u64,
}

impl DeathFact {
    fn encode(self) -> Vec<u8> {
        std::iter::once(DEATH_BLOB_VERSION).chain(self.died_ms.to_le_bytes()).collect()
    }

    /// Any blob means dead: one this build cannot read (a newer layout) is a death with no known time.
    fn decode(bytes: &[u8]) -> Self {
        match bytes.split_first() {
            Some((&DEATH_BLOB_VERSION, rest)) => rest.try_into().map_or_else(|_| Self::default(), |b| Self { died_ms: u64::from_le_bytes(b) }),
            _ => Self::default(),
        }
    }
}

/// A placement character died, for good and for the first time: sent once per death, by the host, when
/// [`record_death`] kept it (a body laid out again after a load sends none). Quests and scripts count these.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct CharacterDied {
    pub placement: PlacementId,
    /// Its base record (`None`: a ready recipe, which has none).
    pub record: Option<RecordId>,
}

/// Records that placement `id` died (module docs). An actor already recorded dead keeps its first fact: false.
pub fn record_death(overlay: &mut PlacementOverlay, id: PlacementId, fact: DeathFact) -> bool {
    if overlay.state(id, DEATH_STATE_OWNER).is_some() {
        return false;
    }
    overlay.set_state(id, DEATH_STATE_OWNER, fact.encode());
    overlay.mark(id, ResetClass::Pinned, fact.died_ms);
    true
}

/// The death fact of placement `id`, if it died.
#[must_use]
pub fn death_of(overlay: &PlacementOverlay, id: PlacementId) -> Option<DeathFact> {
    overlay.state(id, DEATH_STATE_OWNER).map(DeathFact::decode)
}

/// The overlay state blob of a dead actor that had its weapon out: one byte, [`DRAWN`].
pub const DEATH_READINESS_STATE_OWNER: &str = "death_readiness";

// tunables: const (format value)
const DRAWN: u8 = 1;

/// Keeps what placement `id` had out as it died (module docs); written beside its [`record_death`], only for drawn.
pub fn record_death_readiness(overlay: &mut PlacementOverlay, id: PlacementId, readiness: Readiness) {
    if readiness == Readiness::Drawn {
        overlay.set_state(id, DEATH_READINESS_STATE_OWNER, vec![DRAWN]);
    }
}

/// Whether dead placement `id` had its weapon out.
#[must_use]
pub fn death_readiness_of(overlay: &PlacementOverlay, id: PlacementId) -> Readiness {
    match overlay.state(id, DEATH_READINESS_STATE_OWNER) {
        Some([DRAWN]) => Readiness::Drawn,
        _ => Readiness::Sheathed,
    }
}

/// The overlay state blob of a dead actor's rest pose ([`DeathPose`]).
pub const DEATH_POSE_STATE_OWNER: &str = "death_pose";

/// The pose blob's layout version (a byte before the fields).
// tunables: const (format version)
const DEATH_POSE_BLOB_VERSION: u8 = 2;

/// Quaternion components are stored as `i16` of this scale (format; error under 2e-5 per component).
// tunables: const (quantisation scale of the format)
const QUAT_SCALE: f32 = 32767.0;

/// Joint flag: the joint's scale follows (else 1).
// tunables: const (format bit)
const SCALED: u8 = 1;

/// A dead body's pose as it lay at rest (module docs): per skeleton joint, the local transform the animator showed
/// (the physics layer's `PhysicsPose`), the rig's own scale (a ragdoll makes it uniform while it holds the body), and
/// the identity of the skeleton it was taken on (`sf_anim::Skeleton::id`: its joints' names and parents, in order): a host shows it only on that same skeleton (a
/// mod that reorders or renames joints, even keeping their count, gets the crumple, never a garbled body).
///
/// Layout (version 2, little endian): version byte, skeleton key (u64), rig scale (3 x f32), joint count (u16), then
/// per joint a flag byte (bit 0: scale follows), translation (3 x f32), rotation (4 x i16 of [`QUAT_SCALE`], sign
/// chosen so w >= 0), scale (3 x f32, only when flagged). About 21 bytes a joint. Rotations come back within 1e-4 rad
/// (unit length within 6e-5, not renormalized); translations and scales exactly; a decoded pose encodes to the same
/// bytes. A blob whose rig scale is not finite and positive or whose rotations are not unit reads as no pose.
/// Version 1 (no skeleton key; on main for a few hours, 2026-12-20) reads as no pose: its fit can't be told, and the
/// crumple is the fallback every unreadable pose takes.
#[derive(Clone, Debug, PartialEq)]
pub struct DeathPose {
    /// The skeleton the pose was taken on (`sf_anim::Skeleton::id`).
    pub skeleton: u64,
    /// The rig's (the `Animator` entity's) local scale.
    pub rig_scale: Vec3,
    /// Local transform per skeleton joint.
    pub joints: Vec<Trs>,
}

impl DeathPose {
    /// The blob (layout on [`DeathPose`]).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(23 + self.joints.len() * 33);
        out.push(DEATH_POSE_BLOB_VERSION);
        out.extend(self.skeleton.to_le_bytes());
        push_vec3(&mut out, self.rig_scale);
        let count = u16::try_from(self.joints.len()).unwrap_or(u16::MAX);
        out.extend(count.to_le_bytes());
        for j in self.joints.iter().take(usize::from(count)) {
            let scaled = j.scale != Vec3::ONE;
            out.push(if scaled { SCALED } else { 0 });
            push_vec3(&mut out, j.translation);
            // A decoded rotation is unit within the quantisation already: left as is, it encodes to the same bytes.
            let q = if j.rotation.is_normalized() { j.rotation } else { j.rotation.normalize() };
            let q = if q.w < 0.0 { -q } else { q };
            for c in q.to_array() {
                // Truncation is the format: |c| <= 1 after the normalize.
                #[allow(clippy::cast_possible_truncation)]
                out.extend(((c * QUAT_SCALE).round() as i16).to_le_bytes());
            }
            if scaled {
                push_vec3(&mut out, j.scale);
            }
        }
        out
    }

    /// The pose in `bytes`; `None` for a layout this build does not know or a short blob (the host then lays the
    /// body out as if no pose was saved).
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (&version, mut rest) = bytes.split_first()?;
        if version != DEATH_POSE_BLOB_VERSION {
            return None;
        }
        let skeleton = u64::from_le_bytes(take(&mut rest)?);
        let rig_scale = take_vec3(&mut rest)?;
        if !(rig_scale.is_finite() && rig_scale.min_element() > 0.0) {
            return None;
        }
        let count = u16::from_le_bytes(take(&mut rest)?);
        let mut joints = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let [flags] = take(&mut rest)?;
            let translation = take_vec3(&mut rest)?;
            let mut q = [0.0f32; 4];
            for c in &mut q {
                *c = f32::from(i16::from_le_bytes(take(&mut rest)?)) / QUAT_SCALE;
            }
            // Not normalized (unit within 6e-5): a saved pose loaded and saved again keeps its bytes.
            let rotation = Quat::from_array(q);
            if (rotation.length_squared() - 1.0).abs() > UNIT_SLACK {
                return None;
            }
            let scale = if flags & SCALED != 0 { take_vec3(&mut rest)? } else { Vec3::ONE };
            joints.push(Trs { translation, rotation, scale });
        }
        (rest.is_empty() && all_finite(&joints)).then_some(Self { skeleton, rig_scale, joints })
    }
}

/// How far a stored rotation's squared length may be from 1 (a saved one is within 1.2e-4; past this it is damage).
// tunables: const (format sanity bound, ~80x the quantisation error)
const UNIT_SLACK: f32 = 1e-2;

fn all_finite(joints: &[Trs]) -> bool {
    joints.iter().all(|j| j.rotation.is_finite() && j.translation.is_finite() && j.scale.is_finite())
}

fn push_vec3(out: &mut Vec<u8>, v: Vec3) {
    for c in v.to_array() {
        out.extend(c.to_le_bytes());
    }
}

fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = rest.split_first_chunk::<N>()?;
    *rest = tail;
    Some(*head)
}

fn take_vec3(rest: &mut &[u8]) -> Option<Vec3> {
    let mut v = [0.0f32; 3];
    for c in &mut v {
        *c = f32::from_le_bytes(take(rest)?);
    }
    Some(Vec3::from_array(v))
}

/// Keeps `pose` as the rest pose of dead placement `id` (module docs); replaces an earlier one.
pub fn record_death_pose(overlay: &mut PlacementOverlay, id: PlacementId, pose: &DeathPose) {
    overlay.set_state(id, DEATH_POSE_STATE_OWNER, pose.encode());
}

/// Forgets the rest pose of placement `id` (its body moves again: dragged, pushed).
pub fn clear_death_pose(overlay: &mut PlacementOverlay, id: PlacementId) {
    overlay.clear_state(id, DEATH_POSE_STATE_OWNER);
}

/// The rest pose of dead placement `id`, if one was kept and this build reads its layout.
#[must_use]
pub fn death_pose_of(overlay: &PlacementOverlay, id: PlacementId) -> Option<DeathPose> {
    overlay.state(id, DEATH_POSE_STATE_OWNER).and_then(DeathPose::decode)
}

/// On a character spawned from a placement that died before (module docs): the host lays it out dead.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiedBefore(pub DeathFact);

/// Beside [`DiedBefore`] when the placement kept its rest pose (module docs): the host lays the body out in it.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct RestPoseBefore(pub Arc<DeathPose>);

/// New placement characters whose placement holds a [`DeathFact`] get [`DiedBefore`] and what they had out (any
/// spawner: the stock one, a level's, a test's).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn mark_died_before(mut commands: Commands, fresh: Query<(Entity, &CharacterPlacement), Added<CharacterPlacement>>, overlay: Option<Res<WorldOverlay>>) {
    let Some(overlay) = overlay else { return };
    if fresh.is_empty() {
        return;
    }
    let overlay = overlay.0.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (entity, placement) in &fresh {
        if let Some(fact) = death_of(&overlay, placement.0) {
            commands.entity(entity).try_insert(DiedBefore(fact));
            if death_readiness_of(&overlay, placement.0) == Readiness::Drawn {
                commands.entity(entity).try_insert(CharacterReadiness(Readiness::Drawn));
            }
            if let Some(pose) = death_pose_of(&overlay, placement.0) {
                commands.entity(entity).try_insert(RestPoseBefore(Arc::new(pose)));
            }
        }
    }
}

#[cfg(test)]
mod pose_tests {
    use super::*;

    fn pose() -> DeathPose {
        let joints = (0..70u8)
            .map(|i| {
                let f = f32::from(i);
                Trs {
                    translation: Vec3::new(f * 0.013, -f * 0.2, 1.0 / (f + 1.0)),
                    rotation: Quat::from_euler(bevy_math::EulerRot::YXZ, f * 0.31, -f * 0.17, f * 0.07 - 2.0),
                    scale: if i % 9 == 0 { Vec3::new(1.0, 1.2, 0.9) } else { Vec3::ONE },
                }
            })
            .collect();
        DeathPose { skeleton: 0x1234_5678_9abc_def0, rig_scale: Vec3::splat(1.05), joints }
    }

    #[test]
    fn a_rest_pose_round_trips_within_the_quantisation_and_re_encodes_to_the_same_bytes() {
        let pose = pose();
        let bytes = pose.encode();
        let back = DeathPose::decode(&bytes).expect("own layout");
        assert_eq!((back.skeleton, back.rig_scale), (pose.skeleton, pose.rig_scale));
        assert_eq!(back.joints.len(), pose.joints.len());
        for (a, b) in pose.joints.iter().zip(&back.joints) {
            assert_eq!((a.translation, a.scale), (b.translation, b.scale), "exact");
            // The rotation between them, rad (2 |xyz| of the difference: `angle_between`'s acos is coarse near 0 in f32).
            let error = 2.0 * (a.rotation * b.rotation.inverse()).xyz().length();
            assert!(error < 1e-4, "{error} rad");
        }
        assert_eq!(back.encode(), bytes, "stable: a reload and a save again change nothing");
        assert!(bytes.len() <= 23 + 70 * 21 + 8 * 12, "compact: {} bytes", bytes.len());
    }

    #[test]
    fn unknown_or_damaged_pose_blobs_read_as_no_pose() {
        let bytes = pose().encode();
        assert_eq!(DeathPose::decode(&[]), None);
        assert_eq!(DeathPose::decode(&[3, 0, 0]), None, "a newer layout");
        let mut v1 = bytes.clone();
        v1[0] = 1;
        assert_eq!(DeathPose::decode(&v1), None, "layout 1: no skeleton key, its fit can't be told");
        assert_eq!(DeathPose::decode(&bytes[..bytes.len() - 1]), None, "short");
        let mut long = bytes.clone();
        long.push(0);
        assert_eq!(DeathPose::decode(&long), None, "trailing bytes");
        // The rig scale (bytes 9..21) damaged: NaN, zero, negative.
        for bad in [f32::NAN, 0.0, -1.0, f32::INFINITY] {
            let mut b = bytes.clone();
            b[13..17].copy_from_slice(&bad.to_le_bytes());
            assert_eq!(DeathPose::decode(&b), None, "rig scale {bad}");
        }
        // The first joint's rotation (after its flag and translation: 23 + 1 + 12) zeroed, then stretched.
        let q = 23 + 1 + 12;
        let mut zero = bytes.clone();
        zero[q..q + 8].fill(0);
        assert_eq!(DeathPose::decode(&zero), None, "an all-zero rotation");
        let mut long_q = bytes;
        long_q[q..q + 8].copy_from_slice(&[0xff, 0x7f, 0xff, 0x7f, 0xff, 0x7f, 0xff, 0x7f]);
        assert_eq!(DeathPose::decode(&long_q), None, "a rotation of length 2");
    }

    #[test]
    fn the_pose_is_kept_beside_the_fact_and_cleared_on_its_own() {
        let mut overlay = PlacementOverlay::default();
        let id = PlacementId(7);
        assert!(record_death(&mut overlay, id, DeathFact { died_ms: 5 }));
        assert_eq!(death_pose_of(&overlay, id), None, "an older save: the fact alone");
        record_death_pose(&mut overlay, id, &pose());
        assert_eq!(death_pose_of(&overlay, id).map(|p| p.joints.len()), Some(70));
        clear_death_pose(&mut overlay, id);
        assert_eq!(death_pose_of(&overlay, id), None);
        assert_eq!(death_of(&overlay, id), Some(DeathFact { died_ms: 5 }), "the fact stays");
    }
}
