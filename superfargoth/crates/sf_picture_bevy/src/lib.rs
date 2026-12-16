//! Pictures of 3D models: ask [`Pictures`] for a model, a view and a size, get an image with a transparent background.
//!
//! A picture is drawn once. It comes from memory, else from its file ([`disk`]), else from the studio ([`studio`]): one
//! camera and three lights on a render layer of their own, far from the world, that exist only while there is work. The
//! studio draws one model at a time, never an empty picture (it waits for meshes, textures and pipelines), and reads
//! the pixels back without blocking. It runs on real time, so also while the game is paused.

mod disk;
mod framing;
mod model;
mod pixels;
mod queue;
mod studio;
pub mod tunables;
mod view;

use std::path::PathBuf;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_render::{Render, RenderApp, RenderSystems};
use sf_tunables_bevy::TunablesAppExt;

pub use queue::{PictureState, Pictures};
pub use studio::{DrawProbe, PartsLeft};
pub use tunables::TUNABLES;
pub use view::{Lamp, LightSet, Model, Picture, PictureView};

/// Adds [`Pictures`] and the studio.
#[derive(Default)]
pub struct PicturePlugin {
    /// Where pictures are kept between runs; `None`: in memory only.
    pub folder: Option<PathBuf>,
}

impl Plugin for PicturePlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(TUNABLES)
            .insert_resource(Pictures::new(self.folder.clone()))
            .init_resource::<DrawProbe>()
            .init_resource::<studio::Inbox>()
            .add_systems(Update, (queue::apply_tunables, queue::drive.run_if(queue::busy)).chain());
    }

    fn finish(&self, app: &mut App) {
        let probe = app.world().resource::<DrawProbe>().clone();
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.insert_resource(probe).add_systems(Render, studio::probe.in_set(RenderSystems::Cleanup));
        }
    }
}

#[cfg(test)]
mod tests;
