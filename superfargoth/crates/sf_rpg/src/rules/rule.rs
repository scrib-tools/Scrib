//! Rules: concept, criteria, priority, once/cooldown, response, memory writes
//! (dialogue-rules.md "Rules").

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use sf_records::RecordId;

use super::facts::{FactKey, FactResolver, FactSpec, FactTable, KeyError, MemScopeKind, sym};
use crate::recall::{FactRef, RecallVoice};

/// Pack lines that replace content lines.
// tunables: const (priority band, a data layout: dialogue-rules.md "Tunables" lists bands as const)
pub const PRIORITY_OVERRIDE: i32 = 1_000_000;
/// Framework default: pure Valve, specificity decides.
// tunables: const (priority band, a data layout: dialogue-rules.md "Tunables" lists bands as const)
pub const PRIORITY_CONTENT: i32 = 0;
/// Lines that speak only when nothing else matches.
// tunables: const (priority band, a data layout: dialogue-rules.md "Tunables" lists bands as const)
pub const PRIORITY_FALLBACK: i32 = -1_000_000;

/// What a query asks for. `Named` holds `bark.*`, `talk.*`, `reply.*` and pack concepts.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Concept {
    Topic(RecordId),
    Greeting,
    Named(RecordId),
}

impl Concept {
    /// `fnv1a64` of a variant tag byte and the id text: stable across builds and machines (the
    /// tie-break seed, "Selection" 4).
    pub fn stable_hash(&self) -> u64 {
        let (tag, text) = match self {
            Self::Topic(id) => (b'T', id.as_str()),
            Self::Greeting => (b'G', ""),
            Self::Named(id) => (b'N', id.as_str()),
        };
        let mut h = fnv1a64_step(FNV_OFFSET, tag);
        for b in text.bytes() {
            h = fnv1a64_step(h, b);
        }
        h
    }
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a64_step(h: u64, b: u8) -> u64 {
    (h ^ u64::from(b)).wrapping_mul(FNV_PRIME)
}

/// `fnv1a64` of `bytes` (the constants [`Concept::stable_hash`] uses): check ids in the roll seed
/// and `Id` facts in check memory (dialogue-checks.md "Checks").
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |h, b| fnv1a64_step(h, *b))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CmpOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

impl CmpOp {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "=" | "==" => Self::Eq,
            "!=" => Self::Ne,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            "<" => Self::Lt,
            "<=" => Self::Le,
            _ => return None,
        })
    }

    #[expect(clippy::float_cmp, reason = "criteria compare authored integers and exact values")]
    pub fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Self::Eq => a == b,
            Self::Ne => a != b,
            Self::Gt => a > b,
            Self::Ge => a >= b,
            Self::Lt => a < b,
            Self::Le => a <= b,
        }
    }
}

/// A criterion's test. Ints and floats compare as `f64`. Not serde: a [`FactKey`] is an index
/// into one load's [`FactTable`] (records hold the text form).
#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Cmp(CmpOp, f64),
    /// Compares with another fact read the same way (`"<key> <op> @<other>"`, DQ-41a).
    CmpFact(CmpOp, FactKey),
    Is(RecordId),
    IsNot(RecordId),
    Present,
    Absent,
}

/// What a criterion does when its fact is `Missing` (`Present`/`Absent` ignore it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissingIs {
    Pass,
    #[default]
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Criterion {
    pub key: FactKey,
    pub test: Test,
    pub on_missing: MissingIs,
    /// Specificity weight (1 by default).
    pub weight: u8,
    /// A failure here alone is a near miss (Morrowind's Info Refusal).
    pub soft: bool,
}

impl Criterion {
    pub fn new(key: FactKey, test: Test) -> Self {
        Self { key, test, on_missing: MissingIs::Fail, weight: 1, soft: false }
    }

