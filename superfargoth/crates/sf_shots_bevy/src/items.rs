//! The seam to a game's items: what the host of a shot asks of the things that are shot.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_combat_bevy::ShotReleased;
use sf_combat_bevy::lodge::ShotTaken;
use sf_coords::WorldTransform;
use sf_records::RecordId;
use sf_rpg::{ActorKey, Attrs};
use sf_world::{Placement, PlacementId, PlacementOverlay, WorldspaceId};

use crate::body::STICK;
use crate::flight::Loosed;
use crate::look::StandIn;

/// What a game says of the things that are shot. One of them is a record and what the piece says of itself ([`Attrs`]: its wear, its
/// charge, whatever the game keeps there); no more is known of it here.
pub trait ShotItems: Send + Sync + 'static {
    /// Somebody let go: what flies, its piece taken from whoever shot it; or why nothing does, and then nothing is taken.
    fn shoot(&self, world: &mut World, released: &ShotReleased) -> Result<Loosed, &'static str>;
    /// The asset `item` is drawn as; `None`: it has none, and [`Self::stand_in`] is seen.
    fn model(&self, world: &World, item: &RecordId) -> Option<String>;
    /// What `item` is drawn as without a model, or with one that does not load; a plain stick unless the game knows better.
    fn stand_in(&self, _world: &mut World, _item: &RecordId) -> StandIn {
        STICK
    }
    /// How far `item` reaches about its origin, from min to max, its front along -Z; `None`: its [`Self::body_model`] says so.
    fn bounds(&self, _world: &World, _item: &RecordId) -> Option<[Vec3; 2]> {
        None
    }
    /// The model of `item` as [`PhysicsBodySource`](sf_physics_bevy::PhysicsBodySource) is asked for its shape.
    fn body_model(&self, world: &World, item: &RecordId) -> Option<String>;
    /// Where a piece comes to rest that does not stay `from` where it is: it dropped or bounced off. `None`: physics moves it there.
    fn fallen(&self, _world: &World, _worldspace: &WorldspaceId, _from: &WorldTransform) -> Option<WorldTransform> {
        None
    }
    /// Whether the player would miss this `piece`: it does not count for the cap, and time does not take it.
    fn missed(&self, world: &World, item: &RecordId, piece: &Attrs) -> bool;
    /// Lays `piece` into `overlay`, an ordinary thing of the game that can be taken; `None`: it cannot be.
    fn lay(&self, world: &World, overlay: &mut PlacementOverlay, worldspace: &WorldspaceId, item: &RecordId, piece: &Attrs, transform: WorldTransform) -> Option<Placement>;
    /// Spawns what [`Self::lay`] laid, once its cell is there.
    fn show(&self, world: &mut World, worldspace: &WorldspaceId, placement: Placement);
    /// Takes one that was laid out of the world, whether or not it is spawned.
    fn remove(&self, world: &mut World, id: PlacementId);
    /// A body took this `piece`: whose things it is among now; `None`: nobody's, it is gone.
    fn keep(&self, world: &mut World, taken: &ShotTaken, item: &RecordId, piece: &Attrs) -> Option<ActorKey>;
    /// The overlay owner of a shot's number ([`crate::stick`]): a word in the game's saves, so the game's to name.
    fn mark(&self) -> &'static str;
}

/// The game's [`ShotItems`].
#[derive(Resource, Clone)]
pub struct ItemsShot(pub Arc<dyn ShotItems>);
