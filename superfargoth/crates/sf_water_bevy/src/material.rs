//! The water draw (water.md "Water pass, refraction, reflections" step 3): an
//! `ExtendedMaterial<StandardMaterial, WaterExt>` in Bevy's transmissive phase (W-ORDER: the
//! base's `specular_transmission` > 0 routes it there; the shader never reads it), drawn after
//! the opaque pass and **depth-writing**, so the sky, aerial perspective, clouds and fog that
//! follow cover it by its depth like land, and later translucents sort against it. It keeps
//! Bevy's view bindings (directional and clustered lights, shadows, the environment map) with
//! the least code (water.md open question 1, decided at W2). Its own vertex shader displaces the
//! clipmap, or (pipeline key [`WaterKey`]) places a host mesh body flat; its fragment shader reads the colour + depth snapshot of the opaque scene
//! (`render.rs`) for refraction and depth colour, and its SSPR image for local reflections. It does not fog itself (render-order.md
//! "Frame graph").

use bevy_asset::{Asset, Handle};
use bevy_image::Image;
use bevy_math::Vec4;
use bevy_mesh::{Mesh, MeshVertexAttribute, MeshVertexBufferLayoutRef};
use bevy_pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, StandardMaterial};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, VertexAttribute};
use bevy_shader::ShaderRef;

use crate::mesh::{ATTRIBUTE_WATER_FALL, ATTRIBUTE_WATER_FLOW, ATTRIBUTE_WATER_RIVERNESS, ATTRIBUTE_WATER_SHEET};
use crate::WaterImages;

const SHADER: &str = "embedded://sf_water_bevy/shaders/water_material.wesl";

/// The local swell around a shore square (`WaterParams::local_swell`; WGSL `LocalSwell` in `water_local_swell.wesl`):
/// Swash's `sea_at` components (`LongWaves.pack`), the square's frame and depths, and the step for motion vectors.
/// All zero (`frame.w` 0): no local swell, the FFT swell and shore trains alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct LocalSwellUniform {
    /// Per component: kx, kz, omega, phase.
    pub wave: [Vec4; 12],
    /// Per component: amplitude × gain, c / h, direction x and z.
    pub amp: [Vec4; 12],
    /// (heading x, heading z, shelf depth m, far depth m).
    pub heading: Vec4,
    /// (square centre render x, z, side m, on 0/1).
    pub frame: Vec4,
    /// (local +X in render xz, local +Z in render xz).
    pub axes: Vec4,
    /// (the previous frame's time step s for the motion vectors, the components' breaking reach m
    /// ([`sf_water::local_swell::envelope`]), 0, 0).
    pub step: Vec4,
}

