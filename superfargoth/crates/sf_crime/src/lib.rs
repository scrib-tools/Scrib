//! Bevy-free crime core (`superfargoth/docs/specs/crime.md`).
//!
//! `LW4a` ships the stealth seam ("Stealth and detection"): [`DetectionRules::concealment`] turns
//! what an observer sees of a target ([`DetectIn`], its light, stance and speed in `sf_ai`'s
//! [`VisibilityFactors`]) into a concealment number; `sf_ai` turns that into sight visibility with
//! [`visibility_from_concealment`] and runs the detection model (crime owns the formula, AI owns
//! detection: decision 6). [`StandardDetection`] is the framework's modern default (stance, speed,
//! light, facing); a game swaps in its own rules (classic ports live in the game's adapter).
//!
//! `LW1` ships ownership ("Ownership": [`OwnerRules`], [`UseRules`] and their `OpenMW`-ported
//! defaults) and stolen goods (the per-player [`StolenLedger`], [`Cooling`], the services
//! [`stolen_veto`], [`FenceRules`]).
//!
//! `LW3` ships locks and traps (crime-locks.md): [`LockState`], [`TrapState`], [`ObjectLaw`], the
//! activation gate [`gate_activation`], [`LockRules`] with [`StandardLockRules`], the `Roll` attempts
//! [`pick`] and [`probe`], [`force`], the spells and script commands, and the trespass rule.
//!
//! Offences and settlement follow in later slices.

mod lock;
mod ownership;
mod stealth;
mod stolen;
#[cfg(test)]
mod tests_lock;
#[cfg(test)]
mod tests_ownership;
#[cfg(test)]
mod tests_stolen;

pub use lock::{
    ActorView, Attempt, AttemptKind, Chance, Gate, LockConfig, LockOutcome, LockRules, LockState, LockTier, ObjectLaw,
    PickIn, ProbeIn, REASON_LOCKED, REASON_TRAP_SPRUNG, RollMode, SkillUse, StandardLockRules, TAG_LOCKED, TAG_TRAPPED,
    Tool, TrapState, VerbClass, force, gate_activation, is_trespass, is_vandalism, lock_spell, open_spell, pick, probe,
    roll_percent, roll_seed, script_lock, script_unlock, settle_gate, splitmix64,
};
pub use ownership::{
    ActorTargetState, Owner, OwnerCtx, OwnerKey, OwnerRules, Ownership, OwnershipVerdict, StandardOwnership, StandardUse,
    UseCtx, UseRules, UseVerdict,
};
pub use sf_ai::{Stance, StatId, VisibilityFactors};
pub use stolen::{
    CONFISCATE_LABEL, Confiscated, Cooling, FenceRules, Lot, MerchantView, NoFences, REFUSE_LABEL, StolenLedger,
    StolenRefusal, Taken, VetoPolicy, fence_price, stolen_veto,
};
pub use stealth::{
    DetectIn, DetectionRules, ObserverView, STAT_VIEW_CAPACITY, Speed, StandardDetection, StandardDetectionConfig,
    StatView, StealthState, TargetView, visibility_from_concealment,
};
