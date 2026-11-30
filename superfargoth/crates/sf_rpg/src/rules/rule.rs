//! Rules: concept, criteria, priority, once/cooldown, response, memory writes
//! (dialogue-rules.md "Rules").

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use sf_records::RecordId;

use super::facts::{FactKey, FactResolver, FactSpec, FactTable, KeyError, MemScopeKind, sym};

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

/// A criterion's test. Ints and floats compare as `f64`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Test {
    Cmp(CmpOp, f64),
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

    /// Parses the text form: `"<key> <op> <number>"`, `"<key> is <id>"`, `"<key> is not <id>"`,
    /// `"<key> present"`, `"<key> absent"`, then optional `?pass` / `?fail` and `^<weight>`.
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
            [op, v] => Test::Cmp(CmpOp::parse(op).ok_or_else(refuse)?, v.parse().map_err(|_| refuse())?),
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
    pub cooldown: Option<Cooldown>,
    /// Ranked queries: one winner per slot (quick replies).
    pub slot: Option<RecordId>,
    pub response: Response,
    pub writes: SmallVec<[FactWrite; 2]>,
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
            cooldown: None,
            slot: None,
            response: Response::default(),
            writes: SmallVec::new(),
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

/// The `sf.dialogue.rule` record (RON through `sf_records` / `sf_mods`, mod-patchable by id):
/// criteria in text form, times in seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleDef {
    pub id: RecordId,
    pub concept: Concept,
    #[serde(default)]
    pub criteria: Vec<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub once: Option<MemScopeKind>,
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
}

impl RuleDef {
    /// Compiles the record: interns keys, converts seconds to ticks, validates writes.
    pub fn compile(&self, table: &mut FactTable, resolver: &dyn FactResolver, tick_hz: f32) -> Result<Rule, RuleError> {
        let mut rule = Rule::new(self.id.clone(), self.concept.clone());
        rule.priority = self.priority;
        rule.once = self.once;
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
        };
        for c in &self.criteria {
            rule.criteria.push(Criterion::parse(c, table, resolver)?);
        }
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
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error("criterion `{0}`: expected `<key> <op> <number>`, `<key> is [not] <id>`, `present` or `absent`")]
    BadCriterion(String),
    #[error("rule `{rule}` writes `{key}`: rules write only `memory.*`")]
    WriteOutsideMemory { rule: RecordId, key: String },
    #[error("rule `{rule}`: unknown fact key {key}")]
    UnknownKey { rule: RecordId, key: u32 },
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
