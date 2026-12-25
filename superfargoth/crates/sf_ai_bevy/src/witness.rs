//! The event-time witness query (`AI19b`; ai.md "Cost and budget" → "Event-time queries",
//! world-reactions.md "Pipeline" 2, crime.md "Witnesses"): [`AiWitnesses`], a system param that
//! answers "who was there, and who saw it" for one event, now, over every simulated observer
//! (any [`crate::AiTier`], outside the tick's ray budget), through `sf_ai::witness_check`.
//!
//! - **Who:** every [`AiObserver`] actor with a `Mover`, in a fight an `ActionBody`, or an [`AiStands`], not `Dormant`, whose feet are within the
//!   radius of the event (`ai.perception.witness_radius_m`, or the caller's), nearest first, at most
//!   `ai.perception.witness_max`. The culprit's own body is skipped.
//! - **Saw:** the culprit's chest (head if the chest is blocked) in the observer's resolved sight
//!   range and cone, with crime's detection rules over the culprit's light and look
//!   ([`crate::detection`]) as visibility and the observer's alertness toward it, and a ray of the
//!   app's ground probe `G` cast now (synchronously, not queued; no probe yet: nobody saw). A culprit
//!   unknown or without a body: the rays end at the event's place, fully visible.
//! - **Band:** the observer's awareness band toward the culprit (`Unaware` for an unknown one).
//! - **Can report:** false for an actor carrying [`AiCannotReport`] (the host's: dead, downed, the
//!   culprit's allies and followers) and for a player's character.
//!
//! [`CrimeWitnesses`] is crime's `WitnessQuery` over it: the offender's `PlayerId` to its
//! `PlayerKey` is the host's map (crime's `CrimeView`); `heard` is "within the request's radius" (the
//! tier 1 hearing rule, distance only: spaces are not modelled yet, as in sight); `visibility` is the
//! culprit's visibility to a witness that saw, 0 otherwise.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use sf_action_bevy::ActionBody;
use sf_ai::{
    AwarenessBand, LosRay, PerceptTarget, VisibilityFactors, WitnessCandidate, WitnessScratch, WitnessSeen, WitnessTarget,
    witness_check,
};
use sf_controller::{GroundProbe, forward};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_crime::{Witness, WitnessQuery, WitnessRequest};
use sf_ids::{ActorKey, PlayerId, PlayerKey};

use crate::AiActor;
use crate::detection::{AiDetectionRules, AiVisibilityFactors, check_visibility};
use crate::light::AiLightExposure;
use crate::memory::AiStands;
use crate::perception::{AiAwareness, AiEffectivePerception, AiObserver, AiPerceptionSettings, Perceivable, PerceivablePose};
use crate::sight::{AiPerceptClock, LosScratch, ProbeLos, global_perception};

/// An actor that may witness but never reports (crime.md "Witnesses": the dead, the downed, the
/// culprit's allies and followers). Written by the host or adapter.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiCannotReport;

/// One witness of an event (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WitnessSight {
    pub entity: Entity,
    pub actor: ActorKey,
    pub distance_m: f32,
    pub saw: bool,
    pub band: AwarenessBand,
    /// The culprit's visibility to it, 0..1, when it saw; 0 otherwise.
    pub visibility: f32,
    pub can_report: bool,
}

type Observers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static AiActor,
        &'static AiObserver,
        AnyOf<(&'static Mover, &'static ActionBody, &'static AiStands)>,
        &'static AiAwareness,
        Option<&'static AiEffectivePerception>,
        Has<AiCannotReport>,
    ),
    Without<Dormant>,
>;

type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Perceivable,
        Option<&'static Mover>,
        Option<&'static PerceivablePose>,
        Option<&'static AiLightExposure>,
        Option<&'static AiVisibilityFactors>,
    ),
>;

/// The event-time witness query over ground probe `G` (module docs). Read-only: use it from any
/// system after the movers moved.
#[derive(SystemParam)]
pub struct AiWitnesses<'w, 's, G: GroundProbe + Resource> {
    settings: Res<'w, AiPerceptionSettings>,
    clock: Res<'w, AiPerceptClock>,
    rules: Res<'w, AiDetectionRules>,
    probe: Option<Res<'w, G>>,
    observers: Observers<'w, 's>,
    bodies: Bodies<'w, 's>,
}

/// The culprit's body as the rays see it.
struct Body {
    entity: Option<Entity>,
    target: WitnessTarget,
    velocity: Vec3,
    light: Option<f32>,
    factors: VisibilityFactors,
}

