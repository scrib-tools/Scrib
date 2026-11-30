//! Recall: NPCs talk about what they know of the player (dialogue-recall.md, DQ-49b).
//!
//! What a speaker knows comes through one seam, [`RecallSource`] (`sf_ai`'s memory implements it,
//! DQ-49a), as [`KnownView`]s. Rules read one fact through `speaker.knows.<kind>[.<detail>]`
//! ([`knows_fact`], routed by [`crate::rules::Facts::knows`] with the query's `event.fact`), on
//! the concepts `talk.recall.<kind>` and `bark.recall.<kind>`. Every rule on them declares a
//! [`RecallVoice`]: the builder adds the hops criterion, so a speaker never says it saw what it
//! only heard. Line text may use `{place}`, `{when}`, `{teller}`, `{value}` ([`expand`],
//! checked at load by [`check_text`]). Bevy-free.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use sf_records::RecordId;

use std::collections::BTreeSet;

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::ids::{ActorKey, PlayerKey};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactKey, FactPath, FactTable, FactValue, Facts, Pick, Query, QueryCtx, RuleDb, RuleFired,
    RuleIdx, Selection, event, secs_to_ticks,
};

/// Recall concepts said as the greeting: `talk.recall.<kind>`.
pub const TALK_RECALL: &str = "talk.recall.";
/// Recall concepts said on first sight: `bark.recall.<kind>`.
pub const BARK_RECALL: &str = "bark.recall.";
/// Exchange gossip (dialogue-exchanges.md): queried with `event.fact` like recall.
pub const CHAT_GOSSIP: &str = "chat.gossip";
/// The first-sight cue a bark host tries recall on (AI sends it, ai.md AI30).
pub const GREET_CONCEPT: &str = "bark.greet";

pub const ON: Def<bool> = def!(bool "dialogue.recall.on" = true)
    .help("NPCs bring up what they know of the player (Classic preset: false, Morrowind has no recall)")
    .source(Source::Reference("dialogue-recall.md; KCD reputation per town, Watch Dogs: Legion memories"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const GAP_S: Def<f32> = def!(float "dialogue.recall.gap_s" = 300.0)
    .range(0.0, 7200.0)
    .unit(Unit::Seconds)
    .help("One recall per meeting: after a recall the same speaker recalls nothing to that player for this long")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_CANDIDATES: Def<u32> = def!(count "dialogue.recall.max_candidates" = 4)
    .range(1, 16)
    .unit(Unit::Count)
    .help("Known facts tried per recall, one rule query each (cost bound)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The recall tunables in ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecallParams {
    pub on: bool,
    pub gap_ticks: u32,
    pub max_candidates: u32,
}

impl RecallParams {
    pub fn new(on: bool, gap_s: f32, max_candidates: u32, tick_hz: f32) -> Self {
        Self { on, gap_ticks: secs_to_ticks(gap_s, tick_hz), max_candidates }
    }

    pub fn defaults(tick_hz: f32) -> Self {
        Self::new(ON.default_value(), GAP_S.default_value(), MAX_CANDIDATES.default_value(), tick_hz)
    }
}

/// What a recall try reads: the memory seam, the params, the rules and the host's facts.
pub struct RecallEnv<'a> {
    pub source: &'a dyn RecallSource,
    pub params: RecallParams,
    pub db: &'a RuleDb,
    pub facts: &'a dyn Facts,
}

/// A recall line picked for one known fact.
#[derive(Clone, Debug, PartialEq)]
pub struct RecallPick {
    /// `talk.recall.<kind>` or `bark.recall.<kind>`.
    pub concept: RecordId,
    pub pick: Pick,
    pub known: KnownView,
    /// Already applied to the memory (once, cooldown, writes), for `RuleFired` listeners.
    pub fired: Option<RuleFired>,
}

/// One recall try.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecallTry {
    pub pick: Option<RecallPick>,
    /// Rule queries run.
    pub queries: u32,
    /// Stopped because `can_query` refused (the bark budget): try again next tick.
    pub out_of_budget: bool,
}

