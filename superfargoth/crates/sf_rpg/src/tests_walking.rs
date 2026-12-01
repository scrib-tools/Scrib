//! DQ-46a exact tests (dialogue-exchanges.md "Tests"): a walking talk plays its chain, pauses past
//! `pause_m` (line cut, nothing played, no `talk.interrupted`), resumes within `resume_m` at the cut
//! line (hysteresis between), ends on an interrupt or the pause timeout with the unplayed step in
//! the resume record, freezes a timed choice while paused, holds on a host pause; walking claims
//! never block saving; `sf/walktalk` round trip loads paused and resumes at the same line.

use crate::exchange::{LinePacing, LineTiming};
use crate::interrupt::{InterruptReason, ResumeParams, ResumeRecords, TALK_INTERRUPTED, interrupt};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactKey, FactSpec, FactValue, Facts, FollowUp, FollowUpDef, FollowWho, LineRef,
    Lock, MemoryParams, NoResolver, OncePer, QueryCtx, RuleDb, RuleDbBuilder, RuleDef,
};
use crate::walk::{WalkChange, WalkEnv, WalkParams, WalkSave, WalkState, WalkTick};
use crate::*;

const HZ: f32 = 10.0;
const GUIDE: ActorKey = ActorKey(7);
const PAUSE_M: f32 = 12.0;
const RESUME_M: f32 = 6.0;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn def(name: &str, concept: &str, then: Option<&str>) -> RuleDef {
    RuleDef {
        id: id(name),
        concept: Concept::Named(id(concept)),
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: OncePer::Rule,
        voice: None,
        cooldown: None,
        slot: None,
        line: Some(LineRef { topic: id("tour"), response: id(name) }),
        then: then.map(|t| FollowUpDef { concept: id(t), delay_s: 0.0, who: FollowWho::Speaker }),
        replies: None,
        writes: vec![],
        options: None,
        requires: vec![],
        lock: Lock::Show,
        check: None,
        effects: vec![],
    }
}

/// `walk.tour` -> w1, `walk.t2` -> w2, `walk.t3` -> w3 (the end).
fn rule_db() -> RuleDb {
    let mut b = RuleDbBuilder::new();
    for d in [def("w1", "walk.tour", Some("walk.t2")), def("w2", "walk.t2", Some("walk.t3")), def("w3", "walk.t3", None)] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn dialogue_db() -> DialogueDb {
    let mut db = DialogueDb::new();
    db.insert_topic(
        id("tour"),
        TopicEntry { kind: TopicKind::Conversation, name: "tour".into(), responses: vec![id("w1"), id("w2"), id("w3")] },
    );
    db
}

/// Accepts everything; the text is the response id.
struct Echo;

impl DialogueRules for Echo {
    fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
        true
    }
    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        response.as_str().to_owned()
    }
}

struct NoFacts;

impl Facts for NoFacts {
    fn get(&self, _: &QueryCtx, _: FactKey, _: &FactSpec) -> FactValue {
        FactValue::Missing
    }
}

/// Every line is voiced, 1 s (10 ticks).
fn one_second(_: &LineRef) -> LineTiming {
    LineTiming { voice_s: Some(1.0), chars: 0 }
}

/// Gap 1 s, resume delay 0.5 s, timeout 300 s.
fn params() -> WalkParams {
    WalkParams { end_m: 60.0, pause_timeout_ticks: 3_000, line_gap_ticks: 10, resume_delay_ticks: 5, pacing: LinePacing::defaults(), tick_hz: HZ }
}

fn ctx() -> ConversationCtx {
    ConversationCtx { player: PlayerId::HOST, speaker: GUIDE, speaker_base: id("guide"), choice: None }
}

struct Rig {
    s: DialogueSession,
    db: DialogueDb,
    rules: RuleDb,
    mem: DialogueMemory,
    params: WalkParams,
    /// (tick, response) of every line started.
    started: Vec<(u64, String)>,
    last: WalkTick,
}

impl Rig {
    fn new() -> Self {
        Self::with(params())
    }

    fn with(params: WalkParams) -> Self {
        Self {
            s: DialogueSession::open_walking(ctx(), PAUSE_M, RESUME_M, id("walk.tour"), DialogueTick(0)),
            db: dialogue_db(),
            rules: rule_db(),
            mem: DialogueMemory::new(MemoryParams::defaults(HZ)),
            params,
            started: Vec::new(),
            last: WalkTick::default(),
        }
    }

    fn tick(&mut self, t: u64, dist_m: f32) -> &WalkTick {
        let env = WalkEnv { db: &self.db, rules: &Echo, rule_db: &self.rules, facts: &NoFacts, timing: &one_second, params: self.params };
        self.last = self.s.walk_tick(DialogueTick(t), dist_m, &env, &mut self.mem);
        for o in &self.last.out {
            if let DialogueOutput::Line { response, .. } = o {
                self.started.push((t, response.as_str().to_owned()));
            }
        }
        &self.last
    }

