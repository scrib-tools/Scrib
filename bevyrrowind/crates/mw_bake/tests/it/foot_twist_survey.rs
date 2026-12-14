//! Foot twist of raw library takes on the Morrowind humanoid (owner 2026-12-15, clip-preview `--browse` on Bandai
//! Namco takes: "the feet seem to twist a lot"). Measurement only, no limits.
//!
//! `measure_foot_twist`: a few Bandai takes and one LAFAN1 walk (control, judged "feet planted, fine") cooked as the
//! clip browser cooks them ([`mw_bake::anim::cook_library_clip`], review rules), once as shipped (leg IK on the target
//! rig) and once with the target's leg IK off (pure FK: every mapped joint takes the source's model-space delta). Per
//! foot it prints, in degrees, over the source's planted (stance) frames:
//! - the retarget poses' toe-out: the toe direction (foot joint to toes joint, on the ground plane) against the pelvis
//!   forward (left hip minus right hip, crossed with up), out positive; the canonical retarget pose points it at 0;
//! - `toe-out source`: the source's toe-out per frame;
//! - `YAW ERROR`: the shipped target foot's toe-out minus the source's. The target's is the direction its retarget pose
//!   points forward (+Z), since `base_anim` has no toes bone (its foot's first child, a body-part node, is printed too
//!   but is not the mesh's toe direction); mean, p95 and largest. The last line per take: both sides' mean and L-R;
//! - `IK turn`: the angle the IK pass turns the foot by (its model rotation, I against F), and the part of it about
//!   the shank axis (`twist`), mean, p95 and largest.
//!
//! Run with `cargo test -p mw_bake --test it foot_twist_survey:: -- --ignored --nocapture`; skips without a Morrowind
//! install or the library folders (`animation packs/bandai-look`, `animation packs/lafan1-look`).
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_lines)]

use std::path::{Path, PathBuf};

use glam::{Affine3A, Quat, Vec3};
use mw_anim::rig;
use mw_bake::anim::{HumanoidTarget, cook_library_clip, library_rig};
use mw_bake::sources::AnimSources;
use mw_graphs::HUMANOID_SETS;
use mw_install::MorrowindInstall;
use sf_anim::{BoundSource, Clip, ClipRules, LocalPose, Looping, RootMotionMode, RootMotionRules, Skeleton, SkeletonRules, Trs};
use sf_character::{HumanoidBone, Limb, RigMap, Side};
use sf_vfs::{Vfs, VfsPath};

/// The clip browser's review rules (`mw_viewers_bevy`, `clip_preview::cook::preview_rules`).
fn review_rules() -> ClipRules {
    ClipRules { looping: Looping::Once, root_motion: RootMotionRules { mode: RootMotionMode::Drive, ..RootMotionRules::default() }, ..ClipRules::default() }
}

fn target() -> Option<HumanoidTarget> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).unwrap().vfs;
    let bytes = vfs.read(&VfsPath::new(HUMANOID_SETS[0].skeleton).unwrap()).unwrap();
    Some(HumanoidTarget::new(rig::skeleton(&mw_nif::load(&bytes).unwrap()).unwrap()).unwrap())
}

/// (source id, file) of the surveyed takes that are present.
fn takes() -> Vec<(&'static str, PathBuf)> {
    let packs = AnimSources::local().dir;
    let mut out = Vec::new();
    for (source, rel) in [
        ("lafan1", "lafan1-look/walk/walk1_subject1.bvh"),
        ("bandai_namco", "bandai-look/d1-walk/dataset-1_walk_normal_001.bvh"),
        ("bandai_namco", "bandai-look/d1-walk/dataset-1_walk_active_001.bvh"),
        ("bandai_namco", "bandai-look/d2-walk/dataset-2_walk_normal_001.bvh"),
        ("bandai_namco", "bandai-look/d1-run/dataset-1_run_normal_001.bvh"),
        ("bandai_namco", "bandai-look/d1-run/dataset-1_run_active_001.bvh"),
    ] {
        let path = packs.join(rel);
        if path.exists() {
            out.push((source, path));
        } else {
            eprintln!("{} missing; skipping it", path.display());
        }
    }
    out
}

fn model_of(skeleton: &Skeleton, pose: &[Trs]) -> Vec<Affine3A> {
    let mut m: Vec<Affine3A> = Vec::with_capacity(pose.len());
    for (j, t) in pose.iter().enumerate() {
        let parent = skeleton.parent(j).map_or(Affine3A::IDENTITY, |p| m[p]);
        m.push(parent * t.to_affine());
    }
    m
}

