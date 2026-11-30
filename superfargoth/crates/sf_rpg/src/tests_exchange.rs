//! DQ-45a exact tests (dialogue-exchanges.md "Tests"): chain order and gaps, a busy speaker delays
//! and never overlaps, a gone partner cancels, the concurrent cap and the query budget, the player
//! range gate, the gossip truth gate, `max_lines`, the line hold shared with barks, chat load checks.

use std::collections::BTreeMap;

use smallvec::SmallVec;

use crate::barks::{BarkBudget, BarkCue, BarkHost, BarkParams, BarkQueue, BarkUrgency};
use crate::exchange::{ChatCue, ExchangeHost, ExchangeLine, ExchangeParams, ExchangeRunner, LineTiming};
use crate::ids::{ActorKey, PlayerId};
use crate::rules::{
    Concept, DialogueEffect, DialogueMemory, DialogueTick, FactKey, FactSpec, FactTable, FactValue, Facts, FollowUpDef,
    FollowWho, LineRef, MemScopeKind, MemoryParams, NoResolver, QueryCtx, RuleDb, RuleDbBuilder, RuleDef, RuleError,
    event,
};
use crate::RecordId;

const HZ: f32 = 10.0;
const A: ActorKey = ActorKey(1);
const B: ActorKey = ActorKey(2);

fn params() -> ExchangeParams {
    ExchangeParams {
        max_concurrent: 2,
        run_range_m: 30.0,
        apart_m: 6.0,
        cue_ttl_ticks: 50,
        wait_ticks: 30,
        line_gap_ticks: 4,
        max_lines: 8,
        read_cps: 15.0,
        read_base_s: 0.5,
        min_line_s: 1.5,
        max_line_s: 8.0,
        max_queries_per_tick: 4,
        tick_budget_ms: 0.1,
        tick_hz: HZ,
    }
}

fn bark_params() -> BarkParams {
    BarkParams {
        range_m: 40.0,
        max_concurrent: 3,
        speaker_gap_ticks: 0,
        concept_gap_ticks: 0,
        dedupe_radius_m: 0.0,
        preempt: true,
        cue_ttl_ticks: 15,
        tick_budget_ms: 0.2,
        max_queries_per_tick: 8,
    }
}

fn def(id: &str, concept: &str) -> RuleDef {
    RuleDef {
        id: RecordId::new(id),
        concept: Concept::Named(RecordId::new(concept)),
        criteria: vec![],
        priority: 0,
        once: None,
        cooldown: None,
        slot: None,
        line: Some(LineRef { topic: RecordId::new("chat"), response: RecordId::new(id) }),
        then: None,
        replies: None,
        writes: vec![],
        options: None,
        requires: vec![],
        lock: crate::rules::Lock::Show,
        check: None,
        effects: vec![],
    }
}

fn then(mut d: RuleDef, next: &str) -> RuleDef {
    d.then = Some(FollowUpDef { concept: RecordId::new(next), delay_s: 0.0, who: FollowWho::Listener });
    d
}

