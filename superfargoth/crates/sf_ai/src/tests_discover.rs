//! `AI21` discovery by tier: the same concern found by the same actor at tiers 0, 1 and 2 gives the same notice
//! (tier invariance, exact), a tier-2 decision casts at most 2 rays per check and tests at most `max_checks`
//! concerns, the room and radius filters, and the default relation hook.

use glam::DVec3;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_world::{Location, PlacementId, WorldspaceId};

use crate::*;

const TICK_S: f32 = 0.5;
const OWNER: ActorKey = ActorKey(1);
const STRANGER: ActorKey = ActorKey(2);

fn now(tick: u64) -> PerceptClock {
    PerceptClock::new(tick, TICK_S)
}

fn space() -> WorldspaceId {
    WorldspaceId::new("w")
}

fn at(x: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, 0.0, 0.0))
}

/// A board with one unwitnessed `trespass` per entry of `xs` (placement i + 1, owned by `OWNER`, room `room`).
fn board(xs: &[f64], room: Option<u64>) -> (ConcernBoard, ConcernFeeds) {
    let feeds = ConcernFeeds::defaults();
    let mut board = ConcernBoard::new(ConcernConfig::default());
    for (i, &x) in xs.iter().enumerate() {
        let input = ConcernIn {
            kind: feeds.kind("trespass").unwrap(),
            object: Some(ConcernObject::Placement(PlacementId(i as u128 + 1))),
            room,
            owner: Some(OWNER),
            owner_group: None,
            space: space(),
            at: at(x),
            culprit: None,
            known_by: Vec::new(),
            severity: 0.6,
            ttl_s: 3600.0,
            merge_by_room: false,
        };
        assert!(matches!(board.raise(&input, now(0)), RaiseOutcome::New { .. }));
    }
    (board, feeds)
}

/// Tier 2's discovery through a real ray queue against `clear`.
fn tier2(board: &ConcernBoard, who: ActorKey, feet: WorldPos, cfg: &DiscoverConfig, clear: bool) -> (Vec<ConcernId>, RayTickStats) {
    let mut queue = RayQueue::new(64, 64);
    for c in sight_checks(board, &space(), feet, cfg) {
        queue.push(concern_ray(who, c, feet.offset(glam::Vec3::Y * 1.6), cfg), 1).unwrap();
    }
    let mut out = Vec::new();
    let mut los = |_: &LosRay| clear;
    let stats = queue.process(1000, &mut los, &mut out);
    (out.iter().filter_map(concern_seen).collect(), stats)
}

#[test]
fn the_same_concern_at_tiers_0_1_and_2_gives_the_same_notice() {
    let (board, _) = board(&[3.0], None);
    let rules = ConcernRules::defaults();
    let cfg = DiscoverConfig::default();
    let ncfg = NoticeConfig::default();
    let feet = at(0.0);

    for who in [OWNER, STRANGER] {
        let (seen2, _) = tier2(&board, who, feet, &cfg, true);
        let found2: Vec<&Concern> = seen2.iter().filter_map(|&id| board.get(id)).collect();
        let found1 = room_pass(&board, &space(), feet, None, &cfg);
        let found0 = schedule_edge(&board, &Location::new(space(), feet), &cfg);
        assert_eq!(found2.len(), 1);
        assert_eq!(found1.len(), 1);
        assert_eq!(found0.len(), 1);

        let mut outcomes = Vec::new();
        for found in [found0, found1, found2] {
            let mut memory = NoticeMemory::default();
            let first = notice(who, found.iter().copied(), &rules, &OwnerOrStranger, &mut memory, now(10), &ncfg);
            // Inside the repeat, nothing; at the due tick, the same again.
            let repeat = u64::from(seconds_to_ticks(ncfg.repeat_s, TICK_S));
            let early = notice(who, found.iter().copied(), &rules, &OwnerOrStranger, &mut memory, now(10 + repeat - 1), &ncfg);
            let due = notice(who, found.iter().copied(), &rules, &OwnerOrStranger, &mut memory, now(10 + repeat), &ncfg);
            assert_eq!(early, None);
            assert_eq!(due, first);
            outcomes.push(first);
        }
        assert_eq!(outcomes[0], outcomes[1], "tier 0 vs tier 1");
        assert_eq!(outcomes[1], outcomes[2], "tier 1 vs tier 2");
        if who == OWNER {
            let n = outcomes[0].as_ref().unwrap();
            assert_eq!(n.rung, Rung::Investigate, "trespass, owner, culprit unknown");
            assert_eq!(n.act, NoticeAct::Investigate);
            assert_eq!(n.at, Location::new(space(), at(3.0)));
        } else {
            assert_eq!(outcomes[0], None, "a stranger ignores an unwitnessed trespass");
        }
    }
}

