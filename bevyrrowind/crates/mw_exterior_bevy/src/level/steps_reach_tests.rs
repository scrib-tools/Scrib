//! MQ19 reachability (CONTRIBUTING "A check is proven reachable first"): over the real content and the
//! last bake, the life lab's step list resolves on its actor's own body (every clip the bake has, the
//! one it lacks reported missing), and the pieces, placed as `steps.rs` places them (`Anchor`,
//! `root_pose`, the body's race scale), land on the furniture: after the bed enter the pelvis is over
//! the bed's centre a little above its top and no joint is far below the top; after the chair enter the
//! pelvis is over the seat. Prints the joins (largest joint rotation between a piece's last frame and the
//! next one's first) and the landing numbers. Every chain of the level is checked on its own furniture: the
//! hand-fitted one (actor 0) and the MQ22 automatic key-pose one (actor 1, `*.auto.*` slots, green set).
//! Skips without an install or a bake (run `bevyrrowind bake`).

use std::sync::Arc;

use bevy::math::{Affine3A, Quat, Vec3};
use mw_bake::anim::AnimLibrary;
use sf_anim::{Clip, LocalPose, Skeleton};
use sf_coords::WorldPos;
use sf_level::{Level, Step};
use sf_records::RecordId;
use tes3::esp::{Npc, NpcFlags, Race, RaceFlags};

use super::steps::{Anchor, largest_rotation, root_pose};

const LEVEL: &str = "life-lab";
/// One actor's chain: the pieces the landing checks follow, its furniture objects, and the clips the bake
/// must lack (shown as markers).
struct Chain {
    actor: usize,
    bed_enter: &'static str,
    chair_enter: &'static str,
    bed: &'static str,
    seat: &'static str,
    back: &'static str,
    missing: &'static [&'static str],
}

const CHAINS: [Chain; 2] = [
    Chain {
        actor: 0,
        bed_enter: "bed.lie.b52.enter.left",
        chair_enter: "seat.chair.b48.enter.front",
        bed: "bed",
        seat: "chair-seat",
        back: "chair-back",
        // BG-193: the cook rejects the bedchain lie exit (a foot slides 24-36 cm after it lands, regenerated or not;
        // docs/bugs.md); it shows the missing marker.
        missing: &["bed.lie.b52.exit.left", "ledge.jump_down.1m"],
    },
    Chain {
        actor: 1,
        bed_enter: "bed.lie.b52.auto.enter.left",
        chair_enter: "seat.chair.b48.auto.enter.front",
        bed: "bed-auto",
        seat: "chair-seat-auto",
        back: "chair-back-auto",
        // BG-193: the cook rejects the autochain pieces (feet slide 6-40 cm between the hubs) until they are
        // regenerated on the feet rule (docs/bugs.md); they show the missing marker.
        missing: &["bed.lie.b52.auto.enter.left", "bed.lie.b52.auto.exit.left", "seat.chair.b48.auto.enter.front", "seat.chair.b48.auto.exit.front"],
    },
];
/// Landing tolerances, metres: the pelvis over the furniture's centre (bed), inside the seat (chair);
/// how far a joint centre may sink under the bed's top (a limb's radius rests on it).
// tunables: const (test fixture: the check's tolerances)
const BED_CENTRE_M: f32 = 0.06;
// tunables: const (test fixture)
const BED_SINK_M: f32 = 0.04;
/// BG-179: lying, the lowest body joint rests a limb's radius over the bed top (not floating, not sunk).
// tunables: const (test fixture)
const LOWEST_ON_TOP_M: (f32, f32) = (0.03, 0.07);
/// BG-180: seated, the pelvis within this of the seat centre sideways, and along the facing (+ in
/// front; the chair chain's slot frame sits it 3 cm behind the centre, toward the backrest it touches);
/// no joint above the seat further than `BACKREST_SINK_M` behind the backrest's front face (a joint
/// centre: the back's flesh may touch it).
// tunables: const (test fixture)
const SEAT_SIDE_M: f32 = 0.03;
// tunables: const (test fixture)
const SEAT_FRONT_M: (f32, f32) = (-0.06, 0.06);
// tunables: const (test fixture)
const BACKREST_SINK_M: f32 = 0.05;
// tunables: const (test fixture)
const PELVIS_ABOVE_TOP_M: (f32, f32) = (0.02, 0.20);

