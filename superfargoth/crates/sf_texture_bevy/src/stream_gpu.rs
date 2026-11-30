//! Render-world half of a residency change: copy the shared levels from the old texture into the
//! new one on the GPU and upload only the new levels.
//!
//! Ported from `ByroRedux` `crates/renderer/src/texture_registry/upload.rs` /
//! `residency.rs` `image_copies` (MIT, commit `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`;
//! design `docs/engine/texture-streaming.md` §3.2: "copy levels `[a, mip_count)` from the live
//! image into the new one at their new indices, upload `[b, a)` from staging"). Bevy instead of
//! Vulkan: the main world replaces the `Image` with a data-less one of the new level range, so
//! `prepare_assets::<GpuImage>` creates the new (uninitialised) texture; one system before it
//! keeps a reference to the old texture, one after it records `copy_texture_to_texture` per
//! shared level and `write_texture` per new level, all before anything renders that frame. Only
//! public render-world API (`RenderAssets<GpuImage>`, `RenderDevice`, `RenderQueue`) and public
//! system ordering; no Bevy patch. The old texture is freed when the last bind group drops it
//! (the materials re-bind the next frame, S2).

use bevy_app::App;
use bevy_asset::AssetId;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_log::warn;
use bevy_render::render_asset::{RenderAssets, prepare_assets};
use bevy_render::render_resource::{
    CommandEncoderDescriptor, Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureFormat,
};
use bevy_render::renderer::{RenderDevice, RenderQueue};
use bevy_render::texture::GpuImage;
use bevy_render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use sf_texture::stream::{LevelUpload, ResidencyChange};

/// Frames a job waits for its new texture before it is dropped: Bevy prepares a replaced image the
/// frame it is extracted unless a byte budget defers it (off in our apps). A guard, not a knob.
const MAX_WAIT_FRAMES: u32 = 8; // tunables: const (a stale-job guard, not a quality knob)

/// One residency change for the render world.
#[derive(Debug, Clone)]
pub struct GpuLevelJob {
    pub id: AssetId<Image>,
    pub change: ResidencyChange,
    /// Level 0 of the full chain.
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
    /// The new levels `[new_first, old_first)`.
    pub upload: Vec<LevelUpload>,
    /// The old texture, kept before Bevy replaces it.
    pub old: Option<Texture>,
    pub waited: u32,
}

/// Main world: jobs queued this frame. Render world: jobs to execute.
#[derive(Resource, Default, Debug)]
pub struct StreamGpuJobs(pub Vec<GpuLevelJob>);

/// Render-world counters (the last frame's copies and uploads), for tests and gauges.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamGpuStats {
    pub jobs: u64,
    pub copies: u64,
    pub uploads: u64,
    pub upload_bytes: u64,
    pub dropped: u64,
}

pub(crate) fn build(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<StreamGpuJobs>()
        .init_resource::<StreamGpuStats>()
        .add_systems(ExtractSchedule, extract_jobs)
        .add_systems(
            Render,
            (
                keep_old_textures.in_set(RenderSystems::PrepareAssets).before(prepare_assets::<GpuImage>),
                fill_new_textures.in_set(RenderSystems::PrepareAssets).after(prepare_assets::<GpuImage>),
            ),
        );
}

fn extract_jobs(mut main: ResMut<MainWorld>, mut jobs: ResMut<StreamGpuJobs>) {
    if let Some(mut queued) = main.get_resource_mut::<StreamGpuJobs>() {
        jobs.0.append(&mut queued.0);
    }
}

/// Before Bevy prepares the replaced images: hold the old texture of each new job.
fn keep_old_textures(mut jobs: ResMut<StreamGpuJobs>, images: Res<RenderAssets<GpuImage>>) {
    for job in jobs.0.iter_mut().filter(|j| j.old.is_none()) {
        let old_levels = job.change.mip_count - job.change.old_first;
        if let Some(gpu) = images.get(job.id)
            && gpu.texture_descriptor.mip_level_count == old_levels
        {
            job.old = Some(gpu.texture.clone());
        }
    }
}

/// After Bevy prepared them: copy the shared levels and upload the new ones into each new texture.
fn fill_new_textures(
    mut jobs: ResMut<StreamGpuJobs>,
    mut stats: ResMut<StreamGpuStats>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    if jobs.0.is_empty() {
        return;
    }
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("texture_stream_copy") });
    let mut copied = false;
    let pending = std::mem::take(&mut jobs.0);
    for mut job in pending {
        let c = job.change;
        let new_levels = c.mip_count - c.new_first;
        let ready = images.get(job.id).filter(|gpu| {
            gpu.texture_descriptor.mip_level_count == new_levels
                && gpu.texture_descriptor.size.width == (job.width >> c.new_first).max(1)
        });
        let (Some(gpu), Some(old)) = (ready, job.old.as_ref()) else {
            job.waited += 1;
            if job.waited > MAX_WAIT_FRAMES {
                stats.dropped += 1;
                warn!("texture.stream: residency change of {:?} dropped: its new texture never appeared", job.id);
            } else {
                jobs.0.push(job);
            }
            continue;
        };
        for copy in c.level_copies(job.width, job.height) {
            let size = Extent3d { width: copy.width, height: copy.height, depth_or_array_layers: 1 }.physical_size(job.format);
            encoder.copy_texture_to_texture(
                TexelCopyTextureInfo { texture: old, mip_level: copy.src_level, origin: Origin3d::ZERO, aspect: TextureAspect::All },
                TexelCopyTextureInfo {
                    texture: &gpu.texture,
                    mip_level: copy.dst_level,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                size,
            );
            stats.copies += 1;
            copied = true;
        }
        let (bw, bh) = job.format.block_dimensions();
        let block = job.format.block_copy_size(None).unwrap_or(4);
        for level in &job.upload {
            let (w, h) = ((job.width >> level.level).max(1), (job.height >> level.level).max(1));
            let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 }.physical_size(job.format);
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &gpu.texture,
                    mip_level: level.level - c.new_first,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                &level.bytes,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width / bw * block),
                    rows_per_image: Some(size.height / bh),
                },
                size,
            );
            stats.uploads += 1;
            stats.upload_bytes += level.bytes.len() as u64;
        }
        stats.jobs += 1;
    }
    if copied {
        queue.submit([encoder.finish()]);
    }
}
