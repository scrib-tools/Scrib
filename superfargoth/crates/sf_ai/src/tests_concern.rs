//! `AI19a` concern board: merge, eviction order, expiry, attribution on merge, resolve, claims,
//! the radius query's order.

// Exact assertions on purpose (same inputs, same maths, same bits).
#![allow(clippy::float_cmp)]

use glam::DVec3;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerKey};
use sf_world::{PlacementId, WorldspaceId};

use crate::concern::{ConcernBoard, ConcernConfig, ConcernIn, ConcernObject, RaiseOutcome};
use crate::ids::ConcernKindId;
use crate::perception::{PerceptClock, PerceptTarget};

const DARK: ConcernKindId = ConcernKindId(0);
const FIRE: ConcernKindId = ConcernKindId(1);
const TICK_S: f32 = 0.5;
const PLAYER: PerceptTarget = PerceptTarget::Player(PlayerKey(1));

fn at(x: f32, z: f32) -> WorldPos {
    WorldPos::from_f64(DVec3::new(f64::from(x), 0.0, f64::from(z)))
}

fn now(tick: u64) -> PerceptClock {
    PerceptClock::new(tick, TICK_S)
}

fn space() -> WorldspaceId {
    WorldspaceId::new("w")
}

#[allow(clippy::unnecessary_wraps)] // reads as the `object` field it fills
fn lamp(n: u128) -> Option<ConcernObject> {
    Some(ConcernObject::Placement(PlacementId(n)))
}

fn c(kind: ConcernKindId, object: Option<ConcernObject>, x: f32, severity: f32) -> ConcernIn {
    ConcernIn {
        kind,
        object,
        room: None,
        owner: None,
        owner_group: None,
        space: space(),
        at: at(x, 0.0),
        culprit: None,
        known_by: Vec::new(),
        severity,
        ttl_s: 10.0,
        merge_by_room: false,
    }
}

fn new_id(o: RaiseOutcome) -> crate::concern::ConcernId {
    match o {
        RaiseOutcome::New { id, .. } => id,
        other => panic!("expected New, got {other:?}"),
    }
}

#[test]
fn same_object_merges_count_max_severity_latest_position() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let id = new_id(b.raise(&c(DARK, lamp(7), 1.0, 0.3), now(0)));
    assert_eq!(b.raise(&c(DARK, lamp(7), 2.0, 0.6), now(4)), RaiseOutcome::Merged(id));
    assert_eq!(b.raise(&c(DARK, lamp(7), 2.0, 0.2), now(6)), RaiseOutcome::Merged(id));
    let e = b.get(id).unwrap();
    assert_eq!((e.count, e.severity, e.born, e.last, e.at), (3, 0.6, 0, 6, at(2.0, 0.0)));
    // Another kind on the same object and the same kind on another object stay apart.
    assert!(matches!(b.raise(&c(FIRE, lamp(7), 1.0, 0.3), now(6)), RaiseOutcome::New { .. }));
    assert!(matches!(b.raise(&c(DARK, lamp(8), 1.0, 0.3), now(6)), RaiseOutcome::New { .. }));
    assert_eq!(b.len(), 3);
}

#[test]
fn room_merge_only_for_kinds_that_merge_by_room() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let room = |mut x: ConcernIn, by_room: bool| {
        x.room = Some(42);
        x.merge_by_room = by_room;
        x
    };
    let fire = new_id(b.raise(&room(c(FIRE, lamp(1), 0.0, 0.9), true), now(0)));
    assert_eq!(b.raise(&room(c(FIRE, lamp(2), 3.0, 0.9), true), now(1)), RaiseOutcome::Merged(fire));
    assert!(matches!(b.raise(&room(c(DARK, lamp(1), 0.0, 0.3), false), now(1)), RaiseOutcome::New { .. }));
    assert!(matches!(b.raise(&room(c(DARK, lamp(2), 0.0, 0.3), false), now(1)), RaiseOutcome::New { .. }));
    assert_eq!(b.len(), 3);
}

#[test]
fn a_known_culprit_replaces_an_unknown_one_and_the_latest_known_wins() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let id = new_id(b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(0)));
    let known = |who| ConcernIn { culprit: Some(who), ..c(DARK, lamp(7), 0.0, 0.3) };
    b.raise(&known(PLAYER), now(1));
    assert_eq!(b.get(id).unwrap().culprit, Some(PLAYER));
    b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(2));
    assert_eq!(b.get(id).unwrap().culprit, Some(PLAYER), "an unknown raise keeps the known culprit");
    let npc = PerceptTarget::Actor(ActorKey(9));
    b.raise(&known(npc), now(3));
    assert_eq!(b.get(id).unwrap().culprit, Some(npc));
}

#[test]
fn a_full_cell_evicts_the_lowest_severity_oldest_first_or_refuses_a_weaker_one() {
    let mut b = ConcernBoard::new(ConcernConfig { cap_per_cell: 3, ..ConcernConfig::default() });
    let a = new_id(b.raise(&c(DARK, lamp(1), 0.0, 0.5), now(0)));
    let low_old = new_id(b.raise(&c(DARK, lamp(2), 1.0, 0.2), now(1)));
    let low_new = new_id(b.raise(&c(DARK, lamp(3), 2.0, 0.2), now(2)));
    assert_eq!(b.raise(&c(DARK, lamp(4), 3.0, 0.1), now(3)), RaiseOutcome::Refused);
    let o = b.raise(&c(DARK, lamp(5), 3.0, 0.2), now(3));
    let RaiseOutcome::New { id: d, evicted } = o else { panic!("{o:?}") };
    assert_eq!(evicted, Some(low_old), "equal severity: the oldest last tick goes");
    let RaiseOutcome::New { evicted, .. } = b.raise(&c(DARK, lamp(6), 4.0, 0.9), now(4)) else { panic!() };
    assert_eq!(evicted, Some(low_new));
    assert_eq!(b.len(), 3);
    assert!(b.get(a).is_some() && b.get(d).is_some());
    // Another cell (256 m away at shift -1, 128 m cells) has its own cap.
    let far = ConcernIn { at: at(300.0, 0.0), ..c(DARK, lamp(10), 0.0, 0.1) };
    assert!(matches!(b.raise(&far, now(4)), RaiseOutcome::New { evicted: None, .. }));
}

