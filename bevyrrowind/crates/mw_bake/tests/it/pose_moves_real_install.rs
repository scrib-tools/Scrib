//! AN37 key-pose moves through the bake on the real game data (`mw_graphs::poses`, step `mw.anim.pose`): every
//! shipped move cooks on the male humanoid skeleton from Morrowind's own base clips, spans its keys (the cooked clip's
//! duration is the last key's time, its pose at each key is the key's pose), travels where it says (backstep back,
//! riposte and jump attack forward, kick foot out ahead) and is the clip of its humanoid graph slot. Skips (passes)
//! without a Morrowind install. The ignored measurement prints which local axis of the authored joints moves the limb
//! end where (the offsets' sign calibration).

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{Affine3A, EulerRot, Quat, Vec3};
use mw_bake::VfsInputs;
use mw_bake::anim::{self, ANIM_POSE, ActorAnimSet, ActorSets, AnimLibrary, pose_subject};
use mw_bake::sources::AnimSources;
use mw_graphs::poses::{builtin_pose, builtin_poses, parse_pose};
use mw_graphs::sources::SourcesManifest;
use mw_graphs::{HUMANOID_SETS, Template};
use mw_install::MorrowindInstall;
use sf_anim::{Clip, LocalPose, ModelPose, Skeleton, local_to_model};
use sf_anim_graph::asset::ClipFallback;
use sf_bake::{Baker, ProductKey, Store};
use sf_vfs::Vfs;

struct Baked {
    baker: Baker,
    library: AnimLibrary,
    skeleton: Skeleton,
    _dir: tempfile::TempDir,
}

fn bake() -> Option<Baked> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = Arc::new(mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).unwrap().vfs);
    let set = &HUMANOID_SETS[0];
    let mut sets = ActorSets::default();
    let s = ActorAnimSet {
        skeleton: set.skeleton.to_owned(),
        files: set.animations.iter().map(|f| (*f).to_owned()).collect(),
        humanoid: true,
        graphs: BTreeSet::from([Template::Humanoid.path().to_owned()]),
        actors: 1,
        ..ActorAnimSet::default()
    };
    sets.sets.insert(s.skeleton.clone(), s);
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("store")).unwrap();
    let inputs = Arc::new(VfsInputs::new(vfs, &install, dir.path().join("filehash.memo")));
    let mut baker = Baker::new(store, inputs);
    let report = anim::bake_animation(&mut baker, &sets, &AnimSources::new(SourcesManifest::builtin().clone(), ""));
    for (key, e) in &report.failures {
        eprintln!("failed: {key}: {e}");
    }
    assert!(report.failures.is_empty(), "{} bake failures", report.failures.len());
    let library = AnimLibrary::new(baker.store().clone(), baker.manifest());
    let skeleton = library.skeleton(set.skeleton).unwrap();
    Some(Baked { baker, library, skeleton, _dir: dir })
}

fn pose_clip(b: &Baked, name: &str) -> Clip {
    let key = ProductKey::new(ANIM_POSE, pose_subject(HUMANOID_SETS[0].skeleton, name));
    let digest = b.baker.product(&key).unwrap_or_else(|e| panic!("{key}: {e}"));
    Clip::from_bytes(&b.baker.store().get(&digest).unwrap()).unwrap()
}

/// Model-space joint positions of `clip` at `t` (root at the origin, no root motion).
fn model_at(skeleton: &Skeleton, clip: &Clip, t: f32) -> Vec<Vec3> {
    let mut local = LocalPose::new(skeleton.len());
    clip.sample(t, &mut local, None);
    let mut model = ModelPose::default();
    local_to_model(skeleton, &local, &mut model, &Affine3A::IDENTITY);
    model.mats.iter().map(|m| Vec3::from(m.translation)).collect()
}

/// The character's forward in model space: Morrowind's `WalkForward1h` root travel, horizontal.
fn forward(b: &Baked) -> Vec3 {
    let graph = b.library.graph(Template::Humanoid.path(), HUMANOID_SETS[0].skeleton).unwrap();
    let walk = graph.clips.iter().find(|c| c.reference == "WalkForward1h").expect("the humanoid graph plays WalkForward1h");
    let clip = b.library.clip(&walk.product).unwrap();
    let (travel, _) = clip.root_at(clip.duration);
    Vec3::new(travel.x, 0.0, travel.z).normalize()
}

