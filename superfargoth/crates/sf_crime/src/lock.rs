//! Locks and traps (crime-locks.md, slice `LW3`): the state, the activation gate, the pick, probe,
//! force and spell rules on the `Roll` model, and the trespass rule. Pure and seeded; the host
//! (`sf_crime_bevy`, LW6) runs the gate in `ActivationSystems::Gates` and applies the outcomes.
//!
//! - [`LockState`], [`TrapState`] and [`ObjectLaw`] (an object's ownership, lock and trap).
//! - [`gate_activation`]: `Open` uses a held key (unlocks and disarms), then a locked object
//!   refuses (its trap stays), then a trap fires instead of the open; `Pick`, `Probe` and other
//!   verbs pass. [`settle_gate`] applies a gate's
//!   state change.
//! - [`LockRules`]: the game's pick term and chance, probe chance, tiers, hp, wear and skill use;
//!   [`StandardLockRules`] is the framework default over [`LockConfig`] (the host binds the
//!   `lock.*` tunables). The Morrowind port (`pickLock`, `probeTrap`) is the adapter's (A5).
//! - [`pick`] and [`probe`] on the `Roll` model ([`RollMode`]: Classic keeps the rule's
//!   `Impossible`, Auto floors the chance), [`force`] (IN37 blows), [`open_spell`] /
//!   [`lock_spell`], and the script commands [`script_lock`] / [`script_unlock`] (no roll, no
//!   trespass, no noise).
//! - [`is_trespass`] / [`is_vandalism`]: which attempts on an owned object are offences.
//! - [`roll_seed`] and [`roll_percent`]: splitmix64 over (player, object, attempt, tick), as
//!   services SV1 and interaction's `bash_seed`.

use serde::{Deserialize, Serialize};
use sf_ai::StatId;
use sf_records::RecordId;

use crate::ownership::Ownership;
use crate::stealth::StatView;

/// An object's lock (crime-locks.md `LockState`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LockState {
    /// 0 = never locked. Unlocking keeps it, so a once-locked object stays recognisable.
    pub level: i32,
    pub locked: bool,
    pub key: Option<RecordId>,
    /// Force damage left before the lock gives way.
    pub hp: u32,
    /// Forced open: unlocked for good until a script `Lock` repairs it.
    pub broken: bool,
    /// Keyed-only (data flag): no pick, no force, no spell.
    pub impossible: bool,
}

/// An object's trap: an effect source (effects.md `SourceDef`); `None` = disarmed or none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrapState {
    pub source: Option<RecordId>,
}

/// What crime knows about one placed object.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectLaw {
    pub ownership: Ownership,
    pub lock: Option<LockState>,
    pub trap: TrapState,
}

/// The five tier labels the prompt shows instead of the raw level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LockTier {
    Novice,
    Apprentice,
    Adept,
    Expert,
    Master,
}

/// The activating actor, as the gate sees it.
#[derive(Clone, Copy, Debug)]
pub struct ActorView<'a> {
    /// The key items it holds.
    pub keys: &'a [RecordId],
}

/// The verb class the adapter maps verb tags to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerbClass {
    Open,
    Pick,
    Probe,
    Other,
}

/// What [`gate_activation`] decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    Pass,
    /// A held key unlocked (and disarmed); the use passes and the default opens.
    KeyUsed { key: RecordId, trap_disarmed: bool },
    /// Refused with the reason tag `locked`.
    Locked { tier: LockTier, impossible: bool },
    /// Refused with the reason tag `trap_sprung`; the host casts the trap at the actor.
    TrapSprung { source: RecordId },
}

/// The refusal reason tags (`PendingUse::refuse`, `UseRefused.reason`).
pub const REASON_LOCKED: &str = "locked";
pub const REASON_TRAP_SPRUNG: &str = "trap_sprung";
/// The state tags crime mirrors into `InteractionStateTags` for the `pick`, `probe` and `bash` verbs'
/// `requires`.
pub const TAG_LOCKED: &str = "locked";
pub const TAG_TRAPPED: &str = "trapped";
/// The user tag of a player who carries the key of the lock in focus: `pick` asks for its absence, so the key opens.
pub const TAG_HAS_KEY: &str = "has.key";

