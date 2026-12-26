//! Barks: short lines NPCs say about what happens around them (dialogue-rules.md "Barks"; Valve
//! response rules and speech priority, Ruskin GDC 2012; `OpenMW` `sayActive` for one line per
//! actor). Systems that notice something (AI notice rungs, greetings, combat, crime witnesses)
//! push a [`BarkCue`]; once per host tick [`BarkQueue::run`] drops stale cues, orders the rest by
//! urgency then age, dedupes a storm of the same concept to the speaker nearest a player, gates on
//! a free speaker, `speaker.can_speak`, range, the speaker's own gap and the concurrent cap (an
//! urgent cue may cut the least urgent line), queries the rule database within a budget, fires
//! memory and emits [`BarkLine`]s for the presenter. Bevy-free and host-only (DQ-25a).

use std::collections::BTreeMap;
use std::time::Instant;

use smallvec::SmallVec;
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::ids::{ActorKey, Holder, PlayerId};
use crate::recall::{self, BARK_RECALL, GREET_CONCEPT, KnownView, RecallEnv, RecallParams, RecallSource};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactKey, FactValue, Facts, FollowWho, LineRef, Pick, Query, QueryCtx, RuleDb,
    RuleFired, Selection, frame, splitmix64,
};

/// A line about to be emitted: the pick, its fire (already applied), the concept it answered and,
/// for a recall line, the fact.
struct Spoken {
    pick: Pick,
    fired: Option<RuleFired>,
    concept: RecordId,
    recall: Option<KnownView>,
}

/// How much a cue matters; a higher urgency is served first and may cut a lower line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum BarkUrgency {
    Ambient,
    Greet,
    Reaction,
    Alarm,
    Combat,
}

/// Something worth a line, from the system that noticed it (AI owns when it is sent, ai.md AI30).
/// `context` becomes the query's `event.*` facts (keys from [`crate::rules::event`]).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct BarkCue {
    pub speaker: ActorKey,
    /// A `Named` concept (`bark.greet`, `bark.thief`, a pack's own).
    pub concept: RecordId,
    pub urgency: BarkUrgency,
    pub context: SmallVec<[(FactKey, FactValue); 4]>,
    /// The host tick it was noticed on (its age counts from here).
    pub tick: DialogueTick,
    /// Part of an exchange already under way (a rule's `then`, a quick reply's answer): the
    /// speaker's own gap and the concept gap do not hold it, and a speaker still talking makes it
    /// wait (within its TTL) instead of dropping it.
    pub follow_up: bool,
}

impl BarkCue {
    pub fn new(speaker: ActorKey, concept: impl Into<RecordId>, urgency: BarkUrgency, tick: DialogueTick) -> Self {
        Self { speaker, concept: concept.into(), urgency, context: SmallVec::new(), tick, follow_up: false }
    }

    /// Marks the cue a follow-up ([`Self::follow_up`]).
    #[must_use]
    pub fn follow_up(mut self) -> Self {
        self.follow_up = true;
        self
    }

    #[must_use]
    pub fn with(mut self, key: FactKey, value: FactValue) -> Self {
        self.context.push((key, value));
        self
    }
}

/// A line to say: data, replicated to clients in range. The presenter shows the subtitle, plays
/// the voice and calls [`BarkQueue::finished`] when it ends.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct BarkLine {
    pub speaker: ActorKey,
    /// The player it was chosen for (nearest in range).
    pub listener: PlayerId,
    pub concept: RecordId,
    pub rule: RecordId,
    pub line: LineRef,
    pub urgency: BarkUrgency,
    pub tick: DialogueTick,
    /// The winning rule's quick-reply set (`Response.replies`); `None` lets the reply host try the
    /// attach query `replies.<concept>` ([`crate::replies`], DQ-39).
    pub replies: Option<RecordId>,
    /// A recall line (`bark.recall.<kind>`, dialogue-recall.md): the fact it speaks of, so the
    /// presenter expands `{place}`, `{when}`, `{teller}`, `{value}` ([`crate::recall::expand`]).
    pub recall: Option<KnownView>,
}

