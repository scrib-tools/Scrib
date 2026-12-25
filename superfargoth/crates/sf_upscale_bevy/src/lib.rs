//! FSR 3.1 on a camera, on every graphics card that has the features (`docs/specs/upscaler.md`, U3). The upscaler itself
//! is `sf_upscale`; this is its Bevy part, beside DLSS's in `bevy_anti_alias`.
//!
//! [`FsrUpscaling`] on a 3D camera without MSAA renders it smaller by `ratio` and upscales in
//! `Core3dSystems::EarlyPostProcess`. Its pipelines compile off the frame: until they are there, and while the window
//! changes its size, the camera renders at full resolution. One upscaler to a camera: not together with TAA or DLSS.

mod render;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy_app::{App, Plugin};
use bevy_camera::Hdr;
use bevy_core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass};
use bevy_ecs::prelude::*;
use bevy_render::camera::{MipBias, TemporalJitter};

/// Upscales this camera. Needs `Msaa::Off`, a perspective projection and a view that fills its target.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(TemporalJitter, MipBias, DepthPrepass, MotionVectorPrepass, Hdr)]
pub struct FsrUpscaling {
    /// Output pixels to a rendered one, along each axis; 1 is anti-aliasing alone.
    pub ratio: f32,
    /// Strength of the sharpening, 0 to 1; 0 leaves the pass out.
    pub sharpness: f32,
    /// Metres in one unit of the world.
    pub metres_per_unit: f32,
    /// Forget the frames before this one (a camera cut). Clears itself.
    pub reset: bool,
}

impl FsrUpscaling {
    /// In a world of metres. How much and how sharp is the host's to say: they are its settings.
    #[must_use]
    pub fn new(ratio: f32, sharpness: f32) -> Self {
        Self { ratio, sharpness, metres_per_unit: 1.0, reset: false }
    }
}

/// Whether FSR runs here: false without the graphics features it needs, and from the moment it failed.
#[derive(Resource, Clone, Debug, Default)]
pub struct FsrSupport(Arc<AtomicBool>);

impl FsrSupport {
    #[must_use]
    pub fn available(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self, available: bool) {
        self.0.store(available, Ordering::Relaxed);
    }
}

pub struct FsrUpscalingPlugin;

impl Plugin for FsrUpscalingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FsrSupport>();
        render::embed(app);
    }

    fn finish(&self, app: &mut App) {
        let support = app.world().resource::<FsrSupport>().clone();
        render::build(app, support);
    }
}