/// Tries `<prefix><kind>` for the speaker's known facts about the context player, best first, at
/// most `max_candidates`, each with `event.fact`, `event.hops` and (when known) `event.teller` = 1
/// plus `context`; the first winner is the pick. A pick is committed: its rule fires and the
/// meeting cap starts. No query at all when recall is off, the speaker or facts are missing, or
/// the meeting cap is live. `can_query` is asked before each query (the bark budget).
pub fn pick(
    prefix: &str,
    ctx: &QueryCtx,
    now: DialogueTick,
    context: &[(FactKey, FactValue)],
    env: &RecallEnv<'_>,
    mem: &mut DialogueMemory,
    can_query: &mut dyn FnMut() -> bool,
) -> RecallTry {
    let mut out = RecallTry::default();
    let Some(speaker) = ctx.speaker.filter(|_| env.params.on) else { return out };
    let player = mem.player_key(ctx.player);
    if mem.recall_live(speaker, player, now) {
        return out;
    }
    let mut known = SmallVec::new();
    env.source.known_about(speaker, player, &mut known);
    known.truncate(usize::try_from(env.params.max_candidates).unwrap_or(usize::MAX));
    for k in known {
        if !can_query() {
            out.out_of_budget = true;
            return out;
        }
        out.queries += 1;
        let concept = RecordId::new(&format!("{prefix}{}", k.kind));
        let mut q = Query::new(Concept::Named(concept.clone()), ctx.clone(), now);
        q.event.extend(context.iter().cloned());
        q.event.push((event::FACT, k.fact.to_value()));
        q.event.push((event::HOPS, FactValue::Int(i64::from(k.hops))));
        if k.teller.is_some() {
            q.event.push((event::TELLER, FactValue::Int(1)));
        }
        let Selection::Picked(picks) = env.db.select(&q, env.facts, mem) else { continue };
        let Some(pick) = picks.into_iter().next() else { continue };
        let fired = pick.fire.then(|| {
            let f = RuleFired { rule: pick.rule, ctx: ctx.clone(), tick: now, fact: pick.fact };
            mem.fire(env.db, &f);
            f
        });
        mem.mark_recall(speaker, player, env.params.gap_ticks, now);
        out.pick = Some(RecallPick { concept, pick, known: k, fired });
        return out;
    }
    out
}

/// What a greeting shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Greeting {
    Rule(Pick),
    Recall(Box<RecallPick>),
}

/// The greeting order (Modern): a winner that does not yield (`RuleDb::yields_to_recall` false,
/// or a result script) is shown; otherwise a recall pick if `recall` finds one, else the winner.
pub fn greeting(winner: Option<Pick>, yields: bool, recall: impl FnOnce() -> RecallTry) -> Option<Greeting> {
    if winner.is_some() && !yields {
        return winner.map(Greeting::Rule);
    }
    match recall().pick {
        Some(p) => Some(Greeting::Recall(Box::new(p))),
        None => winner.map(Greeting::Rule),
    }
}

/// A recall content gap (load log, never fatal).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecallIssue {
    /// A shareable kind with no `talk.recall.<kind>` rule and not listed silent.
    NoLines { kind: RecordId },
    /// A recall rule names a kind the pack does not define.
    UnknownKind { rule: RecordId, kind: RecordId },
}

/// Checks recall content against the pack's fact kinds `(id, shareable)` (voices are checked at
/// load by the builder).
pub fn validate(kinds: &[(RecordId, bool)], db: &RuleDb, silent: &BTreeSet<RecordId>) -> Vec<RecallIssue> {
    let mut issues = Vec::new();
    let mut spoken: BTreeSet<RecordId> = BTreeSet::new();
    for i in 0..db.len() {
        let rule = db.rule(RuleIdx(u32::try_from(i).unwrap_or(u32::MAX)));
        let Concept::Named(c) = &rule.concept else { continue };
        let Some(kind) = recall_kind(c.as_str()) else { continue };
        let kind = RecordId::new(kind);
        if !kinds.iter().any(|(k, _)| *k == kind) {
            issues.push(RecallIssue::UnknownKind { rule: rule.id.clone(), kind });
        } else if c.as_str().starts_with(TALK_RECALL) {
            spoken.insert(kind);
        }
    }
    for (kind, shareable) in kinds {
        if *shareable && !spoken.contains(kind) && !silent.contains(kind) {
            issues.push(RecallIssue::NoLines { kind: kind.clone() });
        }
    }
    issues
}