/// Everything the water shaders need besides textures (`water_common.wesl` `WaterParams`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct WaterParams {
    /// Origin phase (m) of cascades 0 (xy) and 1 (zw): `sf_water::origin_phase`.
    pub phase01: Vec4,
    /// Origin phase of cascades 2 and 3.
    pub phase23: Vec4,
    /// Cascade tile sizes, metres (0 = unused).
    pub sizes: Vec4,
    /// Shortest wavelength each cascade carries, metres (vertex LOD fade).
    pub lambda_min: Vec4,
    /// Absorption per metre (rgb).
    pub absorption: Vec4,
    /// Scattering per metre (rgb).
    pub scattering: Vec4,
    /// Clipmap (base spacing m, quads per ring side, rings, rest level: render-space Y).
    pub clip: Vec4,
    /// (whitecap intensity, contact-foam depth m, refraction strength m, roughness).
    pub foam: Vec4,
    /// (cascades, skirt radius m, displacement fade end m, snapshot valid 0/1).
    pub misc: Vec4,
    /// (swell scale, chop scale, bounded 0/1, shore field on 0/1).
    pub waves: Vec4,
    /// Render-space XZ rectangle (min x, min z, max x, max z) of a bounded body.
    pub bounds: Vec4,
    /// Shore field: render-space XZ of its corner, 1 / its extent (m).
    pub shore: Vec4,
    /// (range m, swell ramp m, chop ramp m, chop floor): `sf_water::ShoreSettings`.
    pub shore2: Vec4,
    /// (time s, shore foam band m, shore normal floor (`sf_water::ShoreSettings::normal_floor`),
    /// shore foam of the body's own look).
    pub misc2: Vec4,
    /// Optics map: render-space XZ of cell (0, 0)'s centre, 1 / cell size, on 0/1.
    pub regions: Vec4,
    /// SSPR (W-SSPR): (wave distortion; texel scale of the reflection image, 1 or 2, 0 = this
    /// surface does not use it; mirrored plane level, render-space Y; 1 = the second bounce, [`crate::WATER_REFLECTION_SECOND_BOUNCE`]).
    pub reflection: Vec4,
    /// A sloping water's mirror ([`crate::WATER_REFLECTION_SLIP`]): (how far its image may slip, radians; 0 = a level surface;
    /// the same for a level surface that does not lie in the mirrored plane, 0 = it does; 0, 0).
    pub mirror: Vec4,
    /// Shore waves (W-GERSTNER, `sf_water::ShoreWaves`): (ω of the three trains rad/s, the previous
    /// frame's time s, for the motion vectors).
    pub swash: Vec4,
    /// (offshore amplitude m, swash amplitude m, beach slope, band m); amplitude and swash 0 = off.
    pub swash2: Vec4,
    /// (land margin m, variation 0-1, noise origin x, z m: the floating origin modulo
    /// `sf_water::shore_waves::NOISE_PERIOD`).
    pub swash3: Vec4,
    /// A sea-state transition (W-WIND, `ShoreWaves::blend`): (ω of the trains crossfaded from ×3,
    /// weight of `swash.xyz` against them; 1 = none).
    pub swash4: Vec4,
    /// Shore foam (WA-6): (breaking ratio of a full band, `sf_water::ShoreSettings::foam_full_breaking`;
    /// breaker foam on 0/1 (SF-1, `--off surffoam` = 0); its lace's noise origin x, z m: the floating
    /// origin modulo `sf_water::shore_waves::NOISE_PERIOD`, on every surface).
    pub shore3: Vec4,
    /// Breaker foam (SF-1, `sf_water::SurfFoam`): (birth start, birth full, bore decay rad, front rad).
    pub surf: Vec4,
    /// (lace cells per noise period, lace width fresh, aged, feather; cells).
    pub surf2: Vec4,
    /// (lace variation, albedo fresh, albedo aged, aged tint).
    pub surf3: Vec4,
    /// (aged opacity, glow, relief m, swash residue rad).
    pub surf4: Vec4,
    /// (contact on calm water, contact line share, swash spread, the part shown alone, [`crate::WaterShow`]).
    pub surf5: Vec4,
    /// Rain rings (R1, `crate::WaterRain`, `crate::WaterRainSettings`): (intensity 0..1 with the
    /// host's switch applied, 0 = no rings; ring clock s, wrapped at `RAIN_CLOCK_WRAP_S`; strength; 0).
    pub rain: Vec4,
    /// (fade near m, fade far m of pixel footprint; 0, 0).
    pub rain2: Vec4,
    /// River flow (`crate::WaterFlowSettings`, `flow::slots`; read only with `WATER_FLOW`): (cycle
    /// clock s, cycle s, advection scale, phase noise share).
    pub flow: Vec4,
    /// (phase noise cells per noise period, normal gain, foam start m/s, foam full m/s).
    pub flow2: Vec4,
    /// (foam cover at full speed; join fade; the river's own ripples on 0/1; their slope per texture unit).
    pub flow3: Vec4,
    /// The ripples' tiles per metre (read with `WATER_RIBBON` or `WATER_CURRENT`): (broad across, broad along, fine across, fine along).
    pub flow4: Vec4,
    /// (the background drift so far along the river, broad and fine, tiles; drift m/s; 1 / streak).
    pub flow5: Vec4,
    /// (directions the ripples run in; current of full ripples m/s; 0, 0), read with `WATER_CURRENT`.
    pub flow6: Vec4,
    /// Falling water (`fall::slots`, read with `WATER_FALL`): (white; largest share of holes; the strands' noise periods per metre
    /// of pattern; metres of pattern per second of falling).
    pub fall: Vec4,
    /// (how far the white pattern has fallen m, and the strands', periods; relief; a strand's width m).
    pub fall2: Vec4,
    /// Surf shape (SF-2, `sf_water::SurfShape`; its height gain is already in `swash2.x`): (break
    /// sharpness exponent when on, 0 = off (`--off surfskew`); breaker γ; steepen start; bore start;
    /// breaking ratios).
    pub shape: Vec4,
    /// (bore full ratio; skew at the end of the steepening; skew of the full bore; bore loop cap).
    pub shape2: Vec4,
    /// (minimum crest height at the break line m; gap cells per noise period; gap share; gap feather).
    pub shape3: Vec4,
    /// The surface seen from below (U2, `crate::WaterBelow::slot`): (light at the surface the medium
    /// in-scatters, linear RGB before exposure; Snell + TIR on the back faces 0/1, `water.below`).
    pub below: Vec4,
    /// Caustics from above (U5c, `crate::WaterCausticsSlots`): (strength × the direct share `s_dir`;
    /// the body's own [`crate::WaterLook::caustics`]; planes drawn, 0 = off; 0).
    pub caustics: Vec4,
    /// (unit direction toward the key light; 0).
    pub caustics2: Vec4,
    /// (the flat sea's refracted direction `t0`; 0).
    pub caustics3: Vec4,
    /// (fade in m, fade start m, depth max m; 0).
    pub caustics4: Vec4,
    /// (view fade start m, view fade end m; the one-plane mode's blend depth m (0 = planes), its coarsest mip).
    pub caustics5: Vec4,
    /// Plane depths, m (plane `k` = `caustics_depths[k/4][k%4]`).
    pub caustics_depths: [Vec4; 2],
    /// The foam texture's look (FO-1, `water_foam.wesl`): (on 0/1; its tiles, lattice corners across and lattice row pairs down
    /// per noise period); (edge softness fresh, aged; mips an aged foam is blurred by; relief m); (albedo fresh, aged; aged tint;
    /// roughness); (air under the surface 0-1, its depth m; amount scale; lattice blend exponent). All 0: the older foam.
    pub foam_look: Vec4,
    pub foam_look2: Vec4,
    pub foam_look3: Vec4,
    pub foam_look4: Vec4,
    /// (How much of the picture's greys shows in the foam; `RayEngine`'s foam on 0/1 (FO-3); its bubbles' size m; its whitewater's
    /// height m).
    pub foam_look5: Vec4,
    /// `RayEngine`'s foam (FO-3): (colour RGB; roughness).
    pub foam_look6: Vec4,
    /// The carried foam (FO-2, `foam_field.rs` `FoamField::slots`), near and far tier: (render-space XZ of its low corner; 1 / its
    /// side, m; render-space Y its levels count from); then (near on 0/1, far on 0/1; foam against things standing in moving
    /// water; 1 / the current of all of it, s/m); (the share of it in still water; the most foam it
    /// comes to; 0, 0). The first three 0: the amounts made in place.
    pub foam_field: Vec4,
    pub foam_field2: Vec4,
    pub foam_field3: Vec4,
    pub foam_field4: Vec4,
    /// The reacting window (RF-5, `reactive.rs` `ReactiveWater::slots`): (render-space XZ of its low corner; 1 / the texture's
    /// side, m; render-space Y its levels count from); (share of the texture it uses; on 0/1; how near the camera the sea is not
    /// raised, m; its texel, m). All 0: calm.
    pub reactive: Vec4,
    pub reactive2: Vec4,
    /// Optics table of the map, 3 per entry: (absorption, whitecaps), (scattering, contact depth),
    /// (roughness, shore foam, caustics, 0).
    pub looks: [Vec4; 24],
    /// Swash shore patches (`SHORE`, S3a): the typical wavenumber k (m^-1) of each FFT cascade, for Swash's
    /// `ocean_attenuation` (`WindWaves.ts:115`: `ocean_tiles[c].w = sqrt(from * to)`).
    pub chop_k: Vec4,
    /// The shore square's local frame in render space: `(at.x, at.z, domain size m, 0)` (`sf_shore::ShoreFrame`).
    pub shore_frame: Vec4,
    /// `(local +X in world xz, local +Z in world xz)`: `ShoreFrame::ex`, `ShoreFrame::ez`.
    pub shore_axes: Vec4,
    /// The local swell around a shore square (S3b; `water_local_swell.wesl`): Swash's `sea_at` components, the square's
    /// frame and depths, on 0/1. All zero and off: the FFT swell and shore trains alone.
    pub local_swell: LocalSwellUniform,
    /// The water level map's uniform (M2-M4, `level_map::LevelMapUniform`): per level, render-space XZ of the low
    /// corner of local texel (0, 0), its texel size m and its side m; then `(levels, texels, finest m, sea level
    /// render-space Y)`. `map_shape.x == 0`: no map (the sea's analytic function alone).
    pub map_origins: [Vec4; crate::level_map::MAX_LEVELS],
    pub map_shape: Vec4,
    /// The Swash foam look's window inputs (F1, `foam_swash.rs` `WaterFoamLook`): (drift phase B weight, fade 0..1;
    /// 0, 0). All zero: no shore window, the Swash foam style draws the cut look.
    pub foam_look7: Vec4,
    /// The join of the sea's surface with rivers and lakes drawn by their own meshes (`water-seams.md` J5, amended):
    /// x 1 on a mesh whose body is in the map (it keeps the pixels the map's mesh share gives it), y 1 on the ocean
    /// while a body in the map is drawn by its own mesh (it leaves them); z the map's levels `map_owner` reads; w 0.
    pub join: Vec4,
    /// Waves out to the clipmap's end (`far_waves::slot`): (the displacement's coarsest mip a vertex reads, 0 = off; 0, 0, 0).
    pub far_waves: Vec4,
    /// The look of the held water the ocean draws from the map (`water.join.look`, BG-350), as one entry of `looks`; its
    /// last number 1 = on. All 0 on every other body.
    pub held_look: [Vec4; 3],
    /// The light through the crests (`CrestLightSettings::slots`): (strength; 1 / a full crest's height, 1/m; 1 / the pinch of a
    /// breaking crest; how narrow round the sun, 0 = off).
    pub crest_light: Vec4,
}

