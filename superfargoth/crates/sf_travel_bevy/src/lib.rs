//! Runs a [`TravelPlan`] in the world (travel.md "Instant travel"): the Bevy shell of `sf_travel`.
//!
//! One trip per player ([`ActiveTrips`]). A host starts it with [`TripStarter::start`], which refuses while that player
//! travels or while any fade runs, asks the world's fade for the move, and reserves the trip. [`run_trips`] then walks the
//! plan's effects in their order:
//!
//! - The fade picked the move up: the trip has really started. [`TripMsg::Departed`], then the effects up to the move
//!   (the payment, [`TripMsg::Effect`]). A move the fade never picks up ends as [`TripMsg::Cancelled`], nothing paid.
//! - [`TravelArrived`] (full black): the effects after the move (the clock skip), so time passes unseen.
//! - The fade is over: the rest ([`TripMsg::Arrived`]), and the trip is gone.
//!
//! The game answers the effects that are its own: money and the clock ([`TravelEffect::Pay`], [`TravelEffect::SkipClock`]).
//! A save load ([`StartBlackout`]) drops every trip: the loaded state replaces whatever it had changed.
//! While [`ActiveTrips::is_empty`] is false the host must not save ([`run_trips`] is in [`TravelSystems`]).
//! A move with followers asks for the traveller's party ([`StartTravel::party`]): the world's host takes along whoever
//! follows when the screen goes black. The plan's list is whom the fare counted, and `ring_m` a wish the host may read.

use std::collections::BTreeMap;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use bevy_math::{Quat, Vec3};
use sf_ids::PlayerId;
use sf_travel::{RideId, TravelEffect, TravelEvent, TravelEventKind, TravelPlan};
use sf_world::Location;
use sf_world_bevy::{FadeTransition, StartBlackout, StartTravel, StreamingSystems, TravelArrived};

#[cfg(test)]
mod tests;

/// Frames a requested move may wait for the fade before the trip is cancelled.
// tunables: const (message latency: the fade reads the request within a frame of it)
const REQUEST_FRAMES: u8 = 3;

/// What moves for a player: the entity the fade carries (a camera or a body) and how far it sits from the feet, where a
/// plan's landing pose is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traveler {
    pub entity: Entity,
    pub offset: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The move is requested; the fade has not started it.
    Requested { frames: u8 },
    /// Fading out to the move.
    Leaving,
    /// Moved: at black, then fading in.
    Landed,
}

/// A trip under way.
#[derive(Clone, Debug)]
pub struct Trip {
    pub plan: TravelPlan,
    pub traveler: Traveler,
    to: Location,
    /// The next of `plan.effects` to run.
    next: usize,
    stage: Stage,
}

impl Trip {
    /// It really started (the flag "the player is travelling" reads this).
    #[must_use]
    pub fn departed(&self) -> bool {
        !matches!(self.stage, Stage::Requested { .. })
    }

    /// The effects from the next one on, up to (and past) the first `stop` accepts.
    fn run_to(&mut self, stop: impl Fn(&TravelEffect) -> bool) -> Vec<TravelEffect> {
        let rest = &self.plan.effects[self.next..];
        let n = rest.iter().position(stop).map_or(rest.len(), |i| i + 1);
        let ran = rest[..n].to_vec();
        self.next += n;
        ran
    }
}

/// The trips under way, at most one per player.
#[derive(Resource, Default, Debug)]
pub struct ActiveTrips(BTreeMap<PlayerId, Trip>);

impl ActiveTrips {
    #[must_use]
    pub fn get(&self, player: PlayerId) -> Option<&Trip> {
        self.0.get(&player)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `player` is between departure and arrival.
    #[must_use]
    pub fn travelling(&self, player: PlayerId) -> bool {
        self.get(player).is_some_and(Trip::departed)
    }

    /// Drops every trip where it is (a load).
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// What a trip tells its host.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum TripMsg {
    /// The move started; the payment follows.
    Departed(TravelEvent),
    /// An effect the game applies (money, the clock).
    Effect { player: PlayerId, ride: RideId, effect: TravelEffect },
    /// The trip is over.
    Arrived(TravelEvent),
    /// The move never started: nothing was paid.
    Cancelled { player: PlayerId, ride: RideId },
}

/// Why a trip cannot start now. Nothing was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    AlreadyTravelling,
    /// A door, a load or another trip fades the screen.
    TransitionRunning,
    /// No streamed world to move in (no fade).
    NoWorld,
    /// The plan has no move.
    NoMove,
}

/// Starts trips ([`start`](Self::start)).
#[derive(SystemParam)]
pub struct TripStarter<'w> {
    trips: ResMut<'w, ActiveTrips>,
    fade: Option<ResMut<'w, FadeTransition>>,
    moves: Option<ResMut<'w, Messages<StartTravel>>>,
}