/// The ordered gate (crime-locks.md "The gate"). Pure.
#[must_use]
pub fn gate_activation(law: &ObjectLaw, actor: &ActorView<'_>, verb: VerbClass, rules: &dyn LockRules) -> Gate {
    if verb != VerbClass::Open {
        return Gate::Pass;
    }
    let locked = law.lock.as_ref().filter(|l| l.locked && !l.broken);
    let trapped = law.trap.source.as_ref();
    if locked.is_none() && trapped.is_none() {
        return Gate::Pass;
    }
    let key = law.lock.as_ref().and_then(|l| l.key.as_ref()).filter(|k| actor.keys.contains(k));
    if let Some(key) = key {
        return Gate::KeyUsed { key: key.clone(), trap_disarmed: trapped.is_some() };
    }
    // A locked object refuses before its trap can fire: the trap stays (crime-locks.md "Tests").
    if let Some(l) = locked {
        return Gate::Locked { tier: rules.tier(l.level), impossible: l.impossible };
    }
    match trapped {
        Some(source) => Gate::TrapSprung { source: source.clone() },
        None => Gate::Pass,
    }
}

/// The state change a gate makes: a key unlocks and disarms, a sprung trap is cleared.
pub fn settle_gate(law: &mut ObjectLaw, gate: &Gate) {
    match gate {
        Gate::KeyUsed { .. } => {
            if let Some(l) = law.lock.as_mut() {
                l.locked = false;
            }
            law.trap.source = None;
        }
        Gate::TrapSprung { .. } => law.trap.source = None,
        Gate::Pass | Gate::Locked { .. } => {}
    }
}

/// A lock or probe tool, as the rules see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub item: RecordId,
    /// The tool's quality multiplier (Morrowind `LOCK`/`PROB` quality).
    pub quality: f32,
    pub uses: u32,
}

/// One pick question.
#[derive(Clone, Debug)]
pub struct PickIn<'a> {
    pub lock: &'a LockState,
    pub tool: &'a Tool,
    pub picker: StatView,
}

/// One probe question; `difficulty` is the trap's (the host reads it from the effect source).
#[derive(Clone, Debug)]
pub struct ProbeIn<'a> {
    pub trap: &'a RecordId,
    pub difficulty: f32,
    pub tool: &'a Tool,
    pub prober: StatView,
}

/// A success chance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chance {
    /// The rule refuses (Morrowind `x <= 0`).
    Impossible,
    /// 0..=100.
    Percent(f32),
}

/// What the skill use of a success raises: the skill, and which attempt earned it. The game maps
/// the attempt to its skill's use kind (a record format fact of the game) for `StatOp::UseSkill`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkillUse {
    pub skill: StatId,
    pub attempt: AttemptKind,
}

/// Which attempt a skill use is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttemptKind {
    Pick,
    Probe,
}

/// The game's lock rules (pure). The minigame's window and snap terms come with LW11.
pub trait LockRules: Send + Sync {
    /// The picker's skill term against this lock (Morrowind `pickLock`'s `x`): the number a
    /// challenge kind reads as `term01` (over `lock.term_full`) and mastery ranks.
    fn pick_term(&self, i: &PickIn<'_>) -> f32;
    fn pick_chance(&self, i: &PickIn<'_>) -> Chance;
    fn probe_chance(&self, i: &ProbeIn<'_>) -> Chance;
    fn tier(&self, level: i32) -> LockTier;
    fn max_hp(&self, level: i32) -> u32;
    /// Uses one attempt costs.
    fn tool_wear(&self, tool: &Tool) -> u32;
    fn skill_use(&self, kind: AttemptKind, outcome: LockOutcome) -> Option<SkillUse>;
}

/// [`StandardLockRules`]' numbers, bound from the `lock.*` tunables by the host (crime-locks.md
/// "Tunables"; no defaults here).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LockConfig {
    /// `lock.tier_levels`: the lowest level of Apprentice, Adept, Expert, Master.
    pub tier_levels: [i32; 4],
    /// `lock.hp_per_level`.
    pub hp_per_level: u32,
    /// The skill a pick and a probe read and raise (`None`: chance from the tool alone, no raise).
    pub skill: Option<StatId>,
}

/// The framework default: chance = `skill × tool quality − level` (probe: `− difficulty`),
/// clamped to 0..=100, never `Impossible` (a modern lock is hard, never refused: crime-locks.md
/// "The pick seam"); tiers from `tier_levels`; `hp = level × hp_per_level`; one use per attempt;
/// a pick that unlocks or a probe that disarms raises `skill`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandardLockRules(pub LockConfig);

impl StandardLockRules {
    fn skill(&self, stats: &StatView) -> f32 {
        self.0.skill.and_then(|s| stats.get(s)).unwrap_or(0.0)
    }
}

impl LockRules for StandardLockRules {
    #[allow(clippy::cast_precision_loss)] // lock levels are small
    fn pick_term(&self, i: &PickIn<'_>) -> f32 {
        self.skill(&i.picker) * i.tool.quality - i.lock.level as f32
    }

    fn pick_chance(&self, i: &PickIn<'_>) -> Chance {
        Chance::Percent(self.pick_term(i).clamp(0.0, 100.0))
    }

    fn probe_chance(&self, i: &ProbeIn<'_>) -> Chance {
        Chance::Percent((self.skill(&i.prober) * i.tool.quality - i.difficulty).clamp(0.0, 100.0))
    }

    fn tier(&self, level: i32) -> LockTier {
        const TIERS: [LockTier; 4] = [LockTier::Apprentice, LockTier::Adept, LockTier::Expert, LockTier::Master];
        TIERS.iter().zip(self.0.tier_levels).rev().find(|(_, from)| level >= *from).map_or(LockTier::Novice, |(t, _)| *t)
    }

    fn max_hp(&self, level: i32) -> u32 {
        u32::try_from(level.max(0)).unwrap_or(0).saturating_mul(self.0.hp_per_level)
    }

    fn tool_wear(&self, _tool: &Tool) -> u32 {
        1
    }

    fn skill_use(&self, kind: AttemptKind, outcome: LockOutcome) -> Option<SkillUse> {
        let earned = matches!((kind, outcome), (AttemptKind::Pick, LockOutcome::Unlocked) | (AttemptKind::Probe, LockOutcome::Disarmed));
        self.0.skill.filter(|_| earned).map(|skill| SkillUse { skill, attempt: kind })
    }
}

/// Every attempt's result (crime-locks.md `LockOutcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockOutcome {
    Unlocked,
    Failed,
    Jammed,
    ToolBroken,
    Impossible,
    Disarmed,
    TrapSprung,
    Damaged { hp_left: u32 },
    Forced,
    Busy,
}

/// How a `Roll` attempt treats the chance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RollMode {
    /// The rule's chance as is, `Impossible` refuses (Morrowind).
    Classic,
    /// Modern "auto": the chance floors at `min_chance` (`lock.auto_min_chance`); only the
    /// `impossible` data flag refuses.
    Auto { min_chance: f32 },
}

