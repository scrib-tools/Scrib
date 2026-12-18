//! Which camera shows the game, when there can be more than one.
//!
//! A picture made off screen (an item's portrait, a map) needs a `Camera3d`, lights and meshes of its
//! own in the same world as the game. They carry [`Offscreen`], and every system that asks "where is
//! the viewer", "which light is the sun" or "what casts a shadow here" leaves them out with the same
//! filter: [`GameView`] for a 3D camera, `Without<Offscreen>` for anything else.
//!
//! The rule names what is *not* the game's view, because the game's camera has no common marker: a
//! viewer, a test level or an example spawns a plain `Camera3d`. The render target does not tell
//! either: a benchmark draws the game itself into an image.

use bevy_camera::Camera3d;
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;

/// This camera, light or mesh belongs to a picture made off screen, not to the game's world.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offscreen;

/// Filter: the 3D cameras that show the game.
pub type GameView = (With<Camera3d>, Without<Offscreen>);

/// Layers no worldspace takes, inside Bevy's one inline block so that the game's own cameras stay cheap.
pub const RESERVED_LAYERS: std::ops::RangeInclusive<usize> = OTHER_VIEWS_LAYER..=63; // tunables: const (layout: reserved render layers)

/// What only the camera of a character's own eyes draws: their first-person arms.
pub const OWN_VIEW_LAYER: usize = 62; // tunables: const (layout: a reserved render layer)

/// What every camera of a world draws except the one that looks out of the character: their own head, arms and
/// held things while they are in first person.
pub const OTHER_VIEWS_LAYER: usize = 61; // tunables: const (layout: a reserved render layer)

/// The render layer of off-screen pictures. Worldspaces take layers in pairs from 1 up, so this one is
/// far above any that a game can have loaded at once.
pub const OFFSCREEN_LAYER: usize = 1023; // tunables: const (layout: a reserved render layer)

/// [`OFFSCREEN_LAYER`] alone. (`RenderLayers::layer` only takes layers below 64.)
#[must_use]
pub fn offscreen_layers() -> RenderLayers {
    RenderLayers::none().with(OFFSCREEN_LAYER)
}

/// The render layer of a stage: a live character drawn off screen by a camera of its own. Apart from
/// [`OFFSCREEN_LAYER`], since a directional light reaches every view that shares a layer with it and both
/// can be drawn in the same frame.
pub const STAGE_LAYER: usize = 1022; // tunables: const (layout: a reserved render layer)

/// [`STAGE_LAYER`] alone.
#[must_use]
pub fn stage_layers() -> RenderLayers {
    RenderLayers::none().with(STAGE_LAYER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_view_is_one_camera_next_to_an_offscreen_one() {
        let mut world = World::new();
        let game = world.spawn(Camera3d::default()).id();
        world.spawn((Camera3d::default(), Offscreen));
        let mut cameras = world.query_filtered::<Entity, GameView>();
        assert_eq!(cameras.single(&world).ok(), Some(game));
    }

    #[test]
    fn no_world_layer_meets_the_offscreen_one() {
        for n in 0..128 {
            assert!(!RenderLayers::none().with(n).intersects(&offscreen_layers().union(&stage_layers())), "layer {n}");
        }
        assert!(!stage_layers().intersects(&offscreen_layers()), "a studio's lights never reach the stage");
    }
}