impl TripStarter<'_> {
    /// Asks for `plan`'s move and reserves the trip.
    ///
    /// # Errors
    /// [`StartError`]; nothing changed.
    pub fn start(&mut self, plan: TravelPlan, traveler: Traveler) -> Result<(), StartError> {
        let player = plan.departed.player;
        if self.trips.0.contains_key(&player) {
            return Err(StartError::AlreadyTravelling);
        }
        let (Some(fade), Some(moves)) = (self.fade.as_deref_mut(), self.moves.as_deref_mut()) else {
            return Err(StartError::NoWorld);
        };
        if fade.is_active() || !self.trips.0.is_empty() {
            return Err(StartError::TransitionRunning);
        }
        let landing = plan.effects.iter().find_map(|e| match e {
            TravelEffect::Teleport { to, with_followers, .. } => Some((to.clone(), *with_followers)),
            _ => None,
        });
        let Some((pose, party)) = landing else { return Err(StartError::NoMove) };
        let mut secs = (fade.fade_secs, fade.fade_secs);
        for e in &plan.effects {
            match e {
                TravelEffect::FadeOut { secs: s } => secs.0 = *s,
                TravelEffect::FadeIn { secs: s } => secs.1 = *s,
                _ => {}
            }
        }
        fade.time_next_travel(secs.0, secs.1);
        let to = Location::new(pose.at.worldspace.clone(), pose.at.pos.offset(traveler.offset));
        moves.write(StartTravel { traveler: traveler.entity, to: to.clone(), rotation: Quat::from_rotation_y(pose.yaw), reload: false, party });
        self.trips.0.insert(player, Trip { plan, traveler, to, next: 0, stage: Stage::Requested { frames: 0 } });
        Ok(())
    }
}

/// Where [`run_trips`] runs (`Update`, after the fade).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TravelSystems;

/// Advances every trip (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn run_trips(
    mut trips: ResMut<ActiveTrips>,
    mut fade: Option<ResMut<FadeTransition>>,
    mut arrived: MessageReader<TravelArrived>,
    mut loads: MessageReader<StartBlackout>,
    mut out: MessageWriter<TripMsg>,
) {
    let landed: Vec<(Entity, Location)> = arrived.read().map(|a| (a.traveler, a.to.clone())).collect();
    let load = loads.read().count() > 0;
    if trips.is_empty() {
        return;
    }
    if load {
        info!("travel: a load starts: the trip under way is dropped");
        trips.clear();
        return;
    }
    let mut over = Vec::new();
    for (player, trip) in &mut trips.0 {
        let (player, ride) = (*player, trip.plan.departed.ride);
        let here = landed.iter().any(|(e, to)| *e == trip.traveler.entity && *to == trip.to);
        let leaving = fade.as_ref().and_then(|f| f.departing()).is_some_and(|t| t.traveler == trip.traveler.entity && t.to == trip.to);
        if let Stage::Requested { frames } = trip.stage {
            if here || leaving {
                trip.stage = Stage::Leaving;
                out.write(TripMsg::Departed(trip.plan.departed));
                let effects = trip.run_to(|e| matches!(e, TravelEffect::Teleport { .. }));
                tell(&mut out, player, ride, effects);
            } else if frames >= REQUEST_FRAMES {
                warn!("travel: the move to {:?} never started: the trip is cancelled, nothing paid", trip.to.worldspace);
                out.write(TripMsg::Cancelled { player, ride });
                if let Some(fade) = fade.as_deref_mut() {
                    fade.forget_next_timing();
                }
                over.push(player);
            } else {
                trip.stage = Stage::Requested { frames: frames + 1 };
            }
        }
        if trip.stage == Stage::Leaving && here {
            trip.stage = Stage::Landed;
            let effects = trip.run_to(|e| matches!(e, TravelEffect::FadeIn { .. }));
            tell(&mut out, player, ride, effects);
        } else if trip.stage == Stage::Landed && !fade.as_ref().is_some_and(|f| f.is_active()) {
            let effects = trip.run_to(|_| false);
            tell(&mut out, player, ride, effects);
            over.push(player);
        }
    }
    for player in over {
        trips.0.remove(&player);
    }
}

/// The host's share of `effects`: the fade and the move are the world's, done by now.
fn tell(out: &mut MessageWriter<TripMsg>, player: PlayerId, ride: RideId, effects: Vec<TravelEffect>) {
    for effect in effects {
        match effect {
            TravelEffect::Event(e) if e.kind == TravelEventKind::Arrived => {
                out.write(TripMsg::Arrived(e));
            }
            TravelEffect::Event(e) if e.kind == TravelEventKind::Departed => {
                out.write(TripMsg::Departed(e));
            }
            TravelEffect::Event(_) | TravelEffect::FadeOut { .. } | TravelEffect::FadeIn { .. } | TravelEffect::Teleport { .. } => {}
            effect @ (TravelEffect::Pay { .. } | TravelEffect::SkipClock { .. }) => {
                out.write(TripMsg::Effect { player, ride, effect });
            }
        }
    }
}

/// [`ActiveTrips`], [`TripMsg`] and [`run_trips`]. The world's streaming plugin brings the fade and its messages.
pub struct SfTravelPlugin;

impl Plugin for SfTravelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveTrips>()
            .add_message::<TripMsg>()
            .add_message::<StartBlackout>()
            .add_message::<TravelArrived>()
            .add_systems(Update, run_trips.in_set(TravelSystems).after(StreamingSystems::Transition));
    }
}
