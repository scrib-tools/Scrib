//! `AI20b` the Notice drive: exact scores of the shipped drives for three rules rows, a faint notice never beats
//! the directive, overlays never feed the drive, the pick order, the per-concern rate limit, the same notices at
//! every decision rate (tier invariance), claims, and the `Reaction` investigation it pushes.

use glam::DVec3;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerKey};
use sf_records::RecordDb;
use sf_rpg::GameTime;
use sf_world::{Location, PlacementId, WorldspaceId};

use crate::*;

const TICK_S: f32 = 0.5;
const OWNER: ActorKey = ActorKey(1);
const STRANGER: ActorKey = ActorKey(2);
const OTHER: ActorKey = ActorKey(3);
const PLAYER: PerceptTarget = PerceptTarget::Player(PlayerKey(1));

/// `OWNER` owns everything; everyone else is a stranger.
struct Host;
impl RelationOf for Host {
    fn relation(&self, observer: ActorKey, _: &Concern) -> ConcernRelation {
        if observer == OWNER { ConcernRelation::Owner } else { ConcernRelation::Stranger }
    }
}

/// Everyone owns everything.
struct AllOwn;
impl RelationOf for AllOwn {
    fn relation(&self, _: ActorKey, _: &Concern) -> ConcernRelation {
        ConcernRelation::Owner
    }
}

fn now(tick: u64) -> PerceptClock {
    PerceptClock::new(tick, TICK_S)
}

fn space() -> WorldspaceId {
    WorldspaceId::new("w")
}

struct World {
    feeds: ConcernFeeds,
    rules: ConcernRules,
    board: ConcernBoard,
}

impl World {
    fn new() -> Self {
        Self { feeds: ConcernFeeds::defaults(), rules: ConcernRules::defaults(), board: ConcernBoard::new(ConcernConfig::default()) }
    }

    /// Raises a concern of `kind` on placement `object` at x, culprit the player seen by `known_by`.
    fn raise(&mut self, kind: &str, object: u128, x: f64, severity: f32, known_by: &[ActorKey]) -> ConcernId {
        let input = ConcernIn {
            kind: self.feeds.kind(kind).unwrap(),
            object: Some(ConcernObject::Placement(PlacementId(object))),
            room: None,
            owner: None,
            owner_group: None,
            space: space(),
            at: WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)),
            culprit: Some(PLAYER),
            known_by: known_by.to_vec(),
            severity,
            ttl_s: 3600.0,
            merge_by_room: false,
        };
        match self.board.raise(&input, now(0)) {
            RaiseOutcome::New { id, .. } => id,
            other => panic!("{other:?}"),
        }
    }

    fn notice(&self, who: ActorKey, memory: &mut NoticeMemory, tick: u64, cfg: NoticeConfig) -> Option<Noticed> {
        notice(who, self.board.iter(), &self.rules, &Host, memory, now(tick), &cfg)
    }
}

struct Arbiter {
    drives: Drives,
    ids: NoticeInputs,
    notice: DriveId,
    directive: DriveId,
}

impl Arbiter {
    fn shipped() -> Self {
        let mut inputs = Inputs::new();
        let ids = NoticeInputs::register(&mut inputs);
        let _ = CombatInputs::register(&mut inputs);
        let mut db = RecordDb::new();
        register_drive_kinds(&mut db).unwrap();
        let source = db.add_source("sf_ai", &[]);
        let out = apply_default_drives(&mut db, source).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let drives = Drives::build(&db, &inputs).unwrap();
        let notice = drives.drive_id(NOTICE_DRIVE).unwrap();
        let directive = drives.directive().unwrap();
        Self { drives, ids, notice, directive }
    }

