//! DQ-25a exact tests (dialogue-rules.md "Tests"): a storm of 20 cues to one theft, dedupe,
//! gates (busy, gap, `can_speak`, range, gone), the concurrent cap and pre-empt, budget carry-over,
//! TTL drop, `once` within one tick, `then` follow-ups.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::rules::{
    FactSpec, FollowUpDef, MemScopeKind, MemoryParams, NoResolver, RuleDbBuilder, RuleDef, event,
};

const HZ: f32 = 10.0;

fn params() -> BarkParams {
    BarkParams {
        range_m: 40.0,
        occluded_mul: 0.5,
        max_concurrent: 3,
        speaker_gap_ticks: 40,
        concept_gap_ticks: 60,
        dedupe_radius_m: 15.0,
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
        line: Some(LineRef { topic: RecordId::new("bark"), response: RecordId::new(id) }),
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

fn db() -> RuleDb {
    let mut silent = def("silent", "bark.silent");
    silent.line = None;
    silent.then = Some(FollowUpDef { concept: RecordId::new("bark.greet"), delay_s: 0.5, who: FollowWho::Speaker });
    let mut once = def("once", "bark.once");
    once.once = Some(MemScopeKind::World);
    let mut b = RuleDbBuilder::new();
    for d in [def("thief", "bark.thief"), def("greet", "bark.greet"), def("alarm", "bark.alarm"), def("idle", "bark.idle"), silent, once] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn mem() -> DialogueMemory {
    DialogueMemory::new(MemoryParams::defaults(HZ))
}

/// Actors on the x axis; the one player stands at the origin.
#[derive(Default)]
struct World {
    actors: BTreeMap<ActorKey, [f32; 3]>,
    /// A wall just before the player: everyone is behind it.
    wall: bool,
    asked: std::cell::Cell<u32>,
}

impl World {
    fn with(mut self, a: u128, x: f32) -> Self {
        self.actors.insert(ActorKey(a), [x, 0.0, 0.0]);
        self
    }
}

impl BarkHost for World {
    fn speaker_base(&self, s: ActorKey) -> Option<RecordId> {
        self.actors.contains_key(&s).then(|| RecordId::new("guard"))
    }
    fn position(&self, s: ActorKey) -> Option<[f32; 3]> {
        self.actors.get(&s).copied()
    }
    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        Some((PlayerId::HOST, dist(pos, [0.0; 3])))
    }
    fn muffled(&self, _: [f32; 3]) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.wall
    }
}

/// `speaker.can_speak` = 0 for the muted actors, `Missing` otherwise.
#[derive(Default)]
struct Mute(BTreeSet<ActorKey>);

impl Facts for Mute {
    fn get(&self, ctx: &QueryCtx, key: FactKey, _: &FactSpec) -> FactValue {
        if key == frame::SPEAKER_CAN_SPEAK && ctx.speaker.is_some_and(|s| self.0.contains(&s)) {
            FactValue::Int(0)
        } else {
            FactValue::Missing
        }
    }
}

fn cue(a: u128, concept: &str, u: BarkUrgency, tick: u64) -> BarkCue {
    BarkCue::new(ActorKey(a), concept, u, DialogueTick(tick))
}

struct Rig {
    q: BarkQueue,
    db: RuleDb,
    mem: DialogueMemory,
    world: World,
    facts: Mute,
}

impl Rig {
    fn new(p: BarkParams, world: World) -> Self {
        Self { q: BarkQueue::new(p), db: db(), mem: mem(), world, facts: Mute::default() }
    }

    fn run(&mut self, tick: u64, max_queries: u32) -> BarkTick {
        self.q.run(DialogueTick(tick), &self.world, &self.facts, &self.db, &mut self.mem, BarkBudget::queries(max_queries))
    }
}

fn speakers(t: &BarkTick) -> Vec<u128> {
    t.lines.iter().map(|l| l.speaker.0).collect()
}

/// Through a wall a bark carries half as far; the host is asked only between the two distances.
#[test]
fn a_wall_shortens_how_far_a_bark_carries() {
    let said = |wall: bool, mul: f32, x: f32| {
        let mut rig = Rig::new(BarkParams { occluded_mul: mul, ..params() }, World { wall, ..World::default() }.with(1, x));
        rig.q.push(cue(1, "bark.thief", BarkUrgency::Reaction, 0));
        (rig.run(0, 8).lines.len(), rig.world.asked.get())
    };
    assert_eq!(said(true, 0.5, 19.0), (1, 0));
    assert_eq!(said(true, 0.5, 21.0), (0, 1));
    assert_eq!(said(false, 0.5, 21.0), (1, 1));
    assert_eq!(said(true, 0.0, 1.0), (0, 1));
    assert_eq!(said(true, 1.0, 39.0), (1, 0), "walls change nothing, nobody looks for one");
    assert_eq!(said(false, 0.5, 41.0), (0, 0));
}

/// 20 witnesses of one theft, 5-24 m from the player: the nearest speaks, everyone within 15 m
/// of it is deduped, the first beyond (21 m) speaks, the rest are within 15 m of that one.
#[test]
fn storm_of_twenty_collapses_to_two_lines() {
    let mut world = World::default();
    for i in 0..20_u8 {
        world = world.with(100 + u128::from(i), 5.0 + f32::from(i));
    }
    let mut rig = Rig::new(params(), world);
    for i in 0..20_u8 {
        rig.q.push(cue(100 + u128::from(i), "bark.thief", BarkUrgency::Reaction, 0).with(event::OFFENCE, FactValue::Id(RecordId::new("theft"))));
    }
    let t = rig.run(0, 8);
    assert_eq!(speakers(&t), vec![100, 116]);
    assert_eq!(t.queries, 2);
    assert_eq!(t.carried, 0);
    assert!(t.cut.is_empty());
    assert_eq!(t.lines[0].rule.as_str(), "thief");
    assert_eq!(t.lines[0].listener, PlayerId::HOST);
    assert_eq!(rig.q.pending(), 0);
    assert_eq!(rig.q.playing(), 2);
    // The concept gap holds after the lines end: a new witness at 10 m stays quiet until 60 ticks.
    rig.q.finished(ActorKey(100));
    rig.q.finished(ActorKey(116));
    rig.q.push(cue(105, "bark.thief", BarkUrgency::Reaction, 59));
    assert!(rig.run(59, 8).lines.is_empty());
    rig.q.push(cue(105, "bark.thief", BarkUrgency::Reaction, 60));
    assert_eq!(speakers(&rig.run(60, 8)), vec![105]);
}

/// Equal distances: the seed picks, and the same tick picks the same speaker.
#[test]
fn storm_tie_is_seeded_and_repeatable() {
    let pick = || {
        let mut rig = Rig::new(params(), World::default().with(1, 10.0).with(2, 10.0));
        rig.q.push(cue(1, "bark.thief", BarkUrgency::Reaction, 7));
        rig.q.push(cue(2, "bark.thief", BarkUrgency::Reaction, 7));
        speakers(&rig.run(7, 8))
    };
    let first = pick();
    assert_eq!(first.len(), 1);
    assert_eq!(first, pick());
}

#[test]
fn cap_drops_without_preempt_room() {
    let mut p = params();
    p.dedupe_radius_m = 0.0;
    let mut world = World::default();
    for i in 0..20_u8 {
        world = world.with(u128::from(i), 1.0 + f32::from(i));
    }
    let mut rig = Rig::new(p, world);
    for i in 0..20_u8 {
        rig.q.push(cue(u128::from(i), "bark.thief", BarkUrgency::Reaction, 0));
    }
    let t = rig.run(0, 8);
    assert_eq!(speakers(&t), vec![0, 1, 2]);
    assert_eq!(t.queries, 3);
    assert_eq!(rig.q.pending(), 0, "capped cues of equal urgency drop, they do not wait");
}

#[test]
fn budget_carries_over_within_ttl() {
    let mut p = params();
    p.dedupe_radius_m = 0.0;
    p.max_concurrent = 0;
    let mut world = World::default();
    for i in 0..20_u8 {
        world = world.with(u128::from(i), 1.0 + f32::from(i));
    }
    let mut rig = Rig::new(p, world);
    for i in 0..20_u8 {
        rig.q.push(cue(u128::from(i), "bark.thief", BarkUrgency::Reaction, 0));
    }
    let t = rig.run(0, 8);
    assert_eq!((t.lines.len(), t.queries, t.carried), (8, 8, 12));
    let t = rig.run(1, 8);
    assert_eq!((t.lines.len(), t.carried), (8, 4));
    assert_eq!(speakers(&t), (8..16).collect::<Vec<u128>>());
    // Past the TTL (15 ticks) the last four are dropped unsaid.
    let t = rig.run(16, 8);
    assert_eq!((t.lines.len(), t.queries, t.carried), (0, 0, 0));
}

#[test]
fn ttl_drops_stale_cues() {
    let mut rig = Rig::new(params(), World::default().with(1, 5.0));
    rig.q.push(cue(1, "bark.greet", BarkUrgency::Greet, 0));
    assert!(rig.run(16, 8).lines.is_empty());
    assert_eq!(rig.q.pending(), 0);
    rig.q.push(cue(1, "bark.greet", BarkUrgency::Greet, 20));
    assert_eq!(speakers(&rig.run(35, 8)), vec![1], "age 15 is still inside the TTL");
}

#[test]
fn gates_busy_gap_mute_range_gone() {
    let mut rig = Rig::new(params(), World::default().with(1, 5.0).with(2, 41.0).with(3, 39.0).with(4, 6.0));
    rig.facts.0.insert(ActorKey(4));
    rig.q.push(cue(1, "bark.greet", BarkUrgency::Greet, 0));
    rig.q.push(cue(2, "bark.greet", BarkUrgency::Greet, 0));
    rig.q.push(cue(3, "bark.idle", BarkUrgency::Ambient, 0));
    rig.q.push(cue(4, "bark.alarm", BarkUrgency::Alarm, 0));
    rig.q.push(cue(9, "bark.alarm", BarkUrgency::Alarm, 0));
    // 2 is out of range, 4 is muted, 9 is gone.
    assert_eq!(speakers(&rig.run(0, 8)), vec![1, 3]);
    // Busy: 1 is still speaking.
    rig.q.push(cue(1, "bark.idle", BarkUrgency::Ambient, 5));
    assert!(rig.run(5, 8).lines.is_empty());
    // Its own gap (40 ticks) holds after the line ends.
    rig.q.finished(ActorKey(1));
    rig.q.push(cue(1, "bark.idle", BarkUrgency::Ambient, 39));
    assert!(rig.run(39, 8).lines.is_empty());
    rig.q.push(cue(1, "bark.idle", BarkUrgency::Ambient, 40));
    assert_eq!(speakers(&rig.run(40, 8)), vec![1]);
}

#[test]
fn urgent_cue_preempts_the_least_urgent_line() {
    let mut p = params();
    p.max_concurrent = 1;
    let mut rig = Rig::new(p, World::default().with(1, 5.0).with(2, 6.0).with(3, 7.0));
    rig.q.push(cue(1, "bark.idle", BarkUrgency::Ambient, 0));
    assert_eq!(speakers(&rig.run(0, 8)), vec![1]);
    // Urgency first: an older greet loses to the alarm, which cuts the idle line.
    rig.q.push(cue(3, "bark.greet", BarkUrgency::Greet, 1));
    rig.q.push(cue(2, "bark.alarm", BarkUrgency::Alarm, 2));
    let t = rig.run(2, 8);
    assert_eq!(speakers(&t), vec![2]);
    assert_eq!(t.cut, vec![ActorKey(1)]);
    assert_eq!(rig.q.playing(), 1);

    let mut p = params();
    p.max_concurrent = 1;
    p.preempt = false;
    let mut rig = Rig::new(p, World::default().with(1, 5.0).with(2, 6.0));
    rig.q.push(cue(1, "bark.idle", BarkUrgency::Ambient, 0));
    rig.run(0, 8);
    rig.q.push(cue(2, "bark.alarm", BarkUrgency::Alarm, 1));
    let t = rig.run(1, 8);
    assert!(t.lines.is_empty() && t.cut.is_empty());
}

/// A world-`once` rule fires into memory at once: a second speaker the same tick finds it spent.
#[test]
fn once_holds_within_one_tick() {
    let mut p = params();
    p.dedupe_radius_m = 0.0;
    let mut rig = Rig::new(p, World::default().with(1, 5.0).with(2, 30.0));
    rig.q.push(cue(1, "bark.once", BarkUrgency::Reaction, 0));
    rig.q.push(cue(2, "bark.once", BarkUrgency::Reaction, 0));
    let t = rig.run(0, 8);
    assert_eq!(speakers(&t), vec![1]);
    assert_eq!(t.queries, 2);
    assert_eq!(t.fired.len(), 1);
    assert_eq!(rig.db.rule(t.fired[0].rule).id.as_str(), "once");
}

/// A rule with no line and a `then`: the follow-up is said by the same speaker when due.
#[test]
fn then_follow_up_is_delayed() {
    let mut rig = Rig::new(params(), World::default().with(1, 5.0));
    rig.q.push(cue(1, "bark.silent", BarkUrgency::Reaction, 0));
    let t = rig.run(0, 8);
    assert!(t.lines.is_empty());
    assert_eq!(t.queries, 1);
    assert!(rig.run(4, 8).lines.is_empty());
    let t = rig.run(5, 8);
    assert_eq!(speakers(&t), vec![1]);
    assert_eq!(t.lines[0].concept.as_str(), "bark.greet");
}

#[test]
fn defaults_convert_seconds_to_ticks() {
    let p = BarkParams::defaults(60.0);
    assert_eq!((p.speaker_gap_ticks, p.concept_gap_ticks, p.cue_ttl_ticks), (240, 360, 90));
    assert_eq!((p.max_concurrent, p.max_queries_per_tick), (3, 8));
    assert!(p.preempt);
}

/// A follow-up (a rule's `then`, a quick reply's answer) waits for its busy speaker within its
/// TTL instead of dropping, then skips the speaker's own gap and the concept gap; a plain cue
/// still obeys both.
#[test]
fn follow_up_waits_for_its_speaker_and_skips_the_gaps() {
    let mut rig = Rig::new(params(), World::default().with(1, 5.0).with(2, 6.0).with(3, 30.0));
    rig.q.push(cue(1, "bark.thief", BarkUrgency::Reaction, 0));
    rig.q.push(cue(3, "bark.alarm", BarkUrgency::Alarm, 0));
    assert_eq!(speakers(&rig.run(0, 8)), vec![3, 1]);
    // Speaker 1 is still talking: its follow-up waits.
    rig.q.push(cue(1, "bark.greet", BarkUrgency::Reaction, 2).follow_up());
    assert!(rig.run(2, 8).lines.is_empty());
    assert_eq!(rig.q.pending(), 1, "kept, not dropped");
    // Its line ended: the follow-up is said inside the speaker's 40-tick gap.
    rig.q.finished(ActorKey(1));
    assert_eq!(speakers(&rig.run(3, 8)), vec![1]);
    rig.q.finished(ActorKey(1));
    // A plain cue of the same speaker is still held by the gap.
    rig.q.push(cue(1, "bark.idle", BarkUrgency::Ambient, 4));
    assert!(rig.run(4, 8).lines.is_empty());
    assert_eq!(rig.q.pending(), 0, "dropped");
    // A follow-up of a concept said 5 ticks ago nearby is not deduped; a plain one is.
    rig.q.push(cue(2, "bark.thief", BarkUrgency::Reaction, 5));
    assert!(rig.run(5, 8).lines.is_empty());
    rig.q.push(cue(2, "bark.thief", BarkUrgency::Reaction, 6).follow_up());
    assert_eq!(speakers(&rig.run(6, 8)), vec![2]);
    // A follow-up whose speaker never stops talking expires with its TTL (15 ticks).
    rig.q.push(cue(3, "bark.greet", BarkUrgency::Reaction, 7).follow_up());
    assert!(rig.run(22, 8).lines.is_empty());
    assert_eq!(rig.q.pending(), 1);
    assert!(rig.run(23, 8).lines.is_empty());
    assert_eq!(rig.q.pending(), 0, "past its TTL");
}
