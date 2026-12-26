//! Cloth that moves in the wind, drawn (`docs/specs/cloth.md`; the shape is [`sf_cloth`]'s). Put a [`Cloth`] on an entity and it hangs
//! there: the entity's transform is the cloth's upper left corner seen from the front, +X its width, -Y its drop, +Z its front.
//!
//! - **Which kinds there are** the host says: it fills [`ClothLibrary`] from its records and again when they change; what hangs then takes
//!   the new numbers. Tunables likewise ([`ClothSettings`]).
//! - **Where** too: nothing hangs that the host did not put there, in whatever world and on whatever render layer its entity is.
//! - **Shared**: cloths of one kind, scale and look have one mesh and one material; per cloth there is a transform and a [`tag`].
//! - **Near the camera** a cloth swings by itself and [`ClothPusher`]s and [`ClothPushes`] push it (`near`; `cloth.touch`).
//! - **Cost**: the vertex shader does the work. Per frame the main world only looks which cloths' transforms changed, and with
//!   `cloth.enabled` off nothing runs and nothing is drawn.
//! - **Scale**: a uniform one gives a larger cloth, with the waves and the weight of one that size. One that stretches or mirrors is refused.
//! - **A piece of a model** becomes cloth with [`fit_mesh`] and [`ClothPiece`]. Hiding the model's own piece is the host's.
//!
//! The wind comes from `sf_wind_bevy`'s field, read once per cloth where it is held. Presentation only: no gameplay reads the cloth.

mod hang;
mod material;
mod near;
mod piece;
mod settings;

#[cfg(test)]
mod near_tests;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod shader_tests;
#[cfg(test)]
mod sheen_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod through_tests;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{AssetApp, Assets, Handle, embedded_asset, uuid_handle};
use bevy_camera::visibility::VisibilitySystems;
use bevy_ecs::prelude::*;
use bevy_pbr::MaterialPlugin;
use bevy_render::RenderApp;
use bevy_shader::Shader;
use bevy_transform::TransformSystems;
use sf_cloth::Library;
use sf_wind_bevy::WindSystems;

pub use hang::{Cloth, ClothLook, ClothPiece, Hung, uniform_scale};
pub use material::{ATTRIBUTE_CLOTH, ClothMaterial, ClothUniform, ClothWind, tag};
pub use near::{ClothPush, ClothPusher, ClothPushes, NearCloths};
pub use piece::fit_mesh;
pub use settings::ClothSettings;
pub use sf_cloth;

/// The shape module, imported as `sf_cloth::shape`.
const SHAPE_SHADER: Handle<Shader> = uuid_handle!("6f0b9a52-7a1e-4c0c-9d53-2f6a6f1c7e10");

/// The kinds of cloth there are. The host refills it ([`Library::refill`]) when its records change.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ClothLibrary(pub Library);

/// Order within `PostUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClothSystems {
    /// Hangs what is new, updates what changed; after the transforms, before the bounds are used.
    Hang,
    /// Moves the near ones with this frame's wind.
    Near,
}

/// Hangs cloth (see the crate). After the renderer's plugins and, for wind, `sf_wind_bevy::WindPlugin` in any order.
pub struct ClothPlugin;

impl Plugin for ClothPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/cloth.wesl");
        embedded_asset!(app, "shaders/cloth_prepass.wesl");
        embedded_asset!(app, "shaders/cloth_common.wesl");
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            // `embedded://<package>/<module>.wesl` is module path `sf_cloth::shape`.
            shaders
                .insert(&SHAPE_SHADER, Shader::from_wesl(sf_cloth::WESL, "embedded://sf_cloth/shape.wesl"))
                .expect("uuid handles always insert");
            // The import library must stay loaded (as `load_shader_library!`).
            std::mem::forget(bevy_asset::load_embedded_asset!(app, "shaders/cloth_common.wesl") as Handle<Shader>);
        }
        if app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(MaterialPlugin::<ClothMaterial>::default());
        } else {
            app.init_asset::<ClothMaterial>();
        }
        settings::bind(app);
        let on = |s: Res<ClothSettings>| s.enabled;
        app.init_resource::<ClothLibrary>()
            .init_resource::<hang::Drawn>()
            .init_resource::<NearCloths>()
            .init_resource::<ClothPushes>()
            .configure_sets(PostUpdate, ClothSystems::Hang.after(TransformSystems::Propagate).before(VisibilitySystems::CalculateBounds))
            .configure_sets(PostUpdate, ClothSystems::Near.after(ClothSystems::Hang).after(WindSystems::Advance).before(VisibilitySystems::CalculateBounds))
            .add_systems(PostUpdate, near::swing.in_set(ClothSystems::Near).run_if(|s: Res<ClothSettings>, near: Res<NearCloths>| s.enabled && (s.touch || near.count() > 0)))
            .add_systems(PostUpdate, near::forget.in_set(ClothSystems::Near).after(near::swing))
            .add_systems(
                PostUpdate,
                (
                    hang::take_down.run_if(resource_changed::<ClothSettings>.and_then(not(on))),
                    (
                        hang::refresh.run_if(resource_changed::<ClothLibrary>.or_else(resource_changed::<ClothSettings>)),
                        hang::hang,
                    )
                        .chain()
                        .run_if(on),
                )
                    .in_set(ClothSystems::Hang),
            )
            .add_observer(hang::unhang);
    }
}