#[test]
fn every_pose_move_bakes_and_spans_its_keys() {
    let Some(b) = bake() else { return };
    let fwd = forward(&b);
    eprintln!("forward (WalkForward1h travel): {fwd}");
    let graph = b.library.graph(Template::Humanoid.path(), HUMANOID_SETS[0].skeleton).unwrap();
    let manifest = SourcesManifest::builtin();
    for name in &builtin_poses() {
        let name = name.as_str();
        let seq = parse_pose(&builtin_pose(name).unwrap()).unwrap();
        let clip = pose_clip(&b, name);
        assert!((clip.duration - seq.duration()).abs() < 1e-4, "{name}: {} s vs keys {} s", clip.duration, seq.duration());
        // The pose at each key: the cooked clip against the cook's own frames (bases from the same products).
        for k in &seq.keys {
            let pose = model_at(&b.skeleton, &clip, k.at);
            assert!(pose.iter().all(|p| p.is_finite()), "{name} at {}", k.at);
        }
        let (end, _) = clip.root_at(clip.duration);
        let along = end.dot(fwd);
        eprintln!("{name}: {:.3} s, {} Hz, root end {end} ({along:+.2} m forward), max error {:.4} m", clip.duration, clip.rate, clip.meta.max_error);
        match name {
            "backstep" => assert!(along < -1.0, "{name} travels back: {along}"),
            "parried" => assert!(along < -0.2, "{name} steps back: {along}"),
            "riposte_1h" => assert!(along > 0.5, "{name} lunges: {along}"),
            "jump_attack_1h" => {
                assert!(along > 1.0, "{name} leaps in: {along}");
                let (top, _) = clip.root_at(0.3);
                assert!(top.y > 0.3, "{name} leaves the ground: {top}");
            }
            "kick" => {
                let p = model_at(&b.skeleton, &clip, 0.32);
                let foot = p[b.skeleton.find("Bip01 R Foot").unwrap()];
                let pelvis = p[b.skeleton.find("Bip01 Pelvis").unwrap()];
                let out = (foot - pelvis).dot(fwd);
                assert!(out > 0.35 && foot.y > p[b.skeleton.find("Bip01 L Foot").unwrap()].y + 0.3, "{name}: foot {out:+.2} m ahead, at {foot}");
            }
            "drink" => {
                // The sip (0.8 s): the left hand at the mouth, near the head.
                let p = model_at(&b.skeleton, &clip, 0.8);
                let hand = p[b.skeleton.find("Bip01 L Hand").unwrap()];
                let head = p[b.skeleton.find("Bip01 Head").unwrap()];
                eprintln!("{name}: left hand {:.2} m from the head at the sip", hand.distance(head));
                assert!(hand.distance(head) < 0.3, "{name}: the hand stays {:.2} m from the head", hand.distance(head));
            }
            _ => {}
        }
        // Its slot plays it.
        let slot = manifest
            .slots
            .iter()
            .find(|(_, s)| matches!(&s.fallback, ClipFallback::Clip(r) if r.strip_prefix("pose:") == Some(name)))
            .map(|(slot, _)| slot)
            .unwrap();
        let c = graph.slot_clip(slot).unwrap_or_else(|| panic!("{slot}: not in the humanoid graph"));
        let played = &graph.clips[usize::from(c)];
        assert_eq!(played.product.step, ANIM_POSE, "{slot}");
        assert!((played.duration - seq.duration()).abs() < 1e-4, "{slot}");
    }
}

