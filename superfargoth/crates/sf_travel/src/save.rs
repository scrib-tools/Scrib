//! Save section `sf/travel` v1 (travel.md "Saves"): only mutable state; networks are records.
//!
//! Serde types only; the save provider wiring lives with the host. Unknown fields are ignored on load
//! (forward compatible); a section written by a newer version is refused.

use serde::{Deserialize, Serialize};
use sf_ids::{ActorKey, PlayerId};

use crate::book::TravelBook;
use crate::model::{OperatorStatus, Pose, RecallAnchor, StopKey};
use crate::ride::RideState;

/// The section's name.
pub const SECTION: &str = "sf/travel";
/// Its version; bumps migrate as `sf/clock` does.
pub const SAVE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSlot {
    pub stop: StopKey,
    /// Not in the record's serde, so carried here.
    #[serde(default)]
    pub actor: Option<ActorKey>,
    #[serde(default)]
    pub status: OperatorStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TravelSave {
    pub version: u32,
    /// Only slots that differ from the load-time record.
    #[serde(default)]
    pub operators: Vec<SavedSlot>,
    /// Stage 4+; Stage 1 resolves a ride in one tick and never saves one.
    #[serde(default)]
    pub rides: Vec<RideState>,
    #[serde(default)]
    pub next_ride_id: u64,
    #[serde(default)]
    pub anchors: Vec<RecallAnchor>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SaveError {
    #[error("sf/travel version {0} is newer than this build's {SAVE_VERSION}")]
    Newer(u32),
    #[error("sf/travel version 0 does not exist")]
    Zero,
}

/// What a saved ride becomes on load.
#[derive(Clone, Debug, PartialEq)]
pub enum RideOutcome {
    /// Its route still exists: it goes on.
    Continue,
    /// The route is gone: it arrives at this stop (the target if it exists, else the origin).
    Land { stop: StopKey, pose: Pose },
    /// Neither end exists any more.
    Lost,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedRide {
    pub ride: RideState,
    pub outcome: RideOutcome,
}

/// What `apply` did, for the host to log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadReport {
    /// Slots of stops that no longer exist (dropped).
    pub dropped_slots: Vec<StopKey>,
    pub rides: Vec<LoadedRide>,
    pub anchors: Vec<RecallAnchor>,
    pub next_ride_id: u64,
}

impl TravelSave {
    /// The section as it stands.
    pub fn capture(book: &TravelBook, rides: &[RideState], next_ride_id: u64, anchors: &[RecallAnchor]) -> Self {
        let mut operators = Vec::new();
        for (_, net) in book.networks() {
            for stop in &net.stops {
                if let Some(slot) = &stop.operator
                    && book.baseline(&stop.key) != Some(slot)
                {
                    operators.push(SavedSlot { stop: stop.key.clone(), actor: slot.actor, status: slot.status.clone() });
                }
            }
        }
        Self { version: SAVE_VERSION, operators, rides: rides.to_vec(), next_ride_id, anchors: anchors.to_vec() }
    }

    pub fn check_version(&self) -> Result<(), SaveError> {
        match self.version {
            0 => Err(SaveError::Zero),
            v if v > SAVE_VERSION => Err(SaveError::Newer(v)),
            _ => Ok(()),
        }
    }

    /// Puts the saved slots back on `book` and resolves the rides against it.
    pub fn apply(self, book: &mut TravelBook) -> Result<LoadReport, SaveError> {
        self.check_version()?;
        let mut report = LoadReport { next_ride_id: self.next_ride_id, ..LoadReport::default() };
        for saved in self.operators {
            // A stop that lost its slot in the data drops the saved one too.
            let SavedSlot { stop, actor, status } = saved;
            if !book.set_operator(&stop, |s| (s.actor, s.status) = (actor, status)) {
                report.dropped_slots.push(stop);
            }
        }
        for ride in self.rides {
            let (from, to) = (&ride.route.0, &ride.route.1);
            let outcome = if book.find_route(from, to).is_some() {
                RideOutcome::Continue
            } else if let Some(s) = book.stop(to) {
                RideOutcome::Land { stop: to.clone(), pose: s.arrive.clone() }
            } else if let Some(s) = book.stop(from) {
                RideOutcome::Land { stop: from.clone(), pose: s.arrive.clone() }
            } else {
                RideOutcome::Lost
            };
            report.rides.push(LoadedRide { ride, outcome });
        }
        report.anchors = self.anchors;
        Ok(report)
    }
}

/// One anchor per player (`travel.recall.anchors_count` is TV14's).
pub fn anchor_of(anchors: &[RecallAnchor], player: PlayerId) -> Option<&RecallAnchor> {
    anchors.iter().find(|a| a.player == player)
}
