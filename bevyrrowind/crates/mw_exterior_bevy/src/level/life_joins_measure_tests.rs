//! BG-192 / BG-193 measurement (owner 2026-12-03, ANIM-19: feet slide sideways in and out of standing idle, the body
//! drifts, furniture users jitter). Over the real bake, per `level-life-actions` piece on its actor's body:
//! - **stance**: each foot's ground position in the character frame (root-relative, metres) at the piece's first and
//!   last frame against the graph's standing idle (the hub loop `loco.stand.cycle`, else `Idle`: what the NPC plays
//!   between steps): the distance the slot
//!   blend in and out drags each foot across the ground;
//! - **skate**: inside the piece, placed as `steps.rs` places it, each foot's horizontal travel while it is low (a
//!   planted foot should travel ~0), and its largest excursion from where it started;
//! - **root**: the root's travel and end drift, and the pelvis's largest horizontal excursion.
//!
//! Prints only (`#[ignore = "measurement"]`); skips without an install or a bake.

use std::sync::Arc;

use bevy::math::{Vec2, Vec3};
use mw_bake::anim::AnimLibrary;
use sf_anim::{Clip, LocalPose, Skeleton};
use sf_level::{Level, Step};
use sf_records::RecordId;
use tes3::esp::{Npc, NpcFlags, Race};

use super::steps::Anchor;
use super::steps_reach_tests::{model_of, world_joints};

const LEVEL: &str = "life-actions";
/// A foot whose joint is this close to its lowest height in the piece counts as planted (metres).
// tunables: const (test fixture)
const PLANT_DY_M: f32 = 0.03;
/// Sample step (seconds).
// tunables: const (test fixture)
const DT: f32 = 1.0 / 60.0;

fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// Both feet's model-space positions (root frame) of `clip` at `t`.
fn feet_local(skeleton: &Skeleton, clip: &Clip, feet: [usize; 2], t: f32) -> [Vec3; 2] {
    let mut pose = LocalPose::rest(skeleton);
    clip.sample(t, &mut pose, None);
    let m = model_of(skeleton, &pose);
    feet.map(|f| Vec3::from(m[f].translation))
}

