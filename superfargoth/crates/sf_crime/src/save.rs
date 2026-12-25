//! The `sf/crime` section's shape and version (`docs/specs/crime.md` "Saves", crime-locks.md
//! "Saves"). Slice `LW7`. The section constructor is `sf_save_bevy::sections::crime`; the host
//! (`sf_crime_bevy`) fills and applies it.
//!
//! - `players`: per player (by [`PlayerKey`]: saves name players by profile), the stolen ledger,
//!   the crime ledgers per jurisdiction, the open reports and a sentence being served. Bounty is a
//!   stat (`sf.character`), witness ids are AI facts, heat is AI's directive: none is here. Who fights the player for the
//!   law's sake is: AI saves the fight, and only this says that a pardon ends it.
//! - `objects`: a sparse overlay of the objects play changed, each field `None` when it equals
//!   the content base ([`ObjectLawSave::diff`]); reverting an object to its base removes it.
//! - Empty parts are omitted by the host (`None` = no section).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_ids::{ActorKey, PlayerKey};
use sf_records::RecordId;
use sf_world::PlacementId;

use crate::law::Sentence;
use crate::lock::{LockState, ObjectLaw};
use crate::offence::{CrimeLedger, JurisdictionId};
use crate::ownership::Ownership;
use crate::report::Report;
use crate::stolen::StolenLedger;

/// The `sf/crime` section's current version. v2: [`PlayerLaw::fights`]; v1 is frozen in [`legacy::v1`].
pub const CRIME_VERSION: u32 = 2;

/// The `sf/crime` section.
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
    /// Whom crime, not their own nature, made hostile to the player, in key order (v2).
    pub fights: Vec<ActorKey>,
}

impl PlayerLaw {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stolen.is_empty() && self.crime.is_empty() && self.reports.is_empty() && self.sentence.is_none() && self.fights.is_empty()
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

/// Frozen older shapes (save.md "Versioning and migration").
pub mod legacy {
    /// `sf/crime` v1: who fights for the law was not saved.
    pub mod v1 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::PlayerKey;

        use crate::law::Sentence;
        use crate::offence::{CrimeLedger, JurisdictionId};
        use crate::report::Report;
        use crate::save::ObjectLawSave;
        use crate::stolen::StolenLedger;

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct CrimeSave {
            pub players: BTreeMap<PlayerKey, PlayerLaw>,
            pub objects: Vec<ObjectLawSave>,
        }

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct PlayerLaw {
            pub stolen: StolenLedger,
            pub crime: Vec<(JurisdictionId, CrimeLedger)>,
            pub reports: Vec<Report>,
            pub sentence: Option<Sentence>,
        }

        impl CrimeSave {
            /// The same with nobody known to fight for the law.
            #[must_use]
            pub fn migrate(self) -> super::super::CrimeSave {
                let law = |PlayerLaw { stolen, crime, reports, sentence }| super::super::PlayerLaw { stolen, crime, reports, sentence, fights: Vec::new() };
                super::super::CrimeSave { players: self.players.into_iter().map(|(key, l)| (key, law(l))).collect(), objects: self.objects }
            }
        }
    }
}
