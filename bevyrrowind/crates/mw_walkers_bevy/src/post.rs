//! An NPC's post (`AI_W` distance 0: shopkeepers, guards): which place and yaw it is, and when the NPC may turn back to it.
//!
//! - **Which place.** A `StayNear` of radius 0 from the schedule (or a `Do` with nothing to do), or from the record before any package that goes somewhere
//!   ([`PackageExtra::Post`]), is kept at its saved `home`, which the far tier uses too ([`kept`]); its yaw is the
//!   placement's when the home is the placement ([`Spot`]). Any other (a script's, an `AI_W` reached after an `AI_T`) is
//!   kept where the actor stands when it is first served ([`crate::directive_drive`]).
//! - **Turning back.** The wander turns the body (`mw_ai::WanderDriver`, through the mover's `desired_facing` as every other
//!   turn) as soon as no part has the pose, but not while the NPC is in a talk or looks at the player and would then have
//!   its back to it ([`attend`]).

use bevy_ecs::prelude::*;
use mw_ai::packages::PackageExtra;
use mw_ai::placed::PlacedActors;
use mw_game_core::player::{PlayerBody, PlayerCharacter};
use sf_action_bevy::ActionBody;
use sf_ai::alloc::Pin;
use sf_ai::{Directive, DirectiveKind, DirectiveSource};
use sf_ai_bevy::{AiAwareness, AiPerceptClock, AiPerceptionSettings, AiPin};
use sf_controller::CharacterFrame;
use sf_controller_bevy::{Dormant, Mover};
use sf_ids::ActorKey;
use sf_stats_bevy::{StatTableRes, Stats};
use sf_world::{Location, WorldspaceId};

use crate::directives::AiPackageExtras;
use crate::head_track::{HeadCandidate, HeadTrackSettings, Tracker, host_hidden_magnitudes, seen_player, sight_window, tracks};
use crate::light_inputs::LightRecords;
use crate::physics::Dead;
use crate::walkers::{ActorSpace, Walker};

/// Where the content places who keeps a post.
#[derive(Resource, Clone, Debug, Default)]
pub struct Placed(pub PlacedActors);

/// A place and the engine yaw somebody faces there.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub at: Location,
    pub yaw: f32,
}

impl Placed {
    /// The placement of `actor`; `turn` is the content's ([`crate::poses::content_turn`]).
    pub(crate) fn spot(&self, actor: ActorKey, turn: bevy_math::Quat) -> Option<Spot> {
        let (space, pose) = self.0.get(actor)?;
        Some(Spot { at: Location::new(space.clone(), pose.pos), yaw: crate::poses::placement_yaw(pose.rotation, turn) })
    }
}

/// How far apart two notes of the same place may be, m.
// tunables: const (numeric noise: the same point through f32 offsets from different origins)
const SAME_SPOT_M: f32 = 0.01;

impl Spot {
    /// The yaw, if `at` is this place.
    pub(crate) fn yaw_at(&self, at: &Location) -> Option<f32> {
        let here = self.at.worldspace == at.worldspace && self.at.pos.delta_f32(at.pos).with_y(0.0).length() <= SAME_SPOT_M;
        here.then_some(self.yaw)
    }
}

/// The fixed place the served `d` keeps an actor in `space` at (module docs); `None`: where it first serves.
pub(crate) fn kept<'a>(d: &'a Directive, extras: Option<&AiPackageExtras>, space: &WorldspaceId) -> Option<&'a Location> {
    let (DirectiveKind::StayNear { .. } | DirectiveKind::Do(_)) = &d.spec.kind else { return None };
    let (home, radius) = d.spec.kind.stay_near()?;
    let fixed = match d.spec.source {
        DirectiveSource::Schedule => true,
        DirectiveSource::Record => matches!(extras.and_then(|e| e.get(d.id)), Some(PackageExtra::Post(_))),
        _ => false,
    };
    (fixed && radius <= 0.0 && home.worldspace == *space).then_some(home)
}

/// Before the wander: who on post does not turn back to its yaw yet (module docs). The look is the head tracking's own rule
/// on the tick's poses, without its exception for enemies: a fight has the body.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn attend(
    heads: Option<Res<HeadTrackSettings>>,
    (clock, perception): (Option<Res<AiPerceptClock>>, Option<Res<AiPerceptionSettings>>),
    lights: Option<Res<LightRecords>>,
    table: Option<Res<StatTableRes>>,
    players: Query<(&ActionBody, Has<Dead>), With<PlayerBody>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    mut walkers: Query<(&Mover, &ActorSpace, &mut Walker, Option<&AiAwareness>, Option<&AiPin>), Without<Dormant>>,
) {
    let rules = heads.map(|h| h.rules).unwrap_or_default();
    let window = sight_window(clock.as_deref(), perception.as_deref());
    let player = players.iter().next().map(|(body, dead)| {
        let (invisibility, chameleon) = host_hidden_magnitudes(table.as_deref(), sheets.iter());
        HeadCandidate { feet: body.loco.position, dead, invisibility, chameleon, seen: false }
    });
    for (mover, space, mut walker, awareness, pin) in &mut walkers {
        let planner = &walker.driver.planner;
        let Some(post) = planner.facing.filter(|_| planner.keeps_post()) else { continue };
        let talks = pin.is_some_and(|p| p.0 == Pin::Dialogue);
        let attends = talks
            || player.is_some_and(|p| {
                let p = HeadCandidate { seen: seen_player(awareness, window), ..p };
                let interior = lights.as_deref().is_some_and(|l| l.interiors.contains_key(&space.0));
                let looks = |yaw: f32| {
                    let frame = CharacterFrame::new(mover.loco.position, yaw);
                    tracks(&Tracker { frame, knocked_down: false, interior, engaged: false }, &p, &rules)
                };
                p.seen && looks(mover.loco.motion.yaw) && !looks(post)
            });
        if walker.driver.attends != attends {
            walker.driver.attends = attends;
        }
    }
}
