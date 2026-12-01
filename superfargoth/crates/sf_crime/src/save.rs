//! The `sf/crime` section's shape and version (`docs/specs/crime.md` "Saves", crime-locks.md
//! "Saves"). Slice `LW7`. The section constructor is `sf_save_bevy::sections::crime`; the host
//! (`sf_crime_bevy`) fills and applies it.
//!
//! - `players`: per player (by [`PlayerKey`]: saves name players by profile), the stolen ledger,
//!   the crime ledgers per jurisdiction, the open reports and a sentence being served. Bounty is a
//!   stat (`sf.character`), witness ids are AI facts, heat is AI's directive: none is here.
//! - `objects`: a sparse overlay of the objects play changed, each field `None` when it equals
//!   the content base ([`ObjectLawSave::diff`]); reverting an object to its base removes it.
//! - Empty parts are omitted by the host (`None` = no section).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_ids::PlayerKey;
use sf_records::RecordId;
use sf_world::PlacementId;

use crate::law::Sentence;
use crate::lock::{LockState, ObjectLaw};
use crate::offence::{CrimeLedger, JurisdictionId};
use crate::ownership::Ownership;
use crate::report::Report;
use crate::stolen::StolenLedger;

/// The `sf/crime` section's current version.
pub const CRIME_VERSION: u32 = 1;

/// The `sf/crime` section (v1).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CrimeSave {
    pub players: BTreeMap<PlayerKey, PlayerLaw>,
    /// Ordered by object, one entry each.
    pub objects: Vec<ObjectLawSave>,
}

/// One player's law state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerLaw {
    pub stolen: StolenLedger,
    pub crime: Vec<(JurisdictionId, CrimeLedger)>,
    pub reports: Vec<Report>,
    pub sentence: Option<Sentence>,
}

impl PlayerLaw {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stolen.is_empty() && self.crime.is_empty() && self.reports.is_empty() && self.sentence.is_none()
    }
}

/// One changed object: each field is `Some` only where it differs from the content base.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectLawSave {
    pub object: PlacementId,
    pub lock: Option<LockState>,
    /// `Some(None)`: the trap was disarmed or sprung.
    pub trap: Option<Option<RecordId>>,
    pub ownership: Option<Ownership>,
}

impl ObjectLawSave {
    /// What changed from `base` to `now`; `None` when nothing did. A lock that went away (never
    /// done by the rules) is not expressible and keeps the base's.
    #[must_use]
    pub fn diff(object: PlacementId, base: &ObjectLaw, now: &ObjectLaw) -> Option<Self> {
        let lock = (now.lock != base.lock).then(|| now.lock.clone()).flatten();
        let trap = (now.trap != base.trap).then(|| now.trap.source.clone());
        let ownership = (now.ownership != base.ownership).then(|| now.ownership.clone());
        (lock.is_some() || trap.is_some() || ownership.is_some()).then_some(Self { object, lock, trap, ownership })
    }

    /// `base` with this entry's changes.
    #[must_use]
    pub fn apply(&self, base: &ObjectLaw) -> ObjectLaw {
        let mut law = base.clone();
        if let Some(lock) = &self.lock {
            law.lock = Some(lock.clone());
        }
        if let Some(trap) = &self.trap {
            law.trap.source.clone_from(trap);
        }
        if let Some(ownership) = &self.ownership {
            law.ownership = ownership.clone();
        }
        law
    }
}

/// Why a section was refused on load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrimeSaveError {
    /// Objects out of order or listed twice.
    Objects(PlacementId),
    /// A ledger of one player names a jurisdiction twice.
    Jurisdiction(PlayerKey, JurisdictionId),
}

impl std::fmt::Display for CrimeSaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Objects(o) => write!(f, "sf/crime objects not strictly ordered at {:032x}", o.0),
            Self::Jurisdiction(p, j) => write!(f, "sf/crime player {:016x} lists jurisdiction {} twice", p.0, j.0),
        }
    }
}

impl std::error::Error for CrimeSaveError {}

impl CrimeSave {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty() && self.players.values().all(PlayerLaw::is_empty)
    }

    /// The invariants a load checks before anything applies.
    ///
    /// # Errors
    /// The first broken invariant.
    pub fn check(&self) -> Result<(), CrimeSaveError> {
        for pair in self.objects.windows(2) {
            if pair[0].object >= pair[1].object {
                return Err(CrimeSaveError::Objects(pair[1].object));
            }
        }
        for (player, law) in &self.players {
            let mut seen = std::collections::BTreeSet::new();
            for (j, _) in &law.crime {
                if !seen.insert(j) {
                    return Err(CrimeSaveError::Jurisdiction(*player, j.clone()));
                }
            }
        }
        Ok(())
    }
}
