//! Underwater caustics, the raster + resolve pass (spec `water-caustics.md` "U5: caustics", slice
//! U5b1). Each frame the light through the finest drawn cascade's tile is refracted at every grid
//! point and drawn, two triangles per cell at their landed points, onto `P` planes below the mean
//! level (`water_caustics.wesl`): each fragment adds `A0 / |A|` (Wallace's area ratio) into a target
//! `m` texels wider than the tile on each side; a resolve folds the margins back modulo the tile into
//! layer `k` of [`CausticsArray`] and clamps at `max_ratio`. The CPU twin is
//! `sf_water::caustics::splat`; the receivers (U5c from above, U5d from below) read the array.
//!
//! Runs once per frame after the FFT, before the main pass: the pass is a per-view node like
//! `fft_pass`, so a [`CausticsGuard`] keeps the frame's tick of its last run and a second water view
//! skips it. Skipped with the switch [`WATER_CAUSTICS`] off, on [`WaterQuality::Low`], with the key
//! light at or below the horizon, or while the FFT idles (`WaterRender::fft_run`). GPU-timed as
//! `water_caustics` (raster + resolve, and the mips in the one-plane mode).
//!
//! Depth modes ([`WATER_CAUSTICS_DEPTH_MODE`], spec "Depth modes"): `planes` draws `P` planes and the
//! receivers blend the two around their depth; `mip` draws one plane at `water.caustics.mip.plane_m`,
//! then a downsample chain builds its mips (one fullscreen pass per level, each texel the 2×2 box of
//! the level above: the classic render-pass chain, as Bevy's bloom builds its own; BG-289 replaced Bevy's
//! compute mip generator here), and each receiver reads the mip its depth picks
//! (`sf_water::caustics::MipBlend`).
//!
//! Industry: Evan Wallace's WebGL water (2011), research
//! `superfargoth/docs/research/underwater-caustics-2026-11-28.md`. The one-plane mode is Unity HDRP's
//! Water System form (one virtual plane, `GenerateMips`, LOD by depth), read as a technique reference
//! only (Unity Companion License: no code or tables copied): HDRP 17.7.0, Unity-Technologies/Graphics
//! `09e812d2`, `Runtime/Water/HDRenderPipeline.WaterSystem.Simulation.cs` (`EvaluateWaterCaustics`),
//! `Runtime/Water/Shaders/UnderWaterUtilities.hlsl`; research `caustics-industry-2026-12-14.md`.

use std::sync::atomic::{AtomicU64, Ordering};

use bevy_app::App;
use bevy_asset::{load_embedded_asset, Assets, Handle, RenderAssetUsages};
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_light::{AmbientLight, GlobalAmbientLight};
use bevy_math::{UVec4, Vec3, Vec4};
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{texture_2d, texture_2d_array, uniform_buffer};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent, BlendFactor, BlendOperation, BlendState, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, Extent3d, FragmentState, LoadOp, Operations, PipelineCache, PrimitiveState, PrimitiveTopology, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipelineDescriptor, Sampler, ShaderStages, ShaderType, StoreOp, TextureDescriptor, TextureDimension, TextureFormat,
    TextureId, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension, UniformBuffer, VertexState,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::texture::GpuImage;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use sf_tunables::{def, Cost, Def, Effect, FeatureSwitch, Group, Lifetime, Scope, Source, Unit};
use sf_water::caustics::{flat_refracted, key_light, mip_max_lod, plane_depths, sun_disc_radius, sun_share, CausticsSettings, MAX_DISC_TEXELS, MIN_DESCENT};
use sf_water::underwater::WATER_IOR;

/// Every water term that reads the lights goes through this (U3-T).
pub use sf_render_order_bevy::{LightItem, light_pairs};
use sf_render_order_bevy::view_ambient;

use crate::medium::surface_sun;
use crate::render::{WaterRender, WaterView};
use crate::{WaterCamera, WaterImages, WaterMediumSettings, WaterQuality};

/// `water.caustics`: [`WaterCausticsSettings::enabled`], the caustics raster and its applies.
pub const WATER_CAUSTICS: Def<bool> = def!(bool "water.caustics" = true)
    .help("Caustics: the light pattern the waves focus onto the bed and on what lies under the water; off = no raster, a plain bed")
    .source(Source::Owner("2026-11-17: caustics under clear water (water-underwater.md Plan U5)"))
    .scope(Scope::Player)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The feature switch on [`WATER_CAUSTICS`] (the host registers it beside the tunable; live). Off:
/// the raster never runs.
pub const CAUSTICS: FeatureSwitch =
    FeatureSwitch::new(&WATER_CAUSTICS).label("Caustics").effect(Effect::Skips).cost(&[Cost::Gpu("water_caustics")]).at(file!(), line!());

