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
//! Offences, law and jail follow (`A2`-`A3b`).

mod gmst;
mod ownership;
mod refs;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ownership;

pub use gmst::{MwCrimeGmst, gmst_float, gmst_int};
pub use ownership::{
    BED_SCRIPT_PREFIX, CONFISCATED_LOCK_LEVEL, MW_FENCES, MwStolenRules, MwTake, MwTaken, MwTarget, MwTheft, MwUse,
    STOLEN_GOODS, confiscate_to_chest, give_back, give_back_key, is_allowed_to_use, is_gold, is_item_stolen_from,
    is_lifted, is_owned, item_taken, merchant_view, theft_value,
};
pub use refs::{
    PLAYER_ID, RefLaw, RefLawCounts, RefLawRow, ZERO_LOCK, clean, lock_from_content, ownership, trap_from_content,
};
