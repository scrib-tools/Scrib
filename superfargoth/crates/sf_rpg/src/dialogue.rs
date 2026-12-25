//! Dialogue database, adapter hook and the conversation state machine (rpg.md "Dialogue").

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use thiserror::Error;

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use crate::ids::{ActorKey, PlayerId};
use crate::link::{LinkError, LinkRules, TopicLinker};
use crate::quest::{HeardLine, Topics};
use crate::options::{self, OptionEnv, OptionRow, OptionState};
use crate::checks::{self, CheckTry};
use crate::rules::{Concept, DialogueEffect, DialogueTick, FactValue, Query, QueryCtx, RuleIdx, Selection, event};
use crate::state::RpgCommand;
use crate::walk::{SessionMode, WalkCursor};

/// What a topic is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TopicKind {
    /// Listed in the topic list and linkable in text.
    Conversation,
    /// Opening lines, evaluated in [`DialogueDb::greetings`] order.
    Greeting,
    /// Persuasion and service replies (admire, bribe, refusal), asked by the rules.
    Service,
    /// Voiced barks outside conversations.
    Bark,
}

/// A topic and its responses in priority order (the adapter resolves load order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopicEntry {
    pub kind: TopicKind,
    /// Display name (also what links match).
    pub name: String,
    pub responses: Vec<RecordId>,
}

/// Built by the adapter at load; not saved.
#[derive(Clone, Debug, Default)]
pub struct DialogueDb {
    topics: IndexMap<RecordId, TopicEntry>,
    greetings: Vec<RecordId>,
    linker: Option<TopicLinker>,
}

impl DialogueDb {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces a topic. Invalidates the linker (call [`DialogueDb::build_linker`]).
    pub fn insert_topic(&mut self, id: RecordId, entry: TopicEntry) {
        self.topics.insert(id, entry);
        self.linker = None;
    }

    /// Greeting topics in evaluation order.
    pub fn set_greetings(&mut self, greetings: Vec<RecordId>) {
        self.greetings = greetings;
    }

    pub fn greetings(&self) -> &[RecordId] {
        &self.greetings
    }

    pub fn topic(&self, id: &RecordId) -> Option<&TopicEntry> {
        self.topics.get(id)
    }

    pub fn topics(&self) -> impl Iterator<Item = (&RecordId, &TopicEntry)> {
        self.topics.iter()
    }

    /// Builds the link matcher over all `Conversation` topic names.
    pub fn build_linker(&mut self, rules: LinkRules) -> Result<(), LinkError> {
        let names = self
            .topics
            .iter()
            .filter(|(_, t)| t.kind == TopicKind::Conversation)
            .map(|(id, t)| (id.clone(), t.name.as_str()));
        self.linker = Some(TopicLinker::new(names, rules)?);
        Ok(())
    }

    pub fn linker(&self) -> Option<&TopicLinker> {
        self.linker.as_ref()
    }

    /// The response the rules pick under `topic` ([`DialogueRules::select`]; by default the
    /// first one they accept).
    pub fn select(&self, rules: &dyn DialogueRules, ctx: &ConversationCtx, topic: &RecordId) -> Option<RecordId> {
        rules.select(self, ctx, topic)
    }

    /// The greeting the rules pick ([`DialogueRules::select_greeting`]; by default the first
    /// accepted response across the greeting topics, in order).
    pub fn select_greeting(&self, rules: &dyn DialogueRules, ctx: &ConversationCtx) -> Option<(RecordId, RecordId)> {
        rules.select_greeting(self, ctx)
    }

    /// The first response under `topic` that `accepts` passes (the default pick).
    pub fn first_accepted(&self, topic: &RecordId, mut accepts: impl FnMut(&RecordId) -> bool) -> Option<RecordId> {
        self.topics.get(topic)?.responses.iter().find(|r| accepts(r)).cloned()
    }
}

/// Who is talking to whom, plus the pending choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationCtx {
    /// The talking player (the script context player).
    pub player: PlayerId,
    pub speaker: ActorKey,
    /// The speaker's base record.
    pub speaker_base: RecordId,
    /// Set only while re-asking after a choice.
    pub choice: Option<i32>,
}

