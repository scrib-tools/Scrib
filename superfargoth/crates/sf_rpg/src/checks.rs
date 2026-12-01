//! Dialogue checks (dialogue-checks.md "Checks", DQ-41b): a stat against a difficulty, resolved on
//! the host through the adapter's [`CheckRules`] (the framework default is [`D20Rules`], the d20
//! system's ability check [1]); [`odds`] counts the faces the same `pass` accepts, so the shown
//! number is the real one. The roll is seeded without the tick ([`roll`]): reloading and trying
//! again gives the same result (owner answer 6), and only a new attempt rolls anew.
//!
//! A try is remembered in the player's dialogue memory per speaker ([`check_key`], fixed point,
//! no expiry) through [`DialogueMemory::record_check`]; [`lock`] reads it back: a passed check is
//! spent, a failed one stays locked until its [`RetryRule`] reopens it (the stat rose, a listed
//! fact changed). Disco Elysium's white checks reopen on a raised skill the same way [2].
//!
//! [1]: d20 SRD 5.1, "Using Ability Scores": modifier = floor((score - 10) / 2), d20 + modifier >= DC.
//! [2]: research `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §2.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use sf_records::RecordId;

use crate::ids::{ActorKey, PlayerId, PlayerKey};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactKey, FactResolver, FactTable, FactValue, Facts, KeyError, MemScope,
    MemoryChanged, MemoryView, Query, QueryCtx, RuleDb, fnv1a64, splitmix64,
};

/// The record kind of [`CheckDef`] (RON through `sf_records` / `sf_mods`, mod-patchable by id).
pub const CHECK_RECORD: &str = "sf.dialogue.check";

/// Check memory stores numbers as `round(v * FIXED_SCALE)`.
// tunables: const (a format: the fixed-point scale of check memory, dialogue-checks.md "Tunables")
pub const FIXED_SCALE: f64 = 1000.0;

/// Odds are in permille.
// tunables: const (a unit: permille)
pub const PERMILLE: u64 = 1000;

/// "CHECK" in ASCII: keeps the check stream apart from other `splitmix64` users.
// tunables: const (seed salt, dialogue-checks.md "Tunables")
const SALT: u64 = 0x0043_4845_434B;

/// The d20 system's die [1].
// tunables: const (the d20 system's die, dialogue-checks.md "Tunables")
pub const D20_FACES: u32 = 20;

/// The ability score whose modifier is 0 [1].
// tunables: const (the d20 modifier formula, dialogue-checks.md "Tunables")
const D20_MOD_BASE: f64 = 10.0;

/// How a check resolves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CheckMode {
    /// A die roll plus the stat's modifier against the difficulty.
    Roll,
    /// The stat alone against the difficulty (no die).
    Score,
}

/// When a failed check may be tried again (record form).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Retry {
    Never,
    /// Once the stat rose, or any listed fact (key text) changed since the try.
    OnChange {
        #[serde(default)]
        facts: Vec<String>,
    },
    Always,
}

impl Default for Retry {
    fn default() -> Self {
        Self::OnChange { facts: Vec::new() }
    }
}

/// The `sf.dialogue.check` record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckDef {
    pub id: RecordId,
    /// Fact key text, e.g. `player.stat.speechcraft`.
    pub stat: String,
    pub dc: i32,
    pub mode: CheckMode,
    #[serde(default)]
    pub retry: Retry,
    /// "One chance": shown marked; forces [`Retry::Never`].
    #[serde(default)]
    pub critical: bool,
}

/// [`Retry`] compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RetryRule {
    Never,
    OnChange(SmallVec<[FactKey; 2]>),
    Always,
}

/// What a [`CheckRules`] formula sees: no record, so an adapter formula with no check record
/// (persuasion) needs no dummy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckSpec {
    pub dc: i32,
    pub mode: CheckMode,
}

/// A compiled check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub id: RecordId,
    pub stat: FactKey,
    pub spec: CheckSpec,
    pub retry: RetryRule,
    pub critical: bool,
}

