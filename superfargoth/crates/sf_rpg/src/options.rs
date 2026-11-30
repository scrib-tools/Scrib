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
use crate::dialogue::{ConversationCtx, DialogueOutput, DialogueRules};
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

pub const PASSIVE_MAX: Def<u32> = def!(count "dialogue.passive.max" = 2)
    .range(0, 4)
    .unit(Unit::Count)
    .help("Skill interjections shown after one NPC line at most (0: none)")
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
    /// Skill interjections per line at most ([`PASSIVE_MAX`]'s live value).
    pub passive_max: u8,
}

impl<'a> OptionEnv<'a> {
    /// At [`MAX`]'s default.
    pub fn new(rules: &'a RuleDb, facts: &'a dyn Facts, mem: &'a dyn MemoryView, now: DialogueTick) -> Self {
        Self { rules, facts, mem, now, max: max_options(MAX.default_value()), checks: None, passive_max: passive_count(PASSIVE_MAX.default_value()) }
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

/// A count from [`PASSIVE_MAX`], clamped to a `Ranked` query's `u8` (0 allowed: none).
pub fn passive_count(max: u32) -> u8 {
    u8::try_from(max).unwrap_or(u8::MAX)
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

/// `passive.<concept>`: the passive query after a line of that concept (`passive.topic.<id>`,
/// `passive.greeting`, `passive.<named concept>`).
pub fn passive_concept(line: &Concept) -> RecordId {
    RecordId::from(match line {
        Concept::Topic(id) => format!("passive.topic.{}", id.as_str()),
        Concept::Greeting => "passive.greeting".to_owned(),
        Concept::Named(id) => format!("passive.{}", id.as_str()),
    })
}

/// What [`passives`] produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Passives {
    /// [`DialogueOutput::Interjection`]s, in rank order.
    pub out: Vec<DialogueOutput>,
    /// Rules the host reports to memory (`RuleFired`): their `once` and `cooldown` hold.
    pub fired: SmallVec<[RuleIdx; 2]>,
}

/// The player's skill interjections after an NPC line of concept `line` (dialogue-checks.md
/// "Passive interjections", Disco Elysium's passive checks): `passive.<concept>` `Ranked`, one
/// winner per `slot` (the skill's stat id), at most `env.passive_max`. Each is the player's own
/// thought in the skill's name (no voice, not the NPC's line). The session has no rule database, so
/// the host calls this after each NPC line; [`crate::DialogueSession::answer_check`] and
/// [`crate::DialogueSession::pick_option`] report their answer's concept for it.
pub fn passives(env: &OptionEnv<'_>, rules: &dyn DialogueRules, ctx: &ConversationCtx, line: &Concept) -> Passives {
    if env.passive_max == 0 {
        return Passives::default();
    }
    let q = Query::new(Concept::Named(passive_concept(line)), QueryCtx::from(ctx), env.now)
        .mode(Mode::Ranked { max: env.passive_max });
    let Selection::Picked(picks) = env.rules.select(&q, env.facts, env.mem) else { return Passives::default() };
    let mut out = Passives::default();
    for pick in picks {
        let rule = env.rules.rule(pick.rule);
        if pick.fire {
            out.fired.push(pick.rule);
        }
        let Some(l) = pick.response.line else { continue };
        let text = rules.render(ctx, &l.topic, &l.response);
        let skill = rule.slot.clone().unwrap_or_else(|| rule.id.clone());
        out.out.push(DialogueOutput::Interjection { skill, topic: l.topic, response: l.response, text });
    }
    out
}