    /// Parses the text form: `"<key> <op> <number>"`, `"<key> <op> @<other key>"`, `"<key> is <id>"`,
    /// `"<key> is not <id>"`, `"<key> present"`, `"<key> absent"`, then optional `?pass` / `?fail`
    /// and `^<weight>`.
    pub fn parse(text: &str, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<Self, RuleError> {
        let refuse = || RuleError::BadCriterion(text.to_owned());
        let mut toks: Vec<&str> = text.split_whitespace().collect();
        let mut on_missing = MissingIs::Fail;
        let mut weight = 1u8;
        while let Some(last) = toks.last() {
            if let Some(m) = last.strip_prefix('?') {
                on_missing = match m {
                    "pass" => MissingIs::Pass,
                    "fail" => MissingIs::Fail,
                    _ => return Err(refuse()),
                };
            } else if let Some(w) = last.strip_prefix('^') {
                weight = w.parse().map_err(|_| refuse())?;
            } else {
                break;
            }
            toks.pop();
        }
        let (&key, rest) = toks.split_first().ok_or_else(refuse)?;
        let parsed = match rest {
            ["present"] => Test::Present,
            ["absent"] => Test::Absent,
            ["is", "not", id] => Test::IsNot(RecordId::new(id)),
            ["is", id] => Test::Is(RecordId::new(id)),
            [op, v] => {
                let op = CmpOp::parse(op).ok_or_else(refuse)?;
                match v.strip_prefix('@') {
                    Some(other) => Test::CmpFact(op, table.intern(other, resolver)?),
                    None => Test::Cmp(op, v.parse().map_err(|_| refuse())?),
                }
            }
            _ => return Err(refuse()),
        };
        let key = table.intern(key, resolver)?;
        Ok(Self { key, test: parsed, on_missing, weight, soft: false })
    }
}

/// A line a rule says (`DialogueDb` topic + response).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LineRef {
    pub topic: RecordId,
    pub response: RecordId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FollowWho {
    Speaker,
    Listener,
}

/// A follow-up query (Valve `then`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FollowUp {
    pub concept: RecordId,
    pub delay_ticks: u32,
    pub who: FollowWho,
}

/// What the winning rule produces. Effects on other state belong to the line's commands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Response {
    pub line: Option<LineRef>,
    pub then: Option<FollowUp>,
    /// A quick-reply set (`reply.<set>`, DQ-39).
    pub replies: Option<RecordId>,
    /// A dialogue option set (`option.<set>`, DQ-41a).
    pub options: Option<RecordId>,
}

/// How an option whose `requires` fail is offered (dialogue-checks.md "Gates").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Lock {
    /// Listed, greyed, with what it needs and what the player has (Cyberpunk 2077).
    #[default]
    Show,
    /// Not listed until met (secrets).
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriteOp {
    Set(i64),
    Add(i64),
    Clear,
}

/// A `memory.*` write applied when the rule fires (DQ-23b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactWrite {
    pub key: FactKey,
    pub op: WriteOp,
    pub expires_ticks: Option<u32>,
}

/// What a rule's `once` marks (dialogue-recall.md "Per-fact once"): the rule, or the rule per
/// `event.fact` (each deed mentioned once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OncePer {
    #[default]
    Rule,
    Fact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cooldown {
    pub scope: MemScopeKind,
    pub ticks: u32,
}

/// One rule. `order` and `specificity` are set by [`super::RuleDbBuilder::insert`].
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// Stable across loads: memory and saves key on it.
    pub id: RecordId,
    pub concept: Concept,
    pub criteria: SmallVec<[Criterion; 6]>,
    pub priority: i32,
    pub order: u32,
    pub specificity: u32,
    pub once: Option<MemScopeKind>,
    pub once_per: OncePer,
    pub cooldown: Option<Cooldown>,
    /// Ranked queries: one winner per slot (quick replies).
    pub slot: Option<RecordId>,
    pub response: Response,
    pub writes: SmallVec<[FactWrite; 2]>,
    /// Option rules: whether the option is open (listing is `criteria`); never part of selection
    /// or specificity (DQ-41a).
    pub requires: SmallVec<[Criterion; 2]>,
    pub lock: Lock,
    /// The check this option rolls (DQ-41b).
    pub check: Option<RecordId>,
    /// Applied by the host after the line, in order (DQ-41c).
    pub effects: Vec<DialogueEffect>,
    /// Recall rules (`talk.recall.*`, `bark.recall.*`): what the line claims; the builder adds the
    /// hops criterion (dialogue-recall.md "Honest voice").
    pub voice: Option<RecallVoice>,
}