/// The water draw's pipeline key: which vertex path (`WATER_MESH`: a host mesh body,
/// [`crate::WaterMeshSurface`]; otherwise the clipmap).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WaterKey {
    pub mesh: bool,
    /// One part of the light alone (`WATER_TERMS`, [`crate::WATER_SHOW`]): a diagnosis pipeline.
    pub terms: bool,
}

impl WaterKey {
    /// The key of a body on the `mesh` path drawn with `params`.
    #[must_use]
    pub fn of(mesh: bool, params: &WaterParams) -> Self {
        Self { mesh, terms: params.surf5.w > 0.5 }
    }
}

impl From<&WaterExt> for WaterKey {
    fn from(e: &WaterExt) -> Self {
        Self { mesh: e.mesh, terms: e.params.surf5.w > 0.5 }
    }
}

/// The water half of [`WaterMaterial`] (bindings 100-107 and 110-117 of the material group).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(WaterKey)]
pub struct WaterExt {
    /// The vertex path: `false` places the clipmap around the camera and displaces it by the
    /// cascades ([`crate::OceanSurface`], [`crate::WaterSurface`]); `true` draws the entity's own
    /// mesh through its transform, flat (a [`crate::WaterMeshSurface`]). Not a binding: the
    /// pipeline key ([`WaterKey`], shader def `WATER_MESH`).
    pub mesh: bool,
    #[uniform(100)]
    pub params: WaterParams,
    /// Per cascade (array layer): (Dx, h, Dz, ∂Dx/∂z).
    #[texture(101, dimension = "2d_array", visibility(vertex, fragment))]
    #[sampler(102, visibility(vertex, fragment))]
    pub displacement: Handle<Image>,
    /// Per cascade: (∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z).
    #[texture(103, dimension = "2d_array")]
    pub slopes: Handle<Image>,
    /// The opaque scene colour before the water (HDR, pre-exposed; no sky, clouds or fog yet).
    #[texture(104, sample_type = "float", filterable = false)]
    pub snapshot_color: Handle<Image>,
    /// Scene depth (reverse Z, R32F).
    #[texture(105, sample_type = "float", filterable = false)]
    pub snapshot_depth: Handle<Image>,
    /// SSPR of the snapshot (premultiplied colour, confidence in alpha; `render.rs`), linear clamp.
    #[texture(106)]
    #[sampler(107)]
    pub reflection: Handle<Image>,
    /// `sf_water::ShoreField::encode_rgba16f` (`Rgba16Float`), or a 1x1 open-sea texel.
    #[texture(110, visibility(vertex, fragment))]
    #[sampler(111, visibility(vertex, fragment))]
    pub shore: Handle<Image>,
    /// Optics index per map cell (`R8Uint`), or a 1x1 zero.
    #[texture(112, sample_type = "u_int")]
    pub regions: Handle<Image>,
    /// The bed slope (`sf_water::ShoreField::encode_slope_r16f`, `R16Float`; W-GERSTNER-DEPTH) over
    /// the shore field's extent, or a 1x1 beach slope; sampled with the shore sampler.
    #[texture(113, visibility(vertex, fragment))]
    pub shore_bed: Handle<Image>,
    /// The caustics array (`crate::caustics`, `R16Float`, one ratio layer per depth plane; a 1×1×1
    /// stand-in of 1 without caustics), repeat + linear.
    #[texture(114, dimension = "2d_array")]
    #[sampler(115)]
    pub caustics: Handle<Image>,
    /// The rivers' own ripples (`crate::flow::ripples_image`: slopes RG, foam mask B), read with `WATER_RIBBON`
    /// or `WATER_CURRENT`.
    #[texture(116)]
    #[sampler(117)]
    pub ripples: Handle<Image>,
    /// The foam texture (`sf_water::foam_pattern`: pattern R, its slope GB), read with the ripples' sampler.
    #[texture(118)]
    pub foam: Handle<Image>,
    /// The carried foam ([`WaterImages::foam_field`]), read with the reflection's sampler (linear, clamped).
    #[texture(119, dimension = "2d_array")]
    pub foam_field: Handle<Image>,
    /// The reacting window ([`WaterImages::reactive`]), read with the shore's sampler (linear, clamped).
    #[texture(120, visibility(vertex, fragment))]
    pub reactive: Handle<Image>,
    /// The water level map, channel A `Rgba32Float` (level, ground, weight, mesh share; M2-M4), read with `textureLoad`
    /// (non-filterable: 32-bit float textures are not filterable everywhere), blended by the shader.
    #[texture(121, dimension = "2d_array", sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub level_map_a: Handle<Image>,
    /// The water level map, channel B `Rgba16Float` (flow x, flow z, foam, sea share S; M2-M4), `textureLoad` too.
    #[texture(122, dimension = "2d_array", sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub level_map_b: Handle<Image>,
    /// The shore window's simulation look inputs (F1, `foam_swash.rs`): the solver's `foam`, `drift` (non-filterable
    /// `Rgba32Float`), `slope` and `rollers`; the foam carries the linear clamp sampler (127).
    #[texture(123)]
    #[sampler(127)]
    pub foam_look_foam: Handle<Image>,
    #[texture(124, sample_type = "float", filterable = false)]
    pub foam_look_drift: Handle<Image>,
    #[texture(125)]
    pub foam_look_slope: Handle<Image>,
    #[texture(126)]
    pub foam_look_rollers: Handle<Image>,
    /// Swash's baked foam look-up maps (F1, `foam_swash.rs`): the lace carries the repeat, linear, mip-mapped,
    /// anisotropic sampler (132).
    #[texture(128)]
    #[sampler(132)]
    pub foam_swash_lace: Handle<Image>,
    #[texture(129)]
    pub foam_swash_raft: Handle<Image>,
    #[texture(130)]
    pub foam_swash_dome: Handle<Image>,
    #[texture(131)]
    pub foam_swash_response: Handle<Image>,
    /// The sea's whitecaps ([`WaterImages::whitecaps`]), read with the waves' sampler.
    #[texture(133, dimension = "2d_array")]
    pub whitecaps: Handle<Image>,
}