fn level() -> Level {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../levels/{LEVEL}.ron"));
    Level::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub(super) fn model_of(skeleton: &Skeleton, local: &LocalPose) -> Vec<Affine3A> {
    let mut out: Vec<Affine3A> = Vec::with_capacity(skeleton.len());
    for (j, t) in local.to_vec().iter().enumerate() {
        let m = t.to_affine();
        out.push(skeleton.parent(j).map_or(m, |p| out[p] * m));
    }
    out
}

/// Whether joint `j` is `ancestor` or sits under it.
pub(super) fn under(skeleton: &Skeleton, j: usize, ancestor: usize) -> bool {
    let mut at = Some(j);
    while let Some(k) = at {
        if k == ancestor {
            return true;
        }
        at = skeleton.parent(k);
    }
    false
}

/// World joint positions of `clip` at `t` started on `anchor` (`steps.rs` placement), body scale `scale`.
pub(super) fn world_joints(
    skeleton: &Skeleton,
    clip: &Clip,
    anchor: Anchor,
    scale: Vec3,
    t: f32,
) -> Vec<Vec3> {
    let mut pose = LocalPose::rest(skeleton);
    clip.sample(t, &mut pose, None);
    let root = root_pose(anchor, scale, clip.root_at(t));
    let turn = Quat::from_rotation_y(root.yaw);
    let origin = WorldPos::ORIGIN.delta_f32(root.pos);
    model_of(skeleton, &pose)
        .iter()
        .map(|m| origin + turn * (Vec3::from(m.translation) * scale))
        .collect()
}

/// An object's footprint centre, top and half extents (x, z) after its yaw (axis-aligned boxes here).
pub(super) fn furniture(level: &Level, name: &str) -> (Vec3, f32, (f32, f32)) {
    let o = level
        .objects
        .iter()
        .find(|o| o.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{LEVEL}: no object {name:?}"));
    let (w, l) = o.shape.footprint();
    let quarter = (o.yaw.rem_euclid(180.0) - 90.0).abs() < 1.0;
    let half = if quarter {
        (l * 0.5, w * 0.5)
    } else {
        (w * 0.5, l * 0.5)
    };
    (o.at, o.at.y + o.shape.height(), half)
}

#[test]
#[allow(clippy::too_many_lines)]
fn life_lab_steps_resolve_and_the_bed_chain_lands_on_the_bed() {
    let level = level();
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder())
        .unwrap()
        .vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let Some(root) = mw_bake::default_cache_root() else {
        eprintln!("no bake cache root; skipping");
        return;
    };
    let Ok(store) = sf_bake::Store::open(root) else {
        eprintln!("bake cache does not open; skipping");
        return;
    };
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake manifest for this install (run `bevyrrowind bake`); skipping");
        return;
    };

    for chain in &CHAINS {
        check_chain(&level, chain, &content, &store, &manifest);
    }
}