/// Adapter hook: filter semantics and text macros. Implementations hold read access to the
/// world and character state their filters need.
pub trait DialogueRules {
    fn accepts(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> bool;
    /// The response to show for `topic`. Default: the first one [`DialogueRules::accepts`]
    /// passes, in the topic's order. An adapter on the rule database (`crate::rules`) answers
    /// with one query instead (dialogue-rules.md "Selection").
    fn select(&self, db: &DialogueDb, ctx: &ConversationCtx, topic: &RecordId) -> Option<RecordId> {
        db.first_accepted(topic, |r| self.accepts(ctx, topic, r))
    }
    /// The greeting as (topic, response). Default: the first [`DialogueRules::select`] across
    /// the greeting topics, in order.
    fn select_greeting(&self, db: &DialogueDb, ctx: &ConversationCtx) -> Option<(RecordId, RecordId)> {
        db.greetings().iter().find_map(|g| self.select(db, ctx, g).map(|r| (g.clone(), r)))
    }
    /// The response text with macros expanded.
    fn render(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> String;
    /// A line to show when no response under `topic` is accepted (e.g. a refusal when only
    /// a disposition check failed), as (topic, response). A topic with a fallback still
    /// shows in the topic list. Default: none.
    fn fallback(&self, ctx: &ConversationCtx, topic: &RecordId) -> Option<(RecordId, RecordId)> {
        let _ = (ctx, topic);
        None
    }
    /// The option set (`option.<set>`) a shown line carries (dialogue-checks.md "Gates"): the
    /// session never sees the rule that picked the line, the adapter does
    /// ([`crate::options::line_set`]). Default: none.
    fn option_set(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> Option<RecordId> {
        let _ = (ctx, topic, response);
        None
    }
}

/// What a step produced, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DialogueOutput {
    /// Show this response (it is also in the session history).
    Line { topic: RecordId, response: RecordId, text: String },
    /// A topic name appeared in the text: learn it (`AddTopic`).
    Learned(RecordId),
    /// Run the response's result script as the speaker (host, context player = `ctx.player`).
    RunResult { topic: RecordId, response: RecordId },
    /// No response passed (`None`: no greeting).
    NoResponse { topic: Option<RecordId> },
    /// The host applies this after the line that carries it (DQ-41c), in order.
    Effect(DialogueEffect),
    /// The player's own thought in a skill's name (a passive check, DQ-41c): shown before the
    /// options, no voice, never in the NPC's history.
    Interjection { skill: RecordId, topic: RecordId, response: RecordId, text: String },
}

impl DialogueOutput {
    /// A line about a conversation topic as `speaker` said it, for the player's list of what was heard; `None` for any other output.
    #[must_use]
    pub fn heard(&self, db: &DialogueDb, speaker: &str) -> Option<RpgCommand> {
        let Self::Line { topic, response, text } = self else { return None };
        db.topic(topic).filter(|t| t.kind == TopicKind::Conversation)?;
        let line = HeardLine { source: response.clone(), speaker: speaker.to_owned(), text: text.clone() };
        Some(RpgCommand::HearLine { topic: topic.clone(), line })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub value: i32,
}

/// A timed choice (dialogue-presentation.md "Interrupts and resume", DQ-31b): on `at_tick` the host
/// picks `default` for the player ([`DialogueSession::expire`]). Ticks are the host's
/// [`DialogueTick`], replicated, so every client draws the same bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deadline {
    pub at_tick: DialogueTick,
    /// The value picked when time runs out; one of the offered choices.
    pub default: i32,
}

impl Deadline {
    /// Ticks left at `now` (0 once due).
    pub fn remaining(&self, now: DialogueTick) -> u64 {
        self.at_tick.0.saturating_sub(now.0)
    }

    pub fn due(&self, now: DialogueTick) -> bool {
        now >= self.at_tick
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Talking,
    Choosing(Vec<Choice>),
    /// A result asked for goodbye: only ending is allowed.
    Goodbye,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownLine {
    pub topic: RecordId,
    pub response: RecordId,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DialogueError {
    #[error("the conversation has ended")]
    Ended,
    #[error("a choice is pending")]
    ChoicePending,
    #[error("only goodbye is allowed")]
    GoodbyeOnly,
    #[error("no choice is pending")]
    NotChoosing,
    #[error("choice {0} was not offered")]
    InvalidChoice(i32),
    #[error("no choices given")]
    NoChoices,
    #[error("option {0} is locked")]
    Locked(i32),
    #[error("no check is waiting for check `{0}`")]
    NoCheckPending(RecordId),
    #[error("unknown topic {0}")]
    UnknownTopic(RecordId),
    #[error("{speaker:?} is talking to {holder:?}")]
    Busy { speaker: ActorKey, holder: PlayerId },
    #[error("{player:?} already has a walking talk with {speaker:?}")]
    WalkingTalkOpen { player: PlayerId, speaker: ActorKey },
}

/// One conversation: plain data, run on the host. `PartialEq` only: a walking mode carries
/// distances in metres ([`SessionMode`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DialogueSession {
    pub(crate) ctx: ConversationCtx,
    pub(crate) state: SessionState,
    pub(crate) current: Option<RecordId>,
    pub(crate) history: Vec<ShownLine>,
    /// Set only while `state` is `Choosing` from [`DialogueSession::offer_choices_timed`].
    pub(crate) deadline: Option<Deadline>,
    /// The option set of the last shown line (non-modal, beside the topics; DQ-41a).
    pub(crate) option_set: Option<RecordId>,
    /// Standing (the window) or walking (DQ-46a, [`crate::walk`]).
    pub(crate) mode: SessionMode,
    /// The walking talk's own line chain; `None` for a standing conversation.
    pub(crate) walk: Option<WalkCursor>,
    /// A picked check option waiting for the host's try (DQ-41c): host-only, within one tick.
    #[serde(skip)]
    pending_check: Option<PendingCheck>,
}

/// A picked check option between [`DialogueSession::pick_option`] and
/// [`DialogueSession::answer_check`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingCheck {
    value: i32,
    rule: RuleIdx,
    check: RecordId,
}

/// What [`DialogueSession::pick_option`] produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionPicked {
    /// The answer, as [`DialogueSession::ask`] returns it.
    pub out: Vec<DialogueOutput>,
    /// Rules the host reports to memory (`RuleFired`): the option's, if it has `once`,
    /// `cooldown` or writes, then the answer's, if its pick says so.
    pub fired: smallvec::SmallVec<[RuleIdx; 2]>,
    /// A check option: the host tries this check ([`crate::checks::resolve`]) and passes the try
    /// to [`DialogueSession::answer_check`]; `out` and `fired` are empty until then.
    pub check: Option<RecordId>,
    /// The concept that answered (for [`crate::options::passives`]); `None` without a line.
    pub answered: Option<Concept>,
}

impl DialogueSession {
    /// A standing session with nothing shown yet.
    pub(crate) fn bare(ctx: ConversationCtx) -> Self {
        Self {
            ctx,
            state: SessionState::Talking,
            current: None,
            history: Vec::new(),
            deadline: None,
            option_set: None,
            mode: SessionMode::Standard,
            walk: None,
            pending_check: None,
        }
    }

    /// Opens a conversation with the first accepted greeting.
    pub fn open(db: &DialogueDb, rules: &dyn DialogueRules, ctx: ConversationCtx) -> (Self, Vec<DialogueOutput>) {
        let mut session = Self::bare(ctx);
        let out = match db.select_greeting(rules, &session.ctx) {
            Some((topic, response)) => {
                session.current = Some(topic.clone());
                session.show(db, rules, topic, response)
            }
            None => vec![DialogueOutput::NoResponse { topic: None }],
        };
        (session, out)
    }

    pub fn ctx(&self) -> &ConversationCtx {
        &self.ctx
    }

    pub fn state(&self) -> &SessionState {
        &self.state
    }

    pub fn current_topic(&self) -> Option<&RecordId> {
        self.current.as_ref()
    }

    pub fn history(&self) -> &[ShownLine] {
        &self.history
    }

    fn check_talking(&self) -> Result<(), DialogueError> {
        match self.state {
            SessionState::Talking => Ok(()),
            SessionState::Choosing(_) => Err(DialogueError::ChoicePending),
            SessionState::Goodbye => Err(DialogueError::GoodbyeOnly),
            SessionState::Ended => Err(DialogueError::Ended),
        }
    }

    /// Asks about a topic (conversation or service).
    pub fn ask(
        &mut self,
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        topic: &RecordId,
    ) -> Result<Vec<DialogueOutput>, DialogueError> {
        self.check_talking()?;
        if db.topic(topic).is_none() {
            return Err(DialogueError::UnknownTopic(topic.clone()));
        }
        self.current = Some(topic.clone());
        self.option_set = None;
        Ok(self.select_and_show(db, rules, topic.clone()))
    }

    /// Shows a response the host chose outside [`DialogueSession::ask`] (a service refusal the
    /// adapter selected, services.md "Dialogue integration"): the same outputs as an answer
    /// (line, learned topics, result), recorded in the history; the current topic is kept.
    pub fn say(
        &mut self,
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        topic: &RecordId,
        response: &RecordId,
    ) -> Result<Vec<DialogueOutput>, DialogueError> {
        self.check_talking()?;
        if db.topic(topic).is_none() {
            return Err(DialogueError::UnknownTopic(topic.clone()));
        }
        Ok(self.show(db, rules, topic.clone(), response.clone()))
    }

    fn select_and_show(&mut self, db: &DialogueDb, rules: &dyn DialogueRules, topic: RecordId) -> Vec<DialogueOutput> {
        if let Some(response) = db.select(rules, &self.ctx, &topic) {
            return self.show(db, rules, topic, response);
        }
        match rules.fallback(&self.ctx, &topic) {
            Some((shown, response)) => self.show(db, rules, shown, response),
            None => vec![DialogueOutput::NoResponse { topic: Some(topic) }],
        }
    }

    /// Opens a conversation with a recall line as its greeting (dialogue-recall.md "Order"): the
    /// same outputs as [`DialogueSession::open`], the text expanded from the picked fact after the
    /// adapter's `render` (topics are learned from the expanded text).
    pub fn open_recall(
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        ctx: ConversationCtx,
        pick: &crate::recall::RecallPick,
        names: &dyn crate::recall::RecallNames,
    ) -> (Self, Vec<DialogueOutput>) {
        let mut session = Self::bare(ctx);
        let out = match &pick.pick.response.line {
            Some(line) => {
                session.current = Some(line.topic.clone());
                session.show_with(db, rules, line.topic.clone(), line.response.clone(), |text| {
                    crate::recall::expand(&text, &pick.known, names)
                })
            }
            None => vec![DialogueOutput::NoResponse { topic: None }],
        };
        (session, out)
    }

    fn show(&mut self, db: &DialogueDb, rules: &dyn DialogueRules, topic: RecordId, response: RecordId) -> Vec<DialogueOutput> {
        self.show_with(db, rules, topic, response, |text| text)
    }

    fn show_with(
        &mut self,
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        topic: RecordId,
        response: RecordId,
        finish: impl FnOnce(String) -> String,
    ) -> Vec<DialogueOutput> {
        let text = finish(rules.render(&self.ctx, &topic, &response));
        self.option_set = rules.option_set(&self.ctx, &topic, &response);
        self.pending_check = None;
        let mut out = vec![DialogueOutput::Line { topic: topic.clone(), response: response.clone(), text: text.clone() }];
        if let Some(linker) = db.linker() {
            let mut learned: Vec<RecordId> = Vec::new();
            for span in linker.link(&text) {
                if !learned.contains(&span.topic) {
                    learned.push(span.topic);
                }
            }
            out.extend(learned.into_iter().map(DialogueOutput::Learned));
        }
        out.push(DialogueOutput::RunResult { topic: topic.clone(), response: response.clone() });
        self.history.push(ShownLine { topic, response, text });
        out
    }

    /// Called by a result script (`Choice`): the player must pick one.
    pub fn offer_choices(&mut self, choices: Vec<Choice>) -> Result<(), DialogueError> {
        self.check_talking()?;
        if choices.is_empty() {
            return Err(DialogueError::NoChoices);
        }
        self.state = SessionState::Choosing(choices);
        self.option_set = None;
        self.deadline = None;
        Ok(())
    }

    /// [`DialogueSession::offer_choices`] with a timer (content asks for it): at
    /// `deadline.at_tick` [`DialogueSession::expire`] picks `deadline.default`, which must be one of
    /// the offered values. Quick replies (DQ-39) reuse the same [`Deadline`].
    pub fn offer_choices_timed(&mut self, choices: Vec<Choice>, deadline: Deadline) -> Result<(), DialogueError> {
        self.check_talking()?;
        if choices.is_empty() {
            return Err(DialogueError::NoChoices);
        }
        if !choices.iter().any(|c| c.value == deadline.default) {
            return Err(DialogueError::InvalidChoice(deadline.default));
        }
        self.state = SessionState::Choosing(choices);
        self.option_set = None;
        self.deadline = Some(deadline);
        Ok(())
    }

    /// The pending choice's timer, if it has one.
    pub fn deadline(&self) -> Option<&Deadline> {
        self.deadline.as_ref()
    }

    /// The host's per-tick check: once the pending choice's deadline is due at `now` (on
    /// `at_tick`, never before), picks its default exactly as [`DialogueSession::choose`] does.
    /// `None` when nothing was due.
    /// A paused walking talk's deadline is frozen: nothing expires until it resumes (DQ-46a).
    pub fn expire(&mut self, db: &DialogueDb, rules: &dyn DialogueRules, now: DialogueTick) -> Option<Vec<DialogueOutput>> {
        if self.is_paused() {
            return None;
        }
        let deadline = self.deadline.filter(|d| d.due(now))?;
        self.choose(db, rules, deadline.default).ok()
    }

    /// The player picked `value`: the current topic is asked again with the choice as a
    /// filter input, then the choice is cleared.
    pub fn choose(
        &mut self,
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        value: i32,
    ) -> Result<Vec<DialogueOutput>, DialogueError> {
        let SessionState::Choosing(choices) = &self.state else {
            return Err(match self.state {
                SessionState::Ended => DialogueError::Ended,
                _ => DialogueError::NotChoosing,
            });
        };
        if !choices.iter().any(|c| c.value == value) {
            return Err(DialogueError::InvalidChoice(value));
        }
        self.state = SessionState::Talking;
        self.deadline = None;
        let topic = self.current.clone().expect("a choice is offered only after a line");
        self.option_set = None;
        self.ctx.choice = Some(value);
        let out = self.select_and_show(db, rules, topic);
        self.ctx.choice = None;
        Ok(out)
    }

    /// Called by a result script (`Goodbye`): only ending remains.
    pub fn force_goodbye(&mut self) {
        if self.state != SessionState::Ended {
            self.state = SessionState::Goodbye;
            self.deadline = None;
        }
    }

    /// The player ends the conversation.
    pub fn goodbye(&mut self) {
        self.state = SessionState::Ended;
        self.deadline = None;
    }

    /// The option set the last line carries, if options are on offer (none while choosing,
    /// after goodbye, or once a topic was asked).
    pub fn option_set(&self) -> Option<&RecordId> {
        (self.state == SessionState::Talking).then_some(self.option_set.as_ref()).flatten()
    }

    /// The last line's options with their state, evaluated on the host (dialogue-checks.md
    /// "Gates"). Non-modal: the player may also ask a topic, which drops them.
    pub fn options(&self, env: &OptionEnv<'_>) -> Vec<OptionRow> {
        self.option_set().map_or_else(Vec::new, |set| options::rows(set, QueryCtx::from(&self.ctx), env))
    }

    /// The player picked option `value`: refused unless [`OptionState::Open`] now (a client never
    /// decides it). An option with a `check` waits for the host's try ([`OptionPicked::check`],
    /// then [`DialogueSession::answer_check`]); any other answers at once through its `then`
    /// concept (`Best`, `event.choice` = `value`; its `delay` does not apply to an answer), shown
    /// like [`DialogueSession::ask`], followed by the answering rule's effects.
    pub fn pick_option(
        &mut self,
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        env: &OptionEnv<'_>,
        value: i32,
    ) -> Result<OptionPicked, DialogueError> {
        self.check_talking()?;
        let row = self.options(env).into_iter().find(|r| r.value == value).ok_or(DialogueError::InvalidChoice(value))?;
        if row.state != OptionState::Open {
            return Err(DialogueError::Locked(value));
        }
        self.option_set = None;
        if let Some(check) = row.check {
            self.pending_check = Some(PendingCheck { value, rule: row.idx, check: check.clone() });
            return Ok(OptionPicked { out: Vec::new(), fired: smallvec::SmallVec::new(), check: Some(check), answered: None });
        }
        let then = env.rules.rule(row.idx).response.then.as_ref().map(|t| Concept::Named(t.concept.clone()));
        let q = then.map(|c| Query::new(c, QueryCtx::from(&self.ctx), env.now).with(event::CHOICE, FactValue::Int(i64::from(value))));
        Ok(self.answer(db, rules, env, row.idx, q))
    }

    /// The host tried the pending check option (`tried`, from [`crate::checks::resolve`] after
    /// [`DialogueSession::pick_option`]): `check.<id>.pass` or `.fail` answers (`Best`, with
    /// `event.margin` and `event.choice`), then the answering rule's effects (dialogue-checks.md
    /// "Outcomes and effects"). Refused unless that check is pending.
    pub fn answer_check(
        &mut self,
        db: &DialogueDb,
        rules: &dyn DialogueRules,
        env: &OptionEnv<'_>,
        tried: &CheckTry,
    ) -> Result<OptionPicked, DialogueError> {
        self.check_talking()?;
        let pending = self.pending_check.take_if(|p| p.check == tried.check).ok_or_else(|| DialogueError::NoCheckPending(tried.check.clone()))?;
        let q = Query::new(Concept::Named(checks::outcome_concept(&tried.check, tried.passed)), QueryCtx::from(&self.ctx), env.now)
            .with(event::MARGIN, FactValue::Int(i64::from(tried.margin)))
            .with(event::CHOICE, FactValue::Int(i64::from(pending.value)));
        Ok(self.answer(db, rules, env, pending.rule, Some(q)))
    }

    /// Answers an option (`option`) with the winner of `q`: its line, then its effects in order.
    fn answer(&mut self, db: &DialogueDb, rules: &dyn DialogueRules, env: &OptionEnv<'_>, option: RuleIdx, q: Option<Query>) -> OptionPicked {
        let mut fired = smallvec::SmallVec::new();
        if env.rules.rule(option).writes_memory() {
            fired.push(option);
        }
        let answer = q.as_ref().and_then(|q| match env.rules.select(q, env.facts, env.mem) {
            Selection::Picked(picks) => picks.into_iter().next(),
            Selection::None { .. } => None,
        });
        if let Some(p) = answer.as_ref().filter(|p| p.fire) {
            fired.push(p.rule);
        }
        let (out, answered) = match answer.and_then(|p| p.response.line.clone().map(|l| (p, l))) {
            Some((p, line)) => {
                let mut out = self.show(db, rules, line.topic, line.response);
                out.extend(env.rules.rule(p.rule).effects.iter().cloned().map(DialogueOutput::Effect));
                (out, q.map(|q| q.concept))
            }
            None => (vec![DialogueOutput::NoResponse { topic: self.current.clone() }], None),
        };
        OptionPicked { out, fired, check: None, answered }
    }

    /// Known conversation topics this speaker has an accepted response for, by name.
    pub fn available_topics(&self, db: &DialogueDb, rules: &dyn DialogueRules, known: &Topics) -> Vec<RecordId> {
        let mut out: Vec<(&str, RecordId)> = db
            .topics()
            .filter(|(id, t)| t.kind == TopicKind::Conversation && known.knows(id))
            .filter(|(id, _)| db.select(rules, &self.ctx, id).is_some() || rules.fallback(&self.ctx, id).is_some())
            .map(|(id, t)| (t.name.as_str(), id.clone()))
            .collect();
        out.sort_by_cached_key(|(name, _)| name.to_lowercase());
        out.into_iter().map(|(_, id)| id).collect()
    }
}

/// Past this the player and the speaker are apart and the conversation ends (`Left` in
/// dialogue-presentation.md "Interrupts and resume"; BG-49). Modern games end a conversation the
/// player walks out of (Skyrim, Witcher 3, Cyberpunk 2077); `OpenMW` pauses the world in menus
/// instead, so nobody can walk. The game host measures it.
pub const LEAVE_RANGE_M: Def<f32> = def!(float "dialogue.interrupt.leave_range_m" = 6.0)
    .range(2.0, 30.0)
    .unit(Unit::Meters)
    .help("A conversation ends when the player and the speaker are farther apart than this")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The host's claim table: one conversation per speaker (net.md "Concurrency"), each standing (the
/// window) or walking (DQ-46a).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversations {
    claims: BTreeMap<ActorKey, PlayerId>,
    /// Claims held by a walking talk ([`Conversations::claim_walking`]); the rest are standing.
    walking: BTreeSet<ActorKey>,
}

impl Conversations {
    /// Claims `speaker` for `player` for a standing conversation; re-claiming by the same player
    /// is fine, and turns that player's walking claim on `speaker` into a standing one (the talk
    /// verb opens the window on a walking talk).
    pub fn claim(&mut self, speaker: ActorKey, player: PlayerId) -> Result<(), DialogueError> {
        match self.claims.get(&speaker) {
            Some(holder) if *holder != player => Err(DialogueError::Busy { speaker, holder: *holder }),
            _ => {
                self.claims.insert(speaker, player);
                self.walking.remove(&speaker);
                Ok(())
            }
        }
    }

