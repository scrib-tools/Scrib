//! The engine's host of people the AI moves (`docs/briefs/after/people-host.md`): what ties an AI order to a drawn body.
//! `performer`: who has which part of the body. `held_host`: hands that take, hold and use things, for people and
//! for a player's body. `npc_hold`: a person picks up, puts down, uses and gives a thing, from where its own arm reaches.
//! `lead_in`: a piece drawn out before a seat is used. `footing`: where a body stands free beside a slot.
//! `slot_use`: a person walks to a seat or a bed, gets in, stays and gets out.
//! `activity`: a person performs an activity record (sits down, takes a cup, drinks, puts it back). `doing`: a schedule's window
//! picks activities by what a place offers. `standing`: clips on a body that stands at a spot. `body_lost`: what ends when
//! something else takes the body.
//! `directive_drive`: who has an order walks to a place, investigates, leads somebody or follows them (`follow`), through doors too.
//! `in_view`: whom a player can see. `run_ops`, `mesh_memo`: the parts of a walk.
//! `errand`: fetch a thing, carry it, put it down or hand it over. `stand_in`: a move that has no clip yet. `names`: what a body's animation graph has to offer.
//!
//! A game marks who the AI moves ([`Person`]) and whom a script moves ([`Scripted`]); records, clips and dialogue stay its own.

use bevy_ecs::prelude::*;
use sf_physics_bevy::sf_physics::HolderLimits;

pub mod activity;
pub mod body_lost;
pub mod directive_drive;
pub mod doing;
pub mod errand;
pub mod footing;
pub mod follow;
pub mod held_host;
pub mod in_view;
pub mod lead_in;
pub mod mesh_memo;
pub mod names;
pub mod npc_hold;
pub mod performer;
pub mod run_ops;
pub mod slot_use;
pub mod stand_in;
pub mod standing;

/// Somebody the AI moves: the host draws what the hands do and goes on with the next use when one is stopped. The game's
/// walker component brings it and takes it away with itself.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Person;

/// A character whose moves a script of the host's plays (a test level's actor): no order of the AI moves it, so it
/// neither wanders nor makes gestures of its own.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Scripted;

/// What a [`Person`]'s hands lift, drag and throw; without it an average holder's. The game sets it from its own stats.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HandLimits(pub HolderLimits);

/// Eye height over standing height (Drillis and Contini 1966 segment ratios, 0.936 H).
// tunables: const (anthropometry: a body proportion, not a trade-off; the body sets the height)
pub const EYE_RATIO: f32 = 0.936;