/// `chat.t` -> t2 -> t3 -> t4, each answered by the partner; `chat.loop` answers itself forever;
/// gossip; two barks.
fn db() -> RuleDb {
    let mut b = RuleDbBuilder::new();
    for d in [
        then(def("t1", "chat.t"), "chat.t2"),
        then(def("t2", "chat.t2"), "chat.t3"),
        then(def("t3", "chat.t3"), "chat.t4"),
        def("t4", "chat.t4"),
        then(def("loop", "chat.loop"), "chat.loop"),
        def("rumour", "chat.gossip"),
        def("hum", "bark.idle"),
        def("thief", "bark.thief"),
    ] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn mem() -> DialogueMemory {
    DialogueMemory::new(MemoryParams::defaults(HZ))
}

/// Actors on the x axis; the one player stands at the origin; every line is voiced, 1 s long.
struct World {
    actors: BTreeMap<ActorKey, [f32; 3]>,
    busy: Vec<ActorKey>,
}

impl World {
    fn new() -> Self {
        Self { actors: BTreeMap::new(), busy: Vec::new() }
    }

    fn with(mut self, a: ActorKey, x: f32) -> Self {
        self.actors.insert(a, [x, 0.0, 0.0]);
        self
    }
}

fn dist0(p: [f32; 3]) -> f32 {
    (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
}

impl BarkHost for World {
    fn speaker_base(&self, s: ActorKey) -> Option<RecordId> {
        self.actors.contains_key(&s).then(|| RecordId::new("villager"))
    }
    fn position(&self, s: ActorKey) -> Option<[f32; 3]> {
        self.actors.get(&s).copied()
    }
    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        Some((PlayerId::HOST, dist0(pos)))
    }
}

impl ExchangeHost for World {
    fn players_near(&self, pos: [f32; 3], range_m: f32) -> SmallVec<[(PlayerId, f32); 4]> {
        let d = dist0(pos);
        if d <= range_m { SmallVec::from_slice(&[(PlayerId::HOST, d)]) } else { SmallVec::new() }
    }
    fn line_of_sight(&self, _: [f32; 3], _: [f32; 3]) -> bool {
        true
    }
    fn line_timing(&self, _: &LineRef) -> LineTiming {
        LineTiming { voice_s: Some(1.0), chars: 0 }
    }
    fn busy(&self, actor: ActorKey) -> bool {
        self.busy.contains(&actor)
    }
}

struct NoFacts;

impl Facts for NoFacts {
    fn get(&self, _: &QueryCtx, _: FactKey, _: &FactSpec) -> FactValue {
        FactValue::Missing
    }
}

struct Rig {
    run: ExchangeRunner,
    barks: BarkQueue,
    db: RuleDb,
    mem: DialogueMemory,
    world: World,
    /// (tick, line) for every line said.
    lines: Vec<(u64, ExchangeLine)>,
    /// (tick, exchange) for every end.
    ended: Vec<(u64, u32)>,
    max_queries_seen: u32,
}

impl Rig {
    fn new(p: ExchangeParams, world: World) -> Self {
        Self {
            run: ExchangeRunner::new(p),
            barks: BarkQueue::new(bark_params()),
            db: db(),
            mem: mem(),
            world,
            lines: Vec::new(),
            ended: Vec::new(),
            max_queries_seen: 0,
        }
    }

    fn tick(&mut self, t: u64) {
        let budget = BarkBudget::queries(self.run.params().max_queries_per_tick);
        let out = self.run.run(DialogueTick(t), &self.world, &mut self.barks, &NoFacts, &self.db, &mut self.mem, budget);
        self.max_queries_seen = self.max_queries_seen.max(out.queries);
        self.lines.extend(out.lines.into_iter().map(|l| (t, l)));
        self.ended.extend(out.ended.into_iter().map(|e| (t, e.0)));
    }

    fn ticks(&mut self, range: std::ops::Range<u64>) {
        for t in range {
            self.tick(t);
        }
    }

    fn bark(&mut self, t: u64, cue: BarkCue) -> crate::barks::BarkTick {
        self.barks.push(cue);
        self.barks.run(DialogueTick(t), &self.world, &NoFacts, &self.db, &mut self.mem, BarkBudget::queries(8))
    }
}

fn pair() -> World {
    World::new().with(A, 5.0).with(B, 7.0)
}

#[test]
fn new_event_keys_keep_earlier_indexes() {
    let t = FactTable::new();
    assert_eq!(t.key("speaker.can_speak"), Some(FactKey(11)));
    let keys = [event::LINE, event::OVERHEARD, event::FACT, event::TELLER, event::HOPS];
    let texts = ["event.line", "event.overheard", "event.fact", "event.teller", "event.hops"];
    for (k, text) in keys.into_iter().zip(texts) {
        assert_eq!(t.key(text), Some(k), "{text}");
    }
}

#[test]
fn four_line_chain_takes_turns_with_gaps() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.ticks(0..80);
    let said: Vec<(u64, ActorKey, ActorKey, &str, u8)> =
        r.lines.iter().map(|(t, l)| (*t, l.speaker, l.listener, l.rule.as_str(), l.index)).collect();
    // 1 s lines (10 ticks), 0.4 s gaps (4 ticks): 0, 14, 28, 42.
    assert_eq!(said, vec![(0, A, B, "t1", 0), (14, B, A, "t2", 1), (28, A, B, "t3", 2), (42, B, A, "t4", 3)]);
    assert!(r.lines.iter().all(|(_, l)| (l.duration_s - 1.0).abs() < 1e-6));
    // The last line ends at 52; the exchange with it.
    assert_eq!(r.ended, vec![(52, 0)]);
    assert!(r.run.is_idle());
}