fn pos(m: &Affine3A) -> Vec3 {
    Vec3::from(m.translation)
}

fn rot(m: &Affine3A) -> Quat {
    m.to_scale_rotation_translation().1.normalize()
}

/// The leg joints of one side: (upper leg, lower leg, foot, toes) and the two upper legs (left, right).
struct Leg {
    upper: usize,
    knee: usize,
    foot: usize,
    toes: usize,
    hips: (usize, usize),
    side: f32,
}

fn leg(skeleton: &Skeleton, map: &RigMap, side: Side) -> Option<Leg> {
    let j = |s: Side, l: Limb| HumanoidBone::limb(s, l).and_then(|b| map.joint(b)).and_then(|n| skeleton.find(n));
    let foot = j(side, Limb::Foot)?;
    // The toes bone, else the foot's first child (a rig whose map has no toes).
    let toes = j(side, Limb::Toes).or_else(|| (0..skeleton.len()).find(|&k| skeleton.parent(k) == Some(foot)))?;
    Some(Leg {
        upper: j(side, Limb::UpperLeg)?,
        knee: j(side, Limb::LowerLeg)?,
        foot,
        toes,
        hips: (j(Side::Left, Limb::UpperLeg)?, j(Side::Right, Limb::UpperLeg)?),
        side: side.sign(),
    })
}

/// Signed twist of `q` about `axis`, degrees.
fn twist_deg(q: Quat, axis: Vec3) -> f32 {
    let p = Vec3::new(q.x, q.y, q.z).dot(axis);
    let t = Quat::from_xyzw(axis.x * p, axis.y * p, axis.z * p, q.w).normalize();
    let (a, angle) = t.to_axis_angle();
    let angle = if angle > std::f32::consts::PI { angle - std::f32::consts::TAU } else { angle };
    (angle * a.dot(axis).signum()).to_degrees()
}

fn wrap(d: f32) -> f32 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

#[derive(Default)]
struct Series(Vec<f32>);

