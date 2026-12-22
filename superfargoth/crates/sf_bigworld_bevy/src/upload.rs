//! Writes byte runs into GPU buffers, the pattern of `sf_groundcover_bevy::render`: the main world queues runs in
//! [`SlotUploads`], the render world takes them each frame and writes them once their target has its buffer, in the order
//! they were queued. A target is an instance batch (its slots) or a storage buffer ([`ShaderBuffer`]), whose asset must
//! then never be changed again: that would make a new, empty buffer.

use bevy_app::App;
use bevy_asset::{AssetId, Assets};
use bevy_ecs::prelude::*;
use bevy_math::{Mat3, Vec3};
use bevy_pbr::gpu_instance_batch::{GpuInstanceBatchReservations, GpuInstanceBatchSystems};
use bevy_render::render_asset::RenderAssets;
use bevy_render::renderer::{RenderGraph, RenderQueue};
use bevy_render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy_render::sync_world::MainEntity;
use bevy_render::{ExtractSchedule, MainWorld, RenderApp};

/// Bytes of one slot (`GpuMeshInstance`).
pub(crate) const SLOT_BYTES: usize = 64;

/// Appends one slot: its mesh turned and scaled by `m`, at `at`; `tag` is the shader's (`mesh_functions::get_tag`). A slot of
/// zeros is an unused one.
pub(crate) fn push_slot(out: &mut Vec<u8>, m: Mat3, at: Vec3, tag: u32) {
    for (i, t) in at.to_array().into_iter().enumerate() {
        out.extend(m.row(i).extend(t).to_array().into_iter().flat_map(f32::to_le_bytes));
    }
    // Active; the tag; padding.
    out.extend([1, tag, 0, 0].into_iter().flat_map(u32::to_le_bytes));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteTarget {
    /// The slots of a `GpuBatchedMesh3d`.
    Batch(Entity),
    #[cfg_attr(not(test), expect(dead_code, reason = "the impostors' tiles (S3) fill it; so far only a test does"))]
    Buffer(AssetId<ShaderBuffer>),
}

/// One run into a buffer.
#[derive(Clone, Debug)]
pub(crate) struct SlotWrite {
    pub target: WriteTarget,
    /// In bytes; `bytes` holds whole elements.
    pub offset: u64,
    pub bytes: Vec<u8>,
}

/// Main world: the runs of this frame. Render world: the ones not written yet.
#[derive(Resource, Default)]
pub(crate) struct SlotUploads(pub Vec<SlotWrite>);

impl SlotUploads {
    /// Forgets what was queued for `target` this frame, e.g. because it goes away.
    pub(crate) fn drop_target(&mut self, target: WriteTarget) {
        self.0.retain(|w| w.target != target);
    }
}

/// Adds the render world's half, once however many plugins ask.
pub(crate) fn finish(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    if render_app.world().contains_resource::<SlotUploads>() {
        return;
    }
    render_app.init_resource::<SlotUploads>().add_systems(ExtractSchedule, extract).add_systems(
        RenderGraph,
        publish.in_set(GpuInstanceBatchSystems::Publish).run_if(resource_exists::<GpuInstanceBatchReservations>),
    );
}

fn extract(mut main: ResMut<MainWorld>, mut pending: ResMut<SlotUploads>) {
    if let Some(mut uploads) = main.get_resource_mut::<SlotUploads>().filter(|u| !u.0.is_empty()) {
        pending.0.append(&mut uploads.0);
    }
    if !pending.0.is_empty() {
        let buffers = main.get_resource::<Assets<ShaderBuffer>>();
        pending.0.retain(|w| match w.target {
            WriteTarget::Batch(batch) => main.get_entity(batch).is_ok(),
            WriteTarget::Buffer(id) => buffers.is_some_and(|b| b.contains(id)),
        });
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn publish(
    mut pending: ResMut<SlotUploads>,
    reservations: Res<GpuInstanceBatchReservations>,
    buffers: Option<Res<RenderAssets<GpuShaderBuffer>>>,
    queue: Res<RenderQueue>,
) {
    if pending.0.is_empty() {
        return;
    }
    pending.0.retain(|w| {
        // A target has no buffer in the frame it appears; none of its runs is written then, so their order holds.
        let (buffer, size) = match w.target {
            WriteTarget::Batch(batch) => {
                let Some(b) = reservations.get(MainEntity::from(batch)) else { return true };
                (b.output_buffer(), u64::from(b.max_capacity()) * SLOT_BYTES as u64)
            }
            WriteTarget::Buffer(id) => {
                let Some(b) = buffers.as_ref().and_then(|b| b.get(id)) else { return true };
                (&b.buffer, b.buffer.size())
            }
        };
        if w.offset + w.bytes.len() as u64 <= size {
            queue.write_buffer(buffer, w.offset, &w.bytes);
        } else {
            log::error!("sf_bigworld_bevy: {} bytes from byte {} are past the end of {:?}", w.bytes.len(), w.offset, w.target);
        }
        false
    });
}