#[test]
fn a_tier_2_decision_tests_at_most_max_checks_with_at_most_two_rays_each() {
    let xs: Vec<f64> = (1..=10).map(f64::from).collect();
    let (board, _) = board(&xs, None);
    let cfg = DiscoverConfig { max_checks: 4, ..DiscoverConfig::default() };
    let checks = sight_checks(&board, &space(), at(0.0), &cfg);
    let nearest: Vec<WorldPos> = checks.iter().map(|c| c.at).collect();
    assert_eq!(nearest, vec![at(1.0), at(2.0), at(3.0), at(4.0)], "nearest first");

    // Every ray blocked: each check casts its first ray and its fallback, then ends unseen.
    let (seen, stats) = tier2(&board, OWNER, at(0.0), &cfg, false);
    assert_eq!(stats.cast, 8);
    assert!(seen.is_empty());
    // Every ray clear: one ray per check.
    let (seen, stats) = tier2(&board, OWNER, at(0.0), &cfg, true);
    assert_eq!(stats.cast, 4);
    assert_eq!(seen.len(), 4);
}

#[test]
fn the_fallback_ray_reaches_a_concern_behind_a_low_wall() {
    let (board, _) = board(&[3.0], None);
    let cfg = DiscoverConfig::default();
    let c = board.iter().next().unwrap();
    let req = concern_ray(OWNER, c, at(0.0).offset(glam::Vec3::Y * 1.6), &cfg);
    assert_eq!(req.kind, RayKind::Concern);
    assert_eq!(req.to, at(3.0).offset(glam::Vec3::Y * cfg.ray_low_m));
    assert_eq!(req.fallback, Some(at(3.0).offset(glam::Vec3::Y * cfg.ray_high_m)));
    let mut queue = RayQueue::new(4, 4);
    queue.push(req, 1).unwrap();
    let mut out = Vec::new();
    let high = cfg.ray_high_m;
    let mut los = |r: &LosRay| r.to == at(3.0).offset(glam::Vec3::Y * high);
    let _ = queue.process(10, &mut los, &mut out);
    assert_eq!(out.iter().filter_map(concern_seen).collect::<Vec<_>>(), vec![c.id]);
}

#[test]
fn radius_and_room_filters() {
    let cfg = DiscoverConfig::default();
    let (board, _) = board(&[f64::from(cfg.room_radius_m) - 1.0, f64::from(cfg.room_radius_m) + 1.0], Some(6));
    assert_eq!(room_pass(&board, &space(), at(0.0), None, &cfg).len(), 1, "the far one is out of the room radius");
    assert_eq!(room_pass(&board, &space(), at(0.0), Some(6), &cfg).len(), 1, "same room");
    assert!(room_pass(&board, &space(), at(0.0), Some(5), &cfg).is_empty(), "another room's concern is behind a wall");
    assert!(room_pass(&board, &WorldspaceId::new("other"), at(0.0), None, &cfg).is_empty(), "another worldspace");
    let far = f64::from(cfg.place_radius_m) + 5.0;
    assert!(schedule_edge(&board, &Location::new(space(), at(-far)), &cfg).is_empty());
}

#[test]
fn the_default_relation_is_owner_for_the_owner_and_stranger_otherwise() {
    let (board, _) = board(&[1.0], None);
    let c = board.iter().next().unwrap();
    assert_eq!(OwnerOrStranger.relation(OWNER, c), ConcernRelation::Owner);
    assert_eq!(OwnerOrStranger.relation(STRANGER, c), ConcernRelation::Stranger);
}