impl WaterExt {
    #[must_use]
    pub fn new(images: &WaterImages, params: WaterParams) -> Self {
        Self {
            mesh: false,
            params,
            displacement: images.displacement.clone(),
            slopes: images.slopes.clone(),
            snapshot_color: images.snapshot_color.clone(),
            snapshot_depth: images.snapshot_depth.clone(),
            reflection: images.reflection.clone(),
            shore: images.shore.clone(),
            shore_bed: images.shore_bed.clone(),
            regions: images.regions.clone(),
            caustics: images.caustics.clone(),
            ripples: images.ripples.clone(),
            foam: images.foam.clone(),
            foam_field: images.foam_field.clone(),
            reactive: images.reactive.clone(),
            level_map_a: images.level_map_a.clone(),
            level_map_b: images.level_map_b.clone(),
            foam_look_foam: images.foam_look.foam.clone(),
            foam_look_drift: images.foam_look.drift.clone(),
            foam_look_slope: images.foam_look.slope.clone(),
            foam_look_rollers: images.foam_look.rollers.clone(),
            foam_swash_lace: images.foam_swash.lace.clone(),
            foam_swash_raft: images.foam_swash.raft.clone(),
            foam_swash_dome: images.foam_swash.dome.clone(),
            foam_swash_response: images.foam_swash.response.clone(),
            whitecaps: images.whitecaps.clone(),
        }
    }

