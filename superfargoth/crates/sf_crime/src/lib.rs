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
//! `LW2` ships offences ("Offences as data"): [`OffenceDef`] in an [`OffenceTable`], the one input
//! [`OffenceAttempt`], the AI seam [`WitnessQuery`], the pure [`assess`] (reactions through
//! [`ReactionRules`], the [`ReportPlan`] through [`ReportRules`] and [`RecognitionRules`], the
//! place's [`JurisdictionId`] through [`JurisdictionRules`]; no bounty), the per-jurisdiction
//! [`CrimeLedger`] and [`Pardon`].
//!
//! `LW2b` ships reports ("Reports and recognition"): [`Report`] filed by [`file_reports`], the
//! pure [`Report::apply`] state machine and [`stop_report`] (every [`CancelCause`]),
//! [`StandardRecognition`] and [`ClassicRecognition`], and [`HeatRaise`] with [`seen_wanted`].
//!
//! `LW5` ships the law ("Reactions, arrest, jail"): [`Jurisdiction`] with its ladder,
//! [`LawRules`] and [`StandardLaw`] (stance, fine, jail days), [`decay`] with the murder floor,
//! [`Warning`], [`ArrestSession`] over [`ArrestOptionDef`] records settling into [`CrimeEffect`]s,
//! [`Sentence`] with its [`JailClock`], and [`JailRules`] with [`StandardJail`].
//!
//! `LW7` ships the `sf/crime` save shape ([`save`]): [`CrimeSave`] with [`PlayerLaw`] per player
//! and the sparse [`ObjectLawSave`] overlay. The host is `sf_crime_bevy`.
//!
//! `LW11a` ships the pick seam's [`challenge`] kinds: records, the catalog, the contract and the roll; `LW11b` the
//! [`sweet_spot`] mechanic.

pub mod challenge;
mod law;
mod lock;
mod offence;
mod ownership;
mod report;
pub mod save;
mod stealth;
pub mod stolen;
pub mod sweet_spot;
#[cfg(test)]
mod tests_challenge;
#[cfg(test)]
mod tests_law;
#[cfg(test)]
mod tests_lock;
#[cfg(test)]
mod tests_offence;
#[cfg(test)]
mod tests_ownership;
#[cfg(test)]
mod tests_report;
#[cfg(test)]
mod tests_stolen;
#[cfg(test)]
mod tests_sweet_spot;

pub use law::{
    ArrestIn, ArrestKind, ArrestOptionDef, ArrestRefusal, ArrestSession, CrimeEffect, JailClock, JailIn, JailRules,
    Jurisdiction, LadderStep, LawCtx, LawRules, LawStance, OfferedOption, Sentence, Settle, StandardJail, StandardLaw,
    DEFAULT_BOUNTY_STAT, DEFAULT_GUARD_CLASS, StandardLadder, Warning, decay, ladder_stance,
};
pub use lock::{
    ActorView, Attempt, AttemptKind, Chance, Gate, LockConfig, LockOutcome, LockRules, LockState, LockTier, ObjectLaw,
    PickIn, ProbeIn, REASON_LOCKED, REASON_TRAP_SPRUNG, RollMode, SkillUse, StandardLockRules, TAG_HAS_KEY, TAG_LOCKED, TAG_TRAPPED,
    Tool, TrapState, VerbClass, effective_chance, force, gate_activation, is_trespass, is_vandalism, lock_spell, open_spell, pick, probe,
    roll_percent, roll_seed, script_lock, script_unlock, settle_gate, splitmix64,
};
pub use offence::{
    Amount, Assessment, BountyCause, BountyRule, CrimeId, CrimeLedger, DispositionHit, ExpelRule, JurisdictionId,
    JurisdictionRules, LawActorView, OffenceAttempt, OffenceCtx, OffenceDef, OffenceTable, Pardon, PlaceView,
    PlannedReport, Provocation, Reaction, ReactionIn, ReactionRules, Recognition, RecognitionIn, RecognitionRules,
    ReportIn, ReportPlan, ReportRules, ReportTarget, Response, RoleAmounts, UnknownOffence, Witness, WitnessQuery,
    WitnessReaction, WitnessRequest, WitnessRule, WitnessView, assess, assess_reported,
};
pub use ownership::{
    ActorTargetState, Owner, OwnerCtx, OwnerKey, OwnerRules, Ownership, OwnershipVerdict, StandardOwnership, StandardUse,
    UseCtx, UseRules, UseVerdict,
};
pub use report::{
    CancelCause, ClassicRecognition, Delivery, HeatCause, HeatConfig, HeatRaise, Report, ReportChanged, ReportEvent, ReportId,
    ReportPolicy, ReportState, StandardRecognition, StopBy, StopIn, TimeoutPolicy, deliver, file_reports, seen_wanted,
    stop_report,
};
pub use save::{CRIME_VERSION, CrimeSave, CrimeSaveError, ObjectLawSave, PlayerLaw};
pub use sf_ai::{Stance, StatId, VisibilityFactors};
pub use stolen::{
    CONFISCATE_LABEL, Confiscated, Cooling, FENCE_KIND, FenceDef, FenceRules, FenceTable, Lot, MerchantView, NoFences,
    REFUSE_LABEL, RecordFences, SaleLine, StolenLedger, StolenRefusal, Taken, VetoPolicy, fence_price, hot_pieces,
    sale_price, stolen_veto,
};
pub use stealth::{
    DetectIn, DetectionRules, ObserverView, STAT_VIEW_CAPACITY, Speed, StandardDetection, StandardDetectionConfig,
    StatView, StealthState, TargetView, visibility_from_concealment,
};