/// The memory owner's fact id (`sf_ai` `FactId`). `event.fact` carries it as `FactValue::Int`,
/// bit for bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FactRef(pub u64);

impl FactRef {
    /// The `event.fact` value.
    pub fn to_value(self) -> FactValue {
        FactValue::Int(i64::from_ne_bytes(self.0.to_ne_bytes()))
    }

    /// From an `event.fact` value (`Int` only).
    pub fn from_value(v: &FactValue) -> Option<Self> {
        match v {
            FactValue::Int(i) => Some(Self(u64::from_ne_bytes(i.to_ne_bytes()))),
            _ => None,
        }
    }
}

/// The query's `event.fact`, if it carries one.
pub fn event_fact(q: &Query) -> Option<FactRef> {
    q.event.iter().find(|(k, _)| *k == event::FACT).and_then(|(_, v)| FactRef::from_value(v))
}

/// What a recall line claims: `Saw` needs `hops == 0`, `Heard` `hops >= 1`, `Any` neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecallVoice {
    Saw,
    Heard,
    Any,
}

/// One holder's view of one fact about the player: data, replicated with a line that uses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownView {
    pub fact: FactRef,
    /// The fact kind id (`sf.ai.fact_kind`).
    pub kind: RecordId,
    /// 0 = witnessed.
    pub hops: u8,
    /// q8 confidence, 255 = certain.
    pub conf: u8,
    /// Whole game days since the deed.
    pub age_days: u32,
    /// The value as heard (a bounty, a count).
    pub value: i32,
    /// Who told it (a boast: `ActorKey::player`); `None`: witnessed, or told by a script or quest.
    pub teller: Option<ActorKey>,
    /// The settlement where it happened.
    pub place: Option<RecordId>,
}

/// The memory seam (`sf_ai` implements it, DQ-49a).
pub trait RecallSource {
    /// `holder`'s live (not retracted, not forgotten) facts whose subject is `player`, best
    /// first (salience x confidence, then fact id), at most `out`'s inline capacity.
    fn known_about(&self, holder: ActorKey, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>);
    /// The player's own live deeds (subject = player), for `Tell` (DQ-51).
    fn deeds_of(&self, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>);
}

/// Which field of the read fact `speaker.knows.<kind>[.<detail>]` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KnowsDetail {
    /// Also the key with no detail.
    Conf,
    Hops,
    AgeDays,
    Value,
    Teller,
    Place,
}

impl KnowsDetail {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "conf" => Self::Conf,
            "hops" => Self::Hops,
            "age_days" => Self::AgeDays,
            "value" => Self::Value,
            "teller" => Self::Teller,
            "place" => Self::Place,
            _ => return None,
        })
    }
}

/// A parsed `speaker.knows.*` key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KnowsKey {
    pub kind: RecordId,
    pub detail: KnowsDetail,
}

impl KnowsKey {
    /// From a `knows` path: `<kind>` alone or `<kind>.<detail>`. A last segment that is no
    /// detail belongs to a dotted kind id (`speaker.knows.my.theft` is kind `my.theft`). `None`
    /// for a bare `speaker.knows`.
    pub fn parse(path: &FactPath, table: &FactTable) -> Option<Self> {
        let arg = path.arg.as_ref()?;
        let Some(tail) = path.tail else { return Some(Self { kind: arg.clone(), detail: KnowsDetail::Conf }) };
        let text = table.sym_text(tail);
        Some(match KnowsDetail::parse(text) {
            Some(detail) => Self { kind: arg.clone(), detail },
            None => Self { kind: RecordId::new(&format!("{arg}.{text}")), detail: KnowsDetail::Conf },
        })
    }
}

