//! Pose-match survey (BG-265, `sf_anim` `pose_match.rs`): measurement only, no limits.
//!
//! Every candidate of every slot that names the clips it joins (`starts_from`, `ends_on` in the sources manifest), cooked
//! the bake's way onto every skeleton that plays the humanoid graph, without the match and with it (refusals off, so a
//! refused take prints its numbers too). One row per candidate, skeletons that cook alike together: the largest joint's
//! gap to the pose before and after at the start and at the end, how far each foot travels while low before and after,
//! the fastest joint and the largest change of its velocity, and the verdict. Run with
//! `cargo test -p mw_bake --test it clip_match_survey:: -- --ignored --nocapture`; skips without a Morrowind install or
//! the generated takes. A slot whose reference only a game clip fills on a body is not matched here (the bake does).
//!
//! Environment, to look at takes or slots before their line exists:
//! - `CLIP_MATCH_POSE=<starts from>,<ends on>`: slot names, either may be empty; `{loop}` is the slot's
//!   own family's loop (`seat.stool.b64.loop` for `seat.stool.b64.enter.front`).
//! - with it, `CLIP_MATCH_SLOTS=<part>,...`: the slots with such a part in their name; or `CLIP_MATCH_DIR=<folder under
//!   generated/>,...`: every `.bvh` there (a fresh batch). `CLIP_MATCH_YAW_ONLY=1`: the batch are turns in place.
#![allow(clippy::cast_precision_loss)]

use std::path::Path;

use glam::{Affine3A, Quat, Vec3};
use mw_bake::anim::{HumanoidTarget, cook_library_clip_report};
use mw_bake::sources::AnimSources;
use mw_graphs::sources::{Candidate, SourcesManifest};
use rayon::prelude::*;
use sf_anim::{Clip, ClipRules, LocalPose, ModelPose, PoseMatch, local_to_model};

use super::foot_lock_survey::{batch_slots, feet, skate, targets};

/// Where every joint is (clip space) at `n` even times.
fn places(target: &HumanoidTarget, clip: &Clip, n: usize) -> Vec<Vec<Vec3>> {
    let mut lp = LocalPose::rest(&target.skeleton);
    let mut mp = ModelPose::new(target.skeleton.len());
    (0..n)
        .map(|f| {
            let t = clip.duration * f as f32 / (n - 1) as f32;
            clip.sample(t, &mut lp, None);
            local_to_model(&target.skeleton, &lp, &mut mp, &Affine3A::IDENTITY);
            let (p, yaw) = clip.root_at(t);
            let r = Affine3A::from_rotation_translation(Quat::from_rotation_y(yaw), p);
            (0..target.skeleton.len()).map(|j| r.transform_point3(mp.translation(j))).collect()
        })
        .collect()
}

/// The fastest joint's speed, cm/s, and the largest change of a joint's velocity, m/s2, at 30 Hz.
fn motion(target: &HumanoidTarget, clip: &Clip) -> (f32, f32) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (clip.duration * 30.0).round().max(2.0) as usize + 1;
    let dt = clip.duration / (n - 1) as f32;
    let at = places(target, clip, n);
    let v = |f: usize, j: usize| (at[f][j] - at[f - 1][j]) / dt;
    let top = |from: usize, of: &dyn Fn(usize, usize) -> f32| (from..n).flat_map(|f| (0..at[f].len()).map(move |j| (f, j))).map(|(f, j)| of(f, j)).fold(0.0, f32::max);
    (top(1, &|f, j| v(f, j).length()) * 100.0, top(2, &|f, j| (v(f, j) - v(f - 1, j)).length() / dt))
}