#[test]
fn a_concern_expires_its_ttl_after_its_last_merge() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let id = new_id(b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(0)));
    // ttl 10 s at 0.5 s per tick = 20 ticks; a merge at tick 10 keeps the longer remaining (10 s).
    b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(10));
    assert!(b.expire(now(29)).is_empty());
    assert_eq!(b.expire(now(30)), vec![id]);
    assert!(b.is_empty());
}

#[test]
fn resolve_counts_down_and_removes_at_zero() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let id = new_id(b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(0)));
    b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(1));
    let obj = ConcernObject::Placement(PlacementId(7));
    assert_eq!(b.resolve(DARK, obj), Some((id, false)));
    assert_eq!(b.resolve(DARK, obj), Some((id, true)));
    assert_eq!(b.resolve(DARK, obj), None);
    assert!(b.is_empty());
}

#[test]
fn a_claim_holds_until_its_owner_releases_it() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let id = new_id(b.raise(&c(DARK, lamp(7), 0.0, 0.3), now(0)));
    assert!(b.claim(id, ActorKey(1)));
    assert!(!b.claim(id, ActorKey(2)));
    b.release(id, ActorKey(2));
    assert_eq!(b.get(id).unwrap().claimed_by, Some(ActorKey(1)));
    b.release(id, ActorKey(1));
    assert!(b.claim(id, ActorKey(2)));
}

#[test]
fn near_lists_within_the_radius_nearest_first_across_cells_and_spaces() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    let a = new_id(b.raise(&c(DARK, lamp(1), 10.0, 0.3), now(0)));
    let d = new_id(b.raise(&c(DARK, lamp(2), -4.0, 0.3), now(0)));
    // Across a cell edge (cells meet at 0 m and 128 m on x at shift -1).
    let e = new_id(b.raise(&c(DARK, lamp(3), 130.0, 0.3), now(0)));
    new_id(b.raise(&c(DARK, lamp(4), 200.0, 0.3), now(0)));
    let other = ConcernIn { space: WorldspaceId::new("interior"), ..c(DARK, lamp(5), 0.0, 0.3) };
    new_id(b.raise(&other, now(0)));
    let ids: Vec<_> = b.near(&space(), at(0.0, 0.0), 130.0).iter().map(|x| x.id).collect();
    assert_eq!(ids, vec![d, a, e]);
    assert!(b.near(&space(), at(0.0, 0.0), f32::NAN).is_empty());
}

#[test]
fn invalid_input_changes_nothing() {
    let mut b = ConcernBoard::new(ConcernConfig::default());
    assert_eq!(b.raise(&c(DARK, lamp(1), 0.0, f32::NAN), now(0)), RaiseOutcome::Invalid);
    assert_eq!(b.raise(&c(DARK, lamp(1), 0.0, 1.5), now(0)), RaiseOutcome::Invalid);
    assert_eq!(b.raise(&ConcernIn { ttl_s: -1.0, ..c(DARK, lamp(1), 0.0, 0.5) }, now(0)), RaiseOutcome::Invalid);
    assert!(b.is_empty());
}

#[test]
fn witnesses_who_know_the_culprit_merge_and_a_new_culprit_replaces_them() {
    let mut b = ConcernBoard::new(ConcernConfig { known_cap: 3, ..ConcernConfig::default() });
    let seen = |who: PerceptTarget, by: &[u128]| ConcernIn {
        culprit: Some(who),
        known_by: by.iter().map(|&k| ActorKey(k)).collect(),
        ..c(DARK, lamp(7), 0.0, 0.3)
    };
    // No culprit: nobody knows, whatever the list says.
    let id = new_id(b.raise(&ConcernIn { known_by: vec![ActorKey(1)], ..c(DARK, lamp(7), 0.0, 0.3) }, now(0)));
    assert!(b.get(id).unwrap().known_by.is_empty());
    b.raise(&seen(PLAYER, &[5, 2]), now(1));
    b.raise(&seen(PLAYER, &[2, 9]), now(2));
    let e = b.get(id).unwrap();
    assert_eq!(e.known_by, vec![ActorKey(2), ActorKey(5), ActorKey(9)]);
    assert!(e.knows_culprit(ActorKey(5)) && !e.knows_culprit(ActorKey(3)));
    // Over the cap the lowest keys stay.
    b.raise(&seen(PLAYER, &[1]), now(3));
    assert_eq!(b.get(id).unwrap().known_by, vec![ActorKey(1), ActorKey(2), ActorKey(5)]);
    // Another culprit seen: only its witnesses know (who knew the old one knew someone else).
    b.raise(&seen(PerceptTarget::Actor(ActorKey(40)), &[8]), now(4));
    assert_eq!(b.get(id).unwrap().known_by, vec![ActorKey(8)]);
}
