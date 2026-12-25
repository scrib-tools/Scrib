//! The looks of snow, ash and moss for `sf_surface_bevy`'s layer array: the records `mw_weather::cover` picks, their pictures read from
//! the content or drawn from noise ([`sf_surface_bevy::sf_surface::cover::DrawnLook`]); again when a dev build's records are saved.

use bevy::log::warn;
use bevy::prelude::*;
use mw_assets::SharedVfs;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_surface_bevy::CoverLayers;
use sf_surface_bevy::cover::{COVER_SIZE, CoverChannel, CoverSource, LayerImage, SurfaceLayer};
use sf_vfs::Vfs;

/// The record of each channel, none where nothing is picked.
type Picked = [Option<SurfaceLayer>; CoverChannel::COUNT];

/// The live reload.
pub(crate) fn plugin(app: &mut App) {
    app.add_message::<RecordsChanged>().add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
}

/// The looks of `picked`, decoded or drawn. Files are the original `.dds`/`.tga`, as the terrain layers read them (the de-lit KTX2s
/// would need a BC7 decoder). A look whose picture can't be read is dropped.
pub(crate) fn looks(vfs: &Vfs, picked: &Picked) -> CoverLayers {
    CoverLayers(picked.each_ref().map(|layer| look(vfs, layer.as_ref()?)))
}

fn look(vfs: &Vfs, layer: &SurfaceLayer) -> Option<CoverSource> {
    let (name, albedo_height) = match &layer.drawn {
        Some(drawn) => ("drawn", Some(LayerImage { width: COVER_SIZE, height: COVER_SIZE, rgba: drawn.picture(COVER_SIZE) })),
        None => (layer.albedo_height.as_str(), decode(vfs, &layer.albedo_height)),
    };
    println!("surface cover {}: {name} ({})", layer.channel.name(), if albedo_height.is_some() { "ok" } else { "missing" });
    Some(CoverSource {
        albedo_height: albedo_height?,
        normal: layer.normal.as_deref().and_then(|p| decode(vfs, p)),
        arm: layer.arm.as_deref().and_then(|p| decode(vfs, p)),
        layer: layer.clone(),
    })
}

fn decode(vfs: &Vfs, path: &str) -> Option<LayerImage> {
    let p = sf_vfs::VfsPath::new(path).ok()?;
    let (resolved, _) = vfs.resolve_preferring(&p, &["dds"])?;
    let bytes = vfs.read(&resolved).ok()?;
    match mw_bake::textures::decode_rgba(resolved.as_str(), &bytes) {
        Ok(img) => Some(LayerImage { width: img.width, height: img.height, rgba: img.rgba }),
        Err(e) => {
            warn!("surface cover: {}: {e}", resolved.as_str());
            None
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, vfs: Option<Res<SharedVfs>>, layers: Option<ResMut<CoverLayers>>) {
    let clean = changed.read().last().is_some_and(|last| last.errors.is_empty());
    let (Some(live), Some(vfs), Some(mut layers)) = (live.filter(|_| clean), vfs, layers) else { return };
    let picked = mw_weather::cover::active_layers().resolve(&live.0, &mw_world::ids::exterior().0);
    let had = layers.0.each_ref().map(|s| s.as_ref().map(|s| &s.layer));
    if had != picked {
        *layers = looks(&vfs.0, &picked.map(Option::<&SurfaceLayer>::cloned));
    }
}

#[cfg(test)]
#[path = "surface_looks_tests.rs"]
mod tests;
