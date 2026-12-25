//! River flow on mesh bodies (water.md "Rivers": shading): two-phase flow-advected normals
//! (Vlachos, "Water Flow in Portal 2", SIGGRAPH 2010; UE's river water bodies read a per-vertex
//! velocity the same way). A [`crate::WaterMeshSurface`] whose mesh carries
//! [`crate::mesh::ATTRIBUTE_WATER_FLOW`] gets the `WATER_FLOW` shader def (`material.rs`): the
//! fragment samples the cascades' slopes twice, offset upstream by the flow × each phase's time,
//! the phases half a cycle apart and cross-faded by triangle weights (each fades out as it wraps,
//! so the jump never shows), with a smooth noise offset on the phase per surface point so the
//! cross-fade does not pulse in step everywhere. The normal strengthens and foam rises with speed.
//! Zero flow (lakes, a still ribbon) and meshes without the attribute shade exactly as before.
//!
//! A river whose mesh also carries its ribbon coordinates (`UV_0`: metres across, metres along) reads its own
//! ripples instead of the sea's cascades (FL-2 + RF-3, `sf_water::flow_normals`, shader def `WATER_RIBBON`): two layers of
//! one frozen texture, a broad one drawn out along the river and a fine one drawn out across it, carried only by
//! the flow and laid out along the river's bends. `water.flow.ripples` off reads the cascades as before.
//!
//! A mesh that carries a flow but no ribbon coordinates (a network's one mesh, RF-6b: lakes, rivers, islands, deltas) gets
//! `WATER_CURRENT`: the same two layers read along the two directions nearest to the current
//! (`sf_water::flow_normals::headings`, [`WATER_FLOW_DIRECTIONS`]), in metres of the mesh, taking over from the wind's small waves as
//! the water speeds up ([`WATER_FLOW_RIPPLE_FULL_MPS`]).
//!
//! [`phases`] is the CPU twin of the shader's `flow_phases`; [`slots`] fills the uniform.

