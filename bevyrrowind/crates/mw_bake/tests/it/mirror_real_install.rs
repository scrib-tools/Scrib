//! BG-244: the `mirror` candidates (the right-side seat enters and exits are left-side takes mirrored at the cook) on the
//! Morrowind humanoid: every joint of the mirrored clip is the mirror image of its left/right counterpart in the same
//! take cooked without the mirror, toes, fingers and twist joints included, and a joint on one side only (weapon,
//! shield) rides its parent as in the take. Skips without a Morrowind install or the library files.

use glam::{Affine3A, Quat, Vec3};
use mw_bake::anim::cook_library_clip_report;
use mw_bake::sources::AnimSources;
use mw_graphs::sources::SourcesManifest;
use sf_anim::{Clip, LocalPose, Skeleton};

use crate::gait_heading::lib;

/// How far a mirrored joint may sit or turn from its counterpart's image: the clip compression on both clips (its
/// error grows along the chain).
const TOLERANCE: (f32, f32) = (0.01, 4.0);

/// The joint on the other side (`Bip01 L Toe0` -> `Bip01 R Toe0`, `Left Foot` -> `Right Foot`), itself when the name has
/// no side, `None` when the skeleton has only this side.
fn counterpart(s: &Skeleton, j: usize) -> Option<usize> {
    let name = s.name(j);
    let swap = [(" L ", " R "), (" R ", " L "), ("Left ", "Right "), ("Right ", "Left ")];
    swap.iter().find(|(from, _)| name.contains(from)).map_or(Some(j), |(from, to)| s.find(&name.replace(from, to)))
}

/// Model-space joints and the local pose of `clip` at `t`.
fn sample(s: &Skeleton, clip: &Clip, t: f32) -> (Vec<Affine3A>, Vec<sf_anim::Trs>) {
    let mut pose = LocalPose::rest(s);
    clip.sample(t, &mut pose, None);
    let local = pose.to_vec();
    let mut m: Vec<Affine3A> = Vec::with_capacity(local.len());
    for (j, t) in local.iter().enumerate() {
        let parent = s.parent(j).map_or(Affine3A::IDENTITY, |p| m[p]);
        m.push(parent * t.to_affine());
    }
    (m, local)
}

/// Where joint `j` belongs when it mirrors `p` (posed at `from`): the reflected pose, rest onto rest (the rig's two sides
/// are not exact images of each other).
fn image(from: Affine3A, rest: &[Affine3A], p: usize, j: usize) -> Affine3A {
    let s = Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    s * from * (s * rest[p]).inverse() * rest[j]
}

#[test]
#[ignore = "BG-244 open: every mirrored seat clip misplaces the joints the rig profile does not pair"]
fn mirrored_seat_clips_mirror_every_joint() {
    let Some(lib) = lib() else { return };
    let (manifest, library, s) = (SourcesManifest::builtin(), AnimSources::local(), &lib.target.skeleton);
    let rest = s.rest_model();
    let paired = |j: usize| counterpart(s, j).is_some_and(|c| c != j);
    let mut failures = Vec::new();
    let mut clips = 0;
    for (name, slot) in &manifest.slots {
        let Some(take_ref) = slot.candidates.first().filter(|c| c.mirror.is_some()) else { continue };
        let Some(path) = library.real_path(&AnimSources::virtual_path(&take_ref.source, take_ref.file.as_deref().unwrap())) else {
            eprintln!("{name}: take not in the library; skipping");
            continue;
        };
        // The foot lock and the fits run on the mirrored pose: compare the mirror alone.
        let mut rules = manifest.candidate_rules(slot, take_ref);
        rules.foot_lock = None;
        rules.pelvis_fit = None;
        let cook = |rules: &sf_anim::ClipRules| cook_library_clip_report(&take_ref.source, &path, Some(&take_ref.clip), rules, &lib.target).unwrap().0;
        let mirrored = cook(&rules);
        rules.mirror = None;
        let take = cook(&rules);
        clips += 1;
        // Per joint, its worst distance (m) and angle (deg) from the counterpart's image.
        let mut worst = vec![(0.0f32, 0.0f32); s.len()];
        for k in 0..=20u8 {
            let at = take.duration * f32::from(k) / 20.0;
            let ((got, got_local), (from, from_local)) = (sample(s, &mirrored, at), sample(s, &take, at));
            for j in 0..s.len() {
                let (d, angle) = if let Some(p) = counterpart(s, j).filter(|&p| p != j || !has_paired_parent(s, j, &paired)) {
                    let want = image(from[p], &rest, p, j);
                    let turn = |m: &Affine3A| Quat::from_mat3a(&m.matrix3).normalize();
                    (Vec3::from(got[j].translation).distance(Vec3::from(want.translation)), turn(&got[j]).angle_between(turn(&want)))
                } else {
                    (got_local[j].translation.distance(from_local[j].translation), got_local[j].rotation.angle_between(from_local[j].rotation))
                };
                worst[j] = (worst[j].0.max(d), worst[j].1.max(angle.to_degrees()));
            }
        }
        let bad: Vec<String> = (0..s.len())
            .filter(|&j| worst[j].0 > TOLERANCE.0 || worst[j].1 > TOLERANCE.1)
            .map(|j| format!("{} {:.1} cm {:.0} deg", s.name(j), worst[j].0 * 100.0, worst[j].1))
            .collect();
        let most = worst.iter().fold((0.0f32, 0.0f32), |m, w| (m.0.max(w.0), m.1.max(w.1)));
        println!("{name}: worst {:.2} cm {:.1} deg; off: {}", most.0 * 100.0, most.1, if bad.is_empty() { "none".to_owned() } else { bad.join(", ") });
        if !bad.is_empty() {
            failures.push(name.clone());
        }
    }
    assert!(failures.is_empty(), "{} of {clips} mirrored clips misplace joints: {failures:?}", failures.len());
}

/// A joint without a side of its own below a limb (a weapon or shield bone).
fn has_paired_parent(s: &Skeleton, j: usize, paired: &impl Fn(usize) -> bool) -> bool {
    std::iter::successors(s.parent(j), |&p| s.parent(p)).any(paired)
}