#[test]
fn line_index_reaches_the_query() {
    // `event.line` is set: a rule on `event.line >= 1` never opens (index 0) and the cue ends.
    let mut d = def("late", "chat.late");
    d.criteria = vec!["event.line >= 1".into()];
    let mut b = RuleDbBuilder::new();
    b.insert_def(&d, &NoResolver, HZ).expect("rule");
    let mut r = Rig::new(params(), pair());
    r.db = b.build();
    r.run.push(ChatCue::new(A, B, "chat.late", DialogueTick(0)));
    r.ticks(0..5);
    assert!(r.lines.is_empty());
    assert_eq!(r.ended, vec![(0, 0)]);
}

#[test]
fn a_short_bark_delays_the_answer_without_overlap() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.ticks(0..5);
    // B barks at 5 for 2 s (the presenter reports its end at 25), inside `wait_s` (3 s).
    let b = r.bark(5, BarkCue::new(B, "bark.idle", BarkUrgency::Ambient, DialogueTick(5)));
    assert_eq!(b.lines.len(), 1);
    r.ticks(5..25);
    r.barks.finished(B);
    r.ticks(25..40);
    let b_line = r.lines.iter().find(|(_, l)| l.index == 1).expect("B answers");
    assert_eq!(b_line.0, 25, "due at 14, delayed to the bark's end");
    assert_eq!(b_line.1.speaker, B);
}

#[test]
fn a_long_bark_ends_the_exchange() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.ticks(0..5);
    r.bark(5, BarkCue::new(B, "bark.idle", BarkUrgency::Ambient, DialogueTick(5)));
    // A 5 s bark (ends at 55): the line due at 14 waits 30 ticks, then the exchange ends.
    r.ticks(5..55);
    assert_eq!(r.lines.len(), 1, "B never answers");
    assert_eq!(r.ended, vec![(45, 0)]);
}

#[test]
fn a_despawned_partner_cancels() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.ticks(0..5);
    r.world.actors.remove(&B);
    r.tick(5);
    assert_eq!(r.ended, vec![(5, 0)]);
    let q = r.max_queries_seen;
    r.ticks(6..60);
    assert_eq!(r.lines.len(), 1);
    assert_eq!(r.max_queries_seen, q);
}

#[test]
fn a_conversation_or_distance_cancels() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.tick(0);
    r.world.busy.push(A);
    r.tick(1);
    assert_eq!(r.ended, vec![(1, 0)]);

    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.tick(0);
    r.world.actors.insert(B, [12.0, 0.0, 0.0]); // 7 m apart > `apart_m` 6
    r.tick(1);
    assert_eq!(r.ended, vec![(1, 0)]);
}

#[test]
fn ten_cues_respect_the_cap_and_the_budget() {
    let mut p = params();
    p.cue_ttl_ticks = 500;
    let mut world = World::new();
    for i in 0..10u128 {
        #[expect(clippy::cast_precision_loss, reason = "small test index")]
        let x = i as f32;
        world = world.with(ActorKey(100 + 2 * i), x).with(ActorKey(101 + 2 * i), x + 1.0);
    }
    let mut r = Rig::new(p, world);
    for i in 0..10u128 {
        r.run.push(ChatCue::new(ActorKey(100 + 2 * i), ActorKey(101 + 2 * i), "chat.t", DialogueTick(0)));
    }
    for t in 0..300 {
        r.tick(t);
        assert!(r.run.running() <= 2, "tick {t}");
    }
    assert!(r.max_queries_seen <= 4);
    // Two at a time, each 52 ticks: all ten finish in five rounds.
    let mut ids: Vec<u32> = r.lines.iter().map(|(_, l)| l.exchange.0).collect();
    ids.dedup();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 10);
    assert_eq!(r.lines.len(), 40);
}

#[test]
fn the_query_budget_carries_lines_to_the_next_tick() {
    let mut p = params();
    p.max_concurrent = 4;
    p.max_queries_per_tick = 1;
    let world = World::new().with(A, 1.0).with(B, 2.0).with(ActorKey(3), 3.0).with(ActorKey(4), 4.0);
    let mut r = Rig::new(p, world);
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.run.push(ChatCue::new(ActorKey(3), ActorKey(4), "chat.t", DialogueTick(0)));
    r.ticks(0..2);
    assert_eq!(r.max_queries_seen, 1);
    let starts: Vec<u64> = r.lines.iter().map(|(t, _)| *t).collect();
    assert_eq!(starts, vec![0, 1]);
}