impl<G: GroundProbe + Resource> AiWitnesses<'_, '_, G> {
    /// The witnesses of an event at `at` by `culprit` (none: unknown), within `radius_m` (none: the
    /// tunable), nearest first.
    #[must_use]
    pub fn witnesses(&self, at: WorldPos, culprit: Option<PerceptTarget>, radius_m: Option<f32>) -> Vec<WitnessSight> {
        let s = &*self.settings;
        let tick = self.clock.tick;
        let now = self.clock.clock();
        let body = self.body(at, culprit);
        let global = global_perception(s, tick);
        let rules = &*self.rules.0;

        let mut candidates = Vec::new();
        let mut extra = Vec::new();
        for (entity, actor, obs, (mover, fighter, stands), meter, eff, cannot) in &self.observers {
            if Some(entity) == body.entity || culprit == Some(PerceptTarget::Actor(actor.0)) {
                continue;
            }
            let moved = mover.map(|m| &m.loco).or(fighter.map(|f| &f.loco)).map(|l| (l.position, l.motion.yaw));
            let Some((feet, yaw)) = moved.or(stands.map(|s| (s.feet, s.yaw))) else { continue };
            let eff = eff.map_or(&global, |e| &e.0);
            let mut eye = feet.offset(Vec3::Y * obs.eye_m);
            if let Some(own) = stands.filter(|_| moved.is_none()) {
                // tunables: const (a centimetre clear of its own surface)
                eye = eye.offset(eye.delta_f32(body.target.chest).with_y(0.0).normalize_or_zero() * (own.radius + 0.01));
            }
            let facing = forward(yaw);
            let visibility = match culprit {
                Some(_) => check_visibility(
                    rules,
                    &body.factors,
                    body.light,
                    body.velocity,
                    facing,
                    eye.delta_f32(body.target.chest),
                    eff.sight.darkness,
                ),
                None => 1.0,
            };
            let (alertness, band) = match culprit {
                Some(t) => (meter.0.alertness(&eff.cfg, t, now), meter.0.band(t)),
                None => (1.0, AwarenessBand::Unaware),
            };
            candidates.push(WitnessCandidate { actor: actor.0, feet, eye, facing, sight: eff.sight, visibility, alertness });
            extra.push((entity, band, !(cannot || actor.0.is_player())));
        }

        let radius = radius_m.unwrap_or(s.witness.radius_m);
        let mut seen: Vec<WitnessSeen> = Vec::new();
        let mut scratch = WitnessScratch::default();
        if let Some(probe) = self.probe.as_deref() {
            let mut los_scratch = LosScratch::default();
            let mut los = ProbeLos { probe, scratch: &mut los_scratch };
            witness_check(&s.witness, radius, &s.sight, &s.budget, &body.target, &candidates, &mut los, &mut scratch, &mut seen);
        } else {
            // No ground probe yet: no ray can confirm a line of sight, so nobody saw (as sight waits).
            let mut blind = |_: &LosRay| false;
            witness_check(&s.witness, radius, &s.sight, &s.budget, &body.target, &candidates, &mut blind, &mut scratch, &mut seen);
        }
        seen.iter()
            .map(|w| {
                let (entity, band, can_report) = extra[w.index];
                let visibility = if w.saw { candidates[w.index].visibility.clamp(0.0, 1.0) } else { 0.0 };
                WitnessSight { entity, actor: w.actor, distance_m: w.distance_m, saw: w.saw, band, visibility, can_report }
            })
            .collect()
    }

    /// Crime's `WitnessQuery` over this query; `player_key` maps an offender to its character.
    pub fn crime<F: Fn(PlayerId) -> Option<PlayerKey>>(&self, player_key: F) -> CrimeWitnesses<'_, '_, '_, G, F> {
        CrimeWitnesses { query: self, player_key }
    }

    fn body(&self, at: WorldPos, culprit: Option<PerceptTarget>) -> Body {
        let unknown =
            Body { entity: None, target: WitnessTarget::at_place(at), velocity: Vec3::ZERO, light: None, factors: VisibilityFactors::default() };
        let Some(culprit) = culprit else { return unknown };
        for (entity, p, mover, pose, light, look) in &self.bodies {
            if p.target != culprit {
                continue;
            }
            let from_mover = mover.map(|m| (m.loco.position, m.loco.motion.velocity));
            let Some((feet, velocity)) = from_mover.or(pose.map(|q| (q.feet, q.velocity))) else { continue };
            return Body {
                entity: Some(entity),
                target: WitnessTarget {
                    at,
                    culprit: Some(culprit),
                    chest: feet.offset(Vec3::Y * p.chest_m),
                    head: feet.offset(Vec3::Y * p.head_m),
                },
                velocity,
                light: light.map(|l| l.0),
                factors: look.copied().unwrap_or_default().factors(),
            };
        }
        Body { target: WitnessTarget { culprit: Some(culprit), ..unknown.target }, ..unknown }
    }
}

/// Crime's `WitnessQuery` over [`AiWitnesses`] (module docs).
pub struct CrimeWitnesses<'a, 'w, 's, G: GroundProbe + Resource, F> {
    query: &'a AiWitnesses<'w, 's, G>,
    player_key: F,
}

impl<G: GroundProbe + Resource, F: Fn(PlayerId) -> Option<PlayerKey>> WitnessQuery for CrimeWitnesses<'_, '_, '_, G, F> {
    fn witnesses(&self, q: &WitnessRequest) -> Vec<Witness> {
        let culprit = (self.player_key)(q.offender).map(PerceptTarget::Player);
        self.query
            .witnesses(q.at, culprit, Some(q.radius_m))
            .into_iter()
            .map(|w| Witness {
                actor: w.actor,
                saw: w.saw,
                heard: true,
                is_victim: q.victim == Some(w.actor),
                can_report: w.can_report,
                band: w.band,
                visibility: w.visibility,
            })
            .collect()
    }
}