/// A consequence of an answer, as plain data the host applies (dialogue-checks.md "Outcomes and
/// effects"): rules never write outside `memory.*` themselves, as result scripts run on the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DialogueEffect {
    /// On the speaker toward the context player.
    Disposition(i32),
    /// A stat of the context player by id (the host makes its stat operation).
    Stat { stat: String, delta: i32 },
    /// A world or AI fact the host routes (key text, value).
    Fact { key: String, value: i64 },
    /// Gold to the context player (negative: taken).
    Gold(i64),
    /// Teaches the context player a topic or lead (dialogue-exchanges.md "Overhearing"); on an
    /// exchange line, once per player who hears it.
    Learn(RecordId),
    /// Pieces of an item to the context player (negative: taken).
    Item { item: RecordId, count: i64 },
    /// Brings a quest to a stage, up or down; `finish` ends it. The words that go into the journal are the host's.
    Stage {
        quest: RecordId,
        stage: i32,
        #[serde(default)]
        finish: bool,
    },
    /// Weather comes over the context player within `grow_minutes`, `radius_m` wide, and is gone after `minutes` of game time:
    /// `kind` names what the host's weather can put over one place.
    Weather { kind: RecordId, radius_m: u32, minutes: u32, grow_minutes: u32 },
    /// The weather of this kind that [`DialogueEffect::Weather`] brought goes.
    WeatherEnds(RecordId),
}

impl Rule {
    pub fn new(id: impl Into<RecordId>, concept: Concept) -> Self {
        Self {
            id: id.into(),
            concept,
            criteria: SmallVec::new(),
            priority: PRIORITY_CONTENT,
            order: 0,
            specificity: 0,
            once: None,
            once_per: OncePer::Rule,
            cooldown: None,
            slot: None,
            response: Response::default(),
            writes: SmallVec::new(),
            requires: SmallVec::new(),
            lock: Lock::Show,
            check: None,
            effects: Vec::new(),
            voice: None,
        }
    }

    /// The id `once` marks for a query carrying `fact` (`event.fact`): the rule id, or
    /// `<rule id>@<fact, hex>` for `once_per: fact`; `None` when a per-fact rule has no fact
    /// (it never matches then).
    pub fn once_mark(&self, fact: Option<FactRef>) -> Option<std::borrow::Cow<'_, RecordId>> {
        match self.once_per {
            OncePer::Rule => Some(std::borrow::Cow::Borrowed(&self.id)),
            OncePer::Fact => fact.map(|f| std::borrow::Cow::Owned(RecordId::new(&format!("{}@{:x}", self.id, f.0)))),
        }
    }

    /// Whether a pick of this rule must be reported to memory (`RuleFired`).
    pub fn writes_memory(&self) -> bool {
        self.once.is_some() || self.cooldown.is_some() || !self.writes.is_empty()
    }
}

/// Seconds to whole ticks at `tick_hz`, rounded up, at least one.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 1..=u32::MAX")]
pub fn secs_to_ticks(secs: f32, tick_hz: f32) -> u32 {
    (f64::from(secs.max(0.0)) * f64::from(tick_hz.max(0.0))).ceil().clamp(1.0, f64::from(u32::MAX)) as u32
}

/// A memory write in the data form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WriteDef {
    pub key: String,
    pub op: WriteOp,
    #[serde(default)]
    pub expires_s: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CooldownDef {
    pub scope: MemScopeKind,
    pub seconds: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowUpDef {
    pub concept: RecordId,
    #[serde(default)]
    pub delay_s: f32,
    pub who: FollowWho,
}

/// The record kind of a [`RuleDef`].
pub const RULE_RECORD: &str = "sf.dialogue.rule";

/// The `sf.dialogue.rule` record (RON through `sf_records` / `sf_mods`, mod-patchable by id):
/// criteria in text form, times in seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleDef {
    /// Left out in a record file: the loader fills in the record's own.
    #[serde(default = "no_id")]
    pub id: RecordId,
    pub concept: Concept,
    #[serde(default)]
    pub criteria: Vec<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub once: Option<MemScopeKind>,
    /// `Fact`: `once` marks each `event.fact` apart (recall, gossip).
    #[serde(default)]
    pub once_per: OncePer,
    #[serde(default)]
    pub cooldown: Option<CooldownDef>,
    #[serde(default)]
    pub slot: Option<RecordId>,
    #[serde(default)]
    pub line: Option<LineRef>,
    #[serde(default)]
    pub then: Option<FollowUpDef>,
    #[serde(default)]
    pub replies: Option<RecordId>,
    #[serde(default)]
    pub writes: Vec<WriteDef>,
    /// The option set this line offers (`option.<set>`).
    #[serde(default)]
    pub options: Option<RecordId>,
    /// Option rules: criteria (text form) that make the option open.
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub lock: Lock,
    #[serde(default)]
    pub check: Option<RecordId>,
    /// What the host applies after this rule's line, in order (an option's answer).
    #[serde(default)]
    pub effects: Vec<DialogueEffect>,
    /// Required on recall concepts: `Saw`, `Heard` or `Any`.
    #[serde(default)]
    pub voice: Option<RecallVoice>,
}