/// `water.caustics.planes`: [`WaterCausticsSettings::planes`].
pub const WATER_CAUSTICS_PLANES: Def<u32> = def!("water.caustics.planes" = 4_u32)
    .range(2, 8)
    .unit(Unit::Count)
    .help("Caustics: depth planes the pattern is drawn on (more = a smoother change with depth; Medium caps at 2)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.caustics.max_ratio`: [`WaterCausticsSettings::max_ratio`].
pub const WATER_CAUSTICS_MAX_RATIO: Def<f32> = def!(float "water.caustics.max_ratio" = 32.0)
    .range(4.0, 64.0)
    .unit(Unit::Ratio)
    .help("Caustics: brightest focus, times the flat-water light (the clamp at a fold)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.caustics.margin_m`: [`WaterCausticsSettings::margin_m`].
pub const WATER_CAUSTICS_MARGIN_M: Def<f32> = def!(float "water.caustics.margin_m" = 1.5)
    .range(0.5, 4.0)
    .unit(Unit::Meters)
    .help("Caustics: how far a refracted ray may land from its grid point and still count (clamped to the tile)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.caustics.strength`: [`WaterCausticsSettings::strength`].
pub const WATER_CAUSTICS_STRENGTH: Def<f32> = def!(float "water.caustics.strength" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Caustics: pattern strength on the bed (1 = physical: the direct light times the focus ratio; 0 = none)")
    .source(Source::Industry("physics: direct irradiance x Wallace's area ratio (water-caustics.md Apply)"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.caustics.land_once`: [`WaterCausticsSettings::land_once`].
pub const WATER_CAUSTICS_LAND_ONCE: Def<bool> = def!(bool "water.caustics.land_once" = true)
    .help("Caustics: refract each grid point once per frame into a landing texture the planes' triangles read; off = every triangle corner refracted again on every plane (18 per cell and plane). Same picture")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.caustics.every_plane`: [`WaterCausticsSettings::every_plane`].
pub const WATER_CAUSTICS_EVERY_PLANE: Def<bool> = def!(bool "water.caustics.every_plane" = true)
    .help("Caustics: redraw every depth plane every frame; off = half of them per frame, round robin (the others keep last frame's pattern)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The feature switch on [`WATER_CAUSTICS_EVERY_PLANE`] (live, the A/B of owner check WA-25): off
/// redraws half the planes a frame.
pub const CAUSTICS_EVERY_PLANE: FeatureSwitch = FeatureSwitch::new(&WATER_CAUSTICS_EVERY_PLANE)
    .label("Caustics: every plane every frame")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("water_caustics")])
    .at(file!(), line!());

/// `water.caustics.depth_mode`: [`WaterCausticsSettings::depth_mode`].
pub const WATER_CAUSTICS_DEPTH_MODE: Def<&'static str> = def!(choice "water.caustics.depth_mode" = "mip")
    .choices(&["planes", "mip"])
    .help("Caustics: how the pattern follows depth. planes = drawn on several depth planes, blended between them; mip = drawn on one plane, its mip chain blurs it for shallow receivers (Unity HDRP's form, a fraction of the fill)")
    .source(Source::Owner("2026-12-14: HDRP's one-plane form beside the planes; 2026-12-15: mip is the default (measured -0.49 ms GPU), planes stay a choice"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.caustics.mip.downsample`: [`WaterCausticsSettings::mip_downsample`].
pub const WATER_CAUSTICS_MIP_DOWNSAMPLE: Def<bool> = def!(bool "water.caustics.mip.downsample" = true)
    .help("Caustics, one-plane mode: build the plane's lower mips every frame (a 2x2 box per level); off = they keep what they hold (a flat 1 from a fresh image), the debug arm that tells a mip-chain fault from a receiver fault (BG-289)")
    .source(Source::Industry("Unity HDRP Water System: GenerateMips on the caustics plane every frame (water-caustics.md Depth modes)"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// This module's tunables (the host registers and binds them, U5b2), with
/// `sf_water::caustics::TUNABLES` (depths, fades and the one-plane mode's plane and blend).
pub const CAUSTICS_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &WATER_CAUSTICS,
    &WATER_CAUSTICS_PLANES,
    &WATER_CAUSTICS_MAX_RATIO,
    &WATER_CAUSTICS_MARGIN_M,
    &WATER_CAUSTICS_STRENGTH,
    &WATER_CAUSTICS_LAND_ONCE,
    &WATER_CAUSTICS_EVERY_PLANE,
    &WATER_CAUSTICS_DEPTH_MODE,
    &WATER_CAUSTICS_MIP_DOWNSAMPLE,
];

/// How the pattern follows the receiver's depth ([`WATER_CAUSTICS_DEPTH_MODE`], spec "Depth modes").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CausticsDepthMode {
    /// `P` planes, the receiver blends the two around it (`sf_water::caustics::PlaneMix`).
    #[default]
    Planes,
    /// One plane and its mips, the receiver's depth picks the mip (`sf_water::caustics::MipBlend`).
    Mip,
}

impl CausticsDepthMode {
    /// The mode a [`WATER_CAUSTICS_DEPTH_MODE`] value names (anything else: planes).
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        if name == "mip" { Self::Mip } else { Self::Planes }
    }
}

/// The one-plane mode's blend depth floor, m: a blend depth of 0 in the slots means the planes.
const MIN_BLEND_M: f32 = 1e-3; // tunables: const (maths: keeps the slot's mode flag positive)

/// Most planes the uniform carries (`water_caustics.wesl` `depths`: two vec4).
pub const MAX_CAUSTICS_PLANES: usize = 8; // tunables: const (capacity: the uniform's depth array)

/// The array's and the margin target's texel format.
pub(crate) const CAUSTICS_FORMAT: TextureFormat = TextureFormat::R16Float; // tunables: const (format: texture format)

/// The landing target's format: (offset, per metre), m (f32: sub-millimetre over the tile).
pub(crate) const LANDING_FORMAT: TextureFormat = TextureFormat::Rgba32Float; // tunables: const (format: texture format)

/// The caustics settings (bound live by the host from [`CAUSTICS_TUNABLES`] and
/// `sf_water::caustics::TUNABLES`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // independent switches, each its own tunable (and the adapter's capability)
pub struct WaterCausticsSettings {
    /// The switch ([`WATER_CAUSTICS`]).
    pub enabled: bool,
    /// Depth planes ([`WATER_CAUSTICS_PLANES`]; the tier caps it, [`WaterQuality::caustics`]).
    pub planes: u32,
    /// The fold clamp ([`WATER_CAUSTICS_MAX_RATIO`]).
    pub max_ratio: f32,
    /// The landing margin, m ([`WATER_CAUSTICS_MARGIN_M`]).
    pub margin_m: f32,
    /// The applies' strength ([`WATER_CAUSTICS_STRENGTH`], 1 = physical).
    pub strength: f32,
    /// Refract each grid point once per frame ([`WATER_CAUSTICS_LAND_ONCE`]).
    pub land_once: bool,
    /// Redraw every plane every frame ([`WATER_CAUSTICS_EVERY_PLANE`]; off: half of them).
    pub every_plane: bool,
    /// Planes or one plane and its mips ([`WATER_CAUSTICS_DEPTH_MODE`]).
    pub depth_mode: CausticsDepthMode,
    /// Plane depths, fades and the one-plane mode's plane and blend (`sf_water::caustics`).
    pub look: CausticsSettings,
    /// The one-plane mode builds its lower mips every frame ([`WATER_CAUSTICS_MIP_DOWNSAMPLE`]).
    pub mip_downsample: bool,
}

impl Default for WaterCausticsSettings {
    fn default() -> Self {
        Self {
            enabled: WATER_CAUSTICS.default_value(),
            planes: WATER_CAUSTICS_PLANES.default_value(),
            max_ratio: WATER_CAUSTICS_MAX_RATIO.default_value(),
            margin_m: WATER_CAUSTICS_MARGIN_M.default_value(),
            strength: WATER_CAUSTICS_STRENGTH.default_value(),
            land_once: WATER_CAUSTICS_LAND_ONCE.default_value(),
            every_plane: WATER_CAUSTICS_EVERY_PLANE.default_value(),
            depth_mode: CausticsDepthMode::from_name(WATER_CAUSTICS_DEPTH_MODE.default_value()),
            look: CausticsSettings::default(),
            mip_downsample: WATER_CAUSTICS_MIP_DOWNSAMPLE.default_value(),
        }
    }
}

/// The caustics array's size: `planes` layers of `grid²` texels (one per texel of the finest cascade),
/// `mips` levels (1 with planes; the one-plane mode's chain down to its coarsest receiver mip).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CausticsDims {
    pub planes: u32,
    pub grid: u32,
    pub mips: u32,
}

impl CausticsDims {
    /// The one-plane mode on these dims' grid: one layer, mips `0..=mip_max_lod(grid)` (render
    /// targets: every adapter renders `R16Float`, so every adapter gets them).
    #[must_use]
    pub fn one_plane(self) -> Self {
        Self { planes: 1, grid: self.grid, mips: mip_max_lod(self.grid) + 1 }
    }

    /// The coarsest mip a receiver reads (0 with planes).
    #[must_use]
    pub fn max_lod(self) -> u32 {
        self.mips.saturating_sub(1)
    }
}

impl WaterCausticsSettings {
    /// The array on `quality` for these settings: the tier's planes ([`WaterQuality::caustics`]),
    /// or one plane and its mips in the one-plane mode.
    #[must_use]
    pub fn dims(&self, quality: WaterQuality) -> Option<CausticsDims> {
        let dims = quality.caustics(self.planes)?;
        Some(match self.depth_mode {
            CausticsDepthMode::Planes => dims,
            CausticsDepthMode::Mip => dims.one_plane(),
        })
    }
}

impl WaterQuality {
    /// The caustics array on this tier for `planes` asked (spec "Planes", `sg.water`): none on Low;
    /// Medium the 16 m cascade's 128² grid on at most 2 planes; High and Ultra the 4 m cascade's 256²
    /// on 2 to [`MAX_CAUSTICS_PLANES`].
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // the FFT grid (≤ 256)
    pub fn caustics(self, planes: u32) -> Option<CausticsDims> {
        let cap = match self {
            Self::Low => return None,
            Self::Medium => 2,
            Self::High | Self::Ultra => MAX_CAUSTICS_PLANES as u32,
        };
        Some(CausticsDims { planes: planes.clamp(2, cap), grid: self.resolution() as u32, mips: 1 })
    }
}

/// What the render world draws this frame (main world → render world, once per frame), `None`
/// while the raster is off ([`CausticsFrame::of`]).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CausticsFrame {
    /// Unit direction toward the key light (`sf_water::caustics::key_light`), `y > 0`.
    pub to_sun: Vec3,
    /// Its index among the directional lights given to [`CausticsFrame::of`].
    pub key: usize,
    pub dims: CausticsDims,
    /// Planes, or one plane and its mips ([`WaterCausticsSettings::depth_mode`]).
    pub mode: CausticsDepthMode,
    /// Plane depths below the mean level, m (the first `dims.planes`).
    pub depths: [f32; MAX_CAUSTICS_PLANES],
    pub max_ratio: f32,
    pub margin_m: f32,
    /// Refract each grid point once ([`WaterCausticsSettings::land_once`]).
    pub land_once: bool,
    /// Redraw every plane ([`WaterCausticsSettings::every_plane`]; off: half of them).
    pub every_plane: bool,
    /// The one-plane mode builds its lower mips ([`WaterCausticsSettings::mip_downsample`]).
    pub mip_downsample: bool,
    /// The sun's angular diameter, degrees (`sf_water::caustics::SUN_DISC_DEG`; 0 = a point).
    pub sun_disc_deg: f32,
    /// This frame's tick (the [`CausticsGuard`]: one raster per tick).
    pub tick: u64,
}

impl CausticsFrame {
    /// The frame's caustics for `lights` (`(illuminance × colour, unit direction toward it)` per
    /// directional light): `None` with the switch off, on Low, or with no key light above the horizon.
    #[must_use]
    pub fn of(settings: &WaterCausticsSettings, quality: WaterQuality, lights: &[(Vec3, Vec3)], tick: u64) -> Option<Self> {
        if !settings.enabled {
            return None;
        }
        let dims = settings.dims(quality)?;
        let key = key_light(lights)?;
        let to_sun = lights[key].1.normalize_or_zero();
        if to_sun.y <= 0.0 {
            return None;
        }
        let mut depths = [0.0; MAX_CAUSTICS_PLANES];
        let planes = match settings.depth_mode {
            CausticsDepthMode::Planes => plane_depths(dims.planes as usize, settings.look.depth_min_m, settings.look.depth_max_m),
            CausticsDepthMode::Mip => vec![settings.look.mip_plane_m],
        };
        for (d, z) in depths.iter_mut().zip(planes) {
            *d = z;
        }
        Some(Self {
            to_sun,
            key,
            dims,
            mode: settings.depth_mode,
            depths,
            max_ratio: settings.max_ratio,
            margin_m: settings.margin_m,
            land_once: settings.land_once,
            every_plane: settings.every_plane,
            mip_downsample: settings.mip_downsample,
            sun_disc_deg: settings.look.sun_disc_deg,
            tick,
        })
    }

    /// The planes drawn on this frame, a bit per plane: every plane with `every_plane` or when
    /// `all` (fresh targets: no plane holds a pattern yet), else `k = ceil(P/2)` of them round
    /// robin by tick, so each is redrawn at least every second frame.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // planes ≤ MAX_CAUSTICS_PLANES
    pub fn planes_drawn(&self, all: bool) -> u32 {
        let p = self.dims.planes.min(MAX_CAUSTICS_PLANES as u32);
        let every = (1_u32 << p) - 1;
        let k = p.div_ceil(2);
        if all || self.every_plane || k >= p {
            return every;
        }
        // The `tick`-th group of `k` planes, wrapping: frames 0, 1, .. draw planes 0..k, k..2k, ..
        let start = (self.tick % u64::from(p)) as u32 * k % p;
        (0..k).fold(0, |mask, i| mask | 1 << ((start + i) % p))
    }
}

/// The water draw's caustics slots (U5c, `WaterParams::caustics` to `caustics_depths`; main world,
/// kept by [`caustics_light`] from the same [`CausticsFrame::of`] the render world draws): all
/// zero (0 planes: no apply) while the raster is off.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterCausticsSlots(pub [Vec4; 7]);

impl WaterCausticsSlots {
    /// The slots for `frame` (`None`: off), `s_dir` the direct share of the light
    /// (`sf_water::caustics::sun_share`): (strength × `s_dir`, the body's look (per body,
    /// [`Self::with_look`]), planes, 0), (toward the key light, 0), (`t0`, 0), (fade in, fade start,
    /// depth max, 0), (view fade start, end, the one-plane mode's blend depth (0 = planes), its
    /// coarsest mip), the plane depths.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn new(frame: Option<&CausticsFrame>, settings: &WaterCausticsSettings, s_dir: f32) -> Self {
        let Some(f) = frame else { return Self::default() };
        let l = &settings.look;
        let d = f.depths;
        Self([
            Vec4::new(settings.strength.max(0.0) * s_dir.clamp(0.0, 1.0), 0.0, f.dims.planes as f32, 0.0),
            f.to_sun.extend(0.0),
            flat_refracted(f.to_sun).extend(0.0),
            Vec4::new(l.fade_in_m, l.fade_start_m, l.depth_max_m, 0.0),
            match f.mode {
                // `caustics_at` reads a blend depth > 0 as the one-plane mode.
                CausticsDepthMode::Planes => Vec4::new(l.view_fade_start_m, l.view_fade_end_m, 0.0, 0.0),
                CausticsDepthMode::Mip => Vec4::new(l.view_fade_start_m, l.view_fade_end_m, l.mip_blend_m.max(MIN_BLEND_M), f.dims.max_lod() as f32),
            },
            Vec4::new(d[0], d[1], d[2], d[3]),
            Vec4::new(d[4], d[5], d[6], d[7]),
        ])
    }

    /// The slots with a body's own [`crate::WaterLook::caustics`] in slot 0's y.
    #[must_use]
    pub fn with_look(self, caustics: f32) -> [Vec4; 7] {
        let mut s = self.0;
        s[0].y = caustics.max(0.0);
        s
    }
}

/// The caustics array image the material binds (U5c) and the raster draws into (U5b1): `dims`
/// (`None`: a 1×1×1 stand-in), every texel 1 (a flat bed until the raster has run), a
/// `texture_2d_array` view even with one layer, repeat + linear (trilinear between the mips). With
/// mips (the one-plane mode) every level is filled; the downsample chain renders into them (render
/// attachments, no storage usage).
#[must_use]
pub fn caustics_image(dims: Option<CausticsDims>) -> Image {
    let (side, layers, mips) = dims.map_or((1, 1, 1), |d| (d.grid, d.planes, d.mips.max(1)));
    let one = crate::f16_bits(1.0).to_le_bytes();
    let mut image = Image::new_fill(Extent3d { width: side, height: side, depth_or_array_layers: layers }, TextureDimension::D2, &one, CAUSTICS_FORMAT, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    if mips > 1 {
        let texels: usize = (0..mips).map(|m| ((side >> m).max(1) as usize).pow(2)).sum::<usize>() * layers as usize;
        image.texture_descriptor.mip_level_count = mips;
        image.data = Some(one.repeat(texels));
    }
    image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    });
    image
}

/// Keeps [`WaterImages::caustics`] at this tier's [`CausticsDims`] while the switch is on (kept as
/// it is while off, so a toggle re-makes nothing); the stand-in on Low.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn size_caustics(settings: Res<WaterCausticsSettings>, quality: Res<WaterQuality>, images: Option<ResMut<WaterImages>>, mut assets: ResMut<Assets<Image>>) {
    let Some(mut images) = images else { return };
    let dims = settings.dims(*quality);
    if (settings.enabled || dims.is_none()) && dims != images.caustics_dims {
        images.caustics = assets.add(caustics_image(dims));
        images.caustics_dims = dims;
    }
}

/// Keeps [`WaterCausticsSlots`]: this frame's [`CausticsFrame::of`] (as the render world's
/// `extract` makes it) and the direct share of the light, `sun_share(Σ sun_term, ambient + sky
/// fill)`, the underwater post's inputs (`medium.rs` `UnderwaterUniform::new`).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn caustics_light(
    (settings, quality, medium): (Res<WaterCausticsSettings>, Res<WaterQuality>, Res<WaterMediumSettings>),
    lights: Query<LightItem, Without<sf_view_bevy::Offscreen>>,
    global: Option<Res<GlobalAmbientLight>>,
    cameras: Query<Option<&AmbientLight>, With<WaterCamera>>,
    mut slots: ResMut<WaterCausticsSlots>,
) {
    let pairs = light_pairs(lights.iter());
    let frame = CausticsFrame::of(&settings, *quality, &pairs, 0);
    let sun = surface_sun(&pairs);
    let ambient = view_ambient(cameras.iter().next().flatten(), global.as_deref()) + sun * medium.sky_fill.max(0.0);
    slots.set_if_neq(WaterCausticsSlots::new(frame.as_ref(), &settings, sun_share(sun, ambient)));
}

/// The margin in texels for a tile of `size` m on a `grid`² grid: `ceil(min(margin_m, size)·grid/size)`
/// (spec "Wrap": at most one tile, so the resolve sums at most 9 aliases).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn margin_texels(margin_m: f32, size: f32, grid: u32) -> u32 {
    if size <= 0.0 {
        return 0;
    }
    (margin_m.clamp(0.0, size) * grid as f32 / size).ceil() as u32
}

/// One raster per frame however many water views run the pass: keeps the tick of the last run.
#[derive(Resource, Default)]
pub struct CausticsGuard(AtomicU64);

impl CausticsGuard {
    /// `true` the first time a pass asks for `tick`, `false` for every later view that frame.
    pub fn claim(&self, tick: u64) -> bool {
        self.0.swap(tick, Ordering::Relaxed) != tick
    }
}

/// The caustics output (render world, while [`CausticsFrame`] is on and the targets exist): the
/// `P`-layer ratio array (`texture_2d_array`, `grid²`, `R16Float`), its repeat + linear sampler, and
/// the plane depths it was drawn at. U5c and U5d bind it.
#[derive(Resource, Clone)]
pub struct CausticsArray {
    pub view: TextureView,
    pub sampler: Sampler,
    pub dims: CausticsDims,
    pub depths: [f32; MAX_CAUSTICS_PLANES],
}

/// The raster's and the resolve's uniform (`water_caustics.wesl` `Caustics`; field order is the layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct CausticsUniform {
    /// xyz: unit direction toward the key light; w: `1/n_w`.
    pub to_sun: Vec4,
    /// xyz: the flat sea's refracted direction `t0`; w: the descent floor (`MIN_DESCENT`).
    pub flat: Vec4,
    /// x: grid `N`, y: margin `m` texels, z: target side `N + 2m`, w: the cascade layer `f`.
    pub grid: UVec4,
    /// x: tile `L` m, y: texel `h = L/N` m, z: rest area `A0 = h²/2` m², w: `max_ratio`.
    pub tile: Vec4,
    /// Plane depths, m (plane `k` = `depths[k/4][k%4]`).
    pub depths: [Vec4; 2],
    /// x: the sun disc's radius on the plane this uniform resolves, texels (0 = a point sun); yzw 0.
    pub disc: Vec4,
}

impl CausticsUniform {
    /// The uniform for `frame` on the finest cascade `layer` (tile `size` m, grid `frame.dims.grid`).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn new(frame: &CausticsFrame, layer: u32, size: f32) -> Self {
        let n = frame.dims.grid;
        let m = margin_texels(frame.margin_m, size, n);
        let h = size / n as f32;
        let d = frame.depths;
        Self {
            to_sun: frame.to_sun.extend(1.0 / WATER_IOR),
            flat: flat_refracted(frame.to_sun).extend(MIN_DESCENT),
            grid: UVec4::new(n, m, n + 2 * m, layer),
            tile: Vec4::new(size, h, 0.5 * h * h, frame.max_ratio),
            depths: [Vec4::new(d[0], d[1], d[2], d[3]), Vec4::new(d[4], d[5], d[6], d[7])],
            disc: Vec4::ZERO,
        }
    }

    /// This uniform for resolving a plane `depth` metres down under a sun `disc_deg` wide.
    #[must_use]
    pub fn with_disc(self, disc_deg: f32, depth: f32) -> Self {
        let texels = sun_disc_radius(disc_deg, depth, self.flat.truncate()) / self.tile.y.max(f32::MIN_POSITIVE);
        Self { disc: Vec4::new(texels.min(MAX_DISC_TEXELS), 0.0, 0.0, 0.0), ..self }
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WaterCausticsSettings>().init_resource::<WaterCausticsSlots>();
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<CausticsGpu>()
        .init_resource::<CausticsGuard>()
        .init_resource::<CausticsPipelineIds>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<CausticsPipeline>)
        .add_systems(Render, (queue.in_set(RenderSystems::Queue), prepare.in_set(RenderSystems::PrepareBindGroups)))
        // After the FFT that writes the cascades it reads, before the main pass that applies it.
        .add_systems(Core3d, caustics_pass.after(crate::render::fft_pass).before(Core3dSystems::MainPass));
}

/// Main world → render world: this frame's [`CausticsFrame`] (removed while off), from the
/// directional lights (the same query `medium.rs` `surface_sun` sums).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn extract(
    mut commands: Commands,
    settings: Extract<Res<WaterCausticsSettings>>,
    quality: Extract<Res<WaterQuality>>,
    lights: Extract<Query<LightItem, Without<sf_view_bevy::Offscreen>>>,
    mut tick: Local<u64>,
) {
    *tick += 1;
    let lights = light_pairs(lights.iter());
    match CausticsFrame::of(&settings, **quality, &lights, *tick) {
        Some(frame) => commands.insert_resource(frame),
        None => commands.remove_resource::<CausticsFrame>(),
    }
}

/// The raster's bind group layout (`water_caustics.wesl` group 0): the uniform, the displacement
/// and slope arrays (`textureLoad` of the finest cascade's layer).
pub(crate) fn raster_layout() -> BindGroupLayoutDescriptor {
    let unfiltered = TextureSampleType::Float { filterable: false };
    BindGroupLayoutDescriptor::new(
        "water_caustics_raster",
        &BindGroupLayoutEntries::sequential(ShaderStages::VERTEX_FRAGMENT, (uniform_buffer::<CausticsUniform>(false), texture_2d_array(unfiltered), texture_2d_array(unfiltered))),
    )
}

/// The land-once raster's bind group layout (`water_caustics.wesl` under `LAND_ONCE`, group 0): the
/// uniform and the landing target at binding 4 (the wave arrays are the landing pass's).
pub(crate) fn raster_landed_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "water_caustics_raster_landed",
        &BindGroupLayoutEntries::with_indices(ShaderStages::VERTEX_FRAGMENT, ((0, uniform_buffer::<CausticsUniform>(false)), (4, texture_2d(TextureSampleType::Float { filterable: false })))),
    )
}

/// The resolve's bind group layout (`water_caustics.wesl` under `RESOLVE`, group 0): the uniform
/// and the margin target.
pub(crate) fn resolve_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "water_caustics_resolve",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            ((0, uniform_buffer::<CausticsUniform>(false)), (3, texture_2d(TextureSampleType::Float { filterable: false }))),
        ),
    )
}

