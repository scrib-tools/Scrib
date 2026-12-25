//! Exchanges: two NPCs talking to each other (dialogue-exchanges.md "The runner", DQ-45a).
//!
//! A [`ChatCue`] names two actors and a `chat.*` concept; [`ExchangeRunner::run`] admits it when
//! a player is near enough to hear and both partners are free, then steps a chain of rule queries:
//! the speaker queries the concept with its partner as `listener`, says the winning line, and the
//! rule's `then` names the next step (`who: Listener` swaps the roles, so the partner answers).
//! This is the Valve response-rule `then` across two speakers (Ruskin GDC 2012, L4D commentary;
//! research `docs/research/gameplay-2026-11-30/dialogue-beyond.md` [16]). Lines are paced on the
//! host from voice or text length, so clients and replays share the timing; each line holds its
//! speaker in the [`BarkQueue`] so a bark never plays over it, and a more urgent bark cuts it
//! (`BarkTick::cut_held`, the host then calls [`ExchangeRunner::cancel`]). Exchanges are cosmetic:
//! nothing here changes the simulation. Each line lists the players who hear it (within
//! `exchanges.hear_m` of its speaker, less behind cover), and a heard line a rule reads or that
//! teaches is remembered per player (`heard.<rule>`), its `Learn` effects sent once. Bevy-free.

use smallvec::SmallVec;
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::barks::{BarkBudget, BarkHost, BarkQueue};
use crate::ids::{ActorKey, Holder, PlayerId};
use crate::rules::{
    Concept, DialogueEffect, DialogueMemory, DialogueTick, FactKey, FactValue, Facts, FollowWho, LineRef, Query, QueryCtx,
    RuleDb, RuleFired, Selection, event, frame, secs_to_ticks,
};

/// Concepts of exchange lines (`chat.idle`, `chat.weather`, `chat.gossip`, a pack's own); the rule
/// builder refuses player input and player-scoped state on them.
pub const CHAT_PREFIX: &str = "chat.";
/// Gossip concepts: a cue must carry the AI swap's `event.fact` and `event.teller` (truth gate).
pub const GOSSIP_PREFIX: &str = "chat.gossip";