impl Series {
    fn mean(&self) -> f32 {
        self.0.iter().sum::<f32>() / self.0.len().max(1) as f32
    }
    fn std(&self) -> f32 {
        let m = self.mean();
        (self.0.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / self.0.len().max(1) as f32).sqrt()
    }
    fn max_abs(&self) -> f32 {
        self.0.iter().fold(0.0f32, |a, v| a.max(v.abs()))
    }
    fn p95_abs(&self) -> f32 {
        let mut v: Vec<f32> = self.0.iter().map(|x| x.abs()).collect();
        v.sort_by(f32::total_cmp);
        v.get(((v.len() as f32 * 0.95) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0)
    }
}

fn sample(skeleton: &Skeleton, clip: &Clip, t: f32) -> Vec<Affine3A> {
    let mut pose = LocalPose::new(skeleton.len());
    clip.sample(t, &mut pose, None);
    let trs: Vec<Trs> = (0..skeleton.len()).map(|j| pose.get(j)).collect();
    model_of(skeleton, &trs)
}

/// Model rotations of a map's retarget pose.
fn ref_rotations(skeleton: &Skeleton, map: &RigMap) -> Vec<Quat> {
    model_of(skeleton, &map.retarget_pose_local(skeleton)).iter().map(rot).collect()
}

/// Toe-out of a direction against the pelvis forward of `m`, degrees, out positive.
fn toe_out_of(m: &[Affine3A], leg: &Leg, dir: Vec3) -> f32 {
    let left = (pos(&m[leg.hips.0]) - pos(&m[leg.hips.1])).with_y(0.0);
    let forward = left.cross(Vec3::Y).normalize_or_zero();
    let toe = dir.with_y(0.0).normalize_or_zero();
    forward.cross(toe).y.atan2(forward.dot(toe)).to_degrees() * leg.side
}

/// The mean hinge axis of the relative rotations `rels` (model space, in the retarget pose's frame) that turn by more
/// than `min_deg`: its yaw off the X axis toward forward (+Z), degrees, and how many frames bent that far.
fn hinge_yaw(rels: &[Quat], min_deg: f32) -> (f32, usize) {
    let mut sum = Vec3::ZERO;
    let mut n = 0;
    for q in rels {
        let (axis, angle) = q.to_axis_angle();
        let angle = if angle > std::f32::consts::PI { std::f32::consts::TAU - angle } else { angle };
        if angle.to_degrees() > min_deg {
            sum += axis * axis.x.signum();
            n += 1;
        }
    }
    let a = sum.with_y(0.0).normalize_or_zero();
    (a.z.atan2(a.x).to_degrees(), n)
}

fn survey(source: &str, path: &Path, target: &HumanoidTarget) -> Option<[f32; 2]> {
    let label = path.file_stem().unwrap().to_string_lossy();
    // The shipped cook, and the same with the target's leg IK off.
    let rules = review_rules();
    let shipped = match cook_library_clip(source, path, None, &rules, target) {
        Ok(c) => c,
        Err(e) => {
            println!("{label}: cook failed: {e}");
            return None;
        }
    };
    let mut fk_target = target.clone();
    for c in &mut fk_target.rig.chains {
        c.ik = false;
    }
    let fk = cook_library_clip(source, path, None, &rules, &fk_target).unwrap();

    // The source, sampled on its own skeleton as the cook imports it.
    let importers = mw_bake::anim::anim_importers();
    let virtual_path = AnimSources::virtual_path(source, &path.file_name().unwrap().to_string_lossy());
    let src = importers.for_path(&virtual_path).unwrap().import(&virtual_path, &std::fs::read(path).unwrap()).unwrap();
    let srules = SkeletonRules { root_motion_joint: src.root_motion.clone(), ..mw_bake::anim::MwAnimRules::skeleton_rules() };
    let (s_skel, _) = Skeleton::with_rules(src.skeleton.as_ref().unwrap(), &srules).unwrap();
    let (s_map, _) = library_rig(&s_skel, source).unwrap();
    let bound = BoundSource::new(&src.clips[0], &s_skel);
    let s_ref = ref_rotations(&s_skel, &s_map);
    let t_ref = ref_rotations(&target.skeleton, &target.map);
    let s_ref_model = model_of(&s_skel, &s_map.retarget_pose_local(&s_skel));
    let t_ref_model = model_of(&target.skeleton, &target.map.retarget_pose_local(&target.skeleton));
    let mut yaw_err = [0.0f32; 2];

    let n = (shipped.duration * 30.0) as usize;
    let mut s_local = vec![Trs::IDENTITY; s_skel.len()];
    let frames: Vec<(Vec<Affine3A>, Vec<Affine3A>, Vec<Affine3A>)> = (0..n)
        .map(|k| {
            let t = k as f32 / 30.0;
            bound.sample(t, s_skel.rest(), &mut s_local);
            (model_of(&s_skel, &s_local), sample(&target.skeleton, &fk, t), sample(&target.skeleton, &shipped, t))
        })
        .collect();

    println!("\n{label} ({source}), {:.1} s, {n} frames", shipped.duration);
    for (si, side) in [Side::Left, Side::Right].into_iter().enumerate() {
        let (Some(sl), Some(tl)) = (leg(&s_skel, &s_map, side), leg(&target.skeleton, &target.map, side)) else {
            println!("  {side:?}: leg not mapped");
            continue;
        };
        // The source's retarget pose: where its toes point (the target's foot points along +Z there).
        let ref_toe = pos(&s_ref_model[sl.toes]) - pos(&s_ref_model[sl.foot]);
        let ref_pitch = (-ref_toe.y).atan2(ref_toe.with_y(0.0).length()).to_degrees();
        println!(
            "  {side:?}: source retarget pose toes {:+.1} deg out, {:.1} deg down (canonical: 0 out)",
            toe_out_of(&s_ref_model, &sl, ref_toe),
            ref_pitch
        );
        let t_ref_toe = pos(&t_ref_model[tl.toes]) - pos(&t_ref_model[tl.foot]);
        println!(
            "    target retarget pose toes {:+.1} deg out ({} -> {}, toes mapped: {})",
            toe_out_of(&t_ref_model, &tl, t_ref_toe),
            target.skeleton.name(tl.foot),
            target.skeleton.name(tl.toes),
            HumanoidBone::limb(side, Limb::Toes).and_then(|b| target.map.joint(b)).is_some()
        );
        // Knee and ankle hinge axes as the target receives them (model-space deltas, retarget-pose frame).
        let delta = |m: &[Affine3A], r: &[Quat], j: usize| (rot(&m[j]) * r[j].inverse()).normalize();
        let knee: Vec<Quat> = frames.iter().map(|(sm, ..)| (delta(sm, &s_ref, sl.upper).inverse() * delta(sm, &s_ref, sl.knee)).normalize()).collect();
        let ankle: Vec<Quat> = frames.iter().map(|(sm, ..)| (delta(sm, &s_ref, sl.knee).inverse() * delta(sm, &s_ref, sl.foot)).normalize()).collect();
        let (ky, kn) = hinge_yaw(&knee, 25.0);
        let (ay, an) = hinge_yaw(&ankle, 12.0);
        println!("    hinge yaw off X (canonical 0): knee {ky:+.1} ({kn} frames bent > 25), ankle {ay:+.1} ({an} frames > 12)");

        // Planted frames of the source foot: low and slow.
        let low = frames.iter().map(|(sm, ..)| pos(&sm[sl.foot]).y).fold(f32::INFINITY, f32::min);
        let planted: Vec<bool> = (0..n)
            .map(|k| {
                let (a, b) = (k.saturating_sub(1), (k + 1).min(n - 1));
                let speed = pos(&frames[b].0[sl.foot]).distance(pos(&frames[a].0[sl.foot])) * 30.0 / (b - a).max(1) as f32;
                pos(&frames[k].0[sl.foot]).y < low + 0.05 && speed < 0.3
            })
            .collect();
        let (mut s_geo, mut diff, mut ik_turn, mut ik_twist) = (Series::default(), Series::default(), Series::default(), Series::default());
        let (mut s_range, mut t_range) = (Series::default(), Series::default());
        let (mut t_geo, mut geo_diff) = (Series::default(), Series::default());
        let mut run: Vec<(f32, f32)> = Vec::new();
        let mut close_run = |run: &mut Vec<(f32, f32)>| {
            if run.len() >= 6 {
                let range = |f: fn(&(f32, f32)) -> f32| {
                    let v: Vec<f32> = run.iter().map(f).collect();
                    v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
                };
                s_range.0.push(range(|p| p.0));
                t_range.0.push(range(|p| p.1));
            }
            run.clear();
        };
        for (k, (sm, fm, im)) in frames.iter().enumerate() {
            let d = (rot(&im[tl.foot]) * rot(&fm[tl.foot]).inverse()).normalize();
            ik_turn.0.push(d.angle_between(Quat::IDENTITY).to_degrees());
            let shank = (pos(&im[tl.foot]) - pos(&im[tl.knee])).normalize_or_zero();
            ik_twist.0.push(twist_deg(d, shank));
            if !planted[k] {
                close_run(&mut run);
                continue;
            }
            let sg = toe_out_of(sm, &sl, pos(&sm[sl.toes]) - pos(&sm[sl.foot]));
            let td = toe_out_of(im, &tl, rot(&im[tl.foot]) * t_ref[tl.foot].inverse() * Vec3::Z);
            s_geo.0.push(sg);
            diff.0.push(wrap(td - sg));
            let tg = toe_out_of(im, &tl, pos(&im[tl.toes]) - pos(&im[tl.foot]));
            t_geo.0.push(tg);
            geo_diff.0.push(wrap(tg - sg));
            run.push((sg, td));
        }
        close_run(&mut run);
        println!("    planted frames {}, plants {}", s_geo.0.len(), s_range.0.len());
        println!("    toe-out source (planted)        mean {:+6.1} std {:5.1}", s_geo.mean(), s_geo.std());
        println!("    toe-out target, foot to toes    mean {:+6.1} std {:5.1} (minus source: mean {:+.1}, p95|.| {:.1})", t_geo.mean(), t_geo.std(), geo_diff.mean(), geo_diff.p95_abs());
        println!("    YAW ERROR target - source       mean {:+6.1} p95|.| {:5.1} max|.| {:5.1}", diff.mean(), diff.p95_abs(), diff.max_abs());
        yaw_err[si] = diff.mean();
        println!("    toe-out swing within one plant  source mean {:5.1} max {:5.1}, target mean {:5.1} max {:5.1}", s_range.mean(), s_range.max_abs(), t_range.mean(), t_range.max_abs());
        println!("    leg IK turns the foot (all)     mean {:5.1} p95 {:5.1} max {:5.1}; about the shank p95 {:4.1}", ik_turn.mean(), ik_turn.p95_abs(), ik_turn.max_abs(), ik_twist.p95_abs());
    }
    println!("  yaw error L {:+.1}, R {:+.1} (out positive): L-R toe-out difference added by the retarget {:+.1}", yaw_err[0], yaw_err[1], yaw_err[0] - yaw_err[1]);
    Some(yaw_err)
}

#[test]
#[ignore = "measurement: foot twist of Bandai and LAFAN1 takes on base_anim, FK vs leg IK vs the source"]
fn measure_foot_twist() {
    let Some(target) = target() else { return };
    let takes = takes();
    if takes.is_empty() {
        eprintln!("no library takes present; skipping");
        return;
    }
    for (source, path) in takes {
        let _ = survey(source, &path, &target);
    }
}
