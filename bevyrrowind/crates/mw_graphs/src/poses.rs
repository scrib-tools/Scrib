//! Key-pose moves (AN37; `bevyrrowind/docs/specs/combat-clips.md` "Missing moves", `superfargoth/docs/specs/animation.md`
//! "Key-pose sequences"): the moves Morrowind never recorded (backstep, parry, riposte, kick, held guards, the parried
//! recoil, a jumping attack), authored as `sf_anim::PoseSeq` RON in the base folder
//! (`bevyrrowind/base/animation/poses/`), so a mod file at the same path replaces one. A graph clip names one as
//! `pose:<name>` ([`POSE_PREFIX`]); its key poses start from Morrowind's own clips (`from: Clip(clip: "Idle1h", ..)`,
//! resolved on the actor's skeleton), so the cooked move fits every humanoid set. The bake cooks them
//! (`mw_bake::anim` step `mw.anim.pose`); [`crate::AnimSet`] does the same in memory.

use std::sync::Arc;

use sf_anim::{Clip, CookSettings, LocalPose, PoseBase, PoseSeq, Skeleton, Trs, cook_frames};

/// A graph clip reference to a key-pose move: `pose:<name>`.
pub const POSE_PREFIX: &str = "pose:";

/// The folder of the moves.
pub const POSES_DIR: &str = "animation/poses";
const POSE_EXTENSION: &str = "pose.ron";

/// The VFS path of move `name`.
pub fn pose_path(name: &str) -> String {
    format!("{POSES_DIR}/{name}.{POSE_EXTENSION}")
}

/// The move a `pose:<name>` reference names.
pub fn pose_name(reference: &str) -> Option<&str> {
    reference.strip_prefix(POSE_PREFIX).filter(|n| !n.is_empty())
}

/// The shipped moves' names, sorted: the files of [`POSES_DIR`].
pub fn builtin_poses() -> Vec<String> {
    let name = |path: String| Some(path.strip_prefix(POSES_DIR)?.strip_prefix('/')?.strip_suffix(POSE_EXTENSION)?.strip_suffix('.')?.to_owned());
    mw_base::GAME.files(POSES_DIR, POSE_EXTENSION).into_iter().filter_map(name).collect()
}

/// The shipped RON of move `name`.
pub fn builtin_pose(name: &str) -> Option<String> {
    builtin_poses().iter().any(|n| n == name).then(|| mw_base::GAME.text(&pose_path(name)))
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
