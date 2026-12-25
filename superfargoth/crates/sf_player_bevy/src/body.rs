//! The player's body and the view of it: what every playable character is made of, whatever it looks like. The game adds its
//! own marker, its grid, what is drawn and its controls.

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use big_space::prelude::CellCoord;
use sf_action::{ActionState, CharacterId, CharacterParams, PlayerId};
use sf_action_bevy::{ActionBody, ActionCharacter, PlayerControls, PlayerInput};
use sf_camera::Look;
use sf_camera_bevy::PlayerCamera;
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;

/// A character that a player drives, before it stands in the world.
#[derive(Clone, Debug)]
pub struct PlayerSpawn {
    pub character: CharacterId,
    pub player: PlayerId,
    /// The state it begins in ([`ActionState::new`] of the move rules' resting move, or a saved one).
    pub state: ActionState,
    /// What the move rules know of it.
    pub measures: CharacterParams,
    /// What moves it.
    pub mover: MoverParams,
    /// Its feet, and its yaw (radians, 0 faces +Z).
    pub at: (WorldPos, f32),
    /// Where the origin of its parent's space is: the cell of its grid, or [`WorldPos::ORIGIN`] without grids.
    pub frame: WorldPos,
}

impl PlayerSpawn {
    /// It hears its player as soon as it has controls ([`crate::spawn_player_controls`]).
    #[must_use]
    pub fn bundle(self) -> impl Bundle {
        let (feet, yaw) = self.at;
        (
            ActionCharacter::new(self.character, self.state, self.measures),
            ActionBody::new(Locomotion::new(feet, yaw), self.mover, self.frame),
            PlayerInput::new(self.player),
            PlayerControls,
        )
    }
}

/// The camera of a fresh `body`, looking along `look`. In the place of an older one it cuts to the body.
#[must_use]
pub fn view_of(body: Entity, look: Look) -> PlayerCamera {
    let mut camera = PlayerCamera::new(body);
    camera.set_look(look);
    camera
}

/// On a floating origin: brings the drawn body of every `M` back into its grid's own coordinates. After the interpolation
/// (`ActionSystems::Interpolate`), which writes the body relative to [`ActionBody::frame_origin`].
pub fn regrid<M: Component>(mut bodies: Query<(&mut ActionBody, &mut CellCoord, &mut Transform), With<M>>) {
    for (mut body, mut cell, mut transform) in &mut bodies {
        let world = body.frame_origin.offset(transform.translation);
        cell.set_if_neq(CellCoord::new(world.cell.x, world.cell.y, world.cell.z));
        transform.translation = world.local;
        body.frame_origin = WorldPos::new(world.cell, Vec3::ZERO);
    }
}
