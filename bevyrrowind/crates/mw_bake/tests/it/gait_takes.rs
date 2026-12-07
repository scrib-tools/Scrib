//! Pick table for generated gait cycles (BG-38, BG-200): every forward walk / jog / sprint cycle of a batch, cooked the
//! way its gait slot is (`loco.<gait>.cycle` of the sources manifest: loop cut, root `Match`, the slot's foot lock with
//! its limits off, so a refused take still prints), one row per take. Measurement only, no limits.
//!
//! Columns, all on the cut loop retargeted onto the Morrowind humanoid:
//! - speed m/s, loop s, steps in it, steps/s;
//! - facing (deg from the capsule's +Z, + = the actor's left): pelvis and chest mean in the root frame, and the
//!   direction the body travels over its stance foot (`Match` draws this frame on a capsule that moves along +Z);
//! - upper-arm swing against the trunk (deg, L and R, back..forward) and pelvis bob (cm);
//! - the loop cut's seam: pose error before the fade (cm RMS), foot step residue after it (cm/frame);
//! - the foot lock: the slide it hid (largest correction, cm), IK miss (cm), and the slot rule's verdict;
//! - stance skate (cm/s, the lower foot near its lowest) without the lock and with it.
//!
//! Run with `GAIT_TAKES=loco3 cargo test -p mw_bake --test it gait_takes:: -- --ignored --nocapture` (folders under
//! `animation packs/generated`, comma separated; default: the takes the slots ship); skips without an install.
#![allow(clippy::cast_precision_loss)]

use std::path::PathBuf;

use mw_bake::anim::cook_library_clip_report;
use mw_bake::sources::AnimSources;
use mw_graphs::sources::SourcesManifest;
use sf_anim::{Clip, ClipRules, FootLock};

use crate::gait_diagnosis::{An5bStats, Body, Lib, clip_row, lib_at};
use crate::gait_heading;

/// The gait a forward cycle's activity folder names (`loco3.jog.cycle.p45`, `loco.run.cycle.3`).
fn gait_of(folder: &str) -> Option<&'static str> {
    let mut tokens = folder.split('.').skip(1);
    let gait = match tokens.next()? {
        "walk" => "walk",
        "jog" | "run" => "jog",
        "sprint" => "sprint",
        _ => return None,
    };
    (tokens.next()? == "cycle").then_some(gait)
}

fn takes() -> Vec<(&'static str, PathBuf)> {
    let generated = AnimSources::local().dir.join("generated");
    let manifest = SourcesManifest::builtin();
    let Ok(batches) = std::env::var("GAIT_TAKES") else {
        return ["walk", "jog", "sprint"]
            .into_iter()
            .flat_map(|g| manifest.slots[&format!("loco.{g}.cycle")].candidates.iter().filter_map(move |c| Some((g, c.file.clone()?))))
            .map(|(g, f)| (g, generated.join(f)))
            .collect();
    };
    let mut out = Vec::new();
    for batch in batches.split(',') {
        let Ok(dir) = std::fs::read_dir(generated.join(batch)) else { panic!("no folder {batch} under {}", generated.display()) };
        for folder in dir.flatten() {
            let Some(gait) = gait_of(&folder.file_name().to_string_lossy()) else { continue };
            let files = std::fs::read_dir(folder.path().join("act")).into_iter().flatten().flatten().map(|e| e.path());
            out.extend(files.filter(|p| p.extension().is_some_and(|x| x == "bvh")).map(|p| (gait, p)));
        }
    }
    out.sort_by_key(|(g, p)| (["walk", "jog", "sprint"].iter().position(|x| x == g), p.clone()));
    out
}

fn stats(lib: &Lib, body: &Body, clip: &Clip) -> An5bStats {
    let (start, end) = clip.loop_range.unwrap_or((0.0, clip.duration));
    let ((p0, _), (p1, _)) = (clip.root_at(start), clip.root_at(end));
    let speed = (p1 - p0).with_y(0.0).length() / (end - start);
    An5bStats::of(&clip_row(String::new(), &lib.target.skeleton, body, clip, None), body, speed)
}

#[test]
#[ignore = "measurement: gait cycle takes, facing / skate / seam / arm swing on the cooked loop"]
fn measure_gait_takes() {
    let Some(lib) = lib_at("loco1") else { return };
    let body = Body::new(&lib.target.skeleton, &lib.target.map);
    let manifest = SourcesManifest::builtin();
    println!(
        "{:<34} | {:>5} {:>5} {:>2} {:>5} | {:>6} {:>6} {:>6} | {:<26} {:>4} | {:>5} {:>5} | {:>5} {:>5} | {:>6} {:>6} | verdict",
        "take", "m/s", "loop", "n", "st/s", "pelvis", "chest", "sweep", "arm swing L R", "bob", "cut", "seam", "corr", "IK", "skate", "locked"
    );
    for (gait, path) in takes() {
        let slot = &manifest.slots[&format!("loco.{gait}.cycle")];
        let id = path.file_stem().unwrap().to_string_lossy().replace(".act.ground0", "");
        let rules = slot.rules(&slot.candidates[0]);
        let rule = manifest.candidate_rules(slot, &slot.candidates[0]).foot_lock.unwrap_or(FootLock { smooth_s: 0.0, ..FootLock::default() });
        let cook = |foot_lock: Option<FootLock>| cook_library_clip_report("generated", &path, None, &ClipRules { foot_lock, ..rules.clone() }, &lib.target);
        let (plain, locked, report) = match (cook(None), cook(Some(rule.unlimited()))) {
            (Ok((p, _)), Ok((l, r))) => (p, l, r),
            (Err(e), _) | (_, Err(e)) => {
                println!("{id:<34} | cook failed: {e}");
                continue;
            }
        };
        let Some(Ok(cut)) = report.loop_cut else {
            println!("{id:<34} | no loop: {:?}", report.loop_cut);
            continue;
        };
        let Some(Ok(lock)) = report.foot_lock else { panic!("{id}: no foot lock stats") };
        let (before, after) = (stats(&lib, &body, &plain), stats(&lib, &body, &locked));
        let (pelvis, chest, sweep) = gait_heading::loop_facing(&lib.target, &locked);
        assert!(pelvis.is_finite() && chest.is_finite() && sweep.is_finite(), "{id}: facing not finite");
        let [l, r] = after.swing;
        println!(
            "{id:<34} | {:>5.2} {:>5.2} {:>2} {:>5.2} | {pelvis:>6.1} {chest:>6.1} {sweep:>6.1} | {:<26} {:>4.1} | {:>5.1} {:>5.2} | {:>5.1} {:>5.2} | {:>6.1} {:>6.1} | {}",
            after.speed,
            after.loop_s,
            after.steps,
            after.cad,
            format!("{:.0}..{:.0} {:.0}..{:.0}", l.0, l.1, r.0, r.1),
            after.bob,
            cut.cut_pose_error * 100.0,
            cut.seam_foot_jump * 100.0,
            lock.max_correction_m * 100.0,
            lock.max_residual_m * 100.0,
            before.skate,
            after.skate,
            lock.rejection(&rule).unwrap_or_else(|| "pass".to_owned())
        );
    }
}