    /// The same on the given vertex path ([`Self::mesh`]).
    #[must_use]
    pub fn with_mesh(self, mesh: bool) -> Self {
        Self { mesh, ..self }
    }
}

/// The shader def of the diagnosis views ([`WaterKey::terms`]).
pub(crate) const WATER_TERMS_DEF: &str = "WATER_TERMS";
/// The shader def of the mesh-body vertex path ([`WaterKey::mesh`]).
pub(crate) const WATER_MESH_DEF: &str = "WATER_MESH";
/// The shader def of a mesh body whose mesh carries [`ATTRIBUTE_WATER_FLOW`] (flow-advected
/// normals, `flow.rs`).
pub(crate) const WATER_FLOW_DEF: &str = "WATER_FLOW";
/// The shader def of the clipmap draw (the water level map's water): its rivers' and lakes' look (ripples by
/// current, speed foam, the sloping mirror plane) reads map channel B instead of a mesh attribute
/// (`water-seams.md` J5; `water_material.wesl`).
pub(crate) const WATER_MAP_FLOW_DEF: &str = "WATER_MAP_FLOW";
/// The flow attribute's shader location (`water_material.wesl` `WaterMeshVertex`): past every
/// location Bevy's mesh and prepass pipelines give the standard attributes (0-7).
pub(crate) const FLOW_LOCATION: u32 = 10;

