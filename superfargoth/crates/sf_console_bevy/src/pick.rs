//! What a click in the world selects, answered by the app: a system from a ray to the nearest
//! thing it knows ([`PickHit`]), registered with [`crate::ConsoleAppExt::add_console_picker`].
//!
//! The overlay casts at meshes itself, but only at those the main world can still read; an app
//! that uploads its meshes for rendering only (or tests bodies and capsules anyway) says what
//! stands there. Outside the `overlay` feature: registering compiles no front end. Pickers run
//! once per click, never without one.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemId;
use bevy_shape::Ray3d;

/// The first thing a picker's ray meets.
#[derive(Clone, Debug, PartialEq)]
pub struct PickHit {
    /// What to select. `None`: this blocks the ray but has no entity of its own.
    pub entity: Option<Entity>,
    /// Along the ray, in its units.
    pub distance: f32,
    /// What the console calls it (`None`: the entity's `Name`).
    pub label: Option<String>,
}

/// From a ray in render space (what `GlobalTransform` holds) to the first thing it meets.
pub type Picker = SystemId<In<Ray3d>, Option<PickHit>>;

/// The registered pickers. The nearest hit of all of them and of the mesh cast is selected.
#[derive(Resource, Clone, Debug, Default)]
pub struct ConsolePickers(pub Vec<Picker>);

impl ConsolePickers {
    /// Every picker's hit along `ray`, and why any could not run.
    pub fn cast(world: &mut World, ray: Ray3d) -> (Vec<PickHit>, Vec<String>) {
        let pickers = world
            .get_resource::<Self>()
            .map_or_else(Vec::new, |p| p.0.clone());
        let (mut hits, mut errors) = (Vec::new(), Vec::new());
        for picker in pickers {
            match world.run_system_with(picker, ray) {
                Ok(hit) => hits.extend(hit),
                Err(e) => errors.push(format!("a picker did not run: {e}")),
            }
        }
        (hits, errors)
    }
}
