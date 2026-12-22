//! The event-time witness check (`AI19b`; ai.md "Cost and budget" → "Event-time queries",
//! world-reactions.md "Pipeline" 2): who was there when something happened, and who of them saw it.
//! Tier-independent (a tier 0 actor answers as a tier 2 one), outside the per-tick ray budget,
//! synchronous: the caller's [`LineOfSight`] is cast now, not queued.
//!
//! [`witness_check`]: every candidate whose feet are within `radius_m` of the event, nearest first
//! (`ActorKey` on ties), at most `max`; each one *saw* it when the culprit's chest is in its sight
//! range and cone with a rate at or above `skip_gain` ([`sight_rate`], never "seen before": an event
//! is a first look) and a ray reaches the chest, or the head when the chest is blocked (the sight
//! system's rule). Rays are cast in two batches (every chest, then the blocked ones' heads).
//!
//! Bevy-free; the host query over the live actors and the crime seam are `sf_ai_bevy::witness`.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_ids::ActorKey;

use crate::perception::PerceptTarget;
use crate::profile::{SightConfig, SightParams};
use crate::sight::{LineOfSight, LosRay, RayKind, RaySubject, SightBudget, SightCheck, sight_rate};

/// The witness tunables (`ai.perception.witness_radius_m`, `ai.perception.witness_max`; bound in
/// `sf_ai_bevy`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WitnessConfig {
    /// Who counts as there, meters from the event (a request may pass its own).
    pub radius_m: f32,
    /// Most witnesses one event lists (the nearest kept).
    pub max: u32,
}

impl Default for WitnessConfig {
    fn default() -> Self {
        Self {
            // tunables: const (bound from ai.perception.witness_radius_m in sf_ai_bevy; Guess)
            radius_m: 25.0,
            // tunables: const (bound from ai.perception.witness_max in sf_ai_bevy; Guess)
            max: 32,
        }
    }
}

/// What was witnessed: the event's place and the culprit's body points (both the place when the
/// culprit is unknown or has no body).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WitnessTarget {
    /// The event's position: the radius is measured from it.
    pub at: WorldPos,
    /// The culprit, if known: the subject of the rays.
    pub culprit: Option<PerceptTarget>,
    /// The first ray's end (the culprit's chest).
    pub chest: WorldPos,
    /// The fallback ray's end (the culprit's head).
    pub head: WorldPos,
}

impl WitnessTarget {
    /// An event with no body to look at: every ray ends at `at`.
    #[must_use]
    pub fn at_place(at: WorldPos) -> Self {
        Self { at, culprit: None, chest: at, head: at }
    }
}

/// One actor the host offers as a possible witness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WitnessCandidate {
    pub actor: ActorKey,
    /// Its feet (the radius test).
    pub feet: WorldPos,
    /// Its eye (the rays' start).
    pub eye: WorldPos,
    /// Its facing (any non-zero length).
    pub facing: Vec3,
    /// Its resolved sight (`EffectivePerception::sight`, or the globals').
    pub sight: SightParams,
    /// The culprit's visibility to it, 0..1 (crime's detection rules over light and look).
    pub visibility: f32,
    /// Its alertness toward the culprit (`AwarenessMeter::alertness`).
    pub alertness: f32,
}

/// One witness: the index of its [`WitnessCandidate`], how far it stood, and whether it saw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WitnessSeen {
    pub index: usize,
    pub actor: ActorKey,
    pub distance_m: f32,
    pub saw: bool,
}

/// Reused buffers for [`witness_check`].
#[derive(Debug, Default)]
pub struct WitnessScratch {
    rays: Vec<LosRay>,
    clear: Vec<bool>,
    slots: Vec<usize>,
}

/// The witnesses of `target` among `candidates`, nearest first, at most `cfg.max`, within
/// `radius_m` (module docs). `out` is cleared first.
#[allow(clippy::too_many_arguments)]
pub fn witness_check(
    cfg: &WitnessConfig,
    radius_m: f32,
    sight_cfg: &SightConfig,
    budget: &SightBudget,
    target: &WitnessTarget,
    candidates: &[WitnessCandidate],
    los: &mut impl LineOfSight,
    scratch: &mut WitnessScratch,
    out: &mut Vec<WitnessSeen>,
) {
    out.clear();
    if !(radius_m.is_finite() && radius_m >= 0.0) {
        return;
    }
    for (index, c) in candidates.iter().enumerate() {
        let distance_m = c.feet.delta_f32(target.at).length();
        if distance_m.is_finite() && distance_m <= radius_m {
            out.push(WitnessSeen { index, actor: c.actor, distance_m, saw: false });
        }
    }
    out.sort_unstable_by(|a, b| a.distance_m.total_cmp(&b.distance_m).then(a.actor.cmp(&b.actor)));
    out.truncate(usize::try_from(cfg.max).unwrap_or(usize::MAX));

    let subject = target.culprit.map_or(RaySubject::Id(0), RaySubject::Target);
    let WitnessScratch { rays, clear, slots } = scratch;
    // Pass 1: the chest of every witness that has the culprit in its range and cone.
    rays.clear();
    slots.clear();
    for (slot, w) in out.iter().enumerate() {
        let c = &candidates[w.index];
        let check = SightCheck {
            observer: c.eye,
            facing: c.facing,
            target: target.chest,
            seen_before: false,
            kept: false,
            visibility: c.visibility,
            alertness: c.alertness,
        };
        if sight_rate(&c.sight, sight_cfg, budget, &check).is_some() {
            rays.push(LosRay { owner: c.actor, kind: RayKind::Sight, subject, from: c.eye, to: target.chest });
            slots.push(slot);
        }
    }
    cast(los, rays, clear);
    // Pass 2: the head of each one whose chest ray was blocked.
    let mut blocked = Vec::new();
    for ((&slot, &ok), ray) in slots.iter().zip(clear.iter()).zip(rays.iter()) {
        if ok {
            out[slot].saw = true;
        } else {
            blocked.push((slot, LosRay { to: target.head, ..*ray }));
        }
    }
    if blocked.is_empty() {
        return;
    }
    rays.clear();
    rays.extend(blocked.iter().map(|(_, r)| *r));
    cast(los, rays, clear);
    for ((slot, _), &ok) in blocked.iter().zip(clear.iter()) {
        out[*slot].saw = ok;
    }
}

fn cast(los: &mut impl LineOfSight, rays: &[LosRay], clear: &mut Vec<bool>) {
    clear.clear();
    clear.resize(rays.len(), false);
    if !rays.is_empty() {
        los.cast(rays, clear);
    }
}