/// One chain: its steps resolve on its actor's body, its pieces join and land on its furniture.
#[allow(clippy::too_many_lines)]
fn check_chain(
    level: &Level,
    chain: &Chain,
    content: &mw_records::LoadedContent,
    store: &sf_bake::Store,
    manifest: &sf_bake::Manifest,
) {
    let actor = &level.actors[chain.actor];
    let steps = actor
        .steps
        .as_ref()
        .expect("the life lab's actor runs a step list");
    println!(
        "--- actor #{} ({}), chain {} / {}",
        chain.actor, actor.id, chain.bed_enter, chain.chair_enter
    );
    // The actor's body: its skeleton (sex, beast race) and race scale, as `mw_actors` dresses it.
    let npc = content
        .db
        .get::<Npc>(&RecordId::new(&actor.id))
        .unwrap_or_else(|| panic!("{}: no NPC record", actor.id));
    assert!(
        npc.mesh.is_empty(),
        "{}: a custom skeleton; pick a stock body",
        actor.id
    );
    let race = content
        .db
        .get::<Race>(&RecordId::new(&npc.race))
        .expect("race");
    let female = npc.npc_flags.contains(NpcFlags::FEMALE);
    let beast = race.data.flags.contains(RaceFlags::BEAST_RACE);
    let set = &mw_graphs::HUMANOID_SETS[if beast { 2 } else { usize::from(female) }];
    let sex = usize::from(female);
    let (width, height) = (race.data.weight[sex], race.data.height[sex]);
    let scale = Vec3::new(width, height, width);
    println!(
        "{}: {} body, race {} scale {scale:?}",
        actor.id, set.name, npc.race
    );

    let library = AnimLibrary::new(store.clone(), manifest.clone());
    let graph = library
        .graph(mw_graphs::Template::Humanoid.path(), set.skeleton)
        .expect("the humanoid graph is baked");
    let skeleton = library.skeleton(set.skeleton).expect("skeleton");
    let pelvis = skeleton.find("Bip01 Pelvis").expect("pelvis");

    // Every Play step resolves on this body; the one the bake lacks reports missing.
    let mut missing = Vec::new();
    let clip = |name: &str| -> Option<Arc<Clip>> {
        let index = graph.slot_clip(name)?;
        Some(Arc::new(
            library
                .clip(&graph.clips[usize::from(index)].product)
                .unwrap_or_else(|e| panic!("{name}: {e}")),
        ))
    };
    for s in steps {
        if let Step::Play { clip: name, .. } = s
            && clip(name).is_none()
        {
            missing.push(name.as_str());
        }
    }
    println!("missing: {missing:?}");
    assert_eq!(
        missing, chain.missing,
        "exactly the clips the chain lacks are missing (a marker, no stand-in)"
    );

    // Walk the list as `steps.rs` does: a walk ends on its spawn facing its way; a piece starts on
    // its `at` spawn, else where the last one ended.
    // The content's placement turn (`mw_anim::rig::FACING_TURN`, `CharacterContent::placement_rotation`).
    let turn = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
    let spawn = |name: &str| Anchor::of_spawn(level.spawn(name).unwrap(), turn);
    let mut here = spawn(&actor.spawn);
    let mut last: Option<(String, Arc<Clip>)> = None;
    let (mut bed_checked, mut chair_checked) = (false, false);
    for s in steps {
        match s {
            Step::Walk { to, .. } => {
                here = spawn(to);
                last = None;
            }
            Step::Wait { .. } => {}
            Step::Play { clip: name, at, .. } => {
                let Some(piece) = clip(name) else {
                    last = None;
                    continue;
                };
                let anchor = at.as_deref().map_or(here, spawn);
                if let Some((from, prev)) = &last {
                    let mut out_pose = LocalPose::rest(&skeleton);
                    let mut in_pose = LocalPose::rest(&skeleton);
                    prev.sample(prev.duration, &mut out_pose, None);
                    piece.sample(0.0, &mut in_pose, None);
                    let (deg, joint) = largest_rotation(&out_pose, &in_pose).unwrap();
                    println!(
                        "join {from} -> {name}: pose {deg:.1} deg max ({})",
                        skeleton.name(joint)
                    );
                }
                let end = world_joints(&skeleton, &piece, anchor, scale, piece.duration);
                let hip = end[pelvis];
                if name == chain.bed_enter {
                    let (centre, top, half) = furniture(level, chain.bed);
                    // The body: the pelvis and every joint under it (the root and accumulation joints stay on the floor).
                    let (low_joint, lowest) = end
                        .iter()
                        .enumerate()
                        .filter(|&(j, v)| {
                            under(&skeleton, j, pelvis)
                                && (v.x - centre.x).abs() <= half.0
                                && (v.z - centre.z).abs() <= half.1
                        })
                        .map(|(j, v)| (j, v.y))
                        .fold(
                            (pelvis, f32::INFINITY),
                            |a, b| if b.1 < a.1 { b } else { a },
                        );
                    let off = Vec3::new(hip.x - centre.x, 0.0, hip.z - centre.z);
                    println!(
                        "bed enter end: pelvis {:.3} m from the bed centre ({:+.3}, {:+.3}), {:+.3} m above the top; lowest body joint over the bed {:+.3} m ({})",
                        off.length(),
                        off.x,
                        off.z,
                        hip.y - top,
                        lowest - top,
                        skeleton.name(low_joint)
                    );
                    assert!(
                        off.length() <= BED_CENTRE_M,
                        "the pelvis ends {off:?} from the bed centre"
                    );
                    assert!(
                        (PELVIS_ABOVE_TOP_M.0..=PELVIS_ABOVE_TOP_M.1).contains(&(hip.y - top)),
                        "pelvis {:.3} m over the top",
                        hip.y - top
                    );
                    assert!(
                        lowest >= top - BED_SINK_M,
                        "a joint ends {:.3} m under the bed top",
                        top - lowest
                    );
                    assert!(
                        (LOWEST_ON_TOP_M.0..=LOWEST_ON_TOP_M.1).contains(&(lowest - top)),
                        "the body floats {:.3} m over the bed",
                        lowest - top
                    );
                    bed_checked = true;
                }
                if name == chain.chair_enter {
                    let (centre, top, half) = furniture(level, chain.seat);
                    let off = Vec3::new(hip.x - centre.x, 0.0, hip.z - centre.z);
                    println!(
                        "chair enter end: pelvis ({:+.3}, {:+.3}) from the seat centre, {:+.3} m above the seat",
                        off.x,
                        off.z,
                        hip.y - top
                    );
                    assert!(
                        off.x.abs() <= half.0 && off.z.abs() <= half.1,
                        "the pelvis ends off the seat: {off:?}"
                    );
                    assert!(
                        (0.0..=PELVIS_ABOVE_TOP_M.1).contains(&(hip.y - top)),
                        "pelvis {:.3} m over the seat",
                        hip.y - top
                    );
                    // The life lab's chair faces south (+z): its backrest's front face is the back box's +z side.
                    let (back, _, back_half) = furniture(level, chain.back);
                    let face = back.z + back_half.1;
                    let (deepest, depth) = end
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| v.y > top)
                        .map(|(j, v)| (j, face - v.z))
                        .fold(
                            (pelvis, f32::NEG_INFINITY),
                            |a, b| if b.1 > a.1 { b } else { a },
                        );
                    println!(
                        "chair enter end: deepest joint {:+.3} m behind the backrest face ({})",
                        depth,
                        skeleton.name(deepest)
                    );
                    assert!(
                        off.x.abs() <= SEAT_SIDE_M,
                        "the pelvis ends {:.3} m to the side of the seat centre",
                        off.x
                    );
                    assert!(
                        (SEAT_FRONT_M.0..=SEAT_FRONT_M.1).contains(&off.z),
                        "the pelvis ends {:.3} m in front of the seat centre (+) or behind it (-)",
                        off.z
                    );
                    assert!(
                        depth <= BACKREST_SINK_M,
                        "{} ends {depth:.3} m behind the backrest face",
                        skeleton.name(deepest)
                    );
                    chair_checked = true;
                }
                here = root_pose(anchor, scale, piece.root_at(piece.duration));
                last = Some((name.clone(), piece));
            }
        }
    }
    // A rejected enter (in `chain.missing`) shows its marker instead of landing.
    let expected = |name: &str| !chain.missing.contains(&name);
    assert!(
        bed_checked == expected(chain.bed_enter) && chair_checked == expected(chain.chair_enter),
        "the step list plays {} and {}",
        chain.bed_enter,
        chain.chair_enter
    );
}