    fn ticks(&mut self, range: std::ops::RangeInclusive<u64>, dist_m: f32) {
        for t in range {
            self.tick(t, dist_m);
        }
    }

    fn played(&self) -> u16 {
        self.s.walk().unwrap().played
    }

    fn history(&self) -> Vec<&str> {
        self.s.history().iter().map(|l| l.response.as_str()).collect()
    }
}

fn step(concept: &str) -> FollowUp {
    FollowUp { concept: id(concept), delay_ticks: 0, who: FollowWho::Speaker }
}

fn started(r: &Rig) -> Vec<(u64, &str)> {
    r.started.iter().map(|(t, s)| (*t, s.as_str())).collect()
}

#[test]
fn a_walking_talk_at_3m_plays_its_chain() {
    let mut r = Rig::new();
    r.ticks(0..=59, 3.0);
    // Lines last 10 ticks, then a 10-tick gap.
    assert_eq!(started(&r), [(0, "w1"), (20, "w2"), (40, "w3")]);
    assert_eq!(r.history(), ["w1", "w2", "w3"]);
    assert_eq!(r.last.change, None);
    assert_eq!(r.tick(60, 3.0).change, Some(WalkChange::Done), "the chain ran out");
    assert_eq!(*r.s.state(), SessionState::Ended);
}

#[test]
fn pause_cuts_the_line_resume_replays_it_with_hysteresis() {
    let mut r = Rig::new();
    r.ticks(0..=24, 3.0);
    assert_eq!(started(&r), [(0, "w1"), (20, "w2")]);
    let t = r.tick(25, 13.0).clone();
    assert_eq!(t.change, Some(WalkChange::Paused { cut: true }));
    assert!(t.out.is_empty(), "a pause cues nothing (no talk.interrupted)");
    assert!(r.s.is_paused());
    assert_eq!(r.played(), 1, "the cut line stays unplayed");
    assert_eq!(r.history(), ["w1"]);
    assert_eq!(r.s.walk().unwrap().next, Some(step("walk.t2")));
    // 8 m: between resume (6) and pause (12): stays paused.
    for t in 26..=35 {
        assert_eq!(r.tick(t, 8.0).change, None);
    }
    assert!(r.s.is_paused());
    assert_eq!(r.tick(36, 5.0).change, Some(WalkChange::Resumed));
    r.ticks(37..=41, 5.0);
    assert_eq!(started(&r), [(0, "w1"), (20, "w2"), (41, "w2")], "resumes after the delay with the cut line");
    r.ticks(42..=51, 5.0);
    assert_eq!(r.history(), ["w1", "w2"]);
}

#[test]
fn an_interrupt_ends_it_with_a_remark_and_keeps_the_unplayed_step() {
    let mut r = Rig::new();
    let mut claims = Conversations::default();
    claims.claim_walking(GUIDE, PlayerId::HOST).unwrap();
    r.ticks(0..=24, 3.0);
    let mut resume = ResumeRecords::default();
    let rp = ResumeParams::defaults(HZ);
    let out = interrupt(&mut r.s, &mut claims, &mut resume, InterruptReason::Combat, false, DialogueTick(25), &rp).unwrap();
    assert_eq!(out.cue.unwrap().concept.as_str(), TALK_INTERRUPTED);
    assert_eq!(*r.s.state(), SessionState::Ended);
    assert_eq!(claims.holder(GUIDE), None);
    let rec = resume.get(GUIDE, PlayerId::HOST, DialogueTick(25), &rp).unwrap();
    assert_eq!(rec.next, Some(step("walk.t2")));
    assert_eq!(rec.history.len(), 1);
    assert_eq!(r.tick(26, 3.0), &WalkTick::default(), "an ended talk no longer steps");
}

#[test]
fn the_pause_timeout_and_end_m_end_it_as_left_with_next() {
    let mut r = Rig::with(WalkParams { pause_timeout_ticks: 50, ..params() });
    r.ticks(0..=24, 3.0);
    assert_eq!(r.tick(25, 13.0).change, Some(WalkChange::Paused { cut: true }));
    for t in 26..=74 {
        assert_eq!(r.tick(t, 20.0).change, None);
    }
    assert_eq!(r.tick(75, 20.0).change, Some(WalkChange::End(InterruptReason::Left)));
    let (mut claims, mut resume, rp) = (Conversations::default(), ResumeRecords::default(), ResumeParams::defaults(HZ));
    let out = interrupt(&mut r.s, &mut claims, &mut resume, InterruptReason::Left, false, DialogueTick(75), &rp).unwrap();
    assert!(out.cue.is_none());
    assert_eq!(resume.get(GUIDE, PlayerId::HOST, DialogueTick(75), &rp).unwrap().next, Some(step("walk.t2")));

    let mut far = Rig::new();
    far.ticks(0..=5, 3.0);
    assert_eq!(far.tick(6, 61.0).change, Some(WalkChange::End(InterruptReason::Left)), "past end_m");
}