/// The flow attribute of a mesh with `layout` at [`FLOW_LOCATION`], on the mesh-body path only and
/// only when the mesh carries it (lakes and other meshes without it keep today's layout).
pub(crate) fn flow_attribute(mesh: bool, layout: &MeshVertexBufferLayoutRef) -> Option<VertexAttribute> {
    body_attribute(mesh, layout, &ATTRIBUTE_WATER_FLOW, FLOW_LOCATION)
}

/// The shader def of a mesh body whose mesh carries [`ATTRIBUTE_WATER_RIVERNESS`] (a river's join:
/// dithered coverage, `water_material.wesl`).
pub(crate) const WATER_RIVERNESS_DEF: &str = "WATER_RIVERNESS";
/// The river-ness attribute's shader location (`water_material.wesl` `WaterMeshVertex`), next to
/// [`FLOW_LOCATION`].
pub(crate) const RIVERNESS_LOCATION: u32 = 11;

/// The river-ness attribute of a mesh with `layout` at [`RIVERNESS_LOCATION`], under
/// [`flow_attribute`]'s rule (with or without the flow).
pub(crate) fn riverness_attribute(mesh: bool, layout: &MeshVertexBufferLayoutRef) -> Option<VertexAttribute> {
    body_attribute(mesh, layout, &ATTRIBUTE_WATER_RIVERNESS, RIVERNESS_LOCATION)
}

