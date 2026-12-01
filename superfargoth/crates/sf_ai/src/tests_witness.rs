//! `AI19b` event-time witness check: radius, nearest first, cap, cone, chest then head rays.

use glam::Vec3;
use sf_coords::WorldPos;
use sf_ids::PlayerKey;
use sf_records::RecordId;

use crate::*;

fn at(x: f32, y: f32, z: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::new(x, y, z))
}

fn globals() -> SightParams {
    let none = |_: &RecordId| None::<&PerceptionState>;
    resolve(
        &PerceptionProfile::default(),
        &PerceptionStates::new(),
        none,
        &AwarenessConfig::default(),
        &SightConfig::default(),
        &SearchConfig::default(),
        0,
    )
    .sight
}

/// An actor `id` standing at (x, 0, z), eye 1.6 m up, facing `facing`.
fn cand(id: u128, x: f32, z: f32, facing: Vec3) -> WitnessCandidate {
    WitnessCandidate {
        actor: ActorKey(id),
        feet: at(x, 0.0, z),
        eye: at(x, 1.6, z),
        facing,
        sight: globals(),
        visibility: 1.0,
        alertness: 1.0,
    }
}

/// The culprit (player 1) at the origin: chest 1 m, head 1.7 m.
fn target() -> WitnessTarget {
    WitnessTarget {
        at: WorldPos::ORIGIN,
        culprit: Some(PerceptTarget::Player(PlayerKey(1))),
        chest: at(0.0, 1.0, 0.0),
        head: at(0.0, 1.7, 0.0),
    }
}

/// A wall at z = -4 between x -2..2 hides everything behind it; a low wall at z = 3 hides the
/// chest (below 1.5 m) of what is beyond it, not the head.
fn world(r: &LosRay) -> bool {
    let (from, to) = (r.from.to_f64(), r.to.to_f64());
    let behind_wall = from.z < -4.0 && from.x.abs() < 2.0;
    let low_wall = from.z > 3.0 && to.y < 1.5;
    !(behind_wall || low_wall)
}

/// The scene: A sees (5 m), E sees over the low wall by the head (6 m), C is behind the wall
/// (8 m), B faces away (10 m), D is out of the radius (30 m).
fn scene() -> Vec<WitnessCandidate> {
    vec![
        cand(4, 30.0, 0.0, -Vec3::X),  // D
        cand(2, 10.0, 0.0, Vec3::X),   // B
        cand(3, 0.0, -8.0, Vec3::Z),   // C
        cand(1, 5.0, 0.0, -Vec3::X),   // A
        cand(5, 0.0, 6.0, -Vec3::Z),   // E
    ]
}

fn run(cfg: WitnessConfig, radius_m: f32, cands: &[WitnessCandidate]) -> Vec<(u128, bool)> {
    let mut los = world;
    let mut scratch = WitnessScratch::default();
    let mut out = Vec::new();
    witness_check(&cfg, radius_m, &SightConfig::default(), &SightBudget::default(), &target(), cands, &mut los, &mut scratch, &mut out);
    out.iter().map(|w| (w.actor.0, w.saw)).collect()
}

#[test]
fn lists_everyone_in_the_radius_nearest_first_and_who_saw() {
    let cfg = WitnessConfig::default();
    let got = run(cfg, cfg.radius_m, &scene());
    assert_eq!(got, vec![(1, true), (5, true), (3, false), (2, false)]);
}

#[test]
fn the_cap_keeps_the_nearest() {
    let cfg = WitnessConfig { max: 2, ..WitnessConfig::default() };
    assert_eq!(run(cfg, cfg.radius_m, &scene()), vec![(1, true), (5, true)]);
}

#[test]
fn equal_distances_order_by_actor_key() {
    let cands = vec![cand(9, 0.0, 5.0, -Vec3::Z), cand(7, 5.0, 0.0, -Vec3::X), cand(8, -5.0, 0.0, Vec3::X)];
    let cfg = WitnessConfig::default();
    let got: Vec<u128> = run(cfg, cfg.radius_m, &cands).into_iter().map(|(a, _)| a).collect();
    assert_eq!(got, vec![7, 8, 9]);
}

#[test]
fn the_request_radius_rules_and_the_index_points_at_the_candidate() {
    let cfg = WitnessConfig::default();
    let cands = scene();
    assert_eq!(run(cfg, 7.0, &cands), vec![(1, true), (5, true)]);
    let mut los = world;
    let mut out = Vec::new();
    witness_check(&cfg, 40.0, &SightConfig::default(), &SightBudget::default(), &target(), &cands, &mut los, &mut WitnessScratch::default(), &mut out);
    // D stands in the wider radius but past its 30 m sight range: there, not a seer.
    let d = out.last().expect("D within 40 m");
    assert_eq!((d.actor.0, d.index, d.saw), (4, 0, false));
    assert!((d.distance_m - 30.0).abs() < 1e-4);
}

#[test]
fn an_invisible_culprit_is_not_seen_and_casts_no_ray() {
    let mut cands = scene();
    for c in &mut cands {
        c.visibility = 0.0;
    }
    let mut rays = 0;
    let mut los = |_: &LosRay| {
        rays += 1;
        true
    };
    let mut out = Vec::new();
    let cfg = WitnessConfig::default();
    witness_check(&cfg, cfg.radius_m, &SightConfig::default(), &SightBudget::default(), &target(), &cands, &mut los, &mut WitnessScratch::default(), &mut out);
    assert_eq!(out.len(), 4);
    assert!(out.iter().all(|w| !w.saw));
    assert_eq!(rays, 0);
}

#[test]
fn a_bad_radius_lists_nobody() {
    let cfg = WitnessConfig::default();
    assert!(run(cfg, f32::NAN, &scene()).is_empty());
    assert!(run(cfg, -1.0, &scene()).is_empty());
}
