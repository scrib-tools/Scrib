//! Where a holder's object-use frames are anchored ([`UseSpace`]): the held host writes it (`held_host`), the head tracking
//! reads a use's gaze in it and the player's grip its targets.

use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_controller::CharacterFrame;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::Frame;

/// Where a holder's use frames are anchored and the frame its bones were last sampled in (`held_host`'s module docs).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct UseSpace {
    pub origin: WorldPos,
    /// The body's drawn frame and scale at the held host's last bone sample.
    pub sampled: Option<(CharacterFrame, Vec3)>,
}

impl UseSpace {
    #[must_use]
    pub fn new(origin: WorldPos) -> Self {
        Self { origin, sampled: None }
    }

    /// A use-space frame in the world.
    #[must_use]
    pub fn to_world(&self, f: &Frame) -> WorldTransform {
        WorldTransform { pos: self.origin.offset(f.translation), rotation: f.rotation, scale: Vec3::ONE }
    }

    /// A world pose in use space.
    #[must_use]
    pub fn from_world(&self, w: &WorldTransform) -> Frame {
        Frame { translation: self.origin.delta(w.pos).as_vec3(), rotation: w.rotation }
    }

    /// A use-space IK target in the character space it was sampled in (metres, before the feed divides by the
    /// body's scale as for its other targets; rotation in model space).
    #[must_use]
    pub fn to_character(&self, f: &Frame) -> Option<(Vec3, Quat)> {
        let (frame, _) = self.sampled?;
        Some(self.to_character_at(&frame, f))
    }

    /// A use-space target in the character space of `frame` (a target fixed in the world: the frame drawn now).
    #[must_use]
    pub fn to_character_at(&self, frame: &CharacterFrame, f: &Frame) -> (Vec3, Quat) {
        let local = frame.to_local(self.origin.offset(f.translation));
        (local, (frame.rotation().inverse() * f.rotation).normalize())
    }
}
