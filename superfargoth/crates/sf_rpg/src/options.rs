//! Dialogue options from rule sets (dialogue-checks.md "Gates", DQ-41a).
//!
//! A shown line may carry an option set: its rule's `Response.options`, or the set of the rule a
//! `Best` query on `options.<line concept>` picks (the attach query, so a pack adds options to
//! lines it does not own, as `replies.<concept>` does). The adapter answers which set a line
//! carries through [`crate::DialogueRules::option_set`] (the session never sees the rule picked);
//! [`line_set`] answers it for an adapter on the rule database.
//!
//! [`rows`] runs the set's `Ranked` query on `option.<set>` (one winner per `slot`, up to
//! [`MAX`], rank order). A rule's `criteria` decide whether its option is listed, its `requires`
//! whether it is open: an unmet option is [`OptionState::Locked`] with what it needs and what the
//! player has (Cyberpunk 2077's dulled option with "4/6"), or [`OptionState::Hidden`] under
//! `lock: Hide` (secrets). A locked option keeps its slot over a lower-ranked open one, so the
//! player sees what they lack. Pure and host-only, like selection: a client never decides a state.
//!
//! An option with a `check` also obeys the check's retry lock ([`crate::checks::lock`], DQ-41b)
//! when the env carries the [`CheckDb`]: a passed check's option leaves the list (as `once`; its
//! slot is not refilled by a lower rule of the same slot), a failed one is `Locked { failed }`.

use smallvec::SmallVec;
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::checks::{self, CheckDb, CheckLock};
use crate::rules::{
    Concept, DialogueTick, Facts, LineRef, Lock, MemoryView, Mode, Query, QueryCtx, Req, RuleDb, RuleIdx, Selection,
};

pub const MAX: Def<u32> = def!(count "dialogue.options.max" = 4)
    .range(2, 8)
    .unit(Unit::Count)
    .help("Dialogue options listed under an NPC's line at most")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `option.<set>`: the concept of a set's options.
pub fn set_concept(set: &RecordId) -> RecordId {
    RecordId::from(format!("option.{}", set.as_str()))
}

/// `options.<concept>`: the attach query for lines whose rule names no set (`options.topic.<id>`,
/// `options.greeting`, `options.<named concept>`).
pub fn attach_concept(line: &Concept) -> RecordId {
    RecordId::from(match line {
        Concept::Topic(id) => format!("options.topic.{}", id.as_str()),
        Concept::Greeting => "options.greeting".to_owned(),
        Concept::Named(id) => format!("options.{}", id.as_str()),
    })
}

/// The option set a line carries: the rule that said it (`picked`) names one, else the attach
/// query's winner does. Attach rules are pure lookups: their memory is never reported.
pub fn line_set(
    db: &RuleDb,
    picked: Option<RuleIdx>,
    line: &Concept,
    ctx: QueryCtx,
    facts: &dyn Facts,
    mem: &dyn MemoryView,
    now: DialogueTick,
) -> Option<RecordId> {
    if let Some(set) = picked.and_then(|i| db.rule(i).response.options.clone()) {
        return Some(set);
    }
    let q = Query::new(Concept::Named(attach_concept(line)), ctx, now);
    match db.select(&q, facts, mem) {
        Selection::Picked(picks) => picks.into_iter().next().and_then(|p| p.response.options),
        Selection::None { .. } => None,
    }
}

/// What options are evaluated against, on the host.
pub struct OptionEnv<'a> {
    pub rules: &'a RuleDb,
    pub facts: &'a dyn Facts,
    pub mem: &'a dyn MemoryView,
    pub now: DialogueTick,
    /// Options listed at most ([`MAX`]'s live value).
    pub max: u8,
    /// The checks options name (`None`: no retry lock is read, DQ-41a hosts).
    pub checks: Option<&'a CheckDb>,
}

impl<'a> OptionEnv<'a> {
    /// At [`MAX`]'s default.
    pub fn new(rules: &'a RuleDb, facts: &'a dyn Facts, mem: &'a dyn MemoryView, now: DialogueTick) -> Self {
        Self { rules, facts, mem, now, max: max_options(MAX.default_value()), checks: None }
    }

    /// With the checks options name (their retry lock applies).
    #[must_use]
    pub fn with_checks(mut self, checks: &'a CheckDb) -> Self {
        self.checks = Some(checks);
        self
    }
}

/// A count from the tunable, clamped to a `Ranked` query's `u8`.
pub fn max_options(max: u32) -> u8 {
    u8::try_from(max).unwrap_or(u8::MAX).max(1)
}

/// Whether the player may pick an option.
#[derive(Clone, Debug, PartialEq)]
pub enum OptionState {
    Open,
    /// Shown greyed with its unmet `requires`; `failed`: a failed check's retry lock holds it
    /// (DQ-41b).
    Locked { reqs: SmallVec<[Req; 2]>, failed: bool },
    /// Unmet under `lock: Hide`: the window does not list it.
    Hidden,
}

/// One listed option.
#[derive(Clone, Debug, PartialEq)]
pub struct OptionRow {
    /// Rank order + 1: what the player picks.
    pub value: i32,
    pub rule: RecordId,
    pub idx: RuleIdx,
    /// The option's text (the rule's `line`).
    pub label: Option<LineRef>,
    pub check: Option<RecordId>,
    pub state: OptionState,
}

/// A set's options for `ctx`, in rank order: spent checks dropped, then capped at `env.max`.
pub fn rows(set: &RecordId, ctx: QueryCtx, env: &OptionEnv<'_>) -> Vec<OptionRow> {
    let ranked = Mode::Ranked { max: if env.checks.is_some() { u8::MAX } else { env.max } };
    let q = Query::new(Concept::Named(set_concept(set)), ctx, env.now).mode(ranked);
    let Selection::Picked(picks) = env.rules.select(&q, env.facts, env.mem) else { return Vec::new() };
    let kept = picks.into_iter().filter_map(|pick| {
        let rule = env.rules.rule(pick.rule);
        let lock = rule
            .check
            .as_ref()
            .and_then(|id| env.checks?.get(id))
            .map_or(CheckLock::Ready, |c| checks::lock(c, env.rules, env.facts, env.mem, &q.ctx, env.now));
        (lock != CheckLock::Spent).then_some((pick, lock == CheckLock::Failed))
    });
    (1i32..)
        .zip(kept.take(usize::from(env.max)))
        .map(|(value, (pick, failed))| {
            let rule = env.rules.rule(pick.rule);
            let reqs = env.rules.failing(&rule.requires, &q, env.facts, env.mem);
            let state = match (reqs.is_empty(), failed, rule.lock) {
                (true, false, _) => OptionState::Open,
                (false, _, Lock::Hide) => OptionState::Hidden,
                _ => OptionState::Locked { reqs, failed },
            };
            OptionRow { value, rule: rule.id.clone(), idx: pick.rule, label: pick.response.line, check: rule.check.clone(), state }
        })
        .collect()
}