/// Answers `speaker.knows.<kind>[.<detail>]` for the host's [`crate::rules::Facts::knows`]: the
/// fact `event.fact` names when the speaker holds it and it is of `<kind>`, else the speaker's
/// best fact of `<kind>`; none: `Missing`. `teller` is the teller's base record (`base_of`),
/// `Missing` for none or a player; `place` `Missing` when unknown.
pub fn knows_fact(
    source: &dyn RecallSource,
    holder: ActorKey,
    player: PlayerKey,
    key: &KnowsKey,
    fact: Option<FactRef>,
    base_of: &dyn Fn(ActorKey) -> Option<RecordId>,
) -> FactValue {
    let mut known = SmallVec::new();
    source.known_about(holder, player, &mut known);
    let of_kind = |k: &&KnownView| k.kind == key.kind;
    let hit = fact.and_then(|f| known.iter().filter(of_kind).find(|k| k.fact == f)).or_else(|| known.iter().find(of_kind));
    let Some(k) = hit else { return FactValue::Missing };
    match key.detail {
        KnowsDetail::Conf => FactValue::Int(i64::from(k.conf)),
        KnowsDetail::Hops => FactValue::Int(i64::from(k.hops)),
        KnowsDetail::AgeDays => FactValue::Int(i64::from(k.age_days)),
        KnowsDetail::Value => FactValue::Int(i64::from(k.value)),
        KnowsDetail::Teller => {
            k.teller.filter(|t| !t.is_player()).and_then(base_of).map_or(FactValue::Missing, FactValue::Id)
        }
        KnowsDetail::Place => k.place.clone().map_or(FactValue::Missing, FactValue::Id),
    }
}

/// The recall kind of a concept id (`talk.recall.<kind>` or `bark.recall.<kind>`).
pub fn recall_kind(concept: &str) -> Option<&str> {
    concept.strip_prefix(TALK_RECALL).or_else(|| concept.strip_prefix(BARK_RECALL)).filter(|k| !k.is_empty())
}

/// Names for line arguments (the adapter's words).
pub trait RecallNames {
    /// A settlement's display name.
    fn place(&self, place: &RecordId) -> String;
    /// An actor's display name (a player's too).
    fn actor(&self, actor: ActorKey) -> String;
    /// An age in words ("today", "yesterday", "a few days ago").
    fn when(&self, age_days: u32) -> String;
    /// An unknown teller or place.
    fn someone(&self) -> String;
}

/// The line arguments a recall line may use.
pub const MACROS: [&str; 4] = ["place", "when", "teller", "value"];

/// Why a recall line's text was refused at load.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MacroError {
    #[error("unknown argument `{{{0}}}` (known: place, when, teller, value)")]
    Unknown(String),
    #[error("unclosed `{{`")]
    Unclosed,
    #[error("`{{teller}}` in a `saw` line: a witness has no teller")]
    TellerInSaw,
}

/// The `{name}` tokens of `text`, in order, as (byte range of the token, name).
fn tokens(text: &str) -> impl Iterator<Item = Result<(std::ops::Range<usize>, &str), MacroError>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let open = at + text[at..].find('{')?;
        let Some(len) = text[open + 1..].find('}') else {
            at = text.len();
            return Some(Err(MacroError::Unclosed));
        };
        let close = open + 1 + len;
        at = close + 1;
        Some(Ok((open..close + 1, &text[open + 1..close])))
    })
}

/// Checks a recall line's text: every `{name}` known and closed, no `{teller}` in a `saw` line.
pub fn check_text(text: &str, voice: RecallVoice) -> Result<(), MacroError> {
    for t in tokens(text) {
        let (_, name) = t?;
        if !MACROS.contains(&name) {
            return Err(MacroError::Unknown(name.to_owned()));
        }
        if name == "teller" && voice == RecallVoice::Saw {
            return Err(MacroError::TellerInSaw);
        }
    }
    Ok(())
}

/// Expands a recall line's arguments from the picked fact (after the adapter's `render`, only for
/// lines picked through recall). Unknown tokens stay as written (refused at load).
pub fn expand(text: &str, known: &KnownView, names: &dyn RecallNames) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut at = 0;
    for (range, name) in tokens(text).map_while(Result::ok) {
        out.push_str(&text[at..range.start]);
        match name {
            "place" => out.push_str(&known.place.as_ref().map_or_else(|| names.someone(), |p| names.place(p))),
            "when" => out.push_str(&names.when(known.age_days)),
            "teller" => out.push_str(&known.teller.map_or_else(|| names.someone(), |t| names.actor(t))),
            "value" => out.push_str(&known.value.to_string()),
            _ => out.push_str(&text[range.clone()]),
        }
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}
