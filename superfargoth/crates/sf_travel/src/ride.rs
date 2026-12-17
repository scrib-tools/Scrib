//! One trip's state and its pure tick and skip maths (travel.md "Instant travel").
//!
//! A ride's duration is fixed at boarding in game ms; the clock moves it, never real time, so a skip,
//! a 1/64 s tick and a 1/30 s tick all end at the same instant: `arrive_at`.

use serde::{Deserialize, Serialize};
use sf_ids::GameInstant;
use sf_records::RecordId;

use crate::model::{Passenger, RideId, RidePhase, StopKey, TravelCost};

const NS_PER_MS: u64 = 1_000_000; // tunables: const (unit)

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RideState {
    pub id: RideId,
    pub network: RecordId,
    pub route: (StopKey, StopKey),
    pub phase: RidePhase,
    pub depart_at: GameInstant,
    /// `depart_at + duration`: the one arrival instant, however the ride is resolved.
    pub arrive_at: GameInstant,
    /// Arc length travelled (off-ring: this number is the vehicle).
    pub s_m: f64,
    pub length_m: f64,
    /// Game time spent under way, ns (exact for any fixed tick).
    #[serde(default)]
    pub elapsed_ns: u64,
    pub passengers: Vec<Passenger>,
    pub fare_paid: i64,
}

impl RideState {
    /// A ride `Boarding` at `now`, lasting `cost.game_ms`, paid `cost.gold`.
    pub fn board(
        id: RideId,
        network: RecordId,
        route: (StopKey, StopKey),
        now: GameInstant,
        cost: &TravelCost,
        length_m: f32,
        passengers: Vec<Passenger>,
    ) -> Self {
        Self {
            id,
            network,
            route,
            phase: RidePhase::Boarding,
            depart_at: now,
            arrive_at: GameInstant(now.0.saturating_add(cost.game_ms)),
            s_m: 0.0,
            length_m: f64::from(length_m),
            elapsed_ns: 0,
            passengers,
            fare_paid: cost.gold,
        }
    }

    /// Duration in game ms.
    pub fn duration_ms(&self) -> u64 {
        self.arrive_at.0 - self.depart_at.0
    }

    fn total_ns(&self) -> u64 {
        self.duration_ms().saturating_mul(NS_PER_MS)
    }

    /// Game ms left, rounded up (what a mid-ride skip passes on the clock).
    pub fn remaining_ms(&self) -> u64 {
        self.total_ns().saturating_sub(self.elapsed_ns).div_ceil(NS_PER_MS)
    }

    /// Moves the ride by `game_dt_ns` of game time (the clock's advance of one fixed tick). A ride
    /// `Halted` or `Arrived` does not move.
    #[expect(clippy::cast_precision_loss, reason = "ns below 2^53 (104 days) per ride; metres need no more")]
    pub fn tick(&mut self, game_dt_ns: u64) {
        if matches!(self.phase, RidePhase::Halted(_) | RidePhase::Arrived) {
            return;
        }
        let total = self.total_ns();
        self.elapsed_ns = self.elapsed_ns.saturating_add(game_dt_ns).min(total);
        if self.elapsed_ns >= total {
            self.finish();
        } else {
            self.phase = RidePhase::UnderWay;
            self.s_m = self.length_m * (self.elapsed_ns as f64 / total as f64);
        }
    }

    /// Resolves the ride at once (instant travel; a skipped ride): the same end state a full tick run has.
    pub fn skip(&mut self) {
        if !matches!(self.phase, RidePhase::Arrived) {
            self.elapsed_ns = self.total_ns();
            self.finish();
        }
    }

    fn finish(&mut self) {
        self.phase = RidePhase::Arrived;
        self.s_m = self.length_m;
    }
}
