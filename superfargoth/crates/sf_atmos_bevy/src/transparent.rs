//! Fog for transparent surfaces (weather.md "Fog", F3 step 4): the froxels'
//! integrated volume as a shared [`Image`] ([`FroxelVolume`]) that blended
//! materials sample in their fragment shader, plus a ready-made
//! [`FroxelFogMaterial`] (`StandardMaterial` + the fog) for hosts that draw
//! glass, particles or water with Bevy's PBR.
//!
//! Transparents can't be fogged by the composite: it runs on the depth buffer
//! before the transparent pass, and blended surfaces don't write depth. The
//! industry answer (UE Volumetric Fog, Frostbite, Decima) is that each
//! translucent material fetches the integrated froxel volume at its own
//! screen position and distance: `sf_render_order_bevy::translucent_fog`'s
//! `froxel_fog_apply`. The volume is the translucent media volume (BG-16,
//! `translucent_media.wesl`, twin `sf_atmos::translucent`): the froxels'
//! slices continued to `sky.translucent_fog.reach_m`, holding the froxel fog,
//! the composite's analytic layers past it and Bevy's aerial perspective, so a
//! blended surface at any distance gets what an opaque pixel gets there
//! (Hillaire 2020, EGSR, section 5.4). W2's water draws its own far fog.

use bevy_asset::{Asset, Assets, Handle, RenderAssetUsages};
use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageSampler, ImageSamplerDescriptor};
use bevy_math::Vec4;
use bevy_pbr::{ExtendedMaterial, MaterialExtension, StandardMaterial};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy_shader::ShaderRef;

use crate::{CloudCamera, CloudImages, Fog};
use sf_render_order_bevy::TranslucentFog;

const SHADER: &str = "embedded://sf_atmos_bevy/shaders/transparent_fog.wesl";

/// The translucent media volume (rgb: in-scattered light, pre-exposed; a:
/// transmittance; texel `s` holds the medium to slice `s`'s far boundary)
/// and how to look it up. Written by the media pass every frame for the
/// exterior camera, before the transparent pass.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct FroxelVolume {
    pub image: Handle<Image>,
    /// (near, reach, slices, 1 when written else 0): `sf_atmos::translucent::TranslucentGrid::params`.
    /// `w` is 0 while no active [`crate::CloudCamera`] writes the volume (e.g. in
    /// an interior): the image then holds zeros or another view's stale fog,
    /// and a reader must skip it (zero transmittance would draw it black).
    pub params: Vec4,
    /// The image's size (tiles across, down, slices).
    pub size: [u32; 3],
}

/// The fog binding of [`FroxelFogMaterial`] (bindings 110-112 of the material group).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct FroxelFogExt {
    /// [`FroxelVolume::params`]; kept current by the plugin.
    #[uniform(110)]
    pub params: Vec4,
    #[texture(111, dimension = "3d")]
    #[sampler(112)]
    pub volume: Handle<Image>,
}

impl FroxelFogExt {
    /// The extension for the current volume.
    #[must_use]
    pub fn new(volume: &FroxelVolume) -> Self {
        Self { params: volume.params, volume: volume.image.clone() }
    }
}

impl MaterialExtension for FroxelFogExt {
    /// Translucents cast no shadows (render-order.md rule 4, RO-1; UE and Unity
    /// translucent materials don't by default): Bevy's shadow pass would draw a
    /// blended or additive surface as solid wherever alpha >= 0.05, so flames,
    /// glows, glass and force fields cast near-opaque shadows. Cutouts are
    /// `AlphaMode::Mask` `StandardMaterial`s and keep casting with their cutoff.
    fn enable_shadows() -> bool {
        false
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// Bevy's `StandardMaterial` fogged by the froxels: use it for blended
/// surfaces (`AlphaMode::Blend`, `Premultiplied`, `Add`, `Multiply`) in fog.
pub type FroxelFogMaterial = ExtendedMaterial<StandardMaterial, FroxelFogExt>;

/// A 3D storage image the froxel integrate pass writes into.
fn volume_image(size: [u32; 3]) -> Image {
    let mut image = Image::new_uninit(
        Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
        TextureDimension::D3,
        TextureFormat::Rgba16Float,
        // Kept in the main world too (no data: cheap), so the handle stays valid.
        RenderAssetUsages::all(),
    );
    image.texture_descriptor.usage = TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING;
    // Trilinear, clamped: one fetch blends neighbouring tiles and slices.
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}

/// Keeps [`FroxelVolume`] matching the translucent media grid (the froxels' grid continued to
/// [`crate::TRANSLUCENT_FOG_REACH`]; a new image when it changes) and every [`FroxelFogMaterial`]
/// pointing at it. The grid does not depend on the froxels running: with them off the media pass
/// still writes the analytic fog and the aerial perspective (BG-16).
#[allow(clippy::too_many_arguments)] // a system's parameters
pub(crate) fn update_volume(
    (fog, clouds, media): (Res<Fog>, Res<crate::Clouds>, Res<crate::TranslucentMedia>),
    cameras: Query<&Camera, With<CloudCamera>>,
    noise: Res<CloudImages>,
    mut volume: ResMut<FroxelVolume>,
    mut translucent: ResMut<TranslucentFog>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<FroxelFogMaterial>>,
    mut applied: Local<Option<FroxelVolume>>,
) {
    let grid = sf_atmos::translucent::TranslucentGrid::new(&fog.froxels.unwrap_or_default(), media.reach_m);
    // The media pass writes the volume for an active cloud camera once the noise exists, while
    // the clouds or the fog draw (`drive`'s `active`: the cloud views exist then); else it holds
    // zeros or another view's stale medium and a reader must skip it.
    let written = (clouds.enabled || (fog.enabled && fog.settings.any())) && noise.noise.is_some() && cameras.iter().any(|c| c.is_active);
    let (size, params) = (grid.size, Vec4::from_array(grid.params(written)));
    if volume.size != size || !images.contains(&volume.image) {
        volume.image = images.add(volume_image(size));
        volume.size = size;
    }
    if volume.params != params {
        volume.params = params;
    }
    let wanted = TranslucentFog { volume: volume.image.clone(), params: volume.params };
    if *translucent != wanted {
        *translucent = wanted;
    }
    if applied.as_ref() == Some(&*volume) {
        return;
    }
    *applied = Some(volume.clone());
    let ids: Vec<_> = materials.ids().collect();
    for id in ids {
        if let Some(mut m) = materials.get_mut(id) {
            m.extension = FroxelFogExt::new(&volume);
        }
    }
}

/// New materials made before the volume existed (or with a default
/// extension) get the current one.
pub(crate) fn fix_new_materials(volume: Res<FroxelVolume>, mut events: MessageReader<bevy_asset::AssetEvent<FroxelFogMaterial>>, mut materials: ResMut<Assets<FroxelFogMaterial>>) {
    for event in events.read() {
        let bevy_asset::AssetEvent::Added { id } = event else { continue };
        let stale = materials.get(*id).is_some_and(|m| m.extension.volume != volume.image || m.extension.params != volume.params);
        if stale && let Some(mut m) = materials.get_mut(*id) {
            m.extension = FroxelFogExt::new(&volume);
        }
    }
}
