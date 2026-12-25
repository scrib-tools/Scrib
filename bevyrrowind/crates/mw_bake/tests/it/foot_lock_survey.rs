//! Foot-lock survey (BG-193, `sf_anim` `foot_lock.rs`): measurement only, no limits.
//!
//! Every slot of the builtin sources manifest whose candidates carry a foot lock (the `generated` source), each
//! candidate cooked the bake's way ([`mw_bake::anim::cook_library_clip_report`] with
//! [`SourcesManifest::candidate_rules`]) onto every skeleton that plays the humanoid graph
//! ([`mw_bake::anim::actor_sets`]: male, female, beast, and the custom and biped-creature skeletons of the records):
//! without the lock (the skate it had) and with it, limits off, so the stats print for clips the limits reject. One
//! row per candidate and skeleton: skate while low per foot before and after (each foot's ground travel while its joint
//! is within 3 cm of its lowest height in the clip), runs, frames locked, the largest correction, IK residual, end gap,
//! how far the lock moved a foot at the clip's first and last frames, and the verdict. Run with
//! `cargo test -p mw_bake --test it foot_lock_survey:: -- --ignored --nocapture`; skips without a Morrowind install or
//! the generated takes. `verdict` is the shipped rule's; `height only` is the same take with the speed test off, and
//! `same` says whether both cook the same clip, bit for bit.
//!
//! Environment:
//! - `FOOT_LOCK_SURVEY_DIR=<folder under generated/>`: every `.bvh` there instead of the slots (a fresh batch before its
//!   slot rows exist: the pick step; a name with `.loop.` or `.hold.` cooks as a whole loop; several with commas);
//!   `FOOT_LOCK_SURVEY_DROP=<m>` lets the body sink that far for reach, as a start or stop needs.
//! - `FOOT_LOCK_SURVEY_OUT=<file>`: one line per cook as the bake does it (skeleton, slot, reference, byte digest or
//!   `rejected`). `FOOT_LOCK_SURVEY_BASE=<file>`: compares with such a file, written by another revision, and lists what
//!   differs: that, not the `height only` column, says whether a change of the rule touches a clip the game plays.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use glam::{Affine3A, Quat, Vec2, Vec3};
use mw_anim::rig;
use mw_bake::anim::{HumanoidTarget, cook_library_clip_report};
use mw_bake::sources::AnimSources;
use mw_graphs::Template;
use mw_graphs::sources::{Candidate, Slot, SourcesManifest};
use sf_anim::RootMotionMode;
use sf_anim_graph::asset::ClipFallback;
use mw_install::MorrowindInstall;
use rayon::prelude::*;
use sf_anim::{Clip, ClipRules, FootLock, LocalPose, ModelPose, Skeleton, local_to_model};
use sf_vfs::{Vfs, VfsPath};

/// A foot joint this close to its lowest height in the clip counts as planted (meters).
// tunables: const (test fixture)
const LOW_M: f32 = 0.03;

/// More skate while low than the height-only rule leaves, cm, that counts as a regression.
// tunables: const (test fixture)
const WORSE_CM: f32 = 0.5;

/// Every skeleton the humanoid graph plays on, as the bake sees them.
pub fn targets() -> Option<Vec<(String, HumanoidTarget)>> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = Arc::new(mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).unwrap().vfs);
    let db = Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db);
    let sets = mw_bake::anim::actor_sets(&db, &vfs);
    let mut out = Vec::new();
    for set in sets.sets.values().filter(|s| s.graphs.iter().any(|g| Template::from_path(g) == Some(Template::Humanoid))) {
        let bytes = vfs.read(&VfsPath::new(&set.skeleton).unwrap()).unwrap();
        // As `MwAnimRules::add_skeleton`: without a humanoid map a skeleton gets no library clip.
        match rig::skeleton(&mw_nif::load(&bytes).unwrap()).map_err(|e| e.to_string()).and_then(HumanoidTarget::new) {
            Ok(t) => out.push((set.skeleton.clone(), t)),
            Err(e) => println!("{}: no library clips ({e})", set.skeleton),
        }
    }
    Some(out)
}