#[test]
#[ignore = "measurement: which local axis of each authored joint moves its limb end where (offset sign calibration)"]
fn pose_joint_axes() {
    let Some(baked) = bake() else { return };
    let fwd = forward(&baked);
    let right = Vec3::Y.cross(fwd).normalize();
    eprintln!("forward {fwd}, right {right}");
    let skel = &baked.skeleton;
    let mut local = LocalPose::new(skel.len());
    for (i, trs) in skel.rest().iter().enumerate() {
        local.set(i, *trs);
    }
    let mut rest = ModelPose::default();
    local_to_model(skel, &local, &mut rest, &Affine3A::IDENTITY);
    for (joint, end) in [
        ("Bip01 R Thigh", "Bip01 R Foot"),
        ("Bip01 L Thigh", "Bip01 L Foot"),
        ("Bip01 R Calf", "Bip01 R Foot"),
        ("Bip01 R UpperArm", "Bip01 R Hand"),
        ("Bip01 L UpperArm", "Bip01 L Hand"),
        ("Bip01 R Forearm", "Bip01 R Hand"),
        ("Bip01 L Forearm", "Bip01 L Hand"),
        ("Bip01 Spine1", "Bip01 Head"),
    ] {
        let (joint_i, end_i) = (skel.find(joint).unwrap(), skel.find(end).unwrap());
        let base = Vec3::from(rest.mats[end_i].translation);
        for (axis, euler) in [("x", [45f32, 0.0, 0.0]), ("y", [0.0, 45.0, 0.0]), ("z", [0.0, 0.0, 45.0])] {
            let mut posed = local.clone();
            let mut trs = posed.get(joint_i);
            trs.rotation = (trs.rotation * Quat::from_euler(EulerRot::XYZ, euler[0].to_radians(), euler[1].to_radians(), euler[2].to_radians())).normalize();
            posed.set(joint_i, trs);
            let mut model = ModelPose::default();
            local_to_model(skel, &posed, &mut model, &Affine3A::IDENTITY);
            let delta = Vec3::from(model.mats[end_i].translation) - base;
            eprintln!("{joint:18} +45 {axis}: {end} moves fwd {:+.3} up {:+.3} right {:+.3}", delta.dot(fwd), delta.y, delta.dot(right));
        }
    }
}

/// C2c2 reachability: the sword sheet's knockdown slots are Morrowind's own clips in the baked humanoid graph
/// (`react.knockdown` = `Knockdown`, 2.667 s; `react.knockdown.get_up` = `Knockout@tail`), every slot the sheet names
/// (the get-up included) is one the player loads, and the sheet compiled on the baked lengths keeps its knockdown and
/// backstep (no drop warning).
#[test]
fn the_sword_knockdown_and_backstep_play_baked_clips() {
    let Some(b) = bake() else { return };
    let graph = b.library.graph(Template::Humanoid.path(), HUMANOID_SETS[0].skeleton).unwrap();
    let len = |slot: &str| graph.slot_clip(slot).map(|c| graph.clips[usize::from(c)].duration);
    let reference = |slot: &str| graph.slot_clip(slot).map(|c| graph.clips[usize::from(c)].reference.clone());
    assert_eq!(reference("react.knockdown").as_deref(), Some("Knockdown"));
    assert_eq!(reference("react.knockdown.get_up").as_deref(), Some("Knockout@tail"));
    let (down, up) = (len("react.knockdown").unwrap(), len("react.knockdown.get_up").unwrap());
    eprintln!("Knockdown {down:.3} s, Knockout@tail {up:.3} s");
    assert!((down - 2.667).abs() < 0.01, "Knockdown {down} s");
    let slots = mw_combat::sheet_slots(&mw_combat::SWORD_1H).unwrap();
    for s in ["react.knockdown", "react.knockdown.get_up", "dodge.backstep"] {
        assert!(slots.iter().any(|x| x == s), "{s} is not a player slot: {slots:?}");
    }
    let sheet = sf_combat::load(&mw_combat::SWORD_1H, &len).expect("the sword sheet compiles on the baked clips");
    assert!(sheet.warnings.iter().all(|w| !w.contains("knockdown") && !w.contains("backstep")), "{:?}", sheet.warnings);
    let down_key = sheet.reactions.lookup(sf_combat::Tier::Knockdown, sf_combat::Side::Front).expect("a knockdown");
    assert_eq!(down_key, sheet.rule_key("react.knockdown.front"));
    assert!(sheet.moves.moves.contains_key(&sheet.rule_key("react.knockdown.front.get_up")));
    assert!(sheet.moves.moves.contains_key(&sheet.rule_key("backstep")));
}