    /// (notice score, directive score, winner is notice) for an actor with a directive.
    fn decide(&self, noticed: Option<&Noticed>) -> (f32, f32, bool) {
        let mut values = Vec::new();
        self.ids.fill(&mut values, true, noticed);
        let a = arbitrate(&self.drives, &values, &ArbiterState::default(), 0, None);
        let n = a.scores[usize::from(self.notice.0)].score;
        let d = a.scores[usize::from(self.directive.0)].score;
        (n, d, a.drive == Some(self.notice))
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn the_shipped_drives_score_three_rules_rows_exactly() {
    let arb = Arbiter::shipped();
    let cfg = NoticeConfig::default();
    // Compensated product (n = 2): v + (1 - v) * 0.5 * v; the heavy consideration is 1 from Investigate on.
    let rows = [
        // harm, owner saw it: Confront (stands in as Investigate), severity 0.6 -> 2 * 0.72 = 1.44, wins.
        ("harm", OWNER, true, 0.6, Rung::Confront, NoticeAct::Investigate, 1.44, true),
        // trespass, owner did not see it: Investigate, 0.4 -> 2 * 0.52 = 1.04, wins.
        ("trespass", OWNER, false, 0.4, Rung::Investigate, NoticeAct::Investigate, 1.04, true),
        // harm, a stranger who saw it: Bark, an overlay -> the drive scores 0, the directive keeps the actor.
        ("harm", STRANGER, true, 0.6, Rung::Bark, NoticeAct::Bark, 0.0, false),
    ];
    for (i, (kind, who, saw, severity, rung, act, score, wins)) in rows.into_iter().enumerate() {
        let mut w = World::new();
        let witnesses = if saw { vec![who] } else { Vec::new() };
        w.raise(kind, 1, 0.0, severity, &witnesses);
        let n = w.notice(who, &mut NoticeMemory::default(), 0, cfg).unwrap();
        assert_eq!((n.rung, n.act), (rung, act), "row {i}");
        let (ns, ds, won) = arb.decide(Some(&n));
        assert!(close(ns, score), "row {i}: notice {ns} != {score}");
        assert!(close(ds, 1.0), "row {i}: the directive's floor");
        assert_eq!(won, wins, "row {i}");
    }
}

#[test]
fn a_faint_notice_never_beats_the_directive() {
    let arb = Arbiter::shipped();
    let n = |severity: f32| Noticed {
        concern: ConcernId(0),
        kind: ConcernKindId(0),
        rung: Rung::Report,
        act: NoticeAct::Investigate,
        severity,
        at: Location::new(space(), WorldPos::from_f64(DVec3::ZERO)),
    };
    // Below (3 - sqrt 5) / 2 ~ 0.382 the product stays under floor / weight = 0.5.
    for s in [0.0, 0.1, 0.2, 0.3, 0.38] {
        assert!(!arb.decide(Some(&n(s))).2, "severity {s} must not beat content");
    }
    for s in [0.39, 0.6, 1.0] {
        assert!(arb.decide(Some(&n(s))).2, "severity {s} beats content");
    }
    assert!(!arb.decide(None).2, "nothing noticed");
    // An overlay never feeds the drive, whatever its severity.
    assert!(close(arb.decide(Some(&Noticed { act: NoticeAct::Glance, ..n(1.0) })).0, 0.0));
}

#[test]
fn the_heaviest_rung_wins_then_severity_then_the_lowest_id() {
    let cfg = NoticeConfig::default();
    let mut w = World::new();
    let nuisance = w.raise("nuisance", 1, 0.0, 0.9, &[]); // owner, unknown: Glance
    let trespass = w.raise("trespass", 2, 1.0, 0.4, &[]); // owner, unknown: Investigate
    let harm = w.raise("harm", 3, 2.0, 0.4, &[]); // owner, unknown: Investigate, same severity, higher id
    assert_eq!(w.notice(OWNER, &mut NoticeMemory::default(), 0, cfg).unwrap().concern, trespass);
    let louder = w.raise("harm", 4, 3.0, 0.7, &[]);
    assert_eq!(w.notice(OWNER, &mut NoticeMemory::default(), 0, cfg).unwrap().concern, louder);
    // A stranger who saw nothing: no trespass or nuisance row, a glance at harm (the more severe one).
    let n = w.notice(STRANGER, &mut NoticeMemory::default(), 0, cfg).unwrap();
    assert_eq!((n.concern, n.act), (louder, NoticeAct::Glance));
    let _ = (nuisance, harm);
}

#[test]
fn the_same_concern_is_noticed_again_only_after_the_repeat() {
    let cfg = NoticeConfig { repeat_s: 5.0, ..NoticeConfig::default() }; // 10 ticks of 0.5 s
    let mut w = World::new();
    let id = w.raise("trespass", 1, 0.0, 0.4, &[]);
    let mut mem = NoticeMemory::default();
    let ticks: Vec<u64> = (0..=25).filter(|&t| w.notice(OWNER, &mut mem, t, cfg).is_some()).collect();
    assert_eq!(ticks, [0, 10, 20]);
    assert!(!mem.due(id, 21) && mem.due(id, 30));
    // Another concern is not held back by the first one's limit.
    let other = w.raise("harm", 2, 1.0, 0.3, &[]);
    assert_eq!(w.notice(OWNER, &mut mem, 26, cfg).unwrap().concern, other);
    // Gone concerns are forgotten.
    w.board.remove(id);
    mem.retain(|c| w.board.get(c).is_some());
    assert_eq!(mem.len(), 1);
}

#[test]
fn every_decision_rate_notices_the_same_concern_as_often() {
    let cfg = NoticeConfig { repeat_s: 5.0, ..NoticeConfig::default() };
    let mut w = World::new();
    w.raise("trespass", 1, 0.0, 0.4, &[]);
    let run = |stride: u64| {
        let mut mem = NoticeMemory::default();
        (0..40).step_by(usize::try_from(stride).unwrap()).filter_map(|t| w.notice(OWNER, &mut mem, t, cfg).map(|n| (t, n))).collect::<Vec<_>>()
    };
    let tier2 = run(1); // every tick
    let tier1 = run(4); // every 4th tick (the slower tier)
    assert_eq!(tier2.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [0, 10, 20, 30]);
    // The first decision on or after the same due ticks 0, 10, 20, 30.
    assert_eq!(tier1.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [0, 12, 20, 32]);
    assert!(tier1.iter().zip(&tier2).all(|((_, a), (_, b))| a == b), "same outcome");
}

#[test]
fn a_concern_claimed_by_another_gets_a_glance_and_the_winner_pushes_one_investigation() {
    let cfg = NoticeConfig::default();
    let mut w = World::new();
    let first = w.raise("trespass", 1, 0.0, 0.4, &[]);
    let n = w.notice(OWNER, &mut NoticeMemory::default(), 0, cfg).unwrap();
    let t0 = GameTime { day: 0, minute: 600 };
    let mut stack = DirectiveStack::new(OWNER, t0);
    let mut ev = Vec::new();
    stack.push(DirectiveSpec::new(DirectiveKind::Custom(sf_records::RecordId::new("work")), DirectiveSource::Schedule), t0, &ModernPolicy, &mut ev);
    let name = w.feeds.name(n.kind).unwrap().to_owned();
    let id = push_investigation(&n, &name, &mut w.board, &mut stack, t0, &cfg, &ModernPolicy, &mut ev).unwrap();
    let top = stack.top().unwrap();
    assert_eq!(top.id, id, "the reaction outranks the schedule");
    assert_eq!(top.spec.kind, DirectiveKind::Investigate(n.at.clone()));
    assert_eq!(top.spec.source, DirectiveSource::Reaction);
    assert_eq!(top.spec.limit, Some(Limit::For { minutes: cfg.investigate_min }));
    assert_eq!(top.spec.origin.as_ref().map(sf_records::RecordId::as_str), Some("trespass"));
    assert_eq!(w.board.get(first).unwrap().claimed_by, Some(OWNER));

    // Another actor noticing it now glances, and could not push.
    let mut other_stack = DirectiveStack::new(OTHER, t0);
    let seen = notice(OTHER, w.board.iter(), &w.rules, &AllOwn, &mut NoticeMemory::default(), now(0), &cfg).unwrap();
    assert_eq!((seen.rung, seen.act), (Rung::Investigate, NoticeAct::Glance));
    assert_eq!(push_investigation(&n, &name, &mut w.board, &mut other_stack, t0, &cfg, &ModernPolicy, &mut ev), None);

    // A second investigation replaces the first.
    let second = w.raise("harm", 2, 5.0, 0.6, &[]);
    let n2 = notice(OWNER, [w.board.get(second).unwrap()], &w.rules, &Host, &mut NoticeMemory::default(), now(0), &cfg).unwrap();
    let id2 = push_investigation(&n2, "harm", &mut w.board, &mut stack, t0, &cfg, &ModernPolicy, &mut ev).unwrap();
    let reactions: Vec<DirectiveId> =
        stack.iter().filter(|d| d.spec.source == DirectiveSource::Reaction).map(|d| d.id).collect();
    assert_eq!(reactions, [id2]);
    assert_eq!(stack.len(), 2, "the schedule waits under it");
}

#[test]
fn rungs_map_to_built_acts() {
    use NoticeAct::{Bark, Glance, Investigate};
    let acts: Vec<Option<NoticeAct>> = Rung::ALL.iter().map(|&r| NoticeAct::of(r)).collect();
    assert_eq!(acts, [None, Some(Glance), Some(Bark), Some(Investigate), Some(Investigate), Some(Investigate), Some(Investigate), Some(Glance)]);
    let idx: Vec<u8> = Rung::ALL.iter().map(|r| r.index()).collect();
    assert_eq!(idx, [0, 1, 2, 3, 4, 5, 6, 7]);
}
