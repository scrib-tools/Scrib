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
//! Ownership rules, offences, law and jail follow (`A1`-`A3b`).

mod gmst;
mod refs;
#[cfg(test)]
mod tests;

pub use gmst::{MwCrimeGmst, gmst_float, gmst_int};
pub use refs::{
    PLAYER_ID, RefLaw, RefLawCounts, RefLawRow, ZERO_LOCK, clean, lock_from_content, ownership, trap_from_content,
};
