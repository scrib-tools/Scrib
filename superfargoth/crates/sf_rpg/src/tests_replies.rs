//! DQ-39a exact tests (quick-replies.md "Tests"): options per slot in rank order capped at `max`;
//! the attach query (only without a set, fired with the pick); refusals; replacement by urgency; pick
//! (memory, outcome cue with `event.reply`, `talk.open`); timeout and walking away; cancels;
//! rejected picks; `BarkLine.replies`; `event.reply` pre-interned.

use std::collections::{BTreeMap, BTreeSet};

use smallvec::SmallVec;

use crate::barks::{BarkBudget, BarkCue, BarkHost, BarkLine, BarkParams, BarkQueue, BarkUrgency};
use crate::ids::{ActorKey, PlayerId};
use crate::replies::{
    PickRejected, REPLY_IGNORE, ReplyCommand, ReplyEnd, ReplyHost, ReplyOffers, ReplyParams, ReplyRefused,
};
use crate::rules::{
    Concept, CooldownDef, DialogueMemory, DialogueTick, FactKey, FactSpec, FactTable, FactValue, Facts, FollowUpDef,
    FollowWho, LineRef, MemScope, MemScopeKind, MemoryParams, MemoryView, NoResolver, QueryCtx, RuleDb, RuleDbBuilder,
    RuleDef, WriteDef, WriteOp, event, frame,
};
use crate::RecordId;

const HZ: f32 = 10.0;
const GUARD: ActorKey = ActorKey(7);
const OTHER: ActorKey = ActorKey(8);