fn row(target: &HumanoidTarget, candidate: &Candidate, rules: &ClipRules, path: &Path) -> String {
    let Some(rule) = &rules.pose_match else { return "names no pose".into() };
    let cook = |m: Option<PoseMatch>| cook_library_clip_report(&candidate.source, path, Some(&candidate.clip), &ClipRules { pose_match: m, ..rules.clone() }, target);
    let before = match cook(None) {
        Ok((c, _)) => c,
        Err(e) => return format!("not cooked: {e}"),
    };
    let (after, report) = match cook(Some(rule.unlimited())) {
        Ok(x) => x,
        Err(e) => return format!("not matched: {e}"),
    };
    let stats = match report.pose_match {
        Some(Ok(s)) => s,
        other => return format!("not matched: {other:?}"),
    };
    let ids = ["Bip01 L Foot", "Bip01 R Foot"].map(|n| target.skeleton.find(n).expect("foot"));
    let (b, a) = (skate(&feet(&target.skeleton, &before, ids)), skate(&feet(&target.skeleton, &after, ids)));
    let (was, is) = (motion(target, &before), motion(target, &after));
    format!(
        "{:.2} s | {stats} | low feet travel L {:.1} -> {:.1}, R {:.1} -> {:.1} cm | top speed {:.0} -> {:.0} cm/s, acceleration {:.0} -> {:.0} m/s2 | {}",
        after.duration,
        b[0],
        a[0],
        b[1],
        a[1],
        was.0,
        is.0,
        was.1,
        is.1,
        stats.rejection(rule).map_or_else(|| "ok".to_owned(), |w| format!("REFUSED: {w}"))
    )
}

#[test]
#[ignore = "measurement: BG-265 the gap of every slot that names the clips it joins, before and after"]
fn measure_pose_matches() {
    let sources = AnimSources::local();
    let generated = sources.dir.join("generated");
    let Some(targets) = targets().filter(|_| generated.exists()) else { return };
    let mut manifest = SourcesManifest::builtin().clone();
    let list = |v: &str| std::env::var(v).ok().map(|s| s.split(',').map(str::to_owned).collect::<Vec<_>>());
    if let Some(pose) = list("CLIP_MATCH_POSE") {
        if let Some(dirs) = list("CLIP_MATCH_DIR") {
            manifest.slots = dirs.iter().flat_map(|d| batch_slots(&generated, d, None)).collect();
        }
        let parts = list("CLIP_MATCH_SLOTS").unwrap_or_else(|| vec![String::new()]);
        manifest.slots.retain(|n, s| s.graph == "humanoid" && parts.iter().any(|p| n.contains(p.as_str())));
        for (name, s) in &mut manifest.slots {
            let family = [".enter", ".exit", ".loop"].iter().find_map(|p| name.split_once(p)).map_or(name.as_str(), |(f, _)| f);
            let named = |i: usize| pose.get(i).map(|p| p.replace("{loop}", &format!("{family}.loop"))).unwrap_or_default();
            (s.starts_from, s.ends_on) = (named(0), named(1));
            s.yaw_only |= std::env::var_os("CLIP_MATCH_YAW_ONLY").is_some();
        }
    }
    for (name, slot) in manifest.slots.iter().filter(|(_, s)| !(s.starts_from.is_empty() && s.ends_on.is_empty())) {
        for c in &slot.candidates {
            let file = c.file.clone().unwrap_or_else(|| manifest.sources[&c.source].files[0].name.clone());
            let path = sources.dir.join(&c.source).join(&file);
            let rules = manifest.candidate_rules(slot, c);
            println!("measurement: {name} {} ({:?} -> {:?})", c.clip, slot.starts_from, slot.ends_on);
            let rows: Vec<(String, String)> = targets.par_iter().map(|(s, t)| (s.clone(), if path.exists() { row(t, c, &rules, &path) } else { "no file".into() })).collect();
            let mut shown: Vec<(String, Vec<String>)> = Vec::new();
            for (s, r) in rows {
                let s = s.trim_start_matches("meshes/").to_owned();
                match shown.iter_mut().find(|(x, _)| *x == r) {
                    Some((_, on)) => on.push(s),
                    None => shown.push((r, vec![s])),
                }
            }
            for (r, on) in shown {
                println!("measurement:    {r} [{}]", on.join(" "));
            }
        }
    }
}