#[test]
#[ignore = "measurement: BG-192/193 stance and skate of the life-actions pieces"]
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn life_actions_stance_and_skate() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../levels/{LEVEL}.ron"));
    let level = Level::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let Some(root) = mw_bake::default_cache_root() else { return };
    let Ok(store) = sf_bake::Store::open(root) else { return };
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake manifest; skipping");
        return;
    };
    let library = AnimLibrary::new(store.clone(), manifest.clone());

    for actor in &level.actors {
        let Some(steps) = actor.steps.as_ref() else { continue };
        let npc = content.db.get::<Npc>(&RecordId::new(&actor.id)).expect("npc");
        let race = content.db.get::<Race>(&RecordId::new(&npc.race)).expect("race");
        let female = npc.npc_flags.contains(NpcFlags::FEMALE);
        let sex = usize::from(female);
        let set = &mw_graphs::HUMANOID_SETS[sex];
        let scale = Vec3::new(race.data.weight[sex], race.data.height[sex], race.data.weight[sex]);
        let graph = library.graph(mw_graphs::Template::Humanoid.path(), set.skeleton).expect("graph");
        let skeleton = library.skeleton(set.skeleton).expect("skeleton");
        let feet = ["Bip01 L Foot", "Bip01 R Foot"].map(|n| skeleton.find(n).expect("foot"));
        let pelvis = skeleton.find("Bip01 Pelvis").expect("pelvis");
        let load = |index: u16| Arc::new(library.clip(&graph.clips[usize::from(index)].product).unwrap());
        // What the unarmed idle plays: the hub loop (BG-192) where the bake has it, else Morrowind's `Idle`.
        let resolved = |name: &str| graph.resolutions.iter().find(|r| r.name == name).and_then(|r| r.slot);
        let idle_slot = resolved("loco.stand.cycle").or_else(|| resolved("Idle")).expect("the humanoid graph has an idle");
        let idle = load(idle_slot);
        let idle_feet = feet_local(&skeleton, &idle, feet, 0.0);
        // The idle's own foot motion over its length (Morrowind's idle sways in place).
        let idle_sway = (0..=(idle.duration / DT) as usize)
            .map(|i| {
                let f = feet_local(&skeleton, &idle, feet, i as f32 * DT);
                (0..2).map(|k| xz(f[k] - idle_feet[k]).length()).fold(0.0, f32::max)
            })
            .fold(0.0, f32::max);
        println!(
            "--- {} ({}) idle feet L ({:+.3},{:+.3}) R ({:+.3},{:+.3}), width {:.3} m, idle's own foot sway {:.1} cm",
            actor.id,
            set.name,
            idle_feet[0].x,
            idle_feet[0].z,
            idle_feet[1].x,
            idle_feet[1].z,
            xz(idle_feet[0] - idle_feet[1]).length(),
            idle_sway * 100.0
        );

        let mut prev_free = true;
        for s in steps {
            let Step::Play { clip: name, .. } = s else {
                prev_free = true;
                continue;
            };
            let Some(index) = graph.slot_clip(name) else {
                println!("  {name}: missing");
                continue;
            };
            let piece = load(index);
            let (first, last) =
                (feet_local(&skeleton, &piece, feet, 0.0), feet_local(&skeleton, &piece, feet, piece.duration));
            let gap = |a: [Vec3; 2]| [xz(a[0] - idle_feet[0]).length(), xz(a[1] - idle_feet[1]).length()];
            let (gin, gout) = (gap(first), gap(last));
            // Skate, placed on a spawn at the origin facing south as the level's.
            let anchor = Anchor { pos: sf_coords::WorldPos::ORIGIN, yaw: 0.0 };
            let n = (piece.duration / DT).ceil() as usize;
            let frames: Vec<Vec<Vec3>> =
                (0..=n).map(|i| world_joints(&skeleton, &piece, anchor, scale, (i as f32 * DT).min(piece.duration))).collect();
            let mut skate = [0.0f32; 2];
            let mut reach = [0.0f32; 2];
            let mut planted_frac = [0usize; 2];
            for k in 0..2 {
                let low = frames.iter().map(|f| f[feet[k]].y).fold(f32::INFINITY, f32::min);
                for w in frames.windows(2) {
                    let (a, b) = (w[0][feet[k]], w[1][feet[k]]);
                    if a.y - low < PLANT_DY_M && b.y - low < PLANT_DY_M {
                        skate[k] += xz(b - a).length();
                        planted_frac[k] += 1;
                    }
                }
                reach[k] = frames.iter().map(|f| xz(f[feet[k]] - frames[0][feet[k]]).length()).fold(0.0, f32::max);
            }
            let root_travel: f32 = (0..n)
                .map(|i| {
                    let a = piece.root_at(i as f32 * DT).0;
                    let b = piece.root_at(((i + 1) as f32 * DT).min(piece.duration)).0;
                    xz(b - a).length()
                })
                .sum();
            let root_end = xz(piece.root_at(piece.duration).0).length();
            let pelvis_reach =
                frames.iter().map(|f| xz(f[pelvis] - frames[0][pelvis]).length()).fold(0.0, f32::max);
            println!(
                "  {name} {:.2} s | stance vs idle: in{} L {:.1} R {:.1} cm, out L {:.1} R {:.1} cm | skate while low L {:.1} R {:.1} cm ({:.0}%/{:.0}% low), foot reach L {:.1} R {:.1} cm | root travel {:.1} cm, ends {:.1} cm, pelvis reach {:.1} cm",
                piece.duration,
                if prev_free { "" } else { " (after a piece)" },
                gin[0] * 100.0,
                gin[1] * 100.0,
                gout[0] * 100.0,
                gout[1] * 100.0,
                skate[0] * 100.0,
                skate[1] * 100.0,
                planted_frac[0] as f32 * 100.0 / n as f32,
                planted_frac[1] as f32 * 100.0 / n as f32,
                reach[0] * 100.0,
                reach[1] * 100.0,
                root_travel * 100.0,
                root_end * 100.0,
                pelvis_reach * 100.0,
            );
            prev_free = false;
        }
    }
}