#[test]
fn a_timed_choice_paused_10s_expires_10s_later() {
    let choices = || vec![Choice { label: "yes".into(), value: 1 }, Choice { label: "no".into(), value: 2 }];
    let offer = |r: &mut Rig| {
        r.ticks(0..=10, 3.0);
        assert_eq!(r.history(), ["w1"]);
        r.s.offer_choices_timed(choices(), Deadline { at_tick: DialogueTick(61), default: 1 }).unwrap();
    };
    // Unpaused: due on 61.
    let mut a = Rig::new();
    offer(&mut a);
    a.ticks(11..=60, 3.0);
    assert!(a.s.expire(&a.db, &Echo, DialogueTick(60)).is_none());
    assert!(a.s.expire(&a.db, &Echo, DialogueTick(61)).is_some());
    // Paused from 15 to 115 (10 s): due on 161, and never while paused.
    let mut b = Rig::new();
    offer(&mut b);
    b.ticks(11..=14, 3.0);
    assert_eq!(b.tick(15, 13.0).change, Some(WalkChange::Paused { cut: false }));
    b.ticks(16..=114, 13.0);
    assert!(b.s.expire(&b.db, &Echo, DialogueTick(61)).is_none(), "frozen while paused");
    assert_eq!(b.tick(115, 5.0).change, Some(WalkChange::Resumed));
    assert_eq!(b.s.deadline().unwrap().at_tick, DialogueTick(161));
    assert!(b.s.expire(&b.db, &Echo, DialogueTick(160)).is_none());
    assert!(b.s.expire(&b.db, &Echo, DialogueTick(161)).is_some());
}

#[test]
fn a_host_pause_holds_at_3m_until_resume() {
    let mut r = Rig::new();
    r.ticks(0..=4, 3.0);
    r.s.pause(DialogueTick(5));
    assert!(matches!(r.s.walk().unwrap().state, WalkState::Paused { host: true, .. }));
    assert!(r.s.walk().unwrap().playing.is_none(), "the line is cut");
    for t in 6..=30 {
        let t = r.tick(t, 3.0);
        assert!(t.change.is_none() && t.out.is_empty());
    }
    r.s.resume(DialogueTick(31));
    assert_eq!(r.tick(31, 3.0).change, Some(WalkChange::Resumed));
    r.ticks(32..=36, 3.0);
    assert_eq!(started(&r), [(0, "w1"), (36, "w1")]);
}

#[test]
fn walking_claims_never_block_saving() {
    const OTHER: ActorKey = ActorKey(8);
    let mut c = Conversations::default();
    c.claim_walking(GUIDE, PlayerId::HOST).unwrap();
    assert!(!c.blocks_save(), "only a walking claim");
    c.claim(OTHER, PlayerId::HOST).unwrap();
    assert!(c.blocks_save(), "a standing claim");
    c.release(OTHER);
    assert!(!c.blocks_save());
    assert_eq!(
        c.claim_walking(OTHER, PlayerId::HOST),
        Err(DialogueError::WalkingTalkOpen { player: PlayerId::HOST, speaker: GUIDE }),
        "one walking talk per player"
    );
    // The talk verb on the walking speaker opens the window: a standing claim.
    c.claim(GUIDE, PlayerId::HOST).unwrap();
    assert!(!c.is_walking(GUIDE));
    assert!(c.blocks_save());
}

#[test]
fn a_saved_paused_talk_loads_paused_and_resumes_at_the_same_line() {
    let mut r = Rig::new();
    r.ticks(0..=24, 3.0);
    assert_eq!(r.tick(25, 13.0).change, Some(WalkChange::Paused { cut: true }));
    let save = r.s.to_walk_save(PlayerKey(42), DialogueTick(35), 8).unwrap();
    assert_eq!(
        save,
        WalkSave {
            speaker: GUIDE,
            player: PlayerKey(42),
            pause_m: PAUSE_M,
            resume_m: RESUME_M,
            history: r.s.history().to_vec(),
            next: Some(step("walk.t2")),
            played: 1,
            paused_age: 10,
        }
    );
    let bytes = postcard::to_allocvec(&save).unwrap();
    let back: WalkSave = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(back, save);

    let mut l = Rig::new();
    l.s = DialogueSession::restore_walking(&back, ctx(), DialogueTick(500));
    assert_eq!(l.s.walk().unwrap().state, WalkState::Paused { since: DialogueTick(490), host: false });
    assert_eq!(l.history(), ["w1"]);
    assert_eq!(l.tick(500, 5.0).change, Some(WalkChange::Resumed));
    l.ticks(501..=505, 5.0);
    assert_eq!(started(&l), [(505, "w2")]);
    // A standing conversation saves nothing.
    let (standing, _) = DialogueSession::open(&dialogue_db(), &Echo, ctx());
    assert_eq!(standing.to_walk_save(PlayerKey(42), DialogueTick(0), 8), None);
}