impl CheckDef {
    /// Interns `stat` and the `OnChange` keys like [`crate::rules::RuleDef::compile`] (the
    /// builder's table, so the rule database reads them).
    pub fn compile(&self, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<Check, KeyError> {
        let stat = table.intern(&self.stat, resolver)?;
        let retry = match &self.retry {
            _ if self.critical => RetryRule::Never,
            Retry::Never => RetryRule::Never,
            Retry::Always => RetryRule::Always,
            Retry::OnChange { facts } => {
                RetryRule::OnChange(facts.iter().map(|f| table.intern(f, resolver)).collect::<Result<_, _>>()?)
            }
        };
        Ok(Check {
            id: self.id.clone(),
            stat,
            spec: CheckSpec { dc: self.dc, mode: self.mode },
            retry,
            critical: self.critical,
        })
    }
}

/// Checks by id (a later record with the same id replaces the earlier: mod patches).
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct CheckDb {
    checks: HashMap<RecordId, Check>,
}

impl CheckDb {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `check`; `true` when it replaced one with the same id.
    pub fn insert(&mut self, check: Check) -> bool {
        self.checks.insert(check.id.clone(), check).is_some()
    }

    /// Compiles and inserts a record.
    pub fn insert_def(&mut self, def: &CheckDef, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<bool, KeyError> {
        Ok(self.insert(def.compile(table, resolver)?))
    }

    pub fn get(&self, id: &RecordId) -> Option<&Check> {
        self.checks.get(id)
    }

    pub fn len(&self) -> usize {
        self.checks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.checks.is_empty()
    }
}

/// The adapter's check formula (Morrowind: its percentile skill checks and persuasion, DQ-43a).
pub trait CheckRules {
    /// Die faces (`Score`: 1).
    fn faces(&self, spec: CheckSpec) -> u32;
    /// Outcome and margin for `roll` in `0..faces`.
    fn pass(&self, spec: CheckSpec, stat: f64, roll: u32) -> (bool, i32);
    /// A per-game seed part, if the game has one (a new game then meets new rolls).
    fn salt(&self) -> u64 {
        0
    }
}

/// The framework default, for stats on an ability-score scale (1-30) [1]: d20 + floor((stat -
/// 10) / 2) >= dc, a natural 20 passes and a natural 1 fails; margin = total - dc. `Score`: stat
/// >= dc, margin = floor(stat) - dc. Another stat scale brings its own [`CheckRules`].
#[derive(Clone, Copy, Debug, Default)]
pub struct D20Rules;

impl CheckRules for D20Rules {
    fn faces(&self, spec: CheckSpec) -> u32 {
        match spec.mode {
            CheckMode::Roll => D20_FACES,
            CheckMode::Score => 1,
        }
    }