/// The shader def of a flowing mesh body that also carries its ribbon coordinates (`UV_0`: metres across from the
/// centre line, metres along; `sf_water::river_mesh`): the river's own ripples (FL-2).
pub(crate) const WATER_RIBBON_DEF: &str = "WATER_RIBBON";
/// The shader def of a flowing mesh body without ribbon coordinates (one mesh for a whole network, RF-6b): the same ripples laid
/// out along the current itself, whatever way it turns (`sf_water::flow_normals::headings`).
pub(crate) const WATER_CURRENT_DEF: &str = "WATER_CURRENT";
/// The ribbon coordinates' shader location (`water_material.wesl` `WaterMeshVertex`), next to
/// [`RIVERNESS_LOCATION`]. (Bevy's pipeline also gives `UV_0` its own location; the water reads this one.)
pub(crate) const RIBBON_LOCATION: u32 = 12;

/// The ribbon coordinates of a mesh with `layout` at [`RIBBON_LOCATION`], only with [`flow_attribute`].
pub(crate) fn ribbon_attribute(mesh: bool, layout: &MeshVertexBufferLayoutRef) -> Option<VertexAttribute> {
    flow_attribute(mesh, layout)?;
    body_attribute(mesh, layout, &Mesh::ATTRIBUTE_UV_0, RIBBON_LOCATION)
}

/// The shader def of a falling sheet ([`crate::WaterMeshSurface::falling`], `crate::fall`): a mesh body that carries its flow,
/// normals, [`ATTRIBUTE_WATER_FALL`] and [`ATTRIBUTE_WATER_SHEET`].
pub(crate) const WATER_FALL_DEF: &str = "WATER_FALL";
/// The water widens its own highlight by how rough its waves are under a pixel: not once more by the view's
/// `SpecularAntialiasing` (vendored `apply_pbr_lighting`), which it calls three times a pixel.
pub(crate) const OWN_SPECULAR_AA_DEF: &str = "OWN_SPECULAR_AA";
/// Bevy's own, for light that comes through white water from behind.
pub(crate) const BACKLIT_DEF: &str = "STANDARD_MATERIAL_DIFFUSE_TRANSMISSION";
/// The falling attributes' shader locations (`water_material.wesl` `WaterMeshVertex`), next to [`RIBBON_LOCATION`]. (Bevy gives
/// the normals theirs, 1.)
pub(crate) const FALL_LOCATIONS: [u32; 2] = [13, 14];

/// The falling attributes of a mesh with `layout` at [`FALL_LOCATIONS`]: only all of them, with normals and [`flow_attribute`].
pub(crate) fn fall_attributes(mesh: bool, layout: &MeshVertexBufferLayoutRef) -> Option<[VertexAttribute; 2]> {
    flow_attribute(mesh, layout)?;
    layout.0.contains(Mesh::ATTRIBUTE_NORMAL).then_some(())?;
    Some([body_attribute(mesh, layout, &ATTRIBUTE_WATER_FALL, FALL_LOCATIONS[0])?, body_attribute(mesh, layout, &ATTRIBUTE_WATER_SHEET, FALL_LOCATIONS[1])?])
}