pub const MAX_CONCURRENT: Def<u32> = def!(count "exchanges.max_concurrent" = 2)
    .range(0, 8)
    .unit(Unit::Count)
    .help("Exchanges running at once (0 = off: no NPC-to-NPC talk)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const RUN_RANGE_M: Def<f32> = def!(float "exchanges.run_range_m" = 30.0)
    .range(5.0, 100.0)
    .unit(Unit::Meters)
    .help("An exchange starts only with a player within this distance of a partner (nobody nearer, no query)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const HEAR_M: Def<f32> = def!(float "exchanges.hear_m" = 15.0)
    .range(2.0, 60.0)
    .unit(Unit::Meters)
    .help("A player within this distance of a line's speaker hears the line (no roll)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const OCCLUDED_MUL: Def<f32> = def!(float "exchanges.occluded_mul" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .help("Hearing range factor when no line of sight joins the speaker and the player")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const APART_M: Def<f32> = def!(float "exchanges.apart_m" = 6.0)
    .range(1.0, 30.0)
    .unit(Unit::Meters)
    .help("Partners farther apart than this end their exchange (as dialogue.interrupt.leave_range_m)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const CUE_TTL_S: Def<f32> = def!(float "exchanges.cue_ttl_s" = 5.0)
    .range(0.5, 60.0)
    .unit(Unit::Seconds)
    .help("A chat cue not started within this age is dropped")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const WAIT_S: Def<f32> = def!(float "exchanges.wait_s" = 3.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("How long a line waits for a speaker busy with a bark before the exchange ends")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const LINE_GAP_S: Def<f32> = def!(float "exchanges.line_gap_s" = 0.4)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Pause between two lines when the rule's then has no delay")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_LINES: Def<u32> = def!(count "exchanges.max_lines" = 8)
    .range(2, 32)
    .unit(Unit::Count)
    .help("Lines one exchange may say; stops a then loop")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const READ_CPS: Def<f32> = def!(float "exchanges.read_cps" = 15.0)
    .range(8.0, 40.0)
    .unit(Unit::None)
    .help("Characters per second a text-only line lasts (below Netflix's 17, dialogue.read.cps)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const READ_BASE_S: Def<f32> = def!(float "exchanges.read_base_s" = 0.5)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("Time added to every text-only line")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MIN_LINE_S: Def<f32> = def!(float "exchanges.min_line_s" = 1.5)
    .range(0.5, 5.0)
    .unit(Unit::Seconds)
    .help("Shortest a text-only exchange line lasts")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_LINE_S: Def<f32> = def!(float "exchanges.max_line_s" = 8.0)
    .range(3.0, 20.0)
    .unit(Unit::Seconds)
    .help("Longest a text-only exchange line lasts")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_QUERIES_PER_TICK: Def<u32> = def!(count "exchanges.max_queries_per_tick" = 4)
    .range(1, 32)
    .unit(Unit::Count)
    .help("Rule queries the exchange runner may run per tick; the rest waits a tick")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const TICK_BUDGET_MS: Def<f32> = def!(float "exchanges.tick_budget_ms" = 0.1)
    .range(0.02, 2.0)
    .unit(Unit::Millis)
    .help("Host time the exchange runner may spend querying per tick (barks hold 0.2)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Two actors and what they talk about (AI chatter slots and gossip swaps send it, AI42/AI42b; a
/// test key in the talk lab). `context` becomes `event.*` on every line of the chain.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct ChatCue {
    /// Opens: queries `concept` first.
    pub a: ActorKey,
    /// Answers.
    pub b: ActorKey,
    pub concept: RecordId,
    pub context: SmallVec<[(FactKey, FactValue); 4]>,
    pub tick: DialogueTick,
}

impl ChatCue {
    pub fn new(a: ActorKey, b: ActorKey, concept: impl Into<RecordId>, tick: DialogueTick) -> Self {
        Self { a, b, concept: concept.into(), context: SmallVec::new(), tick }
    }

    #[must_use]
    pub fn with(mut self, key: FactKey, value: FactValue) -> Self {
        self.context.push((key, value));
        self
    }
}

/// A running exchange's host number (not saved: exchanges are not saved).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExchangeId(pub u32);

/// One line of an exchange: data for the presenter (subtitle for `duration_s`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct ExchangeLine {
    pub exchange: ExchangeId,
    /// From 0.
    pub index: u8,
    pub speaker: ActorKey,
    pub listener: ActorKey,
    pub concept: RecordId,
    pub rule: RecordId,
    pub line: LineRef,
    /// Host-paced length: the voice, else the text at `exchanges.read_cps`.
    pub duration_s: f32,
    /// Players who hear it (only they get the subtitle); empty: nobody, nothing to replicate.
    pub heard: SmallVec<[PlayerId; 4]>,
    /// What the cue was about ([`ChatCue::context`]), for the words.
    pub context: SmallVec<[(FactKey, FactValue); 4]>,
    pub tick: DialogueTick,
}

/// What the host knows of a line's length ([`LineRef`] is ids: the text lives in the adapter).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineTiming {
    /// The voice's length when the line is voiced.
    pub voice_s: Option<f32>,
    /// The subtitle's length in characters.
    pub chars: u32,
}

/// How long the host holds a line (exchanges and walking talks, dialogue-exchanges.md "Pacing"):
/// the host paces from this, never from a client's reading speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinePacing {
    pub read_cps: f32,
    pub read_base_s: f32,
    pub min_line_s: f32,
    pub max_line_s: f32,
}

impl LinePacing {
    /// The `exchanges.read_*` and `exchanges.*_line_s` defaults.
    pub fn defaults() -> Self {
        Self {
            read_cps: READ_CPS.default_value(),
            read_base_s: READ_BASE_S.default_value(),
            min_line_s: MIN_LINE_S.default_value(),
            max_line_s: MAX_LINE_S.default_value(),
        }
    }

    /// A line's length in seconds: the voice, else clamp(base + chars / cps, min, max).
    #[expect(clippy::cast_precision_loss, reason = "a subtitle's character count")]
    pub fn line_s(&self, timing: LineTiming) -> f32 {
        timing.voice_s.unwrap_or_else(|| {
            (self.read_base_s + timing.chars as f32 / self.read_cps.max(1.0)).clamp(self.min_line_s, self.max_line_s)
        })
    }
}

/// The host's world for exchanges, on top of the bark host's (base records, positions, players).
pub trait ExchangeHost: BarkHost {
    /// Players within `range_m` of `pos` and their distances (hearing).
    fn players_near(&self, pos: [f32; 3], range_m: f32) -> SmallVec<[(PlayerId, f32); 4]>;
    /// Where a player's ears are (the far end of the hearing ray).
    fn player_position(&self, player: PlayerId) -> Option<[f32; 3]>;
    /// Ear-height line of sight (hearing; the AI hearing seam).
    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool;
    fn line_timing(&self, line: &LineRef) -> LineTiming;
    /// Claimed by a conversation (`Conversations::holder(actor).is_some()`).
    fn busy(&self, actor: ActorKey) -> bool;
}

/// What one tick produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExchangeTick {
    pub lines: Vec<ExchangeLine>,
    /// `Learn` effects for the players who heard their line for the first time (the host teaches).
    pub learned: Vec<(PlayerId, DialogueEffect)>,
    /// Fires already applied to the memory.
    pub fired: Vec<RuleFired>,
    /// Exchanges that ended this tick (last line done, cancelled, no answer).
    pub ended: Vec<ExchangeId>,
    pub queries: u32,
}

/// The runner's limits, in ticks and metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExchangeParams {
    pub max_concurrent: u32,
    pub run_range_m: f32,
    pub hear_m: f32,
    pub occluded_mul: f32,
    pub apart_m: f32,
    pub cue_ttl_ticks: u64,
    pub wait_ticks: u64,
    pub line_gap_ticks: u64,
    pub max_lines: u32,
    pub read_cps: f32,
    pub read_base_s: f32,
    pub min_line_s: f32,
    pub max_line_s: f32,
    pub max_queries_per_tick: u32,
    pub tick_budget_ms: f32,
    pub tick_hz: f32,
}

fn ticks(secs: f32, tick_hz: f32) -> u64 {
    if secs > 0.0 { u64::from(secs_to_ticks(secs, tick_hz)) } else { 0 }
}

impl ExchangeParams {
    /// The tunables' defaults at the host's fixed rate.
    pub fn defaults(tick_hz: f32) -> Self {
        Self {
            max_concurrent: MAX_CONCURRENT.default_value(),
            run_range_m: RUN_RANGE_M.default_value(),
            hear_m: HEAR_M.default_value(),
            occluded_mul: OCCLUDED_MUL.default_value(),
            apart_m: APART_M.default_value(),
            cue_ttl_ticks: ticks(CUE_TTL_S.default_value(), tick_hz),
            wait_ticks: ticks(WAIT_S.default_value(), tick_hz),
            line_gap_ticks: ticks(LINE_GAP_S.default_value(), tick_hz),
            max_lines: MAX_LINES.default_value(),
            read_cps: READ_CPS.default_value(),
            read_base_s: READ_BASE_S.default_value(),
            min_line_s: MIN_LINE_S.default_value(),
            max_line_s: MAX_LINE_S.default_value(),
            max_queries_per_tick: MAX_QUERIES_PER_TICK.default_value(),
            tick_budget_ms: TICK_BUDGET_MS.default_value(),
            tick_hz,
        }
    }

    /// The line pacing part.
    pub fn pacing(&self) -> LinePacing {
        LinePacing { read_cps: self.read_cps, read_base_s: self.read_base_s, min_line_s: self.min_line_s, max_line_s: self.max_line_s }
    }

    /// A line's length in seconds ([`LinePacing::line_s`]).
    pub fn line_s(&self, timing: LineTiming) -> f32 {
        self.pacing().line_s(timing)
    }

    /// Who hears a line said at `pos`: within `hear_m`, times `occluded_mul` behind cover.
    pub fn hearers(&self, host: &dyn ExchangeHost, pos: [f32; 3]) -> SmallVec<[PlayerId; 4]> {
        let near = self.hear_m * self.occluded_mul;
        host.players_near(pos, self.hear_m)
            .into_iter()
            .filter(|&(player, d)| {
                d <= self.hear_m
                    && (d <= near || host.player_position(player).is_some_and(|ears| host.line_of_sight(pos, ears)))
            })
            .map(|(player, _)| player)
            .collect()
    }

    /// The query budget from `start` (`exchanges.tick_budget_ms`).
    pub fn budget(&self, start: std::time::Instant) -> BarkBudget {
        BarkBudget {
            max_queries: self.max_queries_per_tick,
            deadline: Some(start + std::time::Duration::from_secs_f32(self.tick_budget_ms / 1000.0)),
        }
    }
}

#[derive(Clone, Debug)]
struct Running {
    id: ExchangeId,
    a: ActorKey,
    b: ActorKey,
    /// Who says the next line.
    speaker: ActorKey,
    /// The next step's concept; `None`: the last line is playing, the exchange ends at `due`.
    next: Option<RecordId>,
    context: SmallVec<[(FactKey, FactValue); 4]>,
    index: u8,
    due: u64,
    /// When the speaker was first found busy for this line.
    waiting_since: Option<u64>,
}

impl Running {
    fn partner(&self, of: ActorKey) -> ActorKey {
        if of == self.a { self.b } else { self.a }
    }

    fn has(&self, actor: ActorKey) -> bool {
        self.a == actor || self.b == actor
    }
}

/// The host's exchange runner (a `Resource` behind the `bevy` feature).
#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct ExchangeRunner {
    params: ExchangeParams,
    cues: Vec<ChatCue>,
    running: Vec<Running>,
    next_id: u32,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

impl ExchangeRunner {
    pub fn new(params: ExchangeParams) -> Self {
        Self { params, cues: Vec::new(), running: Vec::new(), next_id: 0 }
    }

    pub fn params(&self) -> ExchangeParams {
        self.params
    }

    pub fn set_params(&mut self, params: ExchangeParams) {
        self.params = params;
    }

    pub fn push(&mut self, cue: ChatCue) {
        self.cues.push(cue);
    }

    /// Cues waiting to start.
    pub fn pending(&self) -> usize {
        self.cues.len()
    }

    /// Exchanges under way.
    pub fn running(&self) -> usize {
        self.running.len()
    }

    /// The exchange `actor` takes part in, if any.
    pub fn exchange_of(&self, actor: ActorKey) -> Option<ExchangeId> {
        self.running.iter().find(|r| r.has(actor)).map(|r| r.id)
    }

    /// Whom `actor` is talking with, if anybody.
    pub fn partner_of(&self, actor: ActorKey) -> Option<ActorKey> {
        self.running.iter().find(|r| r.has(actor)).map(|r| r.partner(actor))
    }

    /// Nothing waiting or running.
    pub fn is_idle(&self) -> bool {
        self.cues.is_empty() && self.running.is_empty()
    }

    /// Ends the exchange `actor` is in (a DQ-31a interrupt, a bark that cut its line). Returns it.
    pub fn cancel(&mut self, actor: ActorKey) -> Option<ExchangeId> {
        let i = self.running.iter().position(|r| r.has(actor))?;
        Some(self.running.remove(i).id)
    }

    /// One host tick: admit cues, then step every running exchange whose next line is due.
    #[expect(clippy::too_many_arguments, reason = "one tick's world, as BarkQueue::run")]
    pub fn run(
        &mut self,
        now: DialogueTick,
        host: &dyn ExchangeHost,
        barks: &mut BarkQueue,
        facts: &dyn Facts,
        db: &RuleDb,
        mem: &mut DialogueMemory,
        budget: BarkBudget,
    ) -> ExchangeTick {
        let mut out = ExchangeTick::default();
        self.admit(now.0, host);
        let mut spent = false;
        for r in std::mem::take(&mut self.running) {
            match self.step(r, now, host, barks, facts, db, mem, budget, &mut spent, &mut out) {
                Ok(r) => self.running.push(r),
                Err(id) => out.ended.push(id),
            }
        }
        out
    }

    /// Starts the oldest cues whose partners are free and near a player, up to the cap.
    fn admit(&mut self, t: u64, host: &dyn ExchangeHost) {
        let p = self.params;
        self.cues.retain(|c| t.saturating_sub(c.tick.0) <= p.cue_ttl_ticks);
        self.cues.sort_by_key(|c| c.tick);
        let mut waiting = Vec::new();
        for cue in std::mem::take(&mut self.cues) {
            let (Some(pa), Some(pb)) = (host.position(cue.a), host.position(cue.b)) else { continue };
            let gossip_without_truth = cue.concept.as_str().starts_with(GOSSIP_PREFIX)
                && !(cue.context.iter().any(|(k, _)| *k == event::FACT) && cue.context.iter().any(|(k, _)| *k == event::TELLER));
            let in_exchange = self.running.iter().any(|r| r.has(cue.a) || r.has(cue.b));
            let heard_by_someone = [pa, pb].iter().any(|pos| host.nearest_player(*pos).is_some_and(|(_, d)| d <= p.run_range_m));
            if cue.a == cue.b || gossip_without_truth || in_exchange || host.busy(cue.a) || host.busy(cue.b) || !heard_by_someone
            {
                continue;
            }
            if self.running.len() >= p.max_concurrent as usize {
                waiting.push(cue);
                continue;
            }
            let id = ExchangeId(self.next_id);
            self.next_id = self.next_id.wrapping_add(1);
            self.running.push(Running {
                id,
                a: cue.a,
                b: cue.b,
                speaker: cue.a,
                next: Some(cue.concept),
                context: cue.context,
                index: 0,
                due: t,
                waiting_since: None,
            });
        }
        self.cues = waiting;
    }

    /// One exchange's tick: `Ok` keeps it running, `Err` ends it.
    #[expect(clippy::too_many_arguments, reason = "one exchange's tick, passed through from run")]
    fn step(
        &self,
        mut r: Running,
        now: DialogueTick,
        host: &dyn ExchangeHost,
        barks: &mut BarkQueue,
        facts: &dyn Facts,
        db: &RuleDb,
        mem: &mut DialogueMemory,
        budget: BarkBudget,
        spent: &mut bool,
        out: &mut ExchangeTick,
    ) -> Result<Running, ExchangeId> {
        let p = self.params;
        let t = now.0;
        // Cancel: a partner gone, claimed by a conversation, or walked off.
        let (Some(pa), Some(pb)) = (host.position(r.a), host.position(r.b)) else { return Err(r.id) };
        if host.busy(r.a) || host.busy(r.b) || dist(pa, pb) > p.apart_m {
            return Err(r.id);
        }
        let Some(concept) = r.next.clone() else {
            // The last line is playing: the exchange ends with it.
            return if t >= r.due { Err(r.id) } else { Ok(r) };
        };
        if t < r.due {
            return Ok(r);
        }
        // One line per actor: a bark playing delays the line, never overlaps it.
        if barks.speaking(r.speaker, now) {
            let since = *r.waiting_since.get_or_insert(t);
            return if t.saturating_sub(since) > p.wait_ticks { Err(r.id) } else { Ok(r) };
        }
        if *spent || budget.spent(out.queries) {
            *spent = true;
            return Ok(r);
        }
        let speaker = r.speaker;
        let listener = r.partner(speaker);
        let pos = if speaker == r.a { pa } else { pb };
        let (Some(base), Some((player, _))) = (host.speaker_base(speaker), host.nearest_player(pos)) else {
            return Err(r.id);
        };
        let ctx = QueryCtx { player, speaker: Some(speaker), speaker_base: Some(base), listener: Some(Holder::Actor(listener)) };
        if let Some(spec) = db.table().spec(frame::SPEAKER_CAN_SPEAK)
            && facts.get(&ctx, frame::SPEAKER_CAN_SPEAK, spec).number().is_some_and(|v| v == 0.0)
        {
            return Err(r.id);
        }
        let heard = p.hearers(host, pos);
        let mut q = Query::new(Concept::Named(concept.clone()), ctx, now);
        q.event.extend(r.context.iter().cloned());
        q.event.push((event::LINE, FactValue::Int(i64::from(r.index))));
        q.event.push((event::OVERHEARD, FactValue::Int(i64::from(!heard.is_empty()))));
        out.queries += 1;
        let Selection::Picked(picks) = db.select(&q, facts, mem) else { return Err(r.id) };
        let Some(pick) = picks.into_iter().next() else { return Err(r.id) };
        if pick.fire {
            let fired = RuleFired { rule: pick.rule, ctx: q.ctx.clone(), tick: now, fact: pick.fact };
            mem.fire(db, &fired);
            out.fired.push(fired);
        }
        let Some(line) = pick.response.line else { return Err(r.id) };
        let duration_s = p.line_s(host.line_timing(&line));
        let end = t + ticks(duration_s, p.tick_hz).max(1);
        barks.hold(speaker, DialogueTick(end));
        let rule = db.rule(pick.rule);
        let teaches = rule.effects.iter().any(|e| matches!(e, DialogueEffect::Learn(_)));
        if teaches || db.heard_read(&rule.id) {
            for &player in &heard {
                if mem.record_heard(player, &rule.id, now) {
                    out.learned.extend(
                        rule.effects.iter().filter(|e| matches!(e, DialogueEffect::Learn(_))).map(|e| (player, e.clone())),
                    );
                }
            }
        }
        out.lines.push(ExchangeLine {
            exchange: r.id,
            index: r.index,
            speaker,
            listener,
            concept,
            rule: rule.id.clone(),
            line,
            duration_s,
            heard,
            context: r.context.clone(),
            tick: now,
        });
        r.index = r.index.saturating_add(1);
        r.waiting_since = None;
        match pick.response.then {
            Some(then) if u32::from(r.index) < p.max_lines => {
                if then.who == FollowWho::Listener {
                    r.speaker = listener;
                }
                let gap = if then.delay_ticks > 0 { u64::from(then.delay_ticks) } else { p.line_gap_ticks };
                r.next = Some(then.concept);
                r.due = end + gap;
            }
            _ => {
                r.next = None;
                r.due = end;
            }
        }
        Ok(r)
    }
}