    fn pass(&self, spec: CheckSpec, stat: f64, roll: u32) -> (bool, i32) {
        match spec.mode {
            CheckMode::Score => (stat >= f64::from(spec.dc), whole(stat).saturating_sub(spec.dc)),
            CheckMode::Roll => {
                let die = roll.saturating_add(1);
                let total = i32::try_from(die).unwrap_or(i32::MAX).saturating_add(whole((stat - D20_MOD_BASE) / 2.0));
                let passed = die == D20_FACES || (die != 1 && total >= spec.dc);
                (passed, total.saturating_sub(spec.dc))
            }
        }
    }
}

/// `floor(v)` as an `i32`, saturating.
#[expect(clippy::cast_possible_truncation, reason = "float to int `as` saturates; stats are far inside i32")]
fn whole(v: f64) -> i32 {
    v.floor() as i32
}

/// Chance to pass in permille: the faces `rules.pass` accepts * 1000 / faces.
pub fn odds(rules: &dyn CheckRules, spec: CheckSpec, stat: f64) -> u32 {
    let faces = rules.faces(spec).max(1);
    let passing = u64::try_from((0..faces).filter(|r| rules.pass(spec, stat, *r).0).count()).unwrap_or(u64::MAX);
    u32::try_from(passing * PERMILLE / u64::from(faces)).unwrap_or(u32::MAX)
}

fn halves(v: u128) -> [u64; 2] {
    let lo = u64::try_from(v & u128::from(u64::MAX)).unwrap_or(0);
    let hi = u64::try_from(v >> 64).unwrap_or(0);
    [lo, hi]
}

/// The roll of `player`'s `attempt`-th try (0 = first) of `check` with `speaker`, in `0..faces`:
/// `splitmix64` folded over the salt, `rules.salt()`, both keys, `fnv1a64(check id)` and the
/// attempt. No tick and no RNG state: the same try always rolls the same.
pub fn roll(rules: &dyn CheckRules, spec: CheckSpec, player: PlayerKey, speaker: ActorKey, check: &RecordId, attempt: u32) -> u32 {
    let [p0, p1] = halves(player.0);
    let [s0, s1] = halves(speaker.0);
    let words = [rules.salt(), p0, p1, s0, s1, fnv1a64(check.as_str().as_bytes()), u64::from(attempt)];
    let h = words.iter().fold(SALT, |h, w| splitmix64(h ^ w));
    u32::try_from(h % u64::from(rules.faces(spec).max(1))).unwrap_or(0)
}

/// A number in check memory's fixed point.
#[expect(clippy::cast_possible_truncation, reason = "float to int `as` saturates; facts are far inside i64")]
pub fn fixed(v: f64) -> i64 {
    (v * FIXED_SCALE).round() as i64
}

/// A fact as check memory stores it: numbers in fixed point, an id as `fnv1a64` of its text,
/// `Missing` as no value.
pub fn encode(v: &FactValue) -> Option<i64> {
    match v {
        FactValue::Missing => None,
        FactValue::Id(id) => Some(i64::from_le_bytes(fnv1a64(id.as_str().as_bytes()).to_le_bytes())),
        FactValue::Int(_) | FactValue::Float(_) => v.number().map(fixed),
    }
}

/// The player-scope memory name of one field of a check tried with `speaker`:
/// `check.<id>.<speaker as 32 hex digits>.<field>`.
pub fn check_key(check: &RecordId, speaker: ActorKey, field: &str) -> String {
    format!("check.{}.{:032x}.{field}", check.as_str(), speaker.0)
}

/// One try, as [`DialogueMemory::record_check`] writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckMark {
    pub check: RecordId,
    pub speaker: ActorKey,
    pub passed: bool,
    /// The tested stat at the try, fixed point.
    pub stat_at: i64,
    /// Each `OnChange` fact at the try ([`encode`]).
    pub facts: SmallVec<[Option<i64>; 2]>,
}

/// A check's last try, read back from memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckMemo {
    pub passed: bool,
    pub attempts: u32,
    pub stat_at: Option<i64>,
    pub facts: SmallVec<[Option<i64>; 2]>,
}

/// The last try of `check` by `player` with `speaker`, if any.
pub fn recalled(check: &Check, mem: &dyn MemoryView, player: PlayerId, speaker: ActorKey, now: DialogueTick) -> Option<CheckMemo> {
    let read = |field: &str| match mem.fact(MemScope::Player(player), &check_key(&check.id, speaker, field), now) {
        FactValue::Int(v) => Some(v),
        _ => None,
    };
    let result = read("result")?;
    let listed = match &check.retry {
        RetryRule::OnChange(keys) => keys.len(),
        RetryRule::Never | RetryRule::Always => 0,
    };
    Some(CheckMemo {
        passed: result > 0,
        attempts: read("attempts").and_then(|a| u32::try_from(a).ok()).unwrap_or(0),
        stat_at: read("stat_at"),
        facts: (0..listed).map(|i| read(&format!("f{i}"))).collect(),
    })
}

/// Whether a check may be tried now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckLock {
    /// Never tried, or reopened.
    Ready,
    /// Passed: its option leaves the list (as `once`).
    Spent,
    /// Failed and not reopened: its option shows `Locked { failed: true }`.
    Failed,
}

fn read_query(check: &Check, ctx: &QueryCtx, now: DialogueTick) -> Query {
    Query::new(Concept::Named(check.id.clone()), ctx.clone(), now)
}

