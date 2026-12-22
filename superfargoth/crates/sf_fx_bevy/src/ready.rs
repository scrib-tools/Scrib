//! Whether hanabi is still compiling a pipeline that draws. It says when an instance can simulate, not when it can be seen: the first
//! burst of a new shader would be over before anyone saw it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor};
use bevy_render::{Render, RenderApp, RenderSystems};

/// Shared by the main and the render world.
#[derive(Resource, Clone, Default)]
pub(crate) struct Compiling(Arc<Flags>);

#[derive(Default)]
struct Flags {
    asked: AtomicBool,
    busy: AtomicBool,
}

impl Compiling {
    /// Looked for only while somebody asks.
    pub(crate) fn ask(&self, on: bool) {
        self.0.asked.store(on, Ordering::Relaxed);
    }

    pub(crate) fn busy(&self) -> bool {
        self.0.busy.load(Ordering::Relaxed)
    }
}

pub(crate) fn add(app: &mut App) {
    let shared = Compiling::default();
    app.insert_resource(shared.clone());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(shared).add_systems(Render, look.in_set(RenderSystems::Cleanup));
    }
}

fn look(shared: Res<Compiling>, cache: Res<PipelineCache>) {
    if !shared.0.asked.load(Ordering::Relaxed) {
        return;
    }
    let busy = cache.pipelines().any(|p| {
        let draws = matches!(&p.descriptor, PipelineDescriptor::RenderPipelineDescriptor(d) if d.label.as_deref().is_some_and(|l| l.starts_with("hanabi:")));
        draws && matches!(p.state, CachedPipelineState::Queued | CachedPipelineState::Creating(_))
    });
    shared.0.busy.store(busy, Ordering::Relaxed);
}