fn no_id() -> RecordId {
    RecordId::new("")
}

impl RuleDef {
    /// Compiles the record: interns keys, converts seconds to ticks, validates writes.
    pub fn compile(&self, table: &mut FactTable, resolver: &dyn FactResolver, tick_hz: f32) -> Result<Rule, RuleError> {
        if self.id.as_str().is_empty() {
            return Err(RuleError::NoId { concept: self.concept.clone() });
        }
        let mut rule = Rule::new(self.id.clone(), self.concept.clone());
        rule.priority = self.priority;
        rule.once = self.once;
        rule.once_per = self.once_per;
        rule.voice = self.voice;
        rule.cooldown = self.cooldown.as_ref().map(|c| Cooldown { scope: c.scope, ticks: secs_to_ticks(c.seconds, tick_hz) });
        rule.slot.clone_from(&self.slot);
        rule.response = Response {
            line: self.line.clone(),
            then: self.then.as_ref().map(|t| FollowUp {
                concept: t.concept.clone(),
                delay_ticks: if t.delay_s > 0.0 { secs_to_ticks(t.delay_s, tick_hz) } else { 0 },
                who: t.who,
            }),
            replies: self.replies.clone(),
            options: self.options.clone(),
        };
        for c in &self.criteria {
            rule.criteria.push(Criterion::parse(c, table, resolver)?);
        }
        for c in &self.requires {
            rule.requires.push(Criterion::parse(c, table, resolver)?);
        }
        rule.lock = self.lock;
        rule.check.clone_from(&self.check);
        rule.effects.clone_from(&self.effects);
        for w in &self.writes {
            let key = table.intern(&w.key, resolver)?;
            rule.writes.push(FactWrite { key, op: w.op, expires_ticks: w.expires_s.map(|s| secs_to_ticks(s, tick_hz)) });
        }
        Ok(rule)
    }
}

/// Why a rule was refused at load.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    #[error("a rule about {concept:?} has no `id`")]
    NoId { concept: Concept },
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error("criterion `{0}`: expected `<key> <op> <number>`, `<key> <op> @<key>`, `<key> is [not] <id>`, `present` or `absent`")]
    BadCriterion(String),
    #[error("condition `{0}`: expected criteria joined by `and`, `or`, `not` and parentheses")]
    BadCondition(String),
    #[error("rule `{rule}` writes `{key}`: rules write only `memory.*`")]
    WriteOutsideMemory { rule: RecordId, key: String },
    #[error("rule `{rule}`: unknown fact key {key}")]
    UnknownKey { rule: RecordId, key: u32 },
    #[error("chat rule `{rule}`: {why}")]
    Chat { rule: RecordId, why: &'static str },
    #[error("recall rule `{rule}` declares no `voice` (saw, heard or any)")]
    RecallVoice { rule: RecordId },
}

/// Store-order class: speaker id tests, then event facts, then the rest, soft last.
pub(crate) fn criterion_class(c: &Criterion, spec: &FactSpec) -> u8 {
    if c.soft {
        3
    } else if matches!(c.test, Test::Is(_)) && matches!(spec, FactSpec::Speaker(p) if p.head == sym::ID && p.arg.is_none()) {
        0
    } else if spec.is_event() {
        1
    } else {
        2
    }
}
