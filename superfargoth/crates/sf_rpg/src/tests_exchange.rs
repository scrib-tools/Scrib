//! DQ-45a exact tests (dialogue-exchanges.md "Tests"): chain order and gaps, a busy speaker delays
//! and never overlaps, a gone partner cancels, the concurrent cap and the query budget, the player
//! range gate, the gossip truth gate, `max_lines`, the line hold shared with barks, chat load checks.
//! DQ-45b: who hears each line (range, cover, partial and co-op hearing), `heard.<rule>` memory
//! and `Learn` once per player.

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
        hear_m: 15.0,
        occluded_mul: 0.5,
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
        occluded_mul: 1.0,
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
        once_per: crate::rules::OncePer::Rule,
        voice: None,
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

/// Actors on the x axis; player `i` stands at `players[i]` (one at the origin by default);
/// every line is voiced, 1 s long; `occluded` blocks every line of sight.
struct World {
    actors: BTreeMap<ActorKey, [f32; 3]>,
    busy: Vec<ActorKey>,
    players: Vec<[f32; 3]>,
    occluded: bool,
}

impl World {
    fn new() -> Self {
        Self { actors: BTreeMap::new(), busy: Vec::new(), players: vec![[0.0; 3]], occluded: false }
    }

    fn players(&self) -> impl Iterator<Item = (PlayerId, [f32; 3])> + '_ {
        self.players.iter().enumerate().map(|(i, p)| (PlayerId::new(u8::try_from(i).unwrap()).unwrap(), *p))
    }

    fn with(mut self, a: ActorKey, x: f32) -> Self {
        self.actors.insert(a, [x, 0.0, 0.0]);
        self
    }
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl BarkHost for World {
    fn speaker_base(&self, s: ActorKey) -> Option<RecordId> {
        self.actors.contains_key(&s).then(|| RecordId::new("villager"))
    }
    fn position(&self, s: ActorKey) -> Option<[f32; 3]> {
        self.actors.get(&s).copied()
    }
    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        self.players().map(|(id, p)| (id, dist(pos, p))).min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

impl ExchangeHost for World {
    fn players_near(&self, pos: [f32; 3], range_m: f32) -> SmallVec<[(PlayerId, f32); 4]> {
        self.players().map(|(id, p)| (id, dist(pos, p))).filter(|(_, d)| *d <= range_m).collect()
    }
    fn player_position(&self, player: PlayerId) -> Option<[f32; 3]> {
        self.players.get(usize::from(player.index())).copied()
    }
    fn line_of_sight(&self, _: [f32; 3], _: [f32; 3]) -> bool {
        !self.occluded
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
    /// (tick, player, effect) for every `Learn` sent.
    learned: Vec<(u64, PlayerId, DialogueEffect)>,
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
            learned: Vec::new(),
            max_queries_seen: 0,
        }
    }

    fn tick(&mut self, t: u64) {
        let budget = BarkBudget::queries(self.run.params().max_queries_per_tick);
        let out = self.run.run(DialogueTick(t), &self.world, &mut self.barks, &NoFacts, &self.db, &mut self.mem, budget);
        self.max_queries_seen = self.max_queries_seen.max(out.queries);
        self.lines.extend(out.lines.into_iter().map(|l| (t, l)));
        self.ended.extend(out.ended.into_iter().map(|e| (t, e.0)));
        self.learned.extend(out.learned.into_iter().map(|(p, e)| (t, p, e)));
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

// ---- DQ-45b: overhearing ----

const HOST: PlayerId = PlayerId::HOST;

/// The `chat.t` chain with A at `xa`, B at `xb` and the player at the origin.
fn hearing(xa: f32, xb: f32) -> Rig {
    let mut r = Rig::new(params(), World::new().with(A, xa).with(B, xb));
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r
}

/// Per line said: (speaker, who heard it).
fn heard(r: &Rig) -> Vec<(ActorKey, Vec<PlayerId>)> {
    r.lines.iter().map(|(_, l)| (l.speaker, l.heard.to_vec())).collect()
}

#[test]
fn a_near_player_hears_every_line_a_far_one_none() {
    let mut near = hearing(8.0, 9.0);
    near.ticks(0..60);
    assert_eq!(heard(&near), vec![(A, vec![HOST]), (B, vec![HOST]), (A, vec![HOST]), (B, vec![HOST])]);
    // 30 m: inside `run_range_m`, so the exchange runs, but past `hear_m`.
    let mut far = hearing(30.0, 31.0);
    far.ticks(0..60);
    assert_eq!(heard(&far), vec![(A, vec![]), (B, vec![]), (A, vec![]), (B, vec![])]);
}

#[test]
fn at_the_edge_only_the_nearer_partner_is_heard() {
    let mut r = hearing(12.0, 18.0);
    r.ticks(0..60);
    assert_eq!(heard(&r), vec![(A, vec![HOST]), (B, vec![]), (A, vec![HOST]), (B, vec![])]);
}

#[test]
fn cover_halves_the_range() {
    let mut r = hearing(10.0, 11.0);
    r.world.occluded = true;
    r.ticks(0..60);
    assert_eq!(r.lines.len(), 4);
    assert!(r.lines.iter().all(|(_, l)| l.heard.is_empty()), "10 m behind cover > 15 x 0.5");
}

#[test]
fn arriving_mid_exchange_hears_the_end() {
    // The player stands 25 m off (the exchange runs, nobody hears), then walks up after line 2.
    let mut r = hearing(8.0, 9.0);
    r.world.players = vec![[33.0, 0.0, 0.0]];
    r.ticks(0..20);
    assert_eq!(r.lines.len(), 2);
    r.world.players = vec![[0.0; 3]];
    r.ticks(20..60);
    assert_eq!(heard(&r), vec![(A, vec![]), (B, vec![]), (A, vec![HOST]), (B, vec![HOST])]);
}

/// `chat.secret` teaches `ashlanders`; `bark.recall` reads `heard.t2`; `chat.t` as in [`db`].
fn hearing_db() -> RuleDb {
    let mut secret = def("secret", "chat.secret");
    secret.effects = vec![DialogueEffect::Learn(RecordId::new("ashlanders"))];
    let mut recall = def("recall", "bark.recall");
    recall.criteria = vec!["memory.player.heard.t2 == 1".into()];
    let mut b = RuleDbBuilder::new();
    for d in [
        then(def("t1", "chat.t"), "chat.t2"),
        then(def("t2", "chat.t2"), "chat.t3"),
        then(def("t3", "chat.t3"), "chat.t4"),
        def("t4", "chat.t4"),
        secret,
        recall,
    ] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn heard_fact(r: &Rig, player: PlayerId, rule: &str) -> FactValue {
    use crate::rules::{MemScope, MemoryView};
    r.mem.fact(MemScope::Player(player), &format!("heard.{rule}"), DialogueTick(1000))
}

fn ashlanders() -> DialogueEffect {
    DialogueEffect::Learn(RecordId::new("ashlanders"))
}

#[test]
fn a_teaching_line_heard_twice_teaches_once() {
    let mut r = Rig::new(params(), pair());
    r.db = hearing_db();
    assert!(!r.db.heard_read(&RecordId::new("secret")) && r.db.heard_read(&RecordId::new("t2")));
    r.run.push(ChatCue::new(A, B, "chat.secret", DialogueTick(0)));
    r.ticks(0..20);
    r.run.push(ChatCue::new(A, B, "chat.secret", DialogueTick(20)));
    r.ticks(20..40);
    assert_eq!(r.lines.len(), 2, "said twice");
    assert!(r.lines.iter().all(|(_, l)| l.heard.as_slice() == [HOST]), "heard twice");
    assert_eq!(r.learned, vec![(0, HOST, ashlanders())]);
    assert_eq!(heard_fact(&r, HOST, "secret"), FactValue::Int(1));
    assert_eq!(r.mem.len(), 1);
    // `record_heard` itself: true the first time only.
    let mut m = mem();
    assert!(m.record_heard(HOST, &RecordId::new("x"), DialogueTick(0)));
    assert!(!m.record_heard(HOST, &RecordId::new("x"), DialogueTick(5)));
    assert_eq!(m.len(), 1);
}

#[test]
fn only_lines_a_rule_reads_are_remembered() {
    let mut r = Rig::new(params(), pair());
    r.db = hearing_db();
    r.run.push(ChatCue::new(A, B, "chat.t", DialogueTick(0)));
    r.ticks(0..60);
    assert_eq!(r.lines.len(), 4);
    // t2 is read by `bark.recall`: remembered; t1, t3, t4 nobody reads: nothing written.
    assert_eq!(heard_fact(&r, HOST, "t2"), FactValue::Int(1));
    assert_eq!(heard_fact(&r, HOST, "t1"), FactValue::Missing);
    assert_eq!(r.mem.len(), 1);
    assert!(r.learned.is_empty());
    // And the recall bark now passes its criterion.
    let recall = r.bark(60, BarkCue::new(A, "bark.recall", BarkUrgency::Ambient, DialogueTick(60)));
    assert_eq!(recall.lines.len(), 1);
}

#[test]
fn co_op_players_hear_and_learn_independently() {
    let p1 = PlayerId::new(1).unwrap();
    let mut r = Rig::new(params(), World::new().with(A, 8.0).with(B, 9.0));
    r.db = hearing_db();
    // The host 8 m from A; player 1 30 m from A.
    r.world.players = vec![[0.0; 3], [38.0, 0.0, 0.0]];
    r.run.push(ChatCue::new(A, B, "chat.secret", DialogueTick(0)));
    r.ticks(0..20);
    assert_eq!(heard(&r), vec![(A, vec![HOST])]);
    assert_eq!(r.learned, vec![(0, HOST, ashlanders())]);
    assert_eq!(heard_fact(&r, HOST, "secret"), FactValue::Int(1));
    assert_eq!(heard_fact(&r, p1, "secret"), FactValue::Missing);
}

#[test]
fn overheard_reaches_the_query() {
    // A line only for listeners (`event.overheard == 1`): nobody in earshot, no line, the cue ends.
    let hush = || {
        let mut d = def("hush", "chat.hush");
        d.criteria = vec!["event.overheard == 1".into()];
        let mut b = RuleDbBuilder::new();
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
        b.build()
    };
    for (xa, said) in [(20.0, 0), (5.0, 1)] {
        let mut r = Rig::new(params(), World::new().with(A, xa).with(B, xa + 1.0));
        r.db = hush();
        r.run.push(ChatCue::new(A, B, "chat.hush", DialogueTick(0)));
        r.ticks(0..5);
        assert_eq!(r.lines.len(), said, "A at {xa} m");
    }
}

#[test]
fn chat_rules_may_teach() {
    let mut learn = def("l", "chat.x");
    learn.effects = vec![DialogueEffect::Learn(RecordId::new("topic"))];
    assert!(RuleDbBuilder::new().insert_def(&learn, &NoResolver, HZ).is_ok());
}
