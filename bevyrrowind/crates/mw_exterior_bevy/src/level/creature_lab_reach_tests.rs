//! MQ25 reachability (CONTRIBUTING "A check is proven reachable first"): over the real content and the last
//! bake, every actor of the creature lab is a creature record, its graph is the creature graph baked for its
//! own skeleton, every `Play` step of its list resolves there (the `creature.*.game` slots on Morrowind's own
//! groups, the `creature.*.unimate` slots on the clips generated for that skeleton, never another creature's),
//! and foot placement runs on the bodies with support legs. Prints per clip its length, root travel speed,
//! planted-foot speed (`stance_velocity`) and the generated file's joints the skeleton lacks.
//! Skips without an install or a bake (run `bevyrrowind bake`).

use mw_bake::anim::AnimLibrary;
use sf_anim_graph::Op;
use sf_level::{Level, Step};
use sf_records::RecordId;
use tes3::esp::Creature;

const LEVEL: &str = "creature-lab";

fn level() -> Level {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../levels/{LEVEL}.ron"));
    Level::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn creature_lab_steps_resolve_on_each_creatures_own_body_with_its_feet_placed() {
    let level = level();
    assert!(level.actors.iter().all(|a| a.feet && a.steps.is_some()), "every twin runs a step list with its feet on");
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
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
    let library = AnimLibrary::new(store.clone(), manifest.clone());

    let mut missing = Vec::new();
    for (i, actor) in level.actors.iter().enumerate() {
        let crea = content.db.get::<Creature>(&RecordId::new(&actor.id)).unwrap_or_else(|| panic!("{}: no CREA record", actor.id));
        let template = mw_graphs::creature_template(u32::from(crea.creature_flags.bits()));
        assert_eq!(template, mw_graphs::Template::Creature, "{}: the lab is for the creature graph", actor.id);
        let skeleton_path = mw_bake::model_path(&crea.mesh).expect("model");
        let graph = library.graph(template.path(), &skeleton_path).unwrap_or_else(|e| panic!("{}: creature graph not baked: {e}", actor.id));
        let skeleton = library.skeleton(&skeleton_path).expect("skeleton");
        let profile = library.profile(&skeleton_path).ok().flatten();
        let support = profile.as_ref().map_or(0, |p| p.limbs.iter().filter(|l| l.support).count());
        let feet = graph.ops.iter().any(|o| matches!(o.op, Op::FootPlacement { .. }));
        println!("--- #{i} {} ({skeleton_path}, {} joints): {support} support legs, foot placement {feet}", actor.id, skeleton.len());
        assert_eq!(feet, support > 0, "{}: foot placement runs exactly on a body with support legs", actor.id);
        for s in actor.steps.iter().flatten() {
            let Step::Play { clip: name, .. } = s else { continue };
            let Some(index) = graph.slot_clip(name) else {
                missing.push(format!("{} #{i}: {name}", actor.id));
                continue;
            };
            let entry = &graph.clips[usize::from(index)];
            let clip = library.clip(&entry.product).unwrap_or_else(|e| panic!("{name}: {e}"));
            // A generated clip is cooked on this skeleton from its own file, never retargeted.
            if name.ends_with(".unimate") {
                assert_eq!(entry.product.step, sf_anim::steps::ANIM_COOK, "{name}: cooked on the creature's own skeleton");
                assert!(entry.product.subject.starts_with(&skeleton_path), "{name}: {}", entry.product.subject);
            }
            let (root, _) = clip.root_at(clip.duration);
            let travel = bevy::math::Vec2::new(root.x, root.z).length() / clip.duration.max(1e-3);
            println!(
                "  {name}: {:.2} s, travel {travel:.2} m/s, stance {:.3} m/s, unbound {:?} ({})",
                clip.duration,
                clip.meta.stance_velocity.length(),
                clip.meta.unbound_joints,
                entry.product.subject
            );
        }
    }
    assert!(missing.is_empty(), "every Play step resolves on its body: missing {missing:?}");
}