fn params() -> ReplyParams {
    ReplyParams { max: 3, window_ticks: 50, gap_ticks: 200, leave_m: 15.0, talk_m: 6.0 }
}

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn def(rule: &str, concept: &str) -> RuleDef {
    RuleDef {
        id: id(rule),
        concept: Concept::Named(id(concept)),
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: crate::rules::OncePer::Rule,
        voice: None,
        cooldown: None,
        slot: None,
        line: Some(LineRef { topic: id("reply"), response: id(rule) }),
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

fn reply(rule: &str, slot: &str, priority: i32, then: Option<&str>) -> RuleDef {
    let mut d = def(rule, "reply.guard");
    d.slot = Some(id(slot));
    d.priority = priority;
    d.then = then.map(|c| FollowUpDef { concept: id(c), delay_s: 0.5, who: FollowWho::Speaker });
    d
}

fn db() -> RuleDb {
    let mut attach = def("attach.guard", "replies.bark.greet");
    attach.line = None;
    attach.replies = Some(id("guard"));
    attach.cooldown = Some(CooldownDef { scope: MemScopeKind::Speaker, seconds: 30.0 });
    let mut retort = reply("reply.guard.retort", "retort", 8, Some("reply.guard.retort_ok"));
    retort.writes = vec![WriteDef { key: "memory.speaker.insulted".into(), op: WriteOp::Set(1), expires_s: None }];
    let mut with_set = def("bark.with_set", "bark.warn");
    with_set.replies = Some(id("guard"));
    let mut b = RuleDbBuilder::new();
    for d in [
        attach,
        reply("reply.guard.pass", "pass", 10, Some("reply.guard.pass_ok")),
        reply("reply.guard.pass_alt", "pass", 5, None),
        retort,
        reply("reply.guard.talk", "talk", 6, Some("talk.open")),
        reply("reply.guard.extra", "extra", 1, None),
        def("reply.guard.pass_ok", "reply.guard.pass_ok"),
        def("bark.greet", "bark.greet"),
        with_set,
    ] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn mem() -> DialogueMemory {
    DialogueMemory::new(MemoryParams::defaults(HZ))
}

/// Actors on the x axis; the host player stands at the origin.
#[derive(Default)]
struct World {
    actors: BTreeMap<ActorKey, f32>,
    session: bool,
    /// Who fights the player.
    hostile: Option<ActorKey>,
}

impl World {
    fn at(mut self, a: ActorKey, x: f32) -> Self {
        self.actors.insert(a, x);
        self
    }
}

impl ReplyHost for World {
    fn speaker_base(&self, s: ActorKey) -> Option<RecordId> {
        self.actors.contains_key(&s).then(|| id("guard"))
    }
    fn distance(&self, s: ActorKey, _: PlayerId) -> Option<f32> {
        self.actors.get(&s).copied()
    }
    fn session_open(&self, _: PlayerId) -> bool {
        self.session
    }
    fn hostile(&self, s: ActorKey, _: PlayerId) -> bool {
        self.hostile == Some(s)
    }
}

impl BarkHost for World {
    fn speaker_base(&self, s: ActorKey) -> Option<RecordId> {
        ReplyHost::speaker_base(self, s)
    }
    fn position(&self, s: ActorKey) -> Option<[f32; 3]> {
        self.actors.get(&s).map(|&x| [x, 0.0, 0.0])
    }
    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        Some((PlayerId::HOST, pos[0].abs()))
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

fn line(speaker: ActorKey, urgency: BarkUrgency, set: Option<&str>) -> BarkLine {
    BarkLine {
        speaker,
        listener: PlayerId::HOST,
        concept: id("bark.greet"),
        rule: id("bark.greet"),
        line: LineRef { topic: id("bark"), response: id("bark.greet") },
        urgency,
        tick: DialogueTick(0),
        replies: set.map(id),
        recall: None,
    }
}

struct Rig {
    offers: ReplyOffers,
    db: RuleDb,
    mem: DialogueMemory,
    world: World,
    facts: Mute,
}

impl Rig {
    fn new() -> Self {
        Self::with(params())
    }

    fn with(p: ReplyParams) -> Self {
        Self { offers: ReplyOffers::new(p), db: db(), mem: mem(), world: World::default().at(GUARD, 5.0).at(OTHER, 8.0), facts: Mute::default() }
    }

    fn offer(&mut self, l: &BarkLine, now: u64) -> Result<crate::replies::Opened, ReplyRefused> {
        self.offers.offer(l, &self.world, &self.db, &self.facts, &self.mem, DialogueTick(now))
    }

    fn pick(&mut self, offer: u32, value: i32, now: u64) -> Result<crate::replies::ReplyStep, PickRejected> {
        let cmd = ReplyCommand::Pick { player: PlayerId::HOST, offer, value };
        self.offers.pick(&cmd, &self.world, &self.db, &mut self.mem, DialogueTick(now))
    }

    fn tick(&mut self, now: u64) -> Vec<crate::replies::ReplyStep> {
        self.offers.tick(DialogueTick(now), &self.world, &self.db, &self.facts)
    }
}

#[test]
fn offers_one_option_per_slot_in_rank_order_capped_at_max() {
    let mut r = Rig::new();
    let opened = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer");
    let o = r.offers.current(PlayerId::HOST).expect("open").clone();
    assert_eq!(o.id, opened.id);
    assert_eq!(o.set, id("guard"));
    let slots: Vec<&str> = o.options.iter().map(|x| x.slot.as_str()).collect();
    assert_eq!(slots, ["pass", "retort", "talk"], "pass_alt loses its slot, extra is past max");
    let values: Vec<i32> = o.options.iter().map(|x| x.value).collect();
    assert_eq!(values, [0, 1, 2]);
    assert_eq!(o.options[0].rule, id("reply.guard.pass"));
    assert_eq!(o.options[0].label, Some(LineRef { topic: id("reply"), response: id("reply.guard.pass") }));
    assert_eq!(o.deadline.at_tick, DialogueTick(150));
    assert_eq!(o.deadline.default, REPLY_IGNORE);
    assert_eq!(o.opened, DialogueTick(100));

    let mut two = Rig::with(ReplyParams { max: 2, ..params() });
    two.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer");
    assert_eq!(two.offers.current(PlayerId::HOST).expect("open").options.len(), 2);

    let mut none = Rig::new();
    assert_eq!(none.offer(&line(GUARD, BarkUrgency::Greet, Some("nobody")), 100), Err(ReplyRefused::NoOptions));
    assert!(none.offers.is_empty());
}

#[test]
fn attach_query_only_without_a_set_and_its_cooldown_holds_the_greeting_after_an_answer() {
    let mut r = Rig::with(ReplyParams { gap_ticks: 0, ..params() });
    // The line's own set: the attach rule is neither run nor fired.
    let opened = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer");
    r.pick(opened.id, 0, 100).expect("pick");
    assert!(r.mem.fired_ago(&id("attach.guard"), MemScope::Speaker(GUARD), DialogueTick(100)).is_none());

    // No set: the attach rule names it, and is fired once the player answers.
    let opened = r.offer(&line(GUARD, BarkUrgency::Greet, None), 110).expect("attach offer");
    assert_eq!(r.offers.current(PlayerId::HOST).expect("open").set, id("guard"));
    let fired_ago = |r: &Rig, now| r.mem.fired_ago(&id("attach.guard"), MemScope::Speaker(GUARD), DialogueTick(now));
    assert_eq!(fired_ago(&r, 110), None, "open is not answered");
    r.pick(opened.id, 0, 110).expect("pick");
    assert_eq!(fired_ago(&r, 110), Some(0));

    // Its 30 s speaker cooldown holds the same guard's next greeting, not another speaker's.
    assert_eq!(r.offer(&line(GUARD, BarkUrgency::Greet, None), 120), Err(ReplyRefused::NoSet));
    r.offer(&line(OTHER, BarkUrgency::Greet, None), 121).expect("another speaker");
    r.offers.cancel_player(PlayerId::HOST, DialogueTick(122));
    r.offer(&line(GUARD, BarkUrgency::Greet, None), 410).expect("cooldown over");

    // A line whose concept has no attach rule gets nothing.
    let mut other = line(GUARD, BarkUrgency::Greet, None);
    other.concept = id("bark.idle");
    r.offers.cancel_player(PlayerId::HOST, DialogueTick(411));
    assert_eq!(r.offer(&other, 420), Err(ReplyRefused::NoSet));
}

/// BG-129: an offer nobody answered (the window ran out, the player walked off, the line was cut) costs nothing.
#[test]
fn an_offer_without_an_answer_comes_back_with_the_next_greeting() {
    let mut r = Rig::with(ReplyParams { gap_ticks: 0, ..params() });
    let greet = line(GUARD, BarkUrgency::Greet, None);
    r.offer(&greet, 100).expect("first");
    assert_eq!(r.tick(150)[0].resolved.end, ReplyEnd::Ignored, "ran out");
    r.offer(&greet, 151).expect("after running out");
    r.world = World::default().at(GUARD, 16.0);
    assert_eq!(r.tick(152)[0].resolved.end, ReplyEnd::Ignored, "walked off");
    r.world = World::default().at(GUARD, 5.0);
    r.offer(&greet, 153).expect("after walking off");
    r.offers.cancel_speaker(GUARD, DialogueTick(154));
    r.offer(&greet, 155).expect("after a cut line");
}

#[test]
fn refused_with_a_session_open_in_a_fight_in_the_gap_beyond_reach_or_under_an_equal_offer() {
    let greet = line(GUARD, BarkUrgency::Greet, Some("guard"));

    let mut r = Rig::new();
    r.world.session = true;
    assert_eq!(r.offer(&greet, 100), Err(ReplyRefused::SessionOpen));

    let mut r = Rig::new();
    r.world.hostile = Some(GUARD);
    assert_eq!(r.offer(&greet, 100), Err(ReplyRefused::Hostile));
    r.offer(&line(OTHER, BarkUrgency::Greet, Some("guard")), 100).expect("somebody calm still offers");

    let mut r = Rig::new();
    r.world = World::default().at(GUARD, 15.5);
    assert_eq!(r.offer(&greet, 100), Err(ReplyRefused::OutOfReach));
    r.world = World::default();
    assert_eq!(r.offer(&greet, 100), Err(ReplyRefused::Gone));

    let mut r = Rig::new();
    r.offer(&greet, 100).expect("first");
    // An equal (or lower) urgency offer does not replace the open one.
    assert_eq!(r.offer(&line(OTHER, BarkUrgency::Greet, Some("guard")), 101), Err(ReplyRefused::Busy));
    assert_eq!(r.offer(&line(OTHER, BarkUrgency::Ambient, Some("guard")), 101), Err(ReplyRefused::Busy));
    // The gap: closed or not, the next equal-urgency offer waits 200 ticks; a more urgent one does not.
    r.offers.cancel_player(PlayerId::HOST, DialogueTick(102));
    assert_eq!(r.offer(&line(OTHER, BarkUrgency::Greet, Some("guard")), 299), Err(ReplyRefused::Gap));
    r.offer(&line(OTHER, BarkUrgency::Reaction, Some("guard")), 150).expect("more urgent passes the gap");
    r.offers.cancel_player(PlayerId::HOST, DialogueTick(151));
    r.offer(&line(OTHER, BarkUrgency::Reaction, Some("guard")), 350).expect("gap over");
}

#[test]
fn a_higher_urgency_offer_cancels_the_lower() {
    let mut r = Rig::new();
    let first = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("greet").id;
    let second = r.offer(&line(OTHER, BarkUrgency::Reaction, Some("guard")), 101).expect("warning");
    let replaced = second.replaced.expect("replaced");
    assert_eq!(replaced.speaker, GUARD);
    assert_eq!(replaced.end, ReplyEnd::Cancelled);
    assert_eq!(replaced.rule, None);
    let now = r.offers.current(PlayerId::HOST).expect("open");
    assert_eq!(now.speaker, OTHER);
    assert_ne!(now.id, first);
    assert_eq!(r.pick(first, 0, 102).map(|_| ()), Err(PickRejected::StaleOffer));
}

#[test]
fn pick_fires_memory_and_cues_then_with_event_reply() {
    let mut r = Rig::new();
    let offer = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer").id;
    let step = r.pick(offer, 1, 103).expect("pick retort");
    assert_eq!(step.resolved.end, ReplyEnd::Picked(id("retort")));
    assert_eq!(step.resolved.rule, Some(id("reply.guard.retort")));
    assert_eq!(step.resolved.speaker, GUARD);
    assert_eq!(step.resolved.set, id("guard"));
    assert!(!step.open_talk);
    let fired = step.fired.expect("fired");
    assert_eq!(r.db.rule(fired.rule).id, id("reply.guard.retort"));
    assert_eq!(r.mem.fact(MemScope::Speaker(GUARD), "insulted", DialogueTick(103)), FactValue::Int(1));
    let cue = step.cue.expect("outcome cue");
    assert_eq!(cue.speaker, GUARD);
    assert_eq!(cue.concept, id("reply.guard.retort_ok"));
    assert_eq!(cue.urgency, BarkUrgency::Reaction);
    assert_eq!(cue.tick, DialogueTick(108), "due after then's 0.5 s");
    assert!(cue.follow_up, "the answer waits for the greeting and skips the speaker's gap");
    let ctx: SmallVec<[(FactKey, FactValue); 4]> =
        [(event::REPLY, FactValue::Id(id("retort"))), (event::REASON, FactValue::Id(id("guard")))].into_iter().collect();
    assert_eq!(cue.context, ctx);
    assert!(r.offers.current(PlayerId::HOST).is_none(), "a pick closes the offer");
}

#[test]
fn outcome_cue_waits_for_its_delay_in_the_bark_queue() {
    let mut r = Rig::new();
    let offer = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer").id;
    let cue = r.pick(offer, 0, 100).expect("pick pass").cue.expect("cue");
    let mut q = BarkQueue::new(BarkParams::defaults(HZ));
    q.push_later(cue);
    let budget = BarkBudget::queries(8);
    assert!(q.run(DialogueTick(104), &r.world, &r.facts, &r.db, &mut r.mem, budget).lines.is_empty(), "not due yet");
    let said = q.run(DialogueTick(105), &r.world, &r.facts, &r.db, &mut r.mem, budget).lines;
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].rule, id("reply.guard.pass_ok"));
}

#[test]
fn talk_open_asks_the_host_for_a_session_without_a_cue() {
    let mut r = Rig::new();
    let offer = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer").id;
    let step = r.pick(offer, 2, 101).expect("pick talk");
    assert!(step.open_talk);
    assert_eq!(step.cue, None);
    assert_eq!(step.resolved.end, ReplyEnd::Picked(id("talk")));
}

/// BG-153: from too far away the window does not open; the offer stays, and so do the replies one can call out.
#[test]
fn talk_open_needs_the_speaker_in_talking_range() {
    let mut r = Rig::new();
    let offer = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer").id;
    r.world.actors.insert(GUARD, 6.1);
    assert_eq!(r.pick(offer, 2, 101), Err(PickRejected::TooFar));
    // The offer says so, for that option alone, from the next tick until the player is near again.
    let far = |r: &Rig| r.offers.current(PlayerId::HOST).expect("open").options.iter().map(|o| o.too_far).collect::<Vec<_>>();
    assert_eq!(far(&r), [false; 3]);
    assert!(r.tick(101).is_empty());
    assert_eq!(far(&r), [false, false, true]);
    r.world.actors.insert(GUARD, 5.9);
    assert!(r.tick(102).is_empty());
    assert_eq!(far(&r), [false; 3]);
    assert!(r.pick(offer, 2, 102).expect("near again").open_talk);

    let mut r = Rig::new();
    let offer = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer").id;
    r.world.actors.insert(GUARD, 12.0);
    assert!(r.pick(offer, 0, 101).is_ok());
}

#[test]
fn timeout_on_at_tick_and_not_before_is_ignored_with_a_cue() {
    let mut r = Rig::new();
    r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer");
    assert!(r.tick(149).is_empty(), "one tick before the deadline");
    let steps = r.tick(150);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].resolved.end, ReplyEnd::Ignored);
    assert_eq!(steps[0].fired, None);
    let cue = steps[0].cue.clone().expect("ignored cue");
    assert_eq!(cue.concept, id("reply.guard.ignored"));
    assert_eq!(cue.urgency, BarkUrgency::Reaction);
    assert_eq!(cue.tick, DialogueTick(150));
    assert!(cue.follow_up);
    assert!(r.offers.is_empty());
}