/// A line [`BarkTick::cut`] ended for a more urgent one: the presenter stops its voice (the queue
/// already counts it finished).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct BarkCut {
    pub speaker: ActorKey,
}

/// Present while a presenter plays [`BarkLine`]s and reports their end ([`BarkQueue::finished`]);
/// without one the host finishes each line as it emits it, so nobody stays busy forever.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct BarkPresenter;

/// The host's view of the world a bark needs (positions in metres, framework units).
pub trait BarkHost {
    /// The speaker's base record (rule sub-bucket, `speaker.id`); `None`: gone, drop its cues.
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId>;
    fn position(&self, speaker: ActorKey) -> Option<[f32; 3]>;
    /// The nearest player to `pos` and its distance in metres (the hearing gate stays AI's).
    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)>;
    /// Whether something solid stands between a speaker at `pos` and the nearest player. Asked only where the answer decides,
    /// so it may cast a ray.
    fn muffled(&self, _pos: [f32; 3]) -> bool {
        false
    }
}

/// What one tick produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarkTick {
    pub lines: Vec<BarkLine>,
    /// Lines cut for a more urgent one (stop their voice).
    pub cut: Vec<ActorKey>,
    /// Speakers whose held exchange line a more urgent bark cut ([`BarkQueue::hold`]): the host
    /// cancels their exchange (`ExchangeRunner::cancel`, dialogue-exchanges.md).
    pub cut_held: Vec<ActorKey>,
    /// Fires already applied to the memory, for `RuleFired` listeners.
    pub fired: Vec<RuleFired>,
    /// Queries run this tick.
    pub queries: u32,
    /// Cues left for the next tick because the budget was spent.
    pub carried: u32,
}

/// A tick's query budget: a count and, on the live host, a wall-clock deadline.
#[derive(Clone, Copy, Debug)]
pub struct BarkBudget {
    pub max_queries: u32,
    pub deadline: Option<Instant>,
}

impl BarkBudget {
    /// A count only (tests, replays).
    pub fn queries(max_queries: u32) -> Self {
        Self { max_queries, deadline: None }
    }

    /// The params' count and time from `start` (`barks.tick_budget_ms`).
    pub fn from_params(p: &BarkParams, start: Instant) -> Self {
        Self { max_queries: p.max_queries_per_tick, deadline: Some(start + std::time::Duration::from_secs_f32(p.tick_budget_ms / 1000.0)) }
    }

    pub(crate) fn spent(&self, used: u32) -> bool {
        used >= self.max_queries || self.deadline.is_some_and(|d| Instant::now() >= d)
    }
}