use bevy_asset::{Assets, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_math::Vec4;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use sf_tunables::{def, Def, Group, Source, Unit};

/// `water.flow.cycle_s`: one advection cycle; each phase's offset grows over it, then wraps.
pub const WATER_FLOW_CYCLE_S: Def<f32> = def!(float "water.flow.cycle_s" = 2.0)
    .range(0.25, 16.0)
    .unit(Unit::Seconds)
    .help("River ripples: seconds of one flow-advection cycle (longer: more stretch on bends, slower pulse)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.advect_scale`: how far the ripples travel per metre the water flows (1 = with the water).
pub const WATER_FLOW_ADVECT_SCALE: Def<f32> = def!(float "water.flow.advect_scale" = 4.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("River ripples: advection distance per metre of flow (1 = the ripples ride with the water, 0 = still)")
    .source(Source::Owner("2026-12-16, scene wa-odai: the panel's value"))
    .group(Group::Water);

/// `water.flow.phase_noise`: share of a cycle the per-point noise shifts the phase by.
pub const WATER_FLOW_PHASE_NOISE: Def<f32> = def!(float "water.flow.phase_noise" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("River ripples: share of a cycle the phase noise shifts each point by (0 = the cross-fade pulses everywhere at once)")
    .source(Source::Reference("Vlachos 2010: a noise offset on the phase hides the pulsing"))
    .group(Group::Water);

/// `water.flow.noise_cell_m`: size of the phase noise's cells.
pub const WATER_FLOW_NOISE_CELL_M: Def<f32> = def!(float "water.flow.noise_cell_m" = 16.0)
    .range(1.0, 128.0)
    .unit(Unit::Meters)
    .help("River ripples: cell size of the phase noise (small cells stretch the ripples more)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.normal_gain`: extra normal strength at [`WATER_FLOW_FOAM_FULL_MPS`] (fast water is rougher).
pub const WATER_FLOW_NORMAL_GAIN: Def<f32> = def!(float "water.flow.normal_gain" = 0.5)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("River ripples: extra normal strength at the full foam speed, linear in speed below it")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.foam_start_mps`: flow speed (m/s) where speed foam starts: about Froude 0.8 on a 0.9 m deep
/// channel (`0.8 sqrt(g d)`), where standing waves begin to break.
pub const WATER_FLOW_FOAM_START_MPS: Def<f32> = def!(float "water.flow.foam_start_mps" = 2.4)
    .range(0.0, 20.0)
    .unit(Unit::None)
    .help("River foam: flow speed in m/s where white water starts (about Froude 0.8 on a 0.9 m channel)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.foam_full_mps`: flow speed (m/s) where speed foam is full: critical flow on a 0.9 m deep channel
/// (Froude 1, `sqrt(g d)`), where rapids break into hydraulic jumps and entrain air.
pub const WATER_FLOW_FOAM_FULL_MPS: Def<f32> = def!(float "water.flow.foam_full_mps" = 3.0)
    .range(0.1, 30.0)
    .unit(Unit::None)
    .help("River foam: flow speed in m/s where white water is full (rapids; Froude 1 on a 0.9 m channel)")
    .source(Source::Industry(
        "Chanson 2004, The Hydraulics of Open Channel Flow ch. 3-4: white water at supercritical flow and hydraulic jumps, Froude 1 = sqrt(g d) = 3 m/s at 0.9 m",
    ))
    .group(Group::Water);

/// `water.flow.foam`: foam cover at full speed.
pub const WATER_FLOW_FOAM: Def<f32> = def!(float "water.flow.foam" = 0.6)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("River foam: cover at the full foam speed (0 = no speed foam)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.ripples`: rivers read their own ripples ([`sf_water::flow_normals`]); off = the sea's waves slid along.
pub const WATER_FLOW_RIPPLES: Def<bool> = def!(bool "water.flow.ripples" = true)
    .help("Rivers draw their own ripples, carried only by the current (off = the sea's waves slid along the river)")
    .source(Source::Industry("Vlachos 2010 (Portal 2): a flow normal map; UE5 Water: river materials scroll their own normal maps along the spline"))
    .group(Group::Water);

/// `water.flow.ripple_slope`: how steep the ripples are (the root mean square slope of each layer).
pub const WATER_FLOW_RIPPLE_SLOPE: Def<f32> = def!(float "water.flow.ripple_slope" = 0.165)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("River ripples: how steep they are (0 = a mirror); fast water adds water.flow.normal_gain")
    .source(Source::Owner("2026-12-16, scene wa-odai: the panel's value"))
    .group(Group::Water);

/// `water.flow.ripple_tile_m`: width of the broad ripples' pattern; its longest ripples are a third of it.
pub const WATER_FLOW_RIPPLE_TILE_M: Def<f32> = def!(float "water.flow.ripple_tile_m" = 20.0)
    .range(1.0, 40.0)
    .unit(Unit::Meters)
    .help("River ripples: width of the broad pattern in metres (larger = larger ripples)")
    .source(Source::Owner("2026-12-16, scene wa-odai: the panel's value"))
    .group(Group::Water);

/// `water.flow.fine_ratio`: how many times finer the fine ripples are.
pub const WATER_FLOW_FINE_RATIO: Def<f32> = def!(float "water.flow.fine_ratio" = 3.7)
    .range(1.0, 10.0)
    .unit(Unit::Ratio)
    .help("River ripples: how many times finer the fine layer is (not a whole number, so the pattern does not repeat)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.streak`: how far the broad ripples are drawn out along the river, and the fine ones across it.
pub const WATER_FLOW_STREAK: Def<f32> = def!(float "water.flow.streak" = 1.0)
    .range(1.0, 8.0)
    .unit(Unit::Ratio)
    .help("River ripples: how far the broad ones are drawn out along the river and the fine ones across it (1 = round)")
    .source(Source::Owner("2026-12-16, scene wa-odai: the panel's value"))
    .group(Group::Water);

/// `water.flow.drift_mps`: the background drift the two copies are read around (RF-3); the ripples still move at
/// the water's own speed. Near the river's speed the copies agree and the blend cannot be seen.
pub const WATER_FLOW_DRIFT_MPS: Def<f32> = def!(float "water.flow.drift_mps" = 0.8)
    .range(0.0, 5.0)
    .unit(Unit::None)
    .help("River ripples: steady drift in m/s under the flow (near the river's own speed = the least blending; never changes how fast ripples move)")
    .source(Source::Reference("Sierra Water f154e61 src/water.js shadeRiver: a constant background drift; the value is the Odai's speed by Manning"))
    .group(Group::Water);

/// `water.flow.anisotropy`: samples along the view for ripples seen at a low angle.
pub const WATER_FLOW_ANISOTROPY: Def<u32> = def!(count "water.flow.anisotropy" = 8)
    .range(1, 16)
    .unit(Unit::Count)
    .help("River ripples: texture samples along a low view (higher = ripples stay sharp further away, more GPU on river pixels)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.directions`: how many directions the ripples of a water without ribbon coordinates can run in.
pub const WATER_FLOW_DIRECTIONS: Def<u32> = def!(count "water.flow.directions" = 24)
    .range(4, 90)
    .unit(Unit::Count)
    .help("Ripples of simulated inland water: directions the pattern is laid out in, the two nearest to the current are mixed (more = truer to the current, more mixing where it turns; same cost)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.flow.ripple_full_mps`: current at which a simulated water's surface is all the current's ripples.
pub const WATER_FLOW_RIPPLE_FULL_MPS: Def<f32> = def!(float "water.flow.ripple_full_mps" = 0.25)
    .range(0.01, 5.0)
    .unit(Unit::None)
    .help("Ripples of simulated inland water: current in m/s at which they are at full strength; slower water calms down to the small wind waves of a lake")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.join.fade`: how far a river's ribbon thins out over a join's mixing zone
/// ([`crate::mesh::ATTRIBUTE_WATER_RIVERNESS`]); 0 = the ribbon ends hard over the water it joins.
pub const WATER_JOIN_FADE: Def<f32> = def!(float "water.join.fade" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("River joins: how far the ribbon thins out where it meets a lake, the sea or a main river (0 = hard end)")
    .source(Source::Industry(
        "UE5 Water: river-to-lake and river-to-ocean transition materials blend the river fully into the receiver over the join",
    ))
    .group(Group::Water);

/// `water.join.look`: where the sea's surface draws a river or lake from the water level map (the shore square), it has
/// that water's own colour, clearness and roughness (BG-350); off = the sea's.
pub const WATER_JOIN_LOOK: Def<bool> = def!(bool "water.join.look" = true)
    .help("A river inside the simulated shore keeps its own colour and clearness (off: it takes the sea's, with an edge where the square begins)")
    .source(Source::Industry("UE5 Water: each water body keeps its own material; only the transition at a river's mouth mixes two"))
    .group(Group::Water);

/// The river flow's look (bound from [`crate::TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterFlowSettings {
    pub cycle_s: f32,
    pub advect_scale: f32,
    pub phase_noise: f32,
    pub noise_cell_m: f32,
    pub normal_gain: f32,
    pub foam_start_mps: f32,
    pub foam_full_mps: f32,
    pub foam: f32,
    /// [`WATER_JOIN_FADE`].
    pub join_fade: f32,
    /// [`WATER_JOIN_LOOK`].
    pub join_look: bool,
    /// [`WATER_FLOW_RIPPLES`].
    pub ripples: bool,
    pub ripple_slope: f32,
    pub ripple_tile_m: f32,
    pub fine_ratio: f32,
    pub streak: f32,
    pub drift_mps: f32,
    pub anisotropy: u32,
    /// [`WATER_FLOW_DIRECTIONS`].
    pub directions: u32,
    /// [`WATER_FLOW_RIPPLE_FULL_MPS`].
    pub ripple_full_mps: f32,
}

impl Default for WaterFlowSettings {
    fn default() -> Self {
        Self {
            cycle_s: WATER_FLOW_CYCLE_S.default_value(),
            advect_scale: WATER_FLOW_ADVECT_SCALE.default_value(),
            phase_noise: WATER_FLOW_PHASE_NOISE.default_value(),
            noise_cell_m: WATER_FLOW_NOISE_CELL_M.default_value(),
            normal_gain: WATER_FLOW_NORMAL_GAIN.default_value(),
            foam_start_mps: WATER_FLOW_FOAM_START_MPS.default_value(),
            foam_full_mps: WATER_FLOW_FOAM_FULL_MPS.default_value(),
            foam: WATER_FLOW_FOAM.default_value(),
            join_fade: WATER_JOIN_FADE.default_value(),
            join_look: WATER_JOIN_LOOK.default_value(),
            ripples: WATER_FLOW_RIPPLES.default_value(),
            ripple_slope: WATER_FLOW_RIPPLE_SLOPE.default_value(),
            ripple_tile_m: WATER_FLOW_RIPPLE_TILE_M.default_value(),
            fine_ratio: WATER_FLOW_FINE_RATIO.default_value(),
            streak: WATER_FLOW_STREAK.default_value(),
            drift_mps: WATER_FLOW_DRIFT_MPS.default_value(),
            anisotropy: WATER_FLOW_ANISOTROPY.default_value(),
            directions: WATER_FLOW_DIRECTIONS.default_value(),
            ripple_full_mps: WATER_FLOW_RIPPLE_FULL_MPS.default_value(),
        }
    }
}

/// The shortest cycle the slots carry (s): the tunable's floor, so a bad bind never divides by zero.
const MIN_CYCLE_S: f32 = 0.25; // tunables: const (maths: the range floor of `water.flow.cycle_s`)

/// The two phases at cycle position `t` (cycles; any real): `[(phase, weight); 2]`, each phase in
/// `[0, 1)`, half a cycle apart, weighted by a triangle that is 0 where the phase wraps and 1
/// half-way, so the weights sum to 1 and the blend of the two offsets is continuous in `t`. The
/// shader's `flow_phases` (`water_material.wesl`) is this.
#[must_use]
pub fn phases(t: f32) -> [(f32, f32); 2] {
    let fract = |x: f32| x - x.floor();
    let weight = |p: f32| 1.0 - (1.0 - 2.0 * p).abs();
    let a = fract(t);
    let b = fract(t + 0.5);
    [(a, weight(a)), (b, weight(b))]
}

/// The uniform's `flow` to `flow6` slots (`water_common.wesl` `WaterParams`): (cycle
/// clock s, wrapped at the cycle; cycle s; advection scale; phase noise share), (phase noise cells
/// per noise period; normal gain; foam start m/s; foam full m/s), (foam cover; join fade;
/// own ripples on 0/1; ripple slope per texture unit), (the broad layer's tiles per metre across and along the
/// river; the fine layer's), (the drift's way so far, broad and fine, in tiles; drift m/s; 1 / streak), (directions; current of full
/// ripples m/s; 0, 0). The clock
/// wraps on whole cycles, so the shader's phase (`clock / cycle`) never jumps.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // (a few directions)
pub(crate) fn slots(time: f64, s: &WaterFlowSettings) -> [Vec4; 6] {
    let cycle = if s.cycle_s.is_finite() { s.cycle_s.max(MIN_CYCLE_S) } else { MIN_CYCLE_S };
    let clock = time.rem_euclid(f64::from(cycle)) as f32;
    let start = s.foam_start_mps.max(0.0);
    let full = s.foam_full_mps.max(start + 1e-3);
    let finite = |x: f32, min: f32, or: f32| if x.is_finite() { x.max(min) } else { or };
    let streak = finite(s.streak, 1.0, 1.0);
    let broad = finite(s.ripple_tile_m, 0.1, 1.0).recip();
    let fine = broad * finite(s.fine_ratio, 0.1, 1.0);
    let drift = finite(s.drift_mps, 0.0, 0.0);
    // Whole tiles drop out (the texture repeats), in f64: exact after hours.
    let drifted = |per_m: f32| (time * f64::from(drift) * f64::from(per_m)).rem_euclid(1.0) as f32;
    [
        Vec4::new(clock.min(cycle), cycle, s.advect_scale.max(0.0), s.phase_noise.clamp(0.0, 1.0)),
        Vec4::new(crate::lace_cells(s.noise_cell_m), s.normal_gain.max(0.0), start, full),
        Vec4::new(s.foam.clamp(0.0, 1.0), if s.join_fade.is_finite() { s.join_fade.clamp(0.0, 1.0) } else { 1.0 }, f32::from(u8::from(s.ripples)), finite(s.ripple_slope, 0.0, 0.0) * sf_water::flow_normals::FLOW_SLOPE_SIGMAS),
        Vec4::new(broad, broad / streak, fine / streak, fine),
        Vec4::new(drifted(broad / streak), drifted(fine), drift, streak.recip()),
        Vec4::new(s.directions.clamp(1, 360) as f32, finite(s.ripple_full_mps, 1e-3, 1.0), 0.0, 0.0),
    ]
}

/// The river ripples' texture ([`sf_water::flow_normals`]), tiled, its mips blended, sharp at low angles
/// ([`WATER_FLOW_ANISOTROPY`]).
pub(crate) fn ripples_image(anisotropy: u32) -> Image {
    let t = sf_water::flow_normals(sf_water::flow_normals::FLOW_SEED, sf_water::flow_normals::FLOW_TEXELS);
    let size = Extent3d { width: t.px, height: t.px, depth_or_array_layers: 1 };
    let mut image = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba8Snorm, RenderAssetUsages::all());
    image.data = Some(t.data.iter().flatten().map(|v| v.to_ne_bytes()[0]).collect());
    image.texture_descriptor.mip_level_count = t.mips;
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image.sampler = ripples_sampler(anisotropy);
    image
}

/// A grey, square, tiling picture as the foam texture (a blank one when it has another shape).
pub(crate) fn foam_image(grey: &[u8], px: u32) -> Image {
    let t = sf_water::foam_pattern::foam_pattern(grey, px).unwrap_or(sf_water::foam_pattern::FoamPattern { px: 1, mips: 1, data: vec![127, 127, 127, 255] });
    let mut image = Image::new_uninit(Extent3d { width: t.px, height: t.px, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::all());
    image.data = Some(t.data);
    image.texture_descriptor.mip_level_count = t.mips;
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image
}

fn ripples_sampler(anisotropy: u32) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: u16::try_from(anisotropy.clamp(1, 16)).unwrap_or(1),
        ..ImageSamplerDescriptor::default()
    })
}

/// Follows [`WATER_FLOW_ANISOTROPY`] live.
pub(crate) fn follow_anisotropy(settings: Res<WaterFlowSettings>, images: Option<Res<crate::WaterImages>>, mut assets: ResMut<Assets<Image>>, mut last: Local<Option<u32>>) {
    let Some(images) = images else { return };
    if last.replace(settings.anisotropy) == Some(settings.anisotropy) {
        return;
    }
    let want = ripples_sampler(settings.anisotropy);
    if assets.get(&images.ripples).is_some_and(|i| i.sampler != want)
        && let Some(mut image) = assets.get_mut(&images.ripples)
    {
        image.sampler = want;
    }
}