/// The downsample's bind group layout (`water_caustics.wesl` under `DOWNSAMPLE`, group 0): the level
/// above, one mip of the array's one layer, read with `textureLoad`.
pub(crate) fn downsample_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("water_caustics_downsample", &BindGroupLayoutEntries::with_indices(ShaderStages::FRAGMENT, ((5, texture_2d(TextureSampleType::Float { filterable: false })),)))
}

/// The pass's layouts and shader.
#[derive(Resource)]
pub(crate) struct CausticsPipeline {
    raster: BindGroupLayoutDescriptor,
    raster_landed: BindGroupLayoutDescriptor,
    resolve: BindGroupLayoutDescriptor,
    downsample: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

impl FromWorld for CausticsPipeline {
    fn from_world(world: &mut World) -> Self {
        Self {
            raster: raster_layout(),
            raster_landed: raster_landed_layout(),
            resolve: resolve_layout(),
            downsample: downsample_layout(),
            shader: load_embedded_asset!(world, "shaders/water_caustics.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
        }
    }
}

impl CausticsPipeline {
    /// The raster: `2N²` non-indexed triangles per plane (plane = instance), cull none, each fragment
    /// adding its ratio (`One + One`); `landed`: the corners read from the landing pass (`LAND_ONCE`).
    fn raster_descriptor(&self, landed: bool) -> RenderPipelineDescriptor {
        let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
        let defs: Vec<_> = if landed { vec!["LAND_ONCE".into()] } else { Vec::new() };
        RenderPipelineDescriptor {
            label: Some(if landed { "water_caustics_raster_landed" } else { "water_caustics_raster" }.into()),
            layout: vec![if landed { self.raster_landed.clone() } else { self.raster.clone() }],
            vertex: VertexState { shader: self.shader.clone(), shader_defs: defs.clone(), entry_point: Some("raster_vertex".into()), buffers: Vec::new(), constants: Vec::default() },
            primitive: PrimitiveState { topology: PrimitiveTopology::TriangleList, cull_mode: None, ..PrimitiveState::default() },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: defs,
                entry_point: Some("raster_fragment".into()),
                targets: vec![Some(ColorTargetState { format: CAUSTICS_FORMAT, blend: Some(BlendState { color: add, alpha: add }), write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }

    /// The landing pass (`LANDING`): a fullscreen triangle over the `N²` landing target, one
    /// refraction per grid point.
    fn landing_descriptor(&self) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("water_caustics_landing".into()),
            layout: vec![self.raster.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: vec!["LANDING".into()],
                entry_point: Some("landing".into()),
                targets: vec![Some(ColorTargetState { format: LANDING_FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }

    /// The resolve: a fullscreen triangle over one array layer, folding the margins back.
    fn resolve_descriptor(&self) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("water_caustics_resolve".into()),
            layout: vec![self.resolve.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: vec!["RESOLVE".into()],
                entry_point: Some("resolve".into()),
                targets: vec![Some(ColorTargetState { format: CAUSTICS_FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }

    /// The downsample (`DOWNSAMPLE`): a fullscreen triangle over one mip, each texel the 2×2 box of
    /// the level above.
    fn downsample_descriptor(&self) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("water_caustics_downsample".into()),
            layout: vec![self.downsample.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: vec!["DOWNSAMPLE".into()],
                entry_point: Some("downsample".into()),
                targets: vec![Some(ColorTargetState { format: CAUSTICS_FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }
}

/// The pipelines, all queued at startup (compiled before the first sunny frame, both arms of
/// `water.caustics.land_once` and both depth modes warm): raster, resolve, landing, land-once
/// raster, downsample.
#[derive(Resource, Default)]
pub(crate) struct CausticsPipelineIds(Option<[CachedRenderPipelineId; 5]>);

pub(crate) fn queue(pipeline: Option<Res<CausticsPipeline>>, cache: Res<PipelineCache>, mut ids: ResMut<CausticsPipelineIds>) {
    let Some(p) = pipeline else { return };
    if ids.0.is_none() {
        ids.0 = Some([
            cache.queue_render_pipeline(p.raster_descriptor(false)),
            cache.queue_render_pipeline(p.resolve_descriptor()),
            cache.queue_render_pipeline(p.landing_descriptor()),
            cache.queue_render_pipeline(p.raster_descriptor(true)),
            cache.queue_render_pipeline(p.downsample_descriptor()),
        ]);
    }
}

/// The targets of one size (re-made when the grid, the planes, the margin or the array image change).
struct Targets {
    key: (CausticsDims, u32, TextureId),
    margin: TextureView,
    /// The landing pass's `N²` target (`water.caustics.land_once`).
    landing: TextureView,
    layers: Vec<TextureView>,
    /// The one-plane mode's chain, mip 1 down: (that mip's attachment, the group reading the mip above).
    chain: Vec<(TextureView, BindGroup)>,
    array: CausticsArray,
}

/// This frame's raster: its bind groups, what to draw.
struct CausticsDraw {
    /// The raster's group (also the landing pass's: same layout), or the land-once raster's.
    raster: BindGroup,
    /// `Some` on the land-once path: the landing pass's group (the plain raster layout).
    landing: Option<BindGroup>,
    /// Per plane: its own sun disc ([`CausticsUniform::with_disc`]).
    resolve: Vec<BindGroup>,
    /// Vertices per plane.
    vertices: u32,
    /// The planes drawn this frame, a bit each ([`CausticsFrame::planes_drawn`]).
    planes: u32,
}

/// This frame's raster inputs: bind groups and the planes to draw.
#[derive(Resource, Default)]
pub(crate) struct CausticsGpu {
    targets: Option<Targets>,
    /// `None`: nothing to draw.
    draw: Option<CausticsDraw>,
}

impl CausticsGpu {
    /// The margin target, one attachment view per layer of the array image (`WaterImages::caustics`,
    /// which the material binds whole) and, with mips, the downsample chain's views and groups.
    fn targets(device: &RenderDevice, key: (CausticsDims, u32, TextureId), image: &GpuImage, depths: [f32; MAX_CAUSTICS_PLANES], downsample: &BindGroupLayout) -> Targets {
        let (dims, m, _) = key;
        let side = dims.grid + 2 * m;
        let margin = device
            .create_texture(&TextureDescriptor {
                label: Some("water_caustics_margin"),
                size: Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: CAUSTICS_FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&TextureViewDescriptor::default());
        let landing = device
            .create_texture(&TextureDescriptor {
                label: Some("water_caustics_landing"),
                size: Extent3d { width: dims.grid, height: dims.grid, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: LANDING_FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&TextureViewDescriptor::default());
        let layers = (0..dims.planes)
            .map(|k| {
                image.texture.create_view(&TextureViewDescriptor {
                    label: Some("water_caustics_layer"),
                    dimension: Some(TextureViewDimension::D2),
                    base_array_layer: k,
                    array_layer_count: Some(1),
                    // An attachment is one mip: the plane's full grid (the mips are generated after).
                    mip_level_count: Some(1),
                    ..TextureViewDescriptor::default()
                })
            })
            .collect();
        // One mip of the one layer: mip `level` as an attachment, or as the source of the next.
        let mip = |level: u32| {
            image.texture.create_view(&TextureViewDescriptor {
                label: Some("water_caustics_mip"),
                dimension: Some(TextureViewDimension::D2),
                base_mip_level: level,
                mip_level_count: Some(1),
                base_array_layer: 0,
                array_layer_count: Some(1),
                ..TextureViewDescriptor::default()
            })
        };
        let chain = (1..dims.mips)
            .map(|level| (mip(level), device.create_bind_group("water_caustics_downsample", downsample, &BindGroupEntries::with_indices(((5, &mip(level - 1)),)))))
            .collect();
        Targets { key, margin, landing, layers, chain, array: CausticsArray { view: image.texture_view.clone(), sampler: image.sampler.clone(), dims, depths } }
    }
}

/// The targets (made on a size change), the uniform and both bind groups for this frame's
/// [`CausticsFrame`]; the [`CausticsArray`] resource follows the targets. Nothing to draw while
/// the frame is off, the wave images are missing, the FFT grid differs from the array's (a tier
/// change not yet applied to the images) or the array image is not yet at the frame's size.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
pub(crate) fn prepare(
    mut commands: Commands,
    frame: Option<Res<CausticsFrame>>,
    state: Res<WaterRender>,
    pipeline: Option<Res<CausticsPipeline>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    images: Res<RenderAssets<GpuImage>>,
    mut gpu: ResMut<CausticsGpu>,
) {
    gpu.draw = None;
    let ready = frame.as_deref().filter(|f| state.active && state.layers > 0 && state.fft.n == f.dims.grid);
    let (Some(frame), Some(p), Some(ids)) = (ready, pipeline, state.images) else {
        if gpu.targets.take().is_some() {
            commands.remove_resource::<CausticsArray>();
        }
        return;
    };
    let (Some(disp), Some(slopes), Some(image)) = (images.get(ids.displacement), images.get(ids.slopes), images.get(ids.caustics)) else { return };
    let size = image.texture_descriptor.size;
    if size.width != frame.dims.grid || size.depth_or_array_layers != frame.dims.planes || image.texture_descriptor.mip_level_count != frame.dims.mips {
        return;
    }
    // The finest drawn cascade: the last layer (`WaterRender::layers`; `fft.count` drops the swell
    // cascade High skips this frame, so it is not an index).
    let layer = state.layers - 1;
    let size = state.fft.sizes[layer as usize];
    let uniform = CausticsUniform::new(frame, layer, size);
    let key = (frame.dims, uniform.grid.y, image.texture.id());
    // New textures or depths: no layer holds this frame's pattern yet, so every plane is drawn.
    let fresh = gpu.targets.as_ref().is_none_or(|t| t.key != key || t.array.depths.map(f32::to_bits) != frame.depths.map(f32::to_bits));
    if fresh {
        let targets = match gpu.targets.take() {
            // Depths alone changed: same textures, new depths for the receivers.
            Some(mut t) if t.key == key => {
                t.array.depths = frame.depths;
                t
            }
            _ => CausticsGpu::targets(&device, key, image, frame.depths, &cache.get_bind_group_layout(&p.downsample)),
        };
        commands.insert_resource(targets.array.clone());
        gpu.targets = Some(targets);
    }
    let Some(targets) = gpu.targets.as_ref() else { return };
    let mut buffer = UniformBuffer::from(uniform);
    buffer.write_buffer(&device, &queue);
    let Some(binding) = buffer.binding() else { return };
    let plain = device.create_bind_group("water_caustics_raster", &cache.get_bind_group_layout(&p.raster), &BindGroupEntries::sequential((binding.clone(), &disp.texture_view, &slopes.texture_view)));
    let (raster, landing) = if frame.land_once {
        let landed = device.create_bind_group(
            "water_caustics_raster_landed",
            &cache.get_bind_group_layout(&p.raster_landed),
            &BindGroupEntries::with_indices(((0, binding.clone()), (4, &targets.landing))),
        );
        (landed, Some(plain))
    } else {
        (plain, None)
    };
    let layout = cache.get_bind_group_layout(&p.resolve);
    let resolve: Vec<BindGroup> = frame.depths[..targets.layers.len()]
        .iter()
        .filter_map(|&z| {
            let mut buffer = UniformBuffer::from(uniform.with_disc(frame.sun_disc_deg, z));
            buffer.write_buffer(&device, &queue);
            Some(device.create_bind_group("water_caustics_resolve", &layout, &BindGroupEntries::with_indices(((0, buffer.binding()?), (3, &targets.margin)))))
        })
        .collect();
    let n = frame.dims.grid;
    gpu.draw = Some(CausticsDraw { raster, landing, resolve, vertices: 6 * n * n, planes: frame.planes_drawn(fresh) });
}

/// The raster + resolve (once per frame: the [`CausticsGuard`]): on the land-once path first the
/// landing pass (one refraction per grid point), then per plane drawn this frame: clear the margin
/// target, draw the landed triangles into it, fold it into the array layer; in the one-plane mode
/// then the plane's mips, one fullscreen pass per level reading the level above
/// ([`WaterCausticsSettings::mip_downsample`]). GPU-timed as `water_caustics`.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn caustics_pass(
    _view: ViewQuery<&WaterView>,
    state: Res<WaterRender>,
    frame: Option<Res<CausticsFrame>>,
    gpu: Res<CausticsGpu>,
    guard: Res<CausticsGuard>,
    ids: Res<CausticsPipelineIds>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    // The visibility gate idles the FFT while no camera sees water (CW-10a): no waves, no caustics.
    if !state.fft_run {
        return;
    }
    let (Some(frame), Some(draw), Some(targets)) = (frame, gpu.draw.as_ref(), gpu.targets.as_ref()) else { return };
    let Some([raster_id, resolve_id, landing_id, landed_id, downsample_id]) = ids.0 else { return };
    // The land-once path while both its pipelines are ready; else the per-corner raster, which
    // binds the landing pass's group (same layout).
    let landing = draw.landing.as_ref().and_then(|group| Some((cache.get_render_pipeline(landing_id)?, cache.get_render_pipeline(landed_id)?, group)));
    let (raster_pipeline, raster_group) = match landing {
        Some((_, landed, _)) => (Some(landed), &draw.raster),
        None => (cache.get_render_pipeline(raster_id), draw.landing.as_ref().unwrap_or(&draw.raster)),
    };
    let (Some(raster_pipeline), Some(resolve_pipeline)) = (raster_pipeline, cache.get_render_pipeline(resolve_id)) else { return };
    if !guard.claim(frame.tick) {
        return;
    }
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "water_caustics");
    #[allow(clippy::default_trait_access)]
    let clear = Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store };
    let attachment = |view| [Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: clear })];
    if let Some((pipeline, _, group)) = landing {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("water_caustics_landing"),
            color_attachments: &attachment(&targets.landing),
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
    for (k, (layer, resolve)) in targets.layers.iter().zip(&draw.resolve).enumerate().filter(|(k, _)| draw.planes & (1 << k) != 0) {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("water_caustics_raster"),
            color_attachments: &attachment(&targets.margin),
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(raster_pipeline);
        pass.set_bind_group(0, raster_group, &[]);
        #[allow(clippy::cast_possible_truncation)] // k < MAX_CAUSTICS_PLANES
        let k = k as u32;
        pass.draw(0..draw.vertices, k..k + 1);
        drop(pass);
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("water_caustics_resolve"),
            color_attachments: &attachment(layer),
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(resolve_pipeline);
        pass.set_bind_group(0, resolve, &[]);
        pass.draw(0..3, 0..1);
    }
    // The one-plane mode's mips, finest first (empty with planes); skipped while the pipeline compiles.
    let downsample = cache.get_render_pipeline(downsample_id).filter(|_| frame.mip_downsample && draw.planes & 1 != 0);
    for (pipeline, (view, group)) in downsample.into_iter().flat_map(|p| targets.chain.iter().map(move |c| (p, c))) {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("water_caustics_downsample"),
            color_attachments: &attachment(view),
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
    span.end(ctx.command_encoder());
}