/// The retry lock for `ctx`'s player and speaker (no speaker: `Ready`). `OnChange` reopens when
/// the stat is now above the tried one or a listed fact differs from its value at the try, both
/// in fixed point; `Never` and `critical` never reopen; `Always` reopens at once.
pub fn lock(check: &Check, db: &RuleDb, facts: &dyn Facts, mem: &dyn MemoryView, ctx: &QueryCtx, now: DialogueTick) -> CheckLock {
    let Some(speaker) = ctx.speaker else { return CheckLock::Ready };
    let Some(memo) = recalled(check, mem, ctx.player, speaker, now) else { return CheckLock::Ready };
    if memo.passed {
        return CheckLock::Spent;
    }
    let reopened = match &check.retry {
        _ if check.critical => false,
        RetryRule::Never => false,
        RetryRule::Always => true,
        RetryRule::OnChange(keys) => {
            let q = read_query(check, ctx, now);
            let stat = db.read_fact(check.stat, &q, facts, mem).number().map(fixed);
            stat.zip(memo.stat_at).is_some_and(|(now, at)| now > at)
                || keys.iter().enumerate().any(|(i, k)| encode(&db.read_fact(*k, &q, facts, mem)) != memo.facts.get(i).copied().flatten())
        }
    };
    if reopened { CheckLock::Ready } else { CheckLock::Failed }
}

/// `check.<id>.pass` or `check.<id>.fail`: the concept that answers a try (DQ-41c).
pub fn outcome_concept(check: &RecordId, passed: bool) -> RecordId {
    RecordId::from(format!("check.{}.{}", check.as_str(), if passed { "pass" } else { "fail" }))
}

/// Why a check could not be tried.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CheckError {
    #[error("check `{0}`: no speaker to try it with")]
    NoSpeaker(RecordId),
    #[error("check `{0}`: its stat is not a number")]
    NoStat(RecordId),
    #[error("check `{0}`: locked ({1:?})")]
    Locked(RecordId, CheckLock),
    #[error("check `{0}`: no such check")]
    Unknown(RecordId),
}

/// A resolved try.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckTry {
    pub check: RecordId,
    pub passed: bool,
    pub margin: i32,
    pub roll: u32,
    /// 0 = the first try.
    pub attempt: u32,
    /// The odds shown before the try (permille).
    pub odds: u32,
    pub changed: MemoryChanged,
}

/// Tries `check` for `ctx`'s player with its speaker on the host: refused unless [`lock`] is
/// `Ready`; rolls ([`roll`], attempt = tries so far), resolves through `rules`, records it.
pub fn resolve(
    check: &Check,
    rules: &dyn CheckRules,
    db: &RuleDb,
    facts: &dyn Facts,
    mem: &mut DialogueMemory,
    ctx: &QueryCtx,
    now: DialogueTick,
) -> Result<CheckTry, CheckError> {
    let speaker = ctx.speaker.ok_or_else(|| CheckError::NoSpeaker(check.id.clone()))?;
    match lock(check, db, facts, mem, ctx, now) {
        CheckLock::Ready => {}
        l => return Err(CheckError::Locked(check.id.clone(), l)),
    }
    let q = read_query(check, ctx, now);
    let stat = db.read_fact(check.stat, &q, facts, mem).number().ok_or_else(|| CheckError::NoStat(check.id.clone()))?;
    let attempt = recalled(check, mem, ctx.player, speaker, now).map_or(0, |m| m.attempts);
    let r = roll(rules, check.spec, mem.player_key(ctx.player), speaker, &check.id, attempt);
    let (passed, margin) = rules.pass(check.spec, stat, r);
    let facts_at = match &check.retry {
        RetryRule::OnChange(keys) => keys.iter().map(|k| encode(&db.read_fact(*k, &q, facts, mem))).collect(),
        RetryRule::Never | RetryRule::Always => SmallVec::new(),
    };
    let mark = CheckMark { check: check.id.clone(), speaker, passed, stat_at: fixed(stat), facts: facts_at };
    let changed = mem.record_check(ctx.player, &mark, now);
    Ok(CheckTry { check: check.id.clone(), passed, margin, roll: r, attempt, odds: odds(rules, check.spec, stat), changed })
}