#[test]
fn no_player_in_range_means_no_query() {
    let world = World::new().with(A, 40.0).with(B, 42.0);
    let mut r = Rig::new(params(), world);
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.tick(0);
    assert_eq!(r.max_queries_seen, 0);
    assert_eq!(r.run.pending(), 0, "dropped, not kept");
    assert!(r.lines.is_empty());
}

#[test]
fn gossip_needs_the_swap_record() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.gossip", DialogueTick(0)).with(event::FACT, FactValue::Int(7)));
    r.tick(0);
    assert!(r.lines.is_empty(), "no teller: dropped");
    r.run.push(
        ChatCue::new(A, B, "chat.gossip", DialogueTick(1))
            .with(event::FACT, FactValue::Int(7))
            .with(event::TELLER, FactValue::Id(RecordId::new("fargoth"))),
    );
    r.tick(1);
    assert_eq!(r.lines.len(), 1);
}

#[test]
fn max_lines_stops_a_then_loop() {
    let mut p = params();
    p.max_lines = 3;
    let mut r = Rig::new(p, pair());
    r.run.push(ChatCue::new(A, B, "chat.loop", DialogueTick(0)));
    r.ticks(0..200);
    let speakers: Vec<ActorKey> = r.lines.iter().map(|(_, l)| l.speaker).collect();
    assert_eq!(speakers, vec![A, B, A]);
    assert_eq!(r.ended.len(), 1);
}

#[test]
fn a_held_line_drops_ambient_barks_and_yields_to_urgent_ones() {
    let mut r = Rig::new(params(), pair());
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.tick(0);
    assert!(r.barks.speaking(A, DialogueTick(1)));
    let idle = r.bark(1, BarkCue::new(A, "bark.idle", BarkUrgency::Ambient, DialogueTick(1)));
    assert!(idle.lines.is_empty(), "A is saying its exchange line");
    assert!(idle.cut_held.is_empty());
    let thief = r.bark(2, BarkCue::new(A, "bark.thief", BarkUrgency::Reaction, DialogueTick(2)));
    assert_eq!(thief.lines.len(), 1);
    assert_eq!(thief.cut_held, vec![A]);
    assert_eq!(r.run.cancel(A).map(|e| e.0), Some(0));
    r.ticks(3..60);
    assert_eq!(r.lines.len(), 1, "the exchange ended with the cut");
}

#[test]
fn held_lines_do_not_count_against_the_bark_cap() {
    let mut r = Rig::new(params(), pair().with(ActorKey(3), 3.0));
    let mut bp = bark_params();
    bp.max_concurrent = 1;
    r.barks.set_params(bp);
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.tick(0);
    let other = r.bark(1, BarkCue::new(ActorKey(3), "bark.idle", BarkUrgency::Ambient, DialogueTick(1)));
    assert_eq!(other.lines.len(), 1);
    assert!(other.cut.is_empty() && other.cut_held.is_empty());
}

#[test]
fn preempt_off_keeps_the_hold() {
    let mut r = Rig::new(params(), pair());
    let mut bp = bark_params();
    bp.preempt = false;
    r.barks.set_params(bp);
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.tick(0);
    let thief = r.bark(1, BarkCue::new(A, "bark.thief", BarkUrgency::Reaction, DialogueTick(1)));
    assert!(thief.lines.is_empty() && thief.cut_held.is_empty());
}

#[test]
fn chat_rules_refuse_player_input_and_player_state() {
    let load = |d: RuleDef| RuleDbBuilder::new().insert_def(&d, &NoResolver, HZ);
    let mut replies = def("r", "chat.x");
    replies.replies = Some(RecordId::new("set"));
    assert!(matches!(load(replies), Err(RuleError::Chat { .. })));
    let mut stat = def("s", "chat.x");
    stat.effects = vec![DialogueEffect::Stat { stat: "speechcraft".into(), delta: 1 }];
    assert!(matches!(load(stat), Err(RuleError::Chat { .. })));
    let mut once = def("o", "chat.x");
    once.once = Some(MemScopeKind::Player);
    assert!(matches!(load(once), Err(RuleError::Chat { .. })));
    let mut world_once = def("w", "chat.x");
    world_once.once = Some(MemScopeKind::World);
    assert!(load(world_once).is_ok());
    // The same fields on a bark are fine.
    let mut bark = def("b", "bark.x");
    bark.replies = Some(RecordId::new("set"));
    assert!(load(bark).is_ok());
}