/// One `Roll` attempt's result: the outcome, the state after it, the tool's uses left (removed at
/// 0) and the skill use. `uses_left` is `None` when the attempt cost nothing (refused before use).
#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub outcome: LockOutcome,
    pub law: ObjectLaw,
    pub uses_left: Option<u32>,
    pub skill: Option<SkillUse>,
}

/// The chance a roll uses under `mode` (`None`: refused, Classic's `Impossible`); the host's
/// challenge start reads it as `ChallengeStart::chance`.
#[must_use]
pub fn effective_chance(chance: Chance, mode: RollMode) -> Option<f32> {
    match (chance, mode) {
        (Chance::Impossible, RollMode::Classic) => None,
        (Chance::Percent(p), RollMode::Classic) => Some(p),
        (Chance::Impossible, RollMode::Auto { min_chance }) => Some(min_chance),
        (Chance::Percent(p), RollMode::Auto { min_chance }) => Some(p.max(min_chance)),
    }
}

/// A pick on the `Roll` model. `roll` is [`roll_percent`] of the attempt's seed. Picking a trapped
/// lock does not spring the trap; an unlocked or lockless object refuses `Failed` at no cost.
pub fn pick(law: &ObjectLaw, i: &PickIn<'_>, rules: &dyn LockRules, mode: RollMode, roll: f32) -> Attempt {
    let refused = |outcome| Attempt { outcome, law: law.clone(), uses_left: None, skill: None };
    let Some(lock) = law.lock.as_ref().filter(|l| l.locked && !l.broken) else { return refused(LockOutcome::Failed) };
    if lock.impossible {
        return refused(LockOutcome::Impossible);
    }
    let Some(chance) = effective_chance(rules.pick_chance(i), mode) else { return refused(LockOutcome::Impossible) };
    let uses_left = Some(i.tool.uses.saturating_sub(rules.tool_wear(i.tool)));
    let mut after = law.clone();
    let outcome = if roll < chance {
        if let Some(l) = after.lock.as_mut() {
            l.locked = false;
        }
        LockOutcome::Unlocked
    } else {
        LockOutcome::Failed
    };
    Attempt { outcome, law: after, uses_left, skill: rules.skill_use(AttemptKind::Pick, outcome) }
}

/// A probe on the `Roll` model (every preset): `Disarmed`, or `Failed` with one use lost. No trap:
/// `Failed` at no cost.
pub fn probe(law: &ObjectLaw, i: &ProbeIn<'_>, rules: &dyn LockRules, mode: RollMode, roll: f32) -> Attempt {
    let refused = |outcome| Attempt { outcome, law: law.clone(), uses_left: None, skill: None };
    if law.trap.source.is_none() {
        return refused(LockOutcome::Failed);
    }
    let Some(chance) = effective_chance(rules.probe_chance(i), mode) else { return refused(LockOutcome::Impossible) };
    let uses_left = Some(i.tool.uses.saturating_sub(rules.tool_wear(i.tool)));
    let mut after = law.clone();
    let outcome = if roll < chance {
        after.trap.source = None;
        LockOutcome::Disarmed
    } else {
        LockOutcome::Failed
    };
    Attempt { outcome, law: after, uses_left, skill: rules.skill_use(AttemptKind::Probe, outcome) }
}