/// Each foot's clip-space positions per frame (root track times the model pose).
pub fn feet(skeleton: &Skeleton, clip: &Clip, ids: [usize; 2]) -> Vec<[Vec3; 2]> {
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
pub fn skate(feet: &[[Vec3; 2]]) -> [f32; 2] {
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

/// One slot per `.bvh` under `generated/<dir>` (sorted), shaped like the life-action furniture rows; `drop` is the
/// slots' [`Slot::max_drop_m`].
pub fn batch_slots(generated: &Path, dir: &str, drop: Option<f32>) -> BTreeMap<String, Slot> {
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
                foot_lock_rule: None,
                symmetric: false,
                max_drop_m: drop,
                yaw_only: false,
                starts_from: String::new(),
                ends_on: String::new(),
                max_gap_m: None,
                events: Vec::new(),
                fallback: ClipFallback::Drop,
            };
            (clip, slot)
        })
        .collect()
}

/// One candidate on one skeleton.
// Independent facts of a table row, counted one by one.
#[allow(clippy::struct_excessive_bools)]
#[derive(Default)]
struct Row {
    text: String,
    /// The `FOOT_LOCK_SURVEY_OUT` line (what was cooked, and its digest): the bake's own cook.
    key: String,
    digest: String,
    pass: bool,
    old_pass: bool,
    same: bool,
    worse: bool,
    failed: bool,
}

fn row(skeleton: &str, target: &HumanoidTarget, name: &str, candidate: &Candidate, rules: &ClipRules, rule: &FootLock, path: &Path) -> Row {
    let ids = ["Bip01 L Foot", "Bip01 R Foot"].map(|n| target.skeleton.find(n).expect("foot"));
    let label = if candidate.mirror.is_some() { format!("{name} (mirror)") } else { name.to_owned() };
    let key = format!("{skeleton}\t{name}\t{}", candidate.reference());
    let cook = |lock: Option<FootLock>| {
        cook_library_clip_report(&candidate.source, path, Some(&candidate.clip), &ClipRules { foot_lock: lock, ..rules.clone() }, target)
    };
    let digest = match cook(Some(rule.clone())) {
        Ok((clip, _)) => format!("{}", sf_bake::Digest::of(&clip.to_bytes())),
        Err(e) if e.contains(sf_anim::steps::REJECTED) => "rejected".to_owned(),
        Err(e) => format!("failed: {e}"),
    };
    let failed = |why: String| Row { text: format!("{label:<34} | {why}"), key: key.clone(), digest: digest.clone(), failed: true, ..Row::default() };
    let (before, (after, report)) = match cook(None).and_then(|(b, _)| cook(Some(rule.unlimited())).map(|a| (b, a))) {
        Ok(x) => x,
        Err(e) => return failed(format!("cook failed: {e}")),
    };
    let stats = match report.foot_lock {
        Some(Ok(s)) => s,
        other => return failed(format!("no foot lock: {other:?}")),
    };
    let (from, to) = (feet(&target.skeleton, &before, ids), feet(&target.skeleton, &after, ids));
    let (b, a) = (skate(&from), skate(&to));
    let moved = |x: &[Vec3; 2], y: &[Vec3; 2]| x[0].distance(y[0]).max(x[1].distance(y[1])) * 100.0;
    let ends = [moved(&from[0], &to[0]), moved(&from[from.len() - 1], &to[to.len() - 1])];
    let verdict = stats.rejection(rule);
    let by_height = FootLock { swing_speed: f32::INFINITY, ..rule.unlimited() };
    let (old_clip, old) = cook(Some(by_height)).ok().and_then(|(c, r)| Some((c, r.foot_lock?.ok()?))).expect("cooked by height and speed but not by height");
    let old_pass = old.rejection(rule).is_none();
    // Feet the old rule held that this one lets slide, in a clip it accepted.
    let o = skate(&feet(&target.skeleton, &old_clip, ids));
    let same = old_clip.to_bytes() == after.to_bytes();
    let text = format!(
        "{label:<34} | {:>5.2} | {:>6.1}/{:<6.1} | {:>6.1}/{:<6.1} | {:>4} | {:>6} | {:>7.1} | {:>6.2} | {:>6.1} | {:>4.1}/{:<4.1} | {:<4} {:>5.1} {:>5.1}/{:<5.1} | {:<4} | {}",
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
        ends[0],
        ends[1],
        if old_pass { "pass" } else { "rej" },
        old.max_correction_m * 100.0,
        o[0],
        o[1],
        if same { "same" } else { "diff" },
        verdict.clone().unwrap_or_else(|| "pass".to_owned())
    );
    let worse = old_pass && (a[0] - o[0]).max(a[1] - o[1]) > WORSE_CM;
    Row { text, key, digest, pass: verdict.is_none(), old_pass, same, worse, failed: false }
}