    /// Claims `speaker` for `player`'s walking talk. A player holds at most one walking talk (a
    /// capacity), beside one standing conversation.
    pub fn claim_walking(&mut self, speaker: ActorKey, player: PlayerId) -> Result<(), DialogueError> {
        if let Some(&other) = self.walking.iter().find(|s| **s != speaker && self.claims.get(s) == Some(&player)) {
            return Err(DialogueError::WalkingTalkOpen { player, speaker: other });
        }
        match self.claims.get(&speaker) {
            Some(holder) if *holder != player => Err(DialogueError::Busy { speaker, holder: *holder }),
            _ => {
                self.claims.insert(speaker, player);
                self.walking.insert(speaker);
                Ok(())
            }
        }
    }

    pub fn release(&mut self, speaker: ActorKey) {
        self.claims.remove(&speaker);
        self.walking.remove(&speaker);
    }

    /// Releases every claim a player holds (disconnect).
    pub fn release_player(&mut self, player: PlayerId) {
        self.claims.retain(|_, p| *p != player);
        let claims = &self.claims;
        self.walking.retain(|s| claims.contains_key(s));
    }

    pub fn holder(&self, speaker: ActorKey) -> Option<PlayerId> {
        self.claims.get(&speaker).copied()
    }

    /// The claim on `speaker` is a walking talk's.
    pub fn is_walking(&self, speaker: ActorKey) -> bool {
        self.walking.contains(&speaker)
    }

    /// The save gate (dialogue-presentation.md "Co-op, saves, accessibility"; BG3 and Witcher 3
    /// never save in dialogue): true while any standing conversation is open. Walking talks never
    /// block (pausing for minutes must not lock saves; they save as `sf/walktalk`). The game's
    /// `can_save` refuses manual and quick saves on it, and a refused autosave stays pending until
    /// it clears; the exit save ignores it (nothing of a standing session is saved).
    pub fn blocks_save(&self) -> bool {
        self.claims.keys().any(|s| !self.walking.contains(s))
    }
}