pub const RANGE_M: Def<f32> = def!(float "barks.range_m" = 40.0)
    .range(5.0, 100.0)
    .unit(Unit::Meters)
    .help("A bark is said only with a player within this distance of the speaker")
    .source(Source::Reference("OpenMW idle voice 3000 units ~ 43 m, apps/openmw/mwmechanics/actors.cpp:442"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const OCCLUDED_MUL: Def<f32> = def!(float "barks.occluded_mul" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .help("How far a bark carries through a wall, as a share of barks.range_m (0 = never, 1 = walls change nothing)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_CONCURRENT: Def<u32> = def!(count "barks.max_concurrent" = 3)
    .range(0, 16)
    .unit(Unit::Count)
    .help("Barks playing at once (0 = no cap)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const SPEAKER_GAP_S: Def<f32> = def!(float "barks.speaker_gap_s" = 4.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Silence an actor keeps after its last bark (Classic 0)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const CONCEPT_GAP_S: Def<f32> = def!(float "barks.concept_gap_s" = 6.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("Time a concept said nearby blocks the same concept (L4D respeak delay; Classic 0)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const DEDUPE_RADIUS_M: Def<f32> = def!(float "barks.dedupe_radius_m" = 15.0)
    .range(0.0, 100.0)
    .unit(Unit::Meters)
    .help("Same-concept barks within this radius collapse to one (0 = off, Classic)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const PREEMPT: Def<bool> = def!(bool "barks.preempt" = true)
    .help("At the concurrent cap, a more urgent bark cuts the least urgent line (L4D speech priority; Classic false)")
    .source(Source::Reference("Valve L4D response rules speech priority, Ruskin GDC 2012"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const CUE_TTL_S: Def<f32> = def!(float "barks.cue_ttl_s" = 1.5)
    .range(0.1, 10.0)
    .unit(Unit::Seconds)
    .help("A cue not said within this age is dropped")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const TICK_BUDGET_MS: Def<f32> = def!(float "barks.tick_budget_ms" = 0.2)
    .range(0.02, 2.0)
    .unit(Unit::Millis)
    .help("Host time the bark queue may spend querying per tick; the rest waits a tick")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_QUERIES_PER_TICK: Def<u32> = def!(count "barks.max_queries_per_tick" = 8)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Rule queries the bark queue may run per tick; the rest waits a tick")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Gates and windows in ticks and metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarkParams {
    pub range_m: f32,
    /// Of `range_m`, for a speaker the host calls [`BarkHost::muffled`].
    pub occluded_mul: f32,
    pub max_concurrent: u32,
    pub speaker_gap_ticks: u64,
    pub concept_gap_ticks: u64,
    pub dedupe_radius_m: f32,
    pub preempt: bool,
    pub cue_ttl_ticks: u64,
    pub tick_budget_ms: f32,
    pub max_queries_per_tick: u32,
}

/// Seconds to ticks rounded up; 0 stays 0 (a gate that is off).
fn ticks(secs: f32, tick_hz: f32) -> u64 {
    if secs > 0.0 { u64::from(crate::rules::secs_to_ticks(secs, tick_hz)) } else { 0 }
}

impl BarkParams {
    /// The tunables' defaults at the host's fixed rate.
    pub fn defaults(tick_hz: f32) -> Self {
        Self {
            range_m: RANGE_M.default_value(),
            occluded_mul: OCCLUDED_MUL.default_value(),
            max_concurrent: MAX_CONCURRENT.default_value(),
            speaker_gap_ticks: ticks(SPEAKER_GAP_S.default_value(), tick_hz),
            concept_gap_ticks: ticks(CONCEPT_GAP_S.default_value(), tick_hz),
            dedupe_radius_m: DEDUPE_RADIUS_M.default_value(),
            preempt: PREEMPT.default_value(),
            cue_ttl_ticks: ticks(CUE_TTL_S.default_value(), tick_hz),
            tick_budget_ms: TICK_BUDGET_MS.default_value(),
            max_queries_per_tick: MAX_QUERIES_PER_TICK.default_value(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Playing {
    speaker: ActorKey,
    urgency: BarkUrgency,
    started: u64,
}

/// A line said (or saying) nearby, for the concept gap.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    concept: RecordId,
    pos: [f32; 3],
    tick: u64,
}

/// What the gates say about a cue this tick.
enum Gate {
    /// Say it; `true` cuts the speaker's held exchange line first.
    Pass(bool),
    Drop,
    /// A follow-up whose speaker is still talking: next tick, within its TTL.
    Wait,
}

/// A cue resolved against the world for one tick.
struct Ready {
    cue: BarkCue,
    base: RecordId,
    pos: [f32; 3],
    player: PlayerId,
    dist: f32,
    seed: u64,
}

/// The host's bark queue (a `Resource` behind the `bevy` feature).
#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct BarkQueue {
    params: BarkParams,
    cues: Vec<BarkCue>,
    /// Follow-ups (`then`) by due tick.
    delayed: Vec<BarkCue>,
    playing: Vec<Playing>,
    said: Vec<Said>,
    last_line: BTreeMap<ActorKey, u64>,
    /// Exchange lines (speaker, end tick): busy for barks, outside `max_concurrent`.
    held: Vec<(ActorKey, u64)>,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

impl BarkQueue {
    pub fn new(params: BarkParams) -> Self {
        Self {
            params,
            cues: Vec::new(),
            delayed: Vec::new(),
            playing: Vec::new(),
            said: Vec::new(),
            last_line: BTreeMap::new(),
            held: Vec::new(),
        }
    }

    pub fn params(&self) -> BarkParams {
        self.params
    }

    pub fn set_params(&mut self, params: BarkParams) {
        self.params = params;
    }

    pub fn push(&mut self, cue: BarkCue) {
        self.cues.push(cue);
    }

    /// A cue due on its `tick` (a follow-up, a reply outcome after its delay): it waits outside
    /// the TTL until then, like a rule's own `then`.
    pub fn push_later(&mut self, cue: BarkCue) {
        self.delayed.push(cue);
    }

    /// Cues waiting (not yet due follow-ups excluded).
    pub fn pending(&self) -> usize {
        self.cues.len()
    }

    /// Lines playing now.
    pub fn playing(&self) -> usize {
        self.playing.len()
    }

    /// No cue waiting, no follow-up due later and no line playing: a tick has nothing to do.
    pub fn is_idle(&self) -> bool {
        self.cues.is_empty() && self.delayed.is_empty() && self.playing.is_empty() && self.held.is_empty()
    }

    /// The presenter's report: the speaker's line ended (or was stopped).
    pub fn finished(&mut self, speaker: ActorKey) {
        self.playing.retain(|p| p.speaker != speaker);
    }

    /// Holds `speaker` for an exchange line until `until` (dialogue-exchanges.md "The runner" 4):
    /// busy for an `Ambient` cue, cut by a more urgent one when `preempt` is on
    /// ([`BarkTick::cut_held`]); never counted against `max_concurrent`. Replaces an older hold.
    pub fn hold(&mut self, speaker: ActorKey, until: DialogueTick) {
        self.held.retain(|(s, _)| *s != speaker);
        self.held.push((speaker, until.0));
    }

    /// `speaker` is saying a bark or holds an exchange line at `now` (one line per actor).
    pub fn speaking(&self, speaker: ActorKey, now: DialogueTick) -> bool {
        self.playing.iter().any(|p| p.speaker == speaker) || self.holding(speaker, now.0)
    }

    fn holding(&self, speaker: ActorKey, t: u64) -> bool {
        self.held.iter().any(|(s, until)| *s == speaker && *until > t)
    }

    /// One host tick ("Barks" 1-5). Fires go to `mem` as they happen, so a `once` rule cannot be
    /// said twice in one tick.
    pub fn run(
        &mut self,
        now: DialogueTick,
        host: &dyn BarkHost,
        facts: &dyn Facts,
        db: &RuleDb,
        mem: &mut DialogueMemory,
        budget: BarkBudget,
    ) -> BarkTick {
        self.run_with_recall(now, host, facts, db, mem, budget, None)
    }

    /// [`BarkQueue::run`] with recall (dialogue-recall.md "First sight"): a `bark.greet` cue that
    /// passed its gates first tries `bark.recall.<kind>` for the speaker's known facts; a pick is
    /// said as a [`BarkLine`] with `recall`, else the cue goes on as `bark.greet`. Every candidate
    /// query counts against `budget`; a try cut by the budget waits a tick like any cue.
    #[expect(clippy::too_many_arguments, reason = "run's arguments plus the recall seam")]
    pub fn run_with_recall(
        &mut self,
        now: DialogueTick,
        host: &dyn BarkHost,
        facts: &dyn Facts,
        db: &RuleDb,
        mem: &mut DialogueMemory,
        budget: BarkBudget,
        recall: Option<(&dyn RecallSource, RecallParams)>,
    ) -> BarkTick {
        let p = self.params;
        let t = now.0;
        let mut out = BarkTick::default();

        // Due follow-ups join the queue; stale cues, windows and lines of gone speakers drop.
        let (due, later): (Vec<_>, Vec<_>) = self.delayed.drain(..).partition(|c| c.tick.0 <= t);
        self.delayed = later;
        self.cues.extend(due);
        self.cues.retain(|c| t.saturating_sub(c.tick.0) <= p.cue_ttl_ticks);
        self.said.retain(|s| t.saturating_sub(s.tick) < p.concept_gap_ticks);
        self.last_line.retain(|_, at| t.saturating_sub(*at) < p.speaker_gap_ticks);
        self.playing.retain(|pl| host.position(pl.speaker).is_some());
        self.held.retain(|(_, until)| *until > t);

        // Resolve against the world: gone speakers and cues with no player in range drop.
        let mut ready: Vec<Ready> = Vec::with_capacity(self.cues.len());
        for cue in self.cues.drain(..) {
            let (Some(base), Some(pos)) = (host.speaker_base(cue.speaker), host.position(cue.speaker)) else { continue };
            let Some((player, d)) = host.nearest_player(pos) else { continue };
            if d > p.range_m || (d > p.range_m * p.occluded_mul && host.muffled(pos)) {
                continue;
            }
            #[expect(clippy::cast_possible_truncation, reason = "folding the halves of a u128 key")]
            let seed = splitmix64(t ^ (cue.speaker.0 >> 64) as u64 ^ cue.speaker.0 as u64);
            ready.push(Ready { cue, base, pos, player, dist: d, seed });
        }
        // Urgency first, then age (oldest first), then nearest a player (the storm's survivor),
        // then the seed.
        ready.sort_by(|a, b| {
            b.cue
                .urgency
                .cmp(&a.cue.urgency)
                .then(a.cue.tick.cmp(&b.cue.tick))
                .then(a.dist.total_cmp(&b.dist))
                .then(a.seed.cmp(&b.seed))
        });

        let mut iter = ready.into_iter();
        while let Some(r) = iter.next() {
            let cut_hold = match self.gates(&r, t, facts, db) {
                Gate::Pass(c) => c,
                Gate::Drop => continue,
                Gate::Wait => {
                    self.cues.push(r.cue);
                    continue;
                }
            };
            // The concurrent cap: wait-free drop, or a cut of the least urgent, oldest line.
            let cut = if p.max_concurrent > 0 && self.playing.len() >= p.max_concurrent as usize {
                let lowest = self.playing.iter().enumerate().min_by_key(|(_, pl)| (pl.urgency, pl.started)).map(|(i, pl)| (i, pl.urgency));
                match lowest {
                    Some((i, u)) if p.preempt && r.cue.urgency > u => Some(i),
                    _ => continue,
                }
            } else {
                None
            };
            if let Some((source, params)) = recall
                && r.cue.concept.as_str() == GREET_CONCEPT
            {
                let env = RecallEnv { source, params, db, facts };
                let ctx = QueryCtx {
                    player: r.player,
                    speaker: Some(r.cue.speaker),
                    speaker_base: Some(r.base.clone()),
                    listener: Some(Holder::Player(r.player)),
                };
                let mut used = out.queries;
                let tried = recall::pick(BARK_RECALL, &ctx, now, &r.cue.context, &env, mem, &mut || {
                    let ok = !budget.spent(used);
                    used += u32::from(ok);
                    ok
                });
                out.queries = used;
                if tried.out_of_budget {
                    self.cues.push(r.cue);
                    self.cues.extend(iter.map(|r| r.cue));
                    break;
                }
                if let Some(p) = tried.pick {
                    let spoken = Spoken { pick: p.pick, fired: p.fired, concept: p.concept, recall: Some(p.known) };
                    self.emit(r, cut, cut_hold, now, db, spoken, &mut out);
                    continue;
                }
            }
            if budget.spent(out.queries) {
                // This cue and every later one wait a tick (still inside their TTL).
                self.cues.push(r.cue);
                self.cues.extend(iter.map(|r| r.cue));
                break;
            }
            out.queries += 1;
            self.say(r, cut, cut_hold, now, facts, db, mem, &mut out);
        }
        out.carried = u32::try_from(self.cues.len()).unwrap_or(u32::MAX);
        out
    }

    /// Free speaker, `speaker.can_speak`, the speaker's gap, the concept gap nearby. A follow-up
    /// skips both gaps and waits for a busy speaker.
    fn gates(&self, r: &Ready, t: u64, facts: &dyn Facts, db: &RuleDb) -> Gate {
        let held = self.holding(r.cue.speaker, t);
        // An exchange line yields to a more urgent cue (pre-empt on); otherwise it is busy.
        let cut_hold = held && self.params.preempt && r.cue.urgency > BarkUrgency::Ambient;
        let busy = self.playing.iter().any(|pl| pl.speaker == r.cue.speaker) || (held && !cut_hold);
        if r.cue.follow_up && busy {
            return Gate::Wait;
        }
        if busy || (!r.cue.follow_up && self.last_line.contains_key(&r.cue.speaker)) {
            return Gate::Drop;
        }
        if let Some(spec) = db.table().spec(frame::SPEAKER_CAN_SPEAK) {
            let ctx = QueryCtx { player: r.player, speaker: Some(r.cue.speaker), speaker_base: Some(r.base.clone()), listener: Some(Holder::Player(r.player)) };
            if facts.get(&ctx, frame::SPEAKER_CAN_SPEAK, spec).number().is_some_and(|v| v == 0.0) {
                return Gate::Drop;
            }
        }
        let radius = self.params.dedupe_radius_m;
        let gap = self.params.concept_gap_ticks;
        let repeated = radius > 0.0
            && gap > 0
            && self.said.iter().any(|s| s.concept == r.cue.concept && t.saturating_sub(s.tick) < gap && dist(s.pos, r.pos) <= radius);
        if repeated && !r.cue.follow_up { Gate::Drop } else { Gate::Pass(cut_hold) }
    }

    #[expect(clippy::too_many_arguments, reason = "one tick's state, passed through from run")]
    fn say(
        &mut self,
        r: Ready,
        cut: Option<usize>,
        cut_hold: bool,
        now: DialogueTick,
        facts: &dyn Facts,
        db: &RuleDb,
        mem: &mut DialogueMemory,
        out: &mut BarkTick,
    ) {
        let ctx = QueryCtx { player: r.player, speaker: Some(r.cue.speaker), speaker_base: Some(r.base.clone()), listener: Some(Holder::Player(r.player)) };
        let mut q = Query::new(Concept::Named(r.cue.concept.clone()), ctx, now);
        q.event.extend(r.cue.context.iter().cloned());
        let Selection::Picked(picks) = db.select(&q, facts, mem) else { return };
        let Some(pick) = picks.into_iter().next() else { return };
        let fired = pick.fire.then(|| {
            let fired = RuleFired { rule: pick.rule, ctx: q.ctx.clone(), tick: now, fact: pick.fact };
            mem.fire(db, &fired);
            fired
        });
        let concept = r.cue.concept.clone();
        self.emit(r, cut, cut_hold, now, db, Spoken { pick, fired, concept, recall: None }, out);
    }

    /// Reports the fire, queues the speaker's `then` and emits the line (cutting what it cuts).
    #[expect(clippy::too_many_arguments, reason = "one tick's state, passed through from run")]
    fn emit(&mut self, r: Ready, cut: Option<usize>, cut_hold: bool, now: DialogueTick, db: &RuleDb, spoken: Spoken, out: &mut BarkTick) {
        let Spoken { pick, fired, concept, recall } = spoken;
        out.fired.extend(fired);
        if let Some(then) = &pick.response.then {
            // A bark's listener is a player, who never barks: only the speaker follows up.
            if then.who == FollowWho::Speaker {
                let mut next =
                    BarkCue::new(r.cue.speaker, then.concept.clone(), r.cue.urgency, DialogueTick(now.0 + u64::from(then.delay_ticks))).follow_up();
                next.context.clone_from(&r.cue.context);
                self.delayed.push(next);
            }
        }
        let Some(line) = pick.response.line else { return };
        if let Some(i) = cut {
            out.cut.push(self.playing.swap_remove(i).speaker);
        }
        if cut_hold {
            self.held.retain(|(s, _)| *s != r.cue.speaker);
            out.cut_held.push(r.cue.speaker);
        }
        self.playing.push(Playing { speaker: r.cue.speaker, urgency: r.cue.urgency, started: now.0 });
        self.said.push(Said { concept: r.cue.concept.clone(), pos: r.pos, tick: now.0 });
        if self.params.speaker_gap_ticks > 0 {
            self.last_line.insert(r.cue.speaker, now.0);
        }
        out.lines.push(BarkLine {
            speaker: r.cue.speaker,
            listener: r.player,
            concept,
            rule: db.rule(pick.rule).id.clone(),
            line,
            urgency: r.cue.urgency,
            tick: now,
            replies: pick.response.replies,
            recall,
        });
    }
}

#[cfg(test)]
mod tests;