#[test]
fn walking_past_leave_m_is_ignoring() {
    let mut r = Rig::new();
    r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer");
    r.world.actors.insert(GUARD, 15.0);
    assert!(r.tick(101).is_empty(), "at the edge");
    r.world.actors.insert(GUARD, 15.1);
    let steps = r.tick(102);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].resolved.end, ReplyEnd::Ignored);
    assert!(steps[0].cue.is_some());
}

#[test]
fn each_cancel_reason_ends_without_a_cue() {
    let greet = line(GUARD, BarkUrgency::Greet, Some("guard"));
    let cancelled = |steps: Vec<crate::replies::ReplyStep>| {
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].resolved.end, ReplyEnd::Cancelled);
        assert_eq!(steps[0].cue, None);
    };

    // The speaker is gone.
    let mut r = Rig::new();
    r.offer(&greet, 100).expect("offer");
    r.world.actors.remove(&GUARD);
    cancelled(r.tick(101));
    // The speaker cannot speak.
    let mut r = Rig::new();
    r.offer(&greet, 100).expect("offer");
    r.facts.0.insert(GUARD);
    cancelled(r.tick(101));
    // The player opened a dialogue session.
    let mut r = Rig::new();
    r.offer(&greet, 100).expect("offer");
    r.world.session = true;
    cancelled(r.tick(101));
    // The speaker attacks the player; somebody else's fight changes nothing.
    let mut r = Rig::new();
    r.offer(&greet, 100).expect("offer");
    r.world.hostile = Some(OTHER);
    assert!(r.tick(101).is_empty(), "not the speaker");
    r.world.hostile = Some(GUARD);
    cancelled(r.tick(102));
    // The speaker's line was cut, or an interrupt involves it.
    let mut r = Rig::new();
    r.offer(&greet, 100).expect("offer");
    assert!(r.offers.cancel_speaker(OTHER, DialogueTick(101)).is_empty(), "not its offer");
    let ended = r.offers.cancel_speaker(GUARD, DialogueTick(101));
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].end, ReplyEnd::Cancelled);
    // An interrupt involves the player.
    let mut r = Rig::new();
    r.offer(&greet, 100).expect("offer");
    assert_eq!(r.offers.cancel_player(PlayerId::HOST, DialogueTick(101)).map(|e| e.end), Some(ReplyEnd::Cancelled));
    assert!(r.offers.is_empty());
}

