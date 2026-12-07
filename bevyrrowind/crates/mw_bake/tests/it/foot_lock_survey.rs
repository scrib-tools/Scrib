//! Foot-lock survey (BG-193, `sf_anim` `foot_lock.rs`): measurement only, no limits.
//!
//! Every slot of the builtin sources manifest whose candidates carry a foot lock (the `generated` source), each
//! candidate cooked the bake's way ([`mw_bake::anim::cook_library_clip_report`] with
//! [`SourcesManifest::candidate_rules`]) onto the Morrowind humanoid twice: without the lock (the skate it had) and
//! with it, limits off, so the stats print for clips the default limits reject. One row per candidate: skate while
//! low per foot before and after (each foot's ground travel while its joint is within 3 cm of its lowest height in
//! the clip), runs, frames locked, the largest correction, IK residual, end gap, and the verdict. Run with
//! `cargo test -p mw_bake --test it foot_lock_survey:: -- --ignored --nocapture`; skips without a Morrowind install
//! or the generated takes. With `FOOT_LOCK_SURVEY_DIR=<folder under generated/>` it surveys every `.bvh` there instead
//! (a fresh batch before its slot rows exist: the pick step; a name with `.loop.` or `.hold.` cooks as a whole loop;
//! several folders with commas; `FOOT_LOCK_SURVEY_DROP=<m>` lets the body sink that far for reach, as a start or stop
//! needs). `verdict` is the shipped rule's; `height only` is the same take with the speed test
//! off, the rule before BG-200, and `same` says whether both cook the same clip, bit for bit.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_lines)]

use glam::{Affine3A, Quat, Vec2, Vec3};
use mw_anim::rig;
use mw_bake::anim::{HumanoidTarget, cook_library_clip_report};
use mw_bake::sources::AnimSources;
use mw_graphs::HUMANOID_SETS;
use mw_graphs::sources::{Candidate, Slot, SourcesManifest};
use sf_anim::RootMotionMode;
use sf_anim_graph::asset::ClipFallback;
use mw_install::MorrowindInstall;
use sf_anim::{Clip, LocalPose, ModelPose, Skeleton, local_to_model};
use sf_vfs::{Vfs, VfsPath};

/// A foot joint this close to its lowest height in the clip counts as planted (meters).
// tunables: const (test fixture)
const LOW_M: f32 = 0.03;

/// More skate while low than the height-only rule leaves, cm, that counts as a regression.
// tunables: const (test fixture)
const WORSE_CM: f32 = 0.5;

fn target() -> Option<HumanoidTarget> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).unwrap().vfs;
    let bytes = vfs.read(&VfsPath::new(HUMANOID_SETS[0].skeleton).unwrap()).unwrap();
    Some(HumanoidTarget::new(rig::skeleton(&mw_nif::load(&bytes).unwrap()).unwrap()).unwrap())
}

/// Each foot's clip-space positions per frame (root track times the model pose).
fn feet(skeleton: &Skeleton, clip: &Clip, ids: [usize; 2]) -> Vec<[Vec3; 2]> {
    let n = clip.frame_count as usize;
    let mut lp = LocalPose::rest(skeleton);
    let mut mp = ModelPose::new(skeleton.len());
    (0..n)
        .map(|f| {
            let t = if n < 2 { 0.0 } else { clip.duration * f as f32 / (n - 1) as f32 };
            clip.sample(t, &mut lp, None);
            local_to_model(skeleton, &lp, &mut mp, &Affine3A::IDENTITY);
            let (p, yaw) = clip.root_at(t);
            let r = Affine3A::from_rotation_translation(Quat::from_rotation_y(yaw), p);
            ids.map(|j| r.transform_point3(mp.translation(j)))
        })
        .collect()
}

/// Per foot, its ground travel while low (cm).
fn skate(feet: &[[Vec3; 2]]) -> [f32; 2] {
    let mut out = [0.0; 2];
    for (k, o) in out.iter_mut().enumerate() {
        let low = feet.iter().map(|f| f[k].y).fold(f32::INFINITY, f32::min);
        *o = feet
            .windows(2)
            .filter(|w| w[0][k].y - low < LOW_M && w[1][k].y - low < LOW_M)
            .map(|w| Vec2::new(w[1][k].x - w[0][k].x, w[1][k].z - w[0][k].z).length())
            .sum::<f32>()
            * 100.0;
    }
    out
}

