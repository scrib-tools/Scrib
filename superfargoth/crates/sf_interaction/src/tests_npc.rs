//! `AI14a` `pick_slot`: free beats queue, full queue skipped, preemption of a lower Reserved claim,
//! equal and Occupied refused, exclusion groups, `users`, the host's `playable` and terms lookups,
//! ties by `SlotRef`, holders and players.
#![allow(clippy::many_single_char_names)] // a, b: users in short scenarios

use std::collections::BTreeMap;

use glam::{Quat, Vec3};
use sf_ids::{ActorKey, PlayerKey};
use sf_records::RecordId;
use sf_world::PlacementId;
use smallvec::{SmallVec, smallvec};

use super::{Pick, PickOp, PickQuery, pick_slot};
use crate::*;

const NPC: &str = "npc";
const T0: Tick = Tick(0);
/// The schedule priority; ambient is lower, quest higher.
const PRIO: u8 = 20;

fn tag(s: &str) -> TagId {
    TagId::of(s)
}

fn sit() -> TagFilter {
    TagFilter { all: smallvec![tag("sit")], ..TagFilter::default() }
}

fn seat(group: Option<u8>, queue: Option<u8>, users: TagFilter) -> SlotDef {
    SlotDef {
        kind: SlotKind::Pose { family: tag("seat.chair") },
        local: Frame::default(),
        band: 0.45,
        verb: VerbDef { verb: tag("sit"), priority: 0, requires: TagFilter::default() },
        entrances: SmallVec::new(),
        clips: ClipFamily("seat.chair".into()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users,
        group,
        queue,
    }
}

fn def(slots: Vec<SlotDef>) -> InteractableDef {
    InteractableDef {
        id: RecordId::new("chair"),
        slots,
        verbs: smallvec![],
        material: None,
        destructible: None,
        carry: None,
        adverts: vec![],
    }
}

fn p(n: u128) -> PlacementId {
    PlacementId(n)
}

fn s(n: u128, i: u8) -> SlotRef {
    SlotRef { placement: p(n), slot: i }
}

fn actor(n: u128) -> UserKey {
    UserKey::Actor(ActorKey(n))
}

/// The placed objects: defs by placement, and their index.
struct Room {
    defs: BTreeMap<PlacementId, InteractableDef>,
    index: PointIndex<u32>,
}

impl Room {
    fn new() -> Self {
        Self { defs: BTreeMap::new(), index: PointIndex::new() }
    }

    /// Places `d` at `x` m along +X from the origin.
    fn put(&mut self, n: u128, x: f32, d: InteractableDef) -> &mut Self {
        let at = Frame { translation: Vec3::new(x, 0.0, 0.0), rotation: Quat::IDENTITY };
        #[allow(clippy::cast_possible_truncation)]
        self.index.insert_placement(p(n), &d, &at, &(n as u32), |_| true);
        self.defs.insert(p(n), d);
        self
    }

    fn terms(&self, r: SlotRef) -> Option<SlotTerms> {
        let slot = self.defs.get(&r.placement)?.slots.get(usize::from(r.slot))?;
        Some(SlotTerms::of(slot, &InteractParams::default()))
    }

    fn pick_as(&self, claims: &Claims, key: UserKey, tags: &[TagId]) -> Option<Pick> {
        self.pick_with(claims, key, tags, |_| true)
    }

    fn pick_with(
        &self,
        claims: &Claims,
        key: UserKey,
        tags: &[TagId],
        playable: impl Fn(&IndexedSlot<u32>) -> bool,
    ) -> Option<Pick> {
        let want = sit();
        let q = PickQuery {
            near: Vec3::ZERO,
            radius: 5.0,
            want: &want,
            user: SlotUser { tags, need: None },
            key,
            priority: PRIO,
        };
        pick_slot(&self.index, claims, &q, |r| self.terms(r), playable)
    }

    fn pick(&self, claims: &Claims) -> Option<Pick> {
        self.pick_as(claims, actor(1), &[])
    }

    /// Claims `r` for `user` at `priority`, through its own terms.
    fn take(&self, claims: &mut Claims, r: SlotRef, user: UserKey, priority: u8) {
        let t = self.terms(r).unwrap();
        claims.claim(r, &t, user, &[], priority, T0).unwrap();
    }
}

fn chair() -> InteractableDef {
    def(vec![seat(None, None, TagFilter::default())])
}

fn queued_chair(cap: u8) -> InteractableDef {
    def(vec![seat(None, Some(cap), TagFilter::default())])
}

fn claim_at(slot: SlotRef, x: f32) -> Pick {
    Pick { slot, score: 1.0 - x / 5.0, op: PickOp::Claim }
}

#[test]
fn nearest_free_slot_wins_and_ties_go_to_the_lower_ref() {
    let mut room = Room::new();
    room.put(3, 2.0, chair()).put(2, 1.0, chair()).put(1, 1.0, chair()).put(4, 6.0, chair());
    let claims = Claims::new(InteractParams::default());
    assert_eq!(room.pick(&claims), Some(claim_at(s(1, 0), 1.0)));
    // Placement 4 is outside the radius: with the three near ones gone, nothing is left.
    let mut claims = claims;
    for n in 1..=3 {
        room.take(&mut claims, s(n, 0), actor(9 + n), PRIO);
    }
    assert_eq!(room.pick(&claims), None);
}

#[test]
fn a_farther_free_slot_beats_a_queue_and_the_queue_comes_last() {
    let mut room = Room::new();
    room.put(1, 1.0, queued_chair(2)).put(2, 3.0, chair());
    let mut claims = Claims::new(InteractParams::default());
    room.take(&mut claims, s(1, 0), actor(10), PRIO);
    assert_eq!(room.pick(&claims), Some(claim_at(s(2, 0), 3.0)));
    // The free chair taken too: the queued one with room.
    room.take(&mut claims, s(2, 0), actor(11), PRIO);
    assert_eq!(room.pick(&claims), Some(Pick { slot: s(1, 0), score: 1.0 - 1.0 / 5.0, op: PickOp::Enqueue }));
}

#[test]
fn a_full_queue_is_skipped_for_the_next_queue_with_room() {
    let mut room = Room::new();
    room.put(1, 1.0, queued_chair(1)).put(2, 2.0, queued_chair(1));
    let mut claims = Claims::new(InteractParams::default());
    room.take(&mut claims, s(1, 0), actor(10), PRIO);
    room.take(&mut claims, s(2, 0), actor(11), PRIO);
    let t = room.terms(s(1, 0)).unwrap();
    assert_eq!(claims.enqueue(s(1, 0), &t, actor(12), &[], PRIO, T0), Ok(Granted::Queued { position: 0 }));
    let picked = room.pick(&claims).unwrap();
    assert_eq!((picked.slot, picked.op), (s(2, 0), PickOp::Enqueue));
    // Both full: nothing.
    let t = room.terms(s(2, 0)).unwrap();
    assert!(claims.enqueue(s(2, 0), &t, actor(13), &[], PRIO, T0).is_ok());
    assert_eq!(room.pick(&claims), None);
}

#[test]
fn lower_reserved_is_preempted_equal_and_occupied_are_skipped() {
    let mut room = Room::new();
    room.put(1, 1.0, chair()).put(2, 2.0, chair()).put(3, 3.0, chair());
    let mut claims = Claims::new(InteractParams::default());
    // Lower priority, Reserved: still picked (the claim preempts it).
    room.take(&mut claims, s(1, 0), actor(10), PRIO - 10);
    assert_eq!(room.pick(&claims), Some(claim_at(s(1, 0), 1.0)));
    // Equal priority, Reserved: skipped.
    let mut claims = Claims::new(InteractParams::default());
    room.take(&mut claims, s(1, 0), actor(10), PRIO);
    assert_eq!(room.pick(&claims), Some(claim_at(s(2, 0), 2.0)));
    // Lower priority but Occupied: skipped too.
    room.take(&mut claims, s(2, 0), actor(11), PRIO - 10);
    claims.occupy(s(2, 0), actor(11), T0).unwrap();
    assert_eq!(room.pick(&claims), Some(claim_at(s(3, 0), 3.0)));
}

#[test]
fn a_group_mate_taken_skips_the_slot() {
    let mut room = Room::new();
    // A two-seat bench whose seats exclude each other, and a chair farther out.
    room.put(1, 1.0, def(vec![seat(Some(1), None, TagFilter::default()), seat(Some(1), None, TagFilter::default())]));
    room.put(2, 2.0, chair());
    let mut claims = Claims::new(InteractParams::default());
    assert_eq!(room.pick(&claims), Some(claim_at(s(1, 0), 1.0)));
    room.take(&mut claims, s(1, 0), actor(10), PRIO);
    assert_eq!(room.pick(&claims), Some(claim_at(s(2, 0), 2.0)));
}

#[test]
fn users_filter_and_the_hosts_checks_skip_slots() {
    let npcs_only = TagFilter { all: smallvec![tag(NPC)], ..TagFilter::default() };
    let mut room = Room::new();
    room.put(1, 1.0, def(vec![seat(None, None, npcs_only)])).put(2, 2.0, chair());
    let claims = Claims::new(InteractParams::default());
    // Without the tag the NPC-only seat is never offered; with it, it is the nearest.
    assert_eq!(room.pick_as(&claims, actor(1), &[]), Some(claim_at(s(2, 0), 2.0)));
    assert_eq!(room.pick_as(&claims, actor(1), &[tag(NPC)]), Some(claim_at(s(1, 0), 1.0)));
    // Not playable for this body.
    let near_not_playable = |e: &IndexedSlot<u32>| e.owner != 1;
    assert_eq!(room.pick_with(&claims, actor(1), &[tag(NPC)], near_not_playable), Some(claim_at(s(2, 0), 2.0)));
    // No terms (the def is gone while the index still holds it).
    room.defs.remove(&p(1));
    assert_eq!(room.pick_as(&claims, actor(1), &[tag(NPC)]), Some(claim_at(s(2, 0), 2.0)));
}

#[test]
fn a_holder_gets_nothing_and_a_player_never_queues() {
    let mut room = Room::new();
    room.put(1, 1.0, queued_chair(2)).put(2, 2.0, chair());
    let mut claims = Claims::new(InteractParams::default());
    room.take(&mut claims, s(2, 0), actor(1), PRIO);
    assert_eq!(room.pick(&claims), None, "actor 1 holds a claim: UserBusy everywhere");
    room.take(&mut claims, s(1, 0), actor(10), PRIO);
    let player = UserKey::Player(PlayerKey(1));
    assert_eq!(room.pick_as(&claims, player, &[]), None);
    assert_eq!(room.pick_as(&claims, actor(2), &[]).map(|k| k.op), Some(PickOp::Enqueue));
}
