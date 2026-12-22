//! Writes byte runs into the slots of GPU instance batches, the pattern of `sf_groundcover_bevy::render`: the main world
//! queues runs in [`SlotUploads`], the render world takes them each frame and writes them once the batch has its buffer,
//! in the order they were queued.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_pbr::gpu_instance_batch::{GpuInstanceBatchReservations, GpuInstanceBatchSystems};
use bevy_render::renderer::{RenderGraph, RenderQueue};
use bevy_render::sync_world::MainEntity;
use bevy_render::{ExtractSchedule, MainWorld, RenderApp};

/// Bytes of one slot (`GpuMeshInstance`).
pub(crate) const SLOT_BYTES: usize = 64;

/// One run into a batch's buffer.
#[derive(Clone, Debug)]
pub(crate) struct SlotWrite {
    /// The `GpuBatchedMesh3d`.
    pub batch: Entity,
    pub first_slot: u32,
    /// Whole slots.
    pub bytes: Vec<u8>,
}

/// Main world: the runs of this frame. Render world: the ones not written yet.
#[derive(Resource, Default)]
pub(crate) struct SlotUploads(pub Vec<SlotWrite>);

/// Adds the render world's half.
pub(crate) fn finish(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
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
        pending.0.retain(|w| main.get_entity(w.batch).is_ok());
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn publish(mut pending: ResMut<SlotUploads>, reservations: Res<GpuInstanceBatchReservations>, queue: Res<RenderQueue>) {
    if pending.0.is_empty() {
        return;
    }
    pending.0.retain(|w| {
        // A batch has no buffer in the frame it appears; none of its runs is written then, so their order holds.
        let Some(buffer) = reservations.get(MainEntity::from(w.batch)) else { return true };
        let first = u64::from(w.first_slot) * SLOT_BYTES as u64;
        if first + w.bytes.len() as u64 <= u64::from(buffer.max_capacity()) * SLOT_BYTES as u64 {
            queue.write_buffer(buffer.output_buffer(), first, &w.bytes);
        } else {
            log::error!("sf_bigworld_bevy: {} bytes from slot {} are past the end of batch {:?}", w.bytes.len(), w.first_slot, w.batch);
        }
        false
    });
}
