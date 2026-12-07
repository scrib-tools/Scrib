//! The trunk gives for a far hand target (interaction-object-use.md "Reach and place"): the shipped humanoid
//! graph's `FullBodyIk` onto the hands' IK targets, weighted by `hand_body_*`, before the arms' two-bone
//! `HandIk`. Standing idle on `base_anim` with the Morrowind clips; skipped without the install.
//! `cargo test -p mw_graphs --test it hand_reach:: -- --ignored --nocapture` prints the solver's cost.

use std::time::Instant;

use glam::Vec3;
use mw_anim::{Animation, rig};
use mw_graphs::build::{ik, params};
use mw_graphs::sim::Sim;
use mw_graphs::{AnimSet, HUMANOID_SETS, Template};
use mw_install::MorrowindInstall;
use sf_anim_graph::IkTarget;
use sf_vfs::{Vfs, VfsPath};

const DT: f32 = 1.0 / 60.0;

fn humanoid_sim() -> Option<Sim> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let read = |path: &str| vfs.read(&VfsPath::new(path).ok()?).ok();
    let set = &HUMANOID_SETS[0];
    let skeleton = rig::skeleton(&mw_nif::load(&read(set.skeleton).unwrap()).unwrap()).unwrap();
    let anims = set
        .animations
        .iter()
        .filter_map(|a| Some(((*a).to_owned(), Animation::from_file(a, &read(a)?).unwrap())))
        .filter(|(_, a)| !a.text_keys.is_empty())
        .collect();
    let mut set = AnimSet::new(set.name, skeleton, anims).with_humanoid_rig();
    let v = mw_graphs::validate(&mut set, Template::Humanoid).unwrap();
    let clips = set.binding_clips(&v.graph).unwrap();
    Some(Sim::new(v.graph, set.skeleton.clone(), clips).unwrap())
}

fn at(sim: &Sim, name: &str) -> Vec3 {
    sim.out.model.translation(sim.skeleton.find(name).unwrap_or_else(|| panic!("no joint {name}")))
}

/// A table-top grip ahead of the right shoulder, low and forward, past the arm: (target, arm length).
fn far_target(sim: &Sim) -> (Vec3, f32) {
    let (upper, lower, hand) = (at(sim, "Bip01 R UpperArm"), at(sim, "Bip01 R Forearm"), at(sim, "Bip01 R Hand"));
    let arm = upper.distance(lower) + lower.distance(hand);
    (Vec3::new(upper.x, 0.65, upper.z + 0.45), arm)
}

/// Reaches the right hand to `target` for 1 s with the trunk's weight `body`: the hand's miss and how far the
/// feet and the chest moved.
fn reach(body: f32) -> Option<(f32, f32, f32, f32)> {
    let mut sim = humanoid_sim()?;
    sim.run(0.5, DT);
    let (target, arm) = far_target(&sim);
    let (feet, chest) = ([at(&sim, "Bip01 L Foot"), at(&sim, "Bip01 R Foot")], at(&sim, "Bip01 Spine2"));
    sim.set_ik(ik::HAND_R, Some(IkTarget::from(target)));
    sim.set(params::HAND_IK_R, 1.0);
    sim.set(params::HAND_BODY_R, body);
    sim.run(1.0, DT);
    let miss = at(&sim, "Bip01 R Hand").distance(target);
    let slid = [at(&sim, "Bip01 L Foot"), at(&sim, "Bip01 R Foot")].iter().zip(feet).map(|(a, b)| a.distance(b)).fold(0.0, f32::max);
    let leaned = at(&sim, "Bip01 Spine2").distance(chest);
    println!("trunk weight {body}: arm {arm:.3} m, shoulder->target {:.3} m, hand miss {miss:.4} m, feet {slid:.4} m, chest {leaned:.3} m", at(&sim, "Bip01 R UpperArm").distance(target));
    Some((miss, slid, leaned, arm))
}

/// The arm alone stops short of a grip 0.65 m high ahead of the shoulder; with the trunk's weight at 1 the
/// spine bends, the placed feet stay and the hand lands on the grip.
#[test]
fn a_far_grip_bends_the_trunk_and_the_hand_lands_on_it() {
    let Some((arm_only, ..)) = reach(0.0) else { return };
    let Some((miss, slid, leaned, _)) = reach(1.0) else { return };
    assert!(arm_only > 0.1, "the target is past the arm: {arm_only} m short");
    assert!(miss < 0.02, "the hand lands on the grip with the trunk: {miss} m");
    assert!(slid < 0.02, "the feet stay planted: {slid} m");
    assert!(leaned > 0.1, "the chest leans in: {leaned} m");
}

/// The solver's cost per character and frame at A0, on this machine (debug or release as built): one update of
/// the whole graph with the trunk's weight at 1 against 0.
#[test]
#[ignore = "measurement: full-body hand reach cost"]
fn full_body_hand_reach_cost() {
    let Some(mut sim) = humanoid_sim() else { return };
    sim.run(0.5, DT);
    let (target, _) = far_target(&sim);
    sim.set_ik(ik::HAND_R, Some(IkTarget::from(target)));
    sim.set(params::HAND_IK_R, 1.0);
    let mut per = [0.0_f64; 2];
    for (i, body) in [0.0, 1.0].into_iter().enumerate() {
        sim.set(params::HAND_BODY_R, body);
        sim.run(0.2, DT);
        let frames: u16 = 600;
        let t = Instant::now();
        sim.run(f32::from(frames) * DT, DT);
        per[i] = t.elapsed().as_secs_f64() * 1e6 / f64::from(frames);
    }
    println!("measurement: graph update {:.1} us arm only, {:.1} us with the trunk: full-body hand reach {:.1} us per character", per[0], per[1], per[1] - per[0]);
}

/// How far past the arm the trunk carries the hand (the `interact.use.trunk_reach_m` default comes from this):
/// grips 0.45 m ahead of the right shoulder at falling heights, the trunk's weight at 1; prints each grip's distance
/// from the shoulder past the arm's length and the hand's miss. The give is the largest excess with a miss under 2 cm.
#[test]
#[ignore = "measurement: full-body hand reach limit"]
fn full_body_reach_limit() {
    let mut give = 0.0_f32;
    for tenth in 0..8_u8 {
        let Some(mut sim) = humanoid_sim() else { return };
        sim.run(0.5, DT);
        let (upper, lower, hand) = (at(&sim, "Bip01 R UpperArm"), at(&sim, "Bip01 R Forearm"), at(&sim, "Bip01 R Hand"));
        let arm = upper.distance(lower) + lower.distance(hand);
        let target = Vec3::new(upper.x, 0.8 - f32::from(tenth) * 0.1, upper.z + 0.45);
        sim.set_ik(ik::HAND_R, Some(IkTarget::from(target)));
        sim.set(params::HAND_IK_R, 1.0);
        sim.set(params::HAND_BODY_R, 1.0);
        sim.run(1.0, DT);
        let miss = at(&sim, "Bip01 R Hand").distance(target);
        let past = upper.distance(target) - arm;
        println!("measurement: grip {:.2} m high, {past:.3} m past the arm ({arm:.3} m): hand miss {miss:.4} m", target.y);
        if miss < 0.02 {
            give = give.max(past);
        }
    }
    println!("measurement: the trunk gives {give:.3} m with the hand under 2 cm off");
}
