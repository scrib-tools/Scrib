//! Locomotion transitions (ROADMAP 3.4c B4): measurement only, no limits.
//!
//! `walk_loop_join_frames`: the shipped walk loop (`loco.walk.cycle`) cooked the bake's way (its slot's rules: the
//! loop cut) onto the Morrowind humanoid; prints the cut window in the raw take (seconds and 30 Hz frames) and each
//! `down.<foot>` marker of the cooked loop with the raw take frame it comes from. Those frames are where the
//! generated stops start and the starts end (scrib-motiongen `loco-transitions.toml`, poses `walk.down.*`), so a
//! stop joins the loop on an exact frame. Run with
//! `cargo test -p mw_bake --test it loco_transitions:: -- --ignored --nocapture`; skips without a Morrowind install
//! or the generated takes.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use mw_anim::rig;
use mw_bake::anim::{HumanoidTarget, cook_library_clip_report};
use mw_bake::sources::AnimSources;
use mw_graphs::HUMANOID_SETS;
use mw_graphs::sources::SourcesManifest;
use mw_install::MorrowindInstall;
use sf_vfs::{Vfs, VfsPath};

/// The generated takes' frame rate (Kimodo, 30 Hz).
// tunables: const (format)
const TAKE_FPS: f32 = 30.0;

fn target() -> Option<HumanoidTarget> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).unwrap().vfs;
    let bytes = vfs.read(&VfsPath::new(HUMANOID_SETS[0].skeleton).unwrap()).unwrap();
    Some(HumanoidTarget::new(rig::skeleton(&mw_nif::load(&bytes).unwrap()).unwrap()).unwrap())
}

#[test]
#[ignore = "measurement: walk loop join frames"]
fn walk_loop_join_frames() {
    let Some(target) = target() else { return };
    let manifest = SourcesManifest::builtin();
    for name in ["loco.walk.cycle"] {
        let slot = &manifest.slots[name];
        let candidate = &slot.candidates[0];
        let Some(file) = candidate.file.as_deref() else { continue };
        let path = AnimSources::local().dir.join(&candidate.source).join(file);
        if !path.exists() {
            eprintln!("{} missing; skipping", path.display());
            continue;
        }
        let rules = manifest.candidate_rules(slot, candidate);
        let (clip, report) = cook_library_clip_report(&candidate.source, &path, Some(&candidate.clip), &rules, &target).unwrap();
        let cut = report.loop_cut.expect("loop cut rule").expect("the walk loops");
        println!(
            "{name}: {file}\n  window {:.3}-{:.3} s = raw frames {}-{} ({} strides, seam foot {}), cooked {:.3} s, speed {:.2} m/s",
            cut.start,
            cut.end,
            (cut.start * TAKE_FPS).round(),
            (cut.end * TAKE_FPS).round(),
            cut.strides,
            cut.foot,
            clip.duration,
            cut.speed
        );
        for m in &clip.markers {
            println!("  {:<24} cooked {:.3} s -> raw frame {}", m.name, m.time, ((cut.start + m.time) * TAKE_FPS).round());
        }
    }
}
