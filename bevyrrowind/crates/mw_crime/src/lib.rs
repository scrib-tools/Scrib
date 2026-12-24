//! Morrowind crime adapter core on `sf_crime` (`bevyrrowind/docs/specs/crime-adapter.md`).
//!
//! `A0` ships the data on references ("Data on references (A0)"): [`RefLaw`] reads every merged CELL
//! ref's owner (`ANAM`, `BNAM`, `CNAM`, `INDX`), lock (`FLTV`, `KNAM`) and trap (`TNAM`) into the
//! framework's [`sf_crime::ObjectLaw`], with the content load rule ([`lock_from_content`]:
//! `locked = key != empty || level > 0`), and [`MwCrimeGmst`] reads the crime game settings.
//!
//! Ported from `OpenMW` (GPL-3.0, fine in this repo) at commit `ca5e2576`: `components/esm3/cellref.cpp`
//! (subrecords 88-132, `ZeroLock` 13 and 236-238, the derived `isLocked` 159-163) as cited by the spec.
//!
//! `A1` ships the ownership rules ("Ownership (A1)", "Stolen items (A1)"): [`is_owned`],
//! [`is_allowed_to_use`], [`item_taken`], the merchant match, give-back and confiscation, and the
//! Classic and Modern stolen presets ([`MwStolenRules`]); `ownership` module docs cite `OpenMW`.
//!
//! `A2` ships the offences ("Offences (A2)", "`commitCrime`", "`reportCrime`"): [`mw_offence_table`],
//! [`MwReactionRules`] and [`MwReportRules`] for the framework's `assess`, [`mw_assess`] with
//! `commitCrime`'s endings, and [`bounty_on_delivery`]; `offences` module docs cite `OpenMW`.
//!
//! `A3b` ships the jurisdictions ("Jurisdictions (A3b)"): [`MwJurisdictionMap`] resolves every cell once
//! ([`MwJurisdictionRows::vanilla`]), with `at`/`of_law`, [`current_jurisdiction`], [`MwCrimeScriptScope`]
//! and the save/preset migration ([`to_modern`], [`to_classic`]).
//!
//! `A3` ships guards, pay and jail ("Guards, pay and jail (A3)", "Sleeping in a bed (A3)"): [`mw_jurisdiction`]
//! (Classic and Modern ladders), [`mw_law`], [`MwDialogueGlobals`], [`run_crime_script`] (`PayFine`,
//! `PayFineThief`, `GoToJail`), [`MwClassicJail`] (the skill loss) and [`sleep_in_bed`]; `law` module docs
//! cite `OpenMW`.
//!
//! `A5` ships the lock rules ("Locks and traps (A5)"): [`MwLockRules`] (`pickLock` and `probeTrap`'s terms
//! and chances over [`MwSecurityStats`], the framework's tiers and hp); `locks` module docs cite `OpenMW`.
//!
//! `LW9b` ships where bounty lives ("Bounty stats (`LW9b`)"): [`bounty_stat_defs`] (Modern's `bounty.<id>`
//! counters), [`bounty_stat_of`] and [`MwBountyMirror`] (`bounty` = the current jurisdiction's, for every
//! single-value reader).

mod bounty;
mod gmst;
mod jurisdiction;
mod law;
mod locks;
mod offences;
mod ownership;
mod refs;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bounty;
#[cfg(test)]
mod tests_jurisdiction;
#[cfg(test)]
mod tests_law;
#[cfg(test)]
mod tests_locks;
#[cfg(test)]
mod tests_offences;
#[cfg(test)]
mod tests_ownership;

pub use bounty::{MirrorStep, MwBountyMirror, bounty_stat_defs, bounty_stat_of};
pub use gmst::{MwCrimeGmst, gmst_float, gmst_int};
pub use jurisdiction::{exterior_grid,
    CLASSIC_BOUNTY, DEFAULT_JURISDICTION, GUARD_CLASS, JURISDICTION_PREFIX, MwCellKey, MwCellRow, MwCrimeScriptScope, MwDoor,
    MwJurisdictionDef, MwJurisdictionMap, MwJurisdictionRows, MwPrisonMarker, MwResolvedBy, MwScriptScope, PRISON_MARKER,
    current_jurisdiction, jurisdiction_id, settlement_of, to_classic, to_modern,
};
pub use law::{
    ARREST_FLEE, ARREST_JAIL, ARREST_PAY, ARREST_PAY_THIEF, ARREST_RESIST, MwClassicJail, MwCrimeScript, MwDialogueGlobals,
    MwModernLaw, MwScriptIn, MwSleep, MwSleepIn, after_bed_crime, mw_arrest_options, mw_jurisdiction, mw_law,
    run_crime_script, sleep_in_bed,
};
pub use locks::{MwLockRules, MwSecurityStats};
pub use offences::{
    ALARM_REPORTS, BARK_INTRUDER, BARK_THIEF, MwAssessment, MwOffence, MwReactionRules, MwReportRules, MwVictim,
    MwWitnessStats, ReportRoute, bounty_on_delivery, mw_assess, mw_offence_def, mw_offence_table, script_write_pardons,
};
pub use ownership::{
    BED_SCRIPT_PREFIX, CONFISCATED_LOCK_LEVEL, MwStolenRules, MwTake, MwTaken, MwTarget, MwTheft, MwUse,
    STOLEN_GOODS, confiscate_to_chest, give_back, give_back_key, is_allowed_to_use, is_gold, is_item_stolen_from,
    is_lifted, is_owned, item_taken, merchant_view, theft_value,
};
pub use refs::{
    PLAYER_ID, RefLaw, RefLawCounts, RefLawRow, SCRIPT_LOCK_LEVEL, ZERO_LOCK, clean, lock_from_content, ownership, security_use_kind, trap_from_content,
};