#[test]
fn stale_offer_id_or_unoffered_value_is_refused() {
    let mut r = Rig::new();
    assert_eq!(r.pick(1, 0, 100).map(|_| ()), Err(PickRejected::NoOffer));
    let offer = r.offer(&line(GUARD, BarkUrgency::Greet, Some("guard")), 100).expect("offer").id;
    assert_eq!(r.pick(offer + 1, 0, 101).map(|_| ()), Err(PickRejected::StaleOffer));
    assert_eq!(r.pick(offer, 3, 101).map(|_| ()), Err(PickRejected::NotOffered));
    assert_eq!(r.pick(offer, REPLY_IGNORE, 101).map(|_| ()), Err(PickRejected::NotOffered));
    assert!(r.offers.current(PlayerId::HOST).is_some(), "a refused pick leaves the offer open");
    assert!(r.mem.fired_ago(&id("reply.guard.pass"), MemScope::Speaker(GUARD), DialogueTick(101)).is_none());
}

#[test]
fn bark_line_carries_its_rule_set() {
    let r = Rig::new();
    let mut mem = mem();
    let mut q = BarkQueue::new(BarkParams::defaults(HZ));
    q.push(BarkCue::new(GUARD, "bark.warn", BarkUrgency::Reaction, DialogueTick(0)));
    q.push(BarkCue::new(OTHER, "bark.greet", BarkUrgency::Greet, DialogueTick(0)));
    let lines = q.run(DialogueTick(0), &r.world, &r.facts, &r.db, &mut mem, BarkBudget::queries(8)).lines;
    let sets: Vec<(ActorKey, Option<RecordId>)> = lines.iter().map(|l| (l.speaker, l.replies.clone())).collect();
    assert_eq!(sets, [(GUARD, Some(id("guard"))), (OTHER, None)]);
}

#[test]
fn event_reply_is_pre_interned() {
    let t = FactTable::new();
    assert_eq!(t.key("event.reply"), Some(event::REPLY));
    assert_eq!(t.text(event::REPLY), "event.reply");
    assert_eq!(t.key("speaker.can_speak"), Some(frame::SPEAKER_CAN_SPEAK));
}
