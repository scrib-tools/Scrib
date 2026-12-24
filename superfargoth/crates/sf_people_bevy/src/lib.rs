//! The engine's host of people the AI moves (`docs/briefs/after/people-host.md`): what ties an AI order to a drawn body.
//! `performer`: who has which part of the body. `held_host`: hands that take, hold and use things, for people and
//! for a player's body. `stand_in`: a move that has no clip yet. `names`: what a body's animation graph has to offer.
//!
//! A game marks who the AI moves ([`Person`]) and whom a script moves ([`Scripted`]); records, clips and dialogue stay its own.

use bevy_ecs::prelude::*;

pub mod held_host;
pub mod names;
pub mod performer;
pub mod stand_in;

/// Somebody the AI moves: the host draws what the hands do and goes on with the next use when one is stopped. The game's
/// walker component brings it and takes it away with itself.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Person;

/// A character whose moves a script of the host's plays (a test level's actor): no order of the AI moves it, so it
/// neither wanders nor makes gestures of its own.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Scripted;