/// `attribute` of a mesh with `layout` at shader `location`: only on the mesh-body path and only
/// when the mesh carries it.
fn body_attribute(mesh: bool, layout: &MeshVertexBufferLayoutRef, attribute: &MeshVertexAttribute, location: u32) -> Option<VertexAttribute> {
    if !mesh || !layout.0.contains(attribute.id) {
        return None;
    }
    layout.0.get_layout(&[attribute.at_shader_location(location)]).ok()?.attributes.first().copied()
}

/// The water's part of the pipeline (`WaterExt::specialize` without the unused pipeline): the
/// mesh-body defs, and the flow, river-ness and ribbon attributes appended to the mesh's vertex buffer (the
/// same interleaved buffer Bevy laid out from the mesh) with `WATER_FLOW`, `WATER_RIVERNESS` and `WATER_RIBBON`, or
/// `WATER_CURRENT` in the last one's place.
#[cfg_attr(not(test), allow(dead_code))] // the flow's tests call this shorter form
pub(crate) fn specialize_water(descriptor: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, mesh: bool) {
    let mut defs = Vec::new();
    if mesh {
        defs.push(WATER_MESH_DEF);
        for (attribute, def) in [(flow_attribute(mesh, layout), WATER_FLOW_DEF), (riverness_attribute(mesh, layout), WATER_RIVERNESS_DEF), (ribbon_attribute(mesh, layout), WATER_RIBBON_DEF)] {
            if let Some(attribute) = attribute
                && let Some(buffer) = descriptor.vertex.buffers.first_mut()
            {
                buffer.attributes.push(attribute);
                defs.push(def);
            }
        }
        if defs.contains(&WATER_FLOW_DEF) && !defs.contains(&WATER_RIBBON_DEF) {
            defs.push(WATER_CURRENT_DEF);
            if let Some(attributes) = fall_attributes(mesh, layout)
                && let Some(buffer) = descriptor.vertex.buffers.first_mut()
            {
                buffer.attributes.extend(attributes);
                defs.extend([WATER_FALL_DEF, BACKLIT_DEF]);
            }
        }
    } else if let Some(fragment) = descriptor.fragment.as_mut() {
        // The clipmap draws the water level map's rest bodies too: their current, ripples and mirror plane are
        // read from the map in the fragment (J5), not from a mesh attribute.
        fragment.shader_defs.push(WATER_MAP_FLOW_DEF.into());
    }
    for def in defs {
        descriptor.vertex.shader_defs.push(def.into());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push(def.into());
        }
    }
    // The water is in no depth prepass: view maps built from it (sky visibility) give it the layer of
    // its own surface (`sf_render_order_bevy::RefractivePlanes`, filled by `drive`), BG-279.
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader_defs.push(sf_render_order_bevy::REFRACTIVE_DEF.into());
        fragment.shader_defs.push(OWN_SPECULAR_AA_DEF.into());
    }
    // Waves show their back faces at grazing angles (and from below, W5).
    descriptor.primitive.cull_mode = None;
    // Depth-writing in the transmissive phase: the sky, clouds and fog after it read the
    // water's depth (W-ORDER), later blended surfaces sort against it,
    // and DLSS/TAA read the water's depth.
    if let Some(depth) = descriptor.depth_stencil.as_mut() {
        depth.depth_write_enabled = Some(true);
    }
}

impl MaterialExtension for WaterExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // A host mesh body: its own vertices through its transform, and its flow (`water_material.wesl`).
        specialize_water(descriptor, layout, key.bind_group_data.mesh);
        if key.bind_group_data.terms
            && let Some(fragment) = descriptor.fragment.as_mut()
        {
            fragment.shader_defs.push(WATER_TERMS_DEF.into());
        }
        Ok(())
    }
}

/// The water draw's material.
pub type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterExt>;