/// One IN37 blow of `damage` (crime-locks.md "Force"): `Damaged` until 0 hp, then `Forced` (broken,
/// unlocked). `impossible` locks take no damage; an unlocked or broken lock is not damaged.
#[must_use]
pub fn force(lock: &LockState, damage: u32) -> (LockState, LockOutcome) {
    if lock.impossible {
        return (lock.clone(), LockOutcome::Impossible);
    }
    if !lock.locked || lock.broken {
        return (lock.clone(), LockOutcome::Failed);
    }
    let mut after = lock.clone();
    after.hp = lock.hp.saturating_sub(damage);
    if after.hp == 0 {
        after.broken = true;
        after.locked = false;
        (after, LockOutcome::Forced)
    } else {
        let hp_left = after.hp;
        (after, LockOutcome::Damaged { hp_left })
    }
}

/// An Open spell of `magnitude`: unlocks when `magnitude >= level` (`impossible` refuses).
#[must_use]
pub fn open_spell(lock: &LockState, magnitude: i32) -> (LockState, LockOutcome) {
    if lock.impossible {
        return (lock.clone(), LockOutcome::Impossible);
    }
    if !lock.locked || lock.broken || magnitude < lock.level {
        return (lock.clone(), LockOutcome::Failed);
    }
    let mut after = lock.clone();
    after.locked = false;
    (after, LockOutcome::Unlocked)
}

/// A Lock spell of `magnitude`: locks at `max(level, magnitude)` when `magnitude > level` or the
/// lock is open; a broken lock stays broken (only a script repairs it). Returns `None` when
/// nothing changes.
#[must_use]
pub fn lock_spell(lock: &LockState, magnitude: i32) -> Option<LockState> {
    if lock.broken || (lock.locked && magnitude <= lock.level) {
        return None;
    }
    let mut after = lock.clone();
    after.level = lock.level.max(magnitude);
    after.locked = true;
    Some(after)
}

/// Script `Lock` (DQ-7): locks at `level` (else the current level, else `default_level` when it
/// was never locked), repairs a broken lock and refills its hp. No roll, no trespass, no noise.
#[must_use]
pub fn script_lock(lock: &LockState, level: Option<i32>, default_level: i32, rules: &dyn LockRules) -> LockState {
    let level = level.unwrap_or(if lock.level == 0 { default_level } else { lock.level });
    LockState { level, locked: true, hp: rules.max_hp(level), broken: false, ..lock.clone() }
}

/// Script `Unlock`: unlocked, the level kept.
#[must_use]
pub fn script_unlock(lock: &LockState) -> LockState {
    LockState { locked: false, ..lock.clone() }
}

/// Whether an unlock attempt (pick, probe, force, Open spell) on this object is trespass: it is
/// owned and has or had a lock, or is trapped (crime-locks.md "Requests and rules").
#[must_use]
pub fn is_trespass(law: &ObjectLaw, owned: bool) -> bool {
    owned && (law.lock.as_ref().is_some_and(|l| l.level != 0 || l.locked) || law.trap.source.is_some())
}

/// Whether an outcome on this object files vandalism: a `Forced` owned lock.
#[must_use]
pub fn is_vandalism(outcome: LockOutcome, owned: bool) -> bool {
    owned && outcome == LockOutcome::Forced
}

/// splitmix64 (Steele, Lea, Flood 2014; the scheme services SV1 and `sf_interaction` use).
#[must_use]
pub const fn splitmix64(z: u64) -> u64 {
    let z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// An attempt's seed: `h = 0; for w in [player, object >> 64, object as u64, attempt, tick] { h =
/// splitmix64(h ^ w) }`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub const fn roll_seed(player: u8, object: u128, attempt: u32, tick: u64) -> u64 {
    let words = [player as u64, (object >> 64) as u64, object as u64, attempt as u64, tick];
    let mut h = 0u64;
    let mut i = 0;
    while i < words.len() {
        h = splitmix64(h ^ words[i]);
        i += 1;
    }
    h
}

/// A roll in `0..100` from a seed (its top 53 bits as a unit fraction; the narrowing to `f32` can
/// round the top of the range up to 100, so it is held just below).
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn roll_percent(seed: u64) -> f32 {
    (((seed >> 11) as f64 / (1u64 << 53) as f64 * 100.0) as f32).min(100.0f32.next_down())
}