/// One slot per `.bvh` under `generated/<dir>` (sorted), shaped like the life-action furniture rows.
fn batch_slots(generated: &std::path::Path, dir: &str) -> std::collections::BTreeMap<String, Slot> {
    let mut files = Vec::new();
    let mut stack = vec![generated.join(dir)];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "bvh") {
                files.push(p.strip_prefix(generated).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files
        .into_iter()
        .map(|file| {
            let clip = file.rsplit('/').next().unwrap().trim_end_matches(".bvh").to_owned();
            let looping = if clip.contains(".loop.") || clip.contains(".hold.") { sf_anim::Looping::Whole } else { sf_anim::Looping::default() };
            let slot = Slot {
                graph: "humanoid".to_owned(),
                candidates: vec![Candidate { source: "generated".to_owned(), clip: clip.clone(), file: Some(file), range: None, mirror: None }],
                looping,
                root: RootMotionMode::Drive,
                vertical: false,
                in_place: false,
                loop_cut: None,
                pelvis_fit: None,
                contacts: true,
                foot_lock: true,
                events: Vec::new(),
                fallback: ClipFallback::Drop,
            };
            (clip, slot)
        })
        .collect()
}

#[test]
#[ignore = "measurement: BG-193 foot lock over the generated slots (skate before/after, correction, verdict)"]
fn measure_foot_lock() {
    let generated = AnimSources::local().dir.join("generated");
    if !generated.exists() {
        eprintln!("{} missing; skipping", generated.display());
        return;
    }
    let Some(target) = target() else { return };
    let ids = ["Bip01 L Foot", "Bip01 R Foot"].map(|n| target.skeleton.find(n).expect("foot"));
    let mut manifest = SourcesManifest::builtin().clone();
    if let Ok(dir) = std::env::var("FOOT_LOCK_SURVEY_DIR") {
        manifest.slots = dir.split(',').flat_map(|d| batch_slots(&generated, d)).collect();
        if let Some(drop) = std::env::var("FOOT_LOCK_SURVEY_DROP").ok().and_then(|v| v.parse().ok()) {
            let source = manifest.sources.get_mut("generated").expect("source");
            source.foot_lock.as_mut().expect("foot lock").max_drop_m = drop;
        }
    }
    println!(
        "{:<34} | {:>5} | {:>13} | {:>13} | {:>4} | {:>6} | {:>7} | {:>6} | {:>6} | height only: corr, after L/R | same | verdict",
        "slot", "sec", "skate L/R cm", "after L/R cm", "runs", "locked", "corr cm", "IK cm", "gap cm"
    );
    let (mut pass, mut reject, mut failed, mut missing) = (0u32, 0u32, 0u32, 0u32);
    let (mut freed, mut lost, mut old_pass, mut worse) = (0u32, 0u32, 0u32, 0u32);
    let mut changed = Vec::new();
    for (name, slot) in &manifest.slots {
        for candidate in &slot.candidates {
            let rules = manifest.candidate_rules(slot, candidate);
            let Some(rule) = rules.foot_lock.clone() else { continue };
            let Some(file) = candidate.file.as_deref() else { continue };
            let path = AnimSources::local().dir.join(&candidate.source).join(file);
            if !path.exists() {
                missing += 1;
                continue;
            }
            let plain = sf_anim::ClipRules { foot_lock: None, ..rules.clone() };
            let measured = sf_anim::ClipRules { foot_lock: Some(rule.unlimited()), ..rules.clone() };
            let cooked = cook_library_clip_report(&candidate.source, &path, Some(&candidate.clip), &plain, &target)
                .and_then(|(before, _)| cook_library_clip_report(&candidate.source, &path, Some(&candidate.clip), &measured, &target).map(|a| (before, a)));
            let (before, (after, report)) = match cooked {
                Ok(x) => x,
                Err(e) => {
                    println!("{name:<34} | cook failed: {e}");
                    failed += 1;
                    continue;
                }
            };
            let stats = match report.foot_lock {
                Some(Ok(s)) => s,
                other => {
                    println!("{name:<34} | no foot lock: {other:?}");
                    failed += 1;
                    continue;
                }
            };
            let (b, a) = (skate(&feet(&target.skeleton, &before, ids)), skate(&feet(&target.skeleton, &after, ids)));
            let verdict = stats.rejection(&rule);
            if verdict.is_some() { reject += 1 } else { pass += 1 }
            let by_height = sf_anim::FootLock { swing_speed: f32::INFINITY, ..rule.unlimited() };
            let old = sf_anim::ClipRules { foot_lock: Some(by_height), ..rules.clone() };
            let old = cook_library_clip_report(&candidate.source, &path, Some(&candidate.clip), &old, &target).ok().and_then(|(c, r)| Some((c, r.foot_lock?.ok()?)));
            let Some((old_clip, old)) = old else { panic!("{name}: cooked by height and speed but not by height") };
            let old_ok = old.rejection(&rule).is_none();
            old_pass += u32::from(old_ok);
            freed += u32::from(verdict.is_none() && !old_ok);
            lost += u32::from(verdict.is_some() && old_ok);
            // Feet the old rule held that this one lets slide, in a clip it accepted.
            let o = skate(&feet(&target.skeleton, &old_clip, ids));
            worse += u32::from(old_ok && (a[0] - o[0]).max(a[1] - o[1]) > WORSE_CM);
            let same = old_clip.to_bytes() == after.to_bytes();
            if old_ok && !same {
                changed.push(name.clone());
            }
            let label = if candidate.mirror.is_some() { format!("{name} (mirror)") } else { name.clone() };
            println!(
                "{label:<34} | {:>5.2} | {:>6.1}/{:<6.1} | {:>6.1}/{:<6.1} | {:>4} | {:>6} | {:>7.1} | {:>6.2} | {:>6.1} | {:<4} {:>5.1} {:>5.1}/{:<5.1} | {:<4} | {}",
                after.duration,
                b[0],
                b[1],
                a[0],
                a[1],
                stats.runs,
                stats.frames_locked,
                stats.max_correction_m * 100.0,
                stats.max_residual_m * 100.0,
                stats.max_end_gap_m * 100.0,
                if old_ok { "pass" } else { "rej" },
                old.max_correction_m * 100.0,
                o[0],
                o[1],
                if same { "same" } else { "diff" },
                verdict.unwrap_or_else(|| "pass".to_owned())
            );
        }
    }
    println!("foot lock: {pass} pass, {reject} rejected, {failed} failed, {missing} files missing");
    println!("height only: {old_pass} pass; the speed test frees {freed} and rejects {lost} that passed; of the {old_pass}, {worse} skate more while low (> {WORSE_CM} cm)");
    println!("accepted by height and cooked differently now: {} {changed:?}", changed.len());
}