#[test]
#[ignore = "measurement: BG-193 foot lock over the generated slots (skate before/after, correction, verdict)"]
fn measure_foot_lock() {
    let generated = AnimSources::local().dir.join("generated");
    if !generated.exists() {
        eprintln!("{} missing; skipping", generated.display());
        return;
    }
    let Some(targets) = targets() else { return };
    let mut manifest = SourcesManifest::builtin().clone();
    if let Ok(dir) = std::env::var("FOOT_LOCK_SURVEY_DIR") {
        let drop = std::env::var("FOOT_LOCK_SURVEY_DROP").ok().map(|v| v.parse().expect("meters"));
        manifest.slots = dir.split(',').flat_map(|d| batch_slots(&generated, d, drop)).collect();
    }
    let mut jobs = Vec::new();
    let mut missing = 0u32;
    for (name, slot) in &manifest.slots {
        for candidate in &slot.candidates {
            let rules = manifest.candidate_rules(slot, candidate);
            let (Some(rule), Some(file)) = (rules.foot_lock.clone(), candidate.file.as_deref()) else { continue };
            let path = AnimSources::local().dir.join(&candidate.source).join(file);
            if path.exists() { jobs.push((name, candidate, rules, rule, path)) } else { missing += 1 }
        }
    }
    let mut lines = BTreeMap::new();
    for (skeleton, target) in &targets {
        let rows: Vec<Row> = jobs.par_iter().map(|(name, candidate, rules, rule, path)| row(skeleton, target, name, candidate, rules, rule, path)).collect();
        println!("== {skeleton}");
        println!(
            "{:<34} | {:>5} | {:>13} | {:>13} | {:>4} | {:>6} | {:>7} | {:>6} | {:>6} | {:>9} | height only: corr, after L/R | same | verdict",
            "slot", "sec", "skate L/R cm", "after L/R cm", "runs", "locked", "corr cm", "IK cm", "gap cm", "ends cm"
        );
        for r in &rows {
            println!("{}", r.text);
        }
        let count = |f: fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count();
        println!(
            "{skeleton}: {} pass, {} rejected, {} failed, {missing} files missing; height only: {} pass; the speed test frees {} and rejects {} that passed, {} skate more while low (> {WORSE_CM} cm), {} cook differently",
            count(|r| r.pass),
            count(|r| !r.pass && !r.failed),
            count(|r| r.failed),
            count(|r| r.old_pass),
            count(|r| r.pass && !r.old_pass),
            count(|r| r.old_pass && !r.pass),
            count(|r| r.worse),
            count(|r| r.old_pass && !r.same)
        );
        lines.extend(rows.into_iter().map(|r| (r.key, r.digest)));
    }
    println!("{} skeletons, {} cooks", targets.len(), lines.len());
    if let Some(out) = std::env::var_os("FOOT_LOCK_SURVEY_OUT") {
        std::fs::write(out, lines.iter().map(|(k, d)| format!("{k}\t{d}")).collect::<Vec<_>>().join("\n")).unwrap();
    }
    if let Some(base) = std::env::var_os("FOOT_LOCK_SURVEY_BASE") {
        let text = std::fs::read_to_string(base).unwrap();
        let base: BTreeMap<&str, &str> = text.lines().filter_map(|l| l.rsplit_once('\t')).collect();
        let played = base.values().filter(|d| **d != "rejected").count();
        let differ: Vec<_> = lines.iter().filter(|(k, d)| base.get(k.as_str()) != Some(&d.as_str())).collect();
        for (k, d) in &differ {
            println!("differs: {k}: {} -> {d}", base.get(k.as_str()).unwrap_or(&"not there"));
        }
        println!("against the base: {} cooks there ({played} accepted), {} here, {} differ", base.len(), lines.len(), differ.len());
    }
}
