//! Operator replacement (travel.md "Operators and replacement"): vacancy, the delay in game time, a spawn
//! request once the board point is out of every player's view and far enough, the host's report, and the
//! orphan check. Pure state over [`TravelBook`]; the host spawns and reports.

use std::collections::HashSet;

use sf_ids::{ActorKey, GameInstant};
use sf_records::RecordId;
use sf_world::Location;

use crate::book::TravelBook;
use crate::model::{OperatorStatus, StopKey};
use crate::params::TravelParams;

/// One player's view, passed in as data. `fov` is the full cone angle in radians: pass the widest (the
/// frustum's diagonal) so the cone covers the frustum.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewSample {
    pub pos: Location,
    pub forward: [f32; 3],
    pub fov: f32,
}

impl ViewSample {
    /// Whether `point` is inside this view's cone, or closer than `min_dist_m` (metres, 3D).
    fn blocks(&self, point: &Location, min_dist_m: f32) -> bool {
        if self.pos.worldspace != point.worldspace {
            return false;
        }
        let d = self.pos.pos.delta(point.pos);
        let dist = d.length();
        if dist < f64::from(min_dist_m) {
            return true;
        }
        let f = self.forward.map(f64::from);
        let flen = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if flen == 0.0 {
            return false;
        }
        let cos = (d.x * f[0] + d.y * f[1] + d.z * f[2]) / (dist * flen);
        cos >= f64::from(self.fov * 0.5).cos()
    }
}

/// The core asks the host to spawn an ordinary actor from `template` at `at`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnRequest {
    pub template: RecordId,
    pub at: Location,
    pub slot: StopKey,
}

/// A stop that has departures but no `Live` or `Pending` operator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orphan {
    pub stop: StopKey,
    pub network: RecordId,
}

impl Orphan {
    /// The line the host logs.
    pub fn log_line(&self) -> String {
        format!("travel: orphan stop {} ({})", self.stop.0.as_str(), self.network.as_str())
    }
}

/// Spawn requests the host has been sent and not yet answered: not saved (a load asks again).
#[derive(Debug, Default)]
pub struct ReplacementState {
    requested: HashSet<StopKey>,
}

impl ReplacementState {
    pub fn is_requested(&self, stop: &StopKey) -> bool {
        self.requested.contains(stop)
    }

    /// The host could not spawn: ask again on a later tick.
    pub fn cancel(&mut self, stop: &StopKey) {
        self.requested.remove(stop);
    }
}

fn delay_ms(params: &TravelParams) -> u64 {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a non-negative ms count")]
    let ms = (f64::from(params.replace_delay_s.max(0.0)) * 1000.0).round() as u64;
    ms
}

impl TravelBook {
    /// The operator of `stop` died or despawned at `now`.
    pub fn mark_vacant(&mut self, stop: &StopKey, now: GameInstant) -> bool {
        self.set_operator(stop, |s| {
            s.actor = None;
            s.status = OperatorStatus::Vacant { since: now };
        })
    }

    /// One host tick: `Vacant { since }` becomes `Pending { spawn_after: since + delay }`; a pending stop
    /// past its time whose board point is out of every view and farther than `spawn_min_dist_m` yields
    /// one [`SpawnRequest`] (once, until answered or cancelled).
    pub fn replacement_tick(
        &mut self,
        state: &mut ReplacementState,
        now: GameInstant,
        views: &[ViewSample],
        params: &TravelParams,
    ) -> Vec<SpawnRequest> {
        let delay = delay_ms(params);
        let mut out = Vec::new();
        for key in self.operator_stops().to_vec() {
            let Some(stop) = self.stop(&key) else { continue };
            let Some(slot) = &stop.operator else { continue };
            match slot.status {
                OperatorStatus::Vacant { since } => {
                    let spawn_after = GameInstant(since.0.saturating_add(delay));
                    self.set_operator(&key, |s| s.status = OperatorStatus::Pending { spawn_after });
                }
                OperatorStatus::Pending { spawn_after } if now >= spawn_after && !state.requested.contains(&key) => {
                    let Some(board) = stop.board.clone() else { continue };
                    if views.iter().any(|v| v.blocks(&board, params.spawn_min_dist_m)) {
                        continue;
                    }
                    out.push(SpawnRequest { template: slot.template.clone(), at: board, slot: key.clone() });
                    state.requested.insert(key);
                }
                _ => {}
            }
        }
        out
    }

    /// The host spawned the replacement: the stop is `Live` with its new actor.
    pub fn operator_spawned(&mut self, state: &mut ReplacementState, stop: &StopKey, actor: ActorKey) -> bool {
        state.requested.remove(stop);
        self.set_operator(stop, |s| {
            s.actor = Some(actor);
            s.status = OperatorStatus::Live;
        })
    }

    /// Every stop with departures that has no `Live` or `Pending` operator. Run at load and after each
    /// network patch; the host logs each [`Orphan::log_line`] (the game-data target is none).
    pub fn orphans(&self) -> Vec<Orphan> {
        let mut out = Vec::new();
        for (network, net) in self.networks() {
            for stop in &net.stops {
                let served = stop
                    .operator
                    .as_ref()
                    .is_some_and(|o| matches!(o.status, OperatorStatus::Live | OperatorStatus::Pending { .. }));
                if !self.outgoing(&stop.key).is_empty() && !served {
                    out.push(Orphan { stop: stop.key.clone(), network: network.clone() });
                }
            }
        }
        out
    }
}
