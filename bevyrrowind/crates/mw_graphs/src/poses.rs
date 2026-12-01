//! Key-pose moves (AN37; `bevyrrowind/docs/specs/combat-clips.md` "Missing moves", `superfargoth/docs/specs/animation.md`
//! "Key-pose sequences"): the moves Morrowind never recorded (backstep, parry, riposte, kick, held guards, the parried
//! recoil, a jumping attack), authored as `sf_anim::PoseSeq` RON under `data/animation/poses/` and shipped in the
//! [`crate::builtin_source`] layer, so a mod file at the same path replaces one. A graph clip names one as
//! `pose:<name>` ([`POSE_PREFIX`]); its key poses start from Morrowind's own clips (`from: Clip(clip: "Idle1h", ..)`,
//! resolved on the actor's skeleton), so the cooked move fits every humanoid set. The bake cooks them
//! (`mw_bake::anim` step `mw.anim.pose`); [`crate::AnimSet`] does the same in memory.

use std::sync::Arc;

use sf_anim::{Clip, CookSettings, LocalPose, PoseBase, PoseSeq, Skeleton, Trs, cook_frames};

/// A graph clip reference to a key-pose move: `pose:<name>`.
pub const POSE_PREFIX: &str = "pose:";

/// The shipped moves: `(name, RON text)`.
pub const POSES: [(&str, &str); 10] = [
    ("backstep", include_str!("../data/animation/poses/backstep.pose.ron")),
    ("parry_1h", include_str!("../data/animation/poses/parry_1h.pose.ron")),
    ("riposte_1h", include_str!("../data/animation/poses/riposte_1h.pose.ron")),
    ("kick", include_str!("../data/animation/poses/kick.pose.ron")),
    ("guard_1h", include_str!("../data/animation/poses/guard_1h.pose.ron")),
    ("guard_2h", include_str!("../data/animation/poses/guard_2h.pose.ron")),
    ("guard_shield", include_str!("../data/animation/poses/guard_shield.pose.ron")),
    ("parried", include_str!("../data/animation/poses/parried.pose.ron")),
    ("jump_attack_1h", include_str!("../data/animation/poses/jump_attack_1h.pose.ron")),
    ("drink", include_str!("../data/animation/poses/drink.pose.ron")),
];

/// The VFS path of move `name`.
pub fn pose_path(name: &str) -> String {
    format!("animation/poses/{name}.pose.ron")
}

/// The move a `pose:<name>` reference names.
pub fn pose_name(reference: &str) -> Option<&str> {
    reference.strip_prefix(POSE_PREFIX).filter(|n| !n.is_empty())
}

/// The shipped RON of move `name`.
pub fn builtin_pose(name: &str) -> Option<&'static str> {
    POSES.iter().find(|(n, _)| *n == name).map(|(_, text)| *text)
}

/// Parses a move's RON.
pub fn parse_pose(text: &str) -> Result<PoseSeq, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

/// The base clips a move's keys read (`from: Clip(..)`), each once, in key order.
pub fn base_clips(seq: &PoseSeq) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for k in &seq.keys {
        if let PoseBase::Clip { clip, .. } = &k.pose.from
            && !out.contains(&clip.as_str())
        {
            out.push(clip);
        }
    }
    out
}

/// Cooks a move on `skeleton`; `base` returns the cooked clip of a base reference (`None`: it doesn't resolve). The
/// clip is named `reference`.
pub fn cook_pose(seq: &PoseSeq, reference: &str, skeleton: &Skeleton, base: &dyn Fn(&str) -> Option<Arc<Clip>>) -> Result<Clip, String> {
    let bases: Vec<(&str, Arc<Clip>)> = base_clips(seq).into_iter().filter_map(|c| base(c).map(|clip| (c, clip))).collect();
    let sample = |clip: &str, at: f32| -> Option<Vec<Trs>> {
        let (_, c) = bases.iter().find(|(n, _)| *n == clip)?;
        let mut pose = LocalPose::new(skeleton.len());
        c.sample(at, &mut pose, None);
        Some((0..skeleton.len()).map(|j| pose.get(j)).collect())
    };
    let frames = seq.frames(skeleton, &sample).map_err(|e| format!("{reference}: {e}"))?;
    let mut clip = cook_frames(skeleton, &frames, &CookSettings::default()).map_err(|e| format!("{reference}: {e}"))?;
    reference.clone_into(&mut clip.name);
    Ok(clip)
}
