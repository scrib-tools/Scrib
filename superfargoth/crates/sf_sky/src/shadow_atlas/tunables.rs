//! Tunables (`shadow.lamp.atlas.*` and `shadow.lamp.contact_max`) and [`ShadowAtlasConfig`].

use sf_tunables::{
    AnyDef, Cost, Def, Effect, FeatureSwitch, Group, RegisterError, Source, Tunables, Unit, def,
};

/// Valid power-of-two bounds for the static shadow atlas texture.
const STATIC_MIN_PX: u16 = 1024; // tunables: const (layout: valid power-of-two static atlas minimum)
const STATIC_MAX_PX: u16 = 8192; // tunables: const (layout: valid power-of-two static atlas maximum)

/// Tile tier bounds (the buddy allocator's smallest and largest blocks) and the pre-F4 ceiling.
pub(crate) const TILE_MIN: u16 = 128; // tunables: const (layout: smallest atlas tile tier)
pub(crate) const TILE_MAX: u16 = 1024; // tunables: const (layout: largest atlas tile tier)
const TILE_512: u16 = 512; // tunables: const (layout: the pre-F4 largest tier)

/// The largest PCF radius the GPU tile record encodes (4 bits in 0.25-texel steps).
pub const MAX_PCF_RADIUS_TEXELS: f32 = 3.75; // tunables: const (format: 4-bit field of the GPU tile record)

/// Valid power-of-two bounds for the live shadow atlas texture.
const LIVE_MIN_PX: u16 = 512; // tunables: const (layout: valid power-of-two live atlas minimum)
const LIVE_MAX_PX: u16 = 4096; // tunables: const (layout: valid power-of-two live atlas maximum)

/// `shadow.lamp.atlas.enabled`: unified cached 2D point shadow atlas (CW-13b).
pub const ENABLED: Def<bool> = def!(bool "shadow.lamp.atlas.enabled" = true)
    .help("Pack lamp shadows into 2D static and live atlases instead of fixed cube-map arrays")
    .source(Source::Owner(
        "2026-11-20: on by default after SH-33 visual check + shadow_a3_atlas interleaved A/B win across all 4 arms",
    ))
    .group(Group::Shadows);

/// The feature switch on [`ENABLED`] (slice FS-2b; registered by `sf_sky_bevy`'s shadow atlas,
/// which binds the tunable). Off skips the atlas packing and its pass: lamp shadows fall back to
/// the fixed cube-map arrays (they keep drawing).
pub const ATLAS: FeatureSwitch = FeatureSwitch::new(&ENABLED)
    .label("Lamp shadow atlas")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("point_shadow_atlas")])
    .at(file!(), line!());

/// `shadow.lamp.atlas.static_size_px`: square side length of the static shadow atlas.
pub const STATIC_SIZE_PX: Def<u32> = def!(count "shadow.lamp.atlas.static_size_px" = 4096)
    .range(1024, 8192)
    .unit(Unit::Pixels)
    .help("Side length of the square 2D shadow atlas holding cached static lamp faces")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.live_size_px`: square side length of the live shadow atlas.
///
/// As large as the static atlas: a face with a mover needs a live tile of its static tile's size,
/// and on a town street at night about half the cached faces have one (`shadow_a3_atlas`,
/// `balmora_walk_night`: live tiles 17 median / 58 max against 42 / 112 static). At 2048 the live
/// atlas ran full (100 % occupancy, 893 failed allocations in one walk, also at 8 lamps): a face
/// without a live tile draws no mover, so character shadows came and went with the viewer's
/// position, and tight faces stepped down a tier, changing their static shadows too.
pub const LIVE_SIZE_PX: Def<u32> = def!(count "shadow.lamp.atlas.live_size_px" = 4096)
    .range(512, 4096)
    .unit(Unit::Pixels)
    .help("Side length of the square 2D shadow atlas holding mover and moving-lamp faces (a mover face needs a tile of its static tile's size)")
    .source(Source::Measured("shadow_a3_atlas 2026-11-20: 2048 px ran 100 % full with 893 allocation failures on balmora_walk_night"))
    .group(Group::Shadows);

/// `shadow.lamp.atlas.guard_texels`: border guard band on every tile edge to prevent PCF bleed.
pub const GUARD_TEXELS: Def<f32> = def!(float "shadow.lamp.atlas.guard_texels" = 2.0)
    .range(0.0, 8.0)
    .unit(Unit::Pixels)
    .help("Guard-band texels padded on each edge of an atlas tile so PCF does not bleed across tiles")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.screen_tiers`: tile tier from the lamp's projected screen size (shadow fix F4).
pub const SCREEN_TIERS: Def<bool> = def!(bool "shadow.lamp.atlas.screen_tiers" = true)
    .help("Size each lamp's shadow tiles from its range sphere's projected screen size, up to max_tile_px, with a world-size PCF kernel (off: the old eye-distance tiers up to 512 px and one texel radius on every tier)")
    .source(Source::Industry(
        "UE: shadow map resolution from the caster's screen size (ULightComponent::ShadowResolutionScale docs); HDRP scales a light's shadow resolution by the screen area it covers (Shadows-in-HDRP); Godot sizes a light's atlas slot by its screen coverage (light_storage.cpp shadow_atlas_update_light)",
    ))
    .group(Group::Shadows);

/// `shadow.lamp.atlas.texels_per_pixel`: tile texels per pixel of the lamp's projected screen radius.
pub const TEXELS_PER_PIXEL: Def<f32> = def!(float "shadow.lamp.atlas.texels_per_pixel" = 1.273_24)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("Wanted tile size per pixel of a lamp's projected range-sphere radius (rounded to the nearest power-of-two tier)")
    .source(Source::Industry("UE r.Shadow.TexelsPerPixel default 1.27324 (shadow texels per subject pixel)"))
    .group(Group::Shadows);

/// `shadow.lamp.atlas.max_tile_px`: largest lamp shadow tile tier (screen-dominant lamps).
pub const MAX_TILE_PX: Def<u32> = def!(count "shadow.lamp.atlas.max_tile_px" = 1024)
    .range(128, 1024)
    .unit(Unit::Pixels)
    .help("Largest shadow atlas tile a lamp face may get (screen-dominant lamps; snapped down to a power of two)")
    .source(Source::Industry("UE r.Shadow.MaxResolution default 2048 (BaseScalability 512 Low .. 4096 Cine); a 1024 face is 1/64 of an 8192 atlas"))
    .group(Group::Shadows);

/// `shadow.lamp.atlas.pcf_ref_tile_px`: the tile size at which `soft_pcf_radius` holds; other
/// tiles scale it by their size, so the penumbra keeps its world size across tiers.
pub const PCF_REF_TILE_PX: Def<u32> = def!(count "shadow.lamp.atlas.pcf_ref_tile_px" = 512)
    .range(128, 1024)
    .unit(Unit::Pixels)
    .help("Tile size at which soft_pcf_radius is in texels; other tiles scale the radius by their size so the penumbra keeps its world size (screen_tiers off: one radius on every tier)")
    .source(Source::Industry("MJP shadow-maps: a fixed world-size kernel across cascades hides seams and tier pops"))
    .group(Group::Shadows);

/// `shadow.lamp.atlas.tier_512_m`: distance threshold for the 512 px tier (`SCREEN_TIERS` off).
pub const TIER_512_M: Def<f32> = def!(float "shadow.lamp.atlas.tier_512_m" = 10.0)
    .range(1.0, 100.0)
    .unit(Unit::Meters)
    .help("Effective viewer distance within which a lamp requests 512 px shadow atlas tiles")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.tier_256_m`: distance threshold for the 256 px tier (`SCREEN_TIERS` off).
pub const TIER_256_M: Def<f32> = def!(float "shadow.lamp.atlas.tier_256_m" = 24.0)
    .range(2.0, 200.0)
    .unit(Unit::Meters)
    .help("Effective viewer distance within which a lamp requests 256 px shadow atlas tiles (128 px beyond)")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.tier_hysteresis`: downgrade ratio preventing tier oscillation (screen size
/// under `SCREEN_TIERS`, eye distance otherwise).
pub const TIER_HYSTERESIS: Def<f32> = def!(float "shadow.lamp.atlas.tier_hysteresis" = 1.5)
    .range(1.0, 3.0)
    .unit(Unit::Ratio)
    .help("Ratio a lamp's screen size (or, screen_tiers off, its distance) must pass beyond a tier's bound before its tile tier drops")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.resize_cooldown_s`: minimum seconds between tier resizes for a lamp.
pub const RESIZE_COOLDOWN_S: Def<f32> = def!(float "shadow.lamp.atlas.resize_cooldown_s" = 2.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Minimum seconds a lamp keeps its current shadow atlas tile tier before resizing again")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.max_lamps`: maximum simultaneous shadow-atlas lamps.
pub const MAX_LAMPS: Def<u32> = def!(count "shadow.lamp.atlas.max_lamps" = 48)
    .range(1, 128)
    .unit(Unit::Count)
    .help("Maximum simultaneous lamps tracked by the 2D shadow atlas")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.handover_spares`: spare 6-face 256 px lamp budgets reserved for crossfades.
pub const HANDOVER_SPARES: Def<u32> = def!(count "shadow.lamp.atlas.handover_spares" = 2)
    .range(0, 8)
    .unit(Unit::Count)
    .help("Spare 256 px lamp budgets reserved in the static atlas for simultaneous handover crossfades")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.soft_pcf_radius`: 4-tap rotated PCF filter radius in texels of a
/// `pcf_ref_tile_px` tile (`0` = 1-tap 2x2 HW PCF); the radius per tile is capped at
/// [`MAX_PCF_RADIUS_TEXELS`].
pub const SOFT_PCF_RADIUS: Def<f32> = def!(float "shadow.lamp.atlas.soft_pcf_radius" = 1.0)
    .range(0.0, 1.75)
    .unit(Unit::Texels)
    .help("Rotated 4-tap PCF filter radius in texels of a pcf_ref_tile_px tile (scaled per tier under screen_tiers; 0 = crisp 1-tap 2x2 hardware PCF)")
    .source(Source::Industry("UE/Frostbite/Doom 2016: 4-tap IGN-rotated PCF inside tile guard band, resolved by TAA/DLSS"))
    .group(Group::Shadows);

/// `shadow.lamp.contact_max`: maximum nearby lamps contributing screen-space contact shadows.
pub const CONTACT_MAX: Def<u32> = def!(count "shadow.lamp.contact_max" = 8)
    .range(0, 32)
    .unit(Unit::Count)
    .help("Maximum local lamps casting screen-space contact shadows at once")
    .group(Group::Shadows);

/// `shadow.lamp.bias.texel`: lamp shadow bias in texels of the lamp's own tile, a lower near
/// plane and the lamp's own fixture left out of its shadow (shadow fix F8, BG-79); off: the
/// light's own depth bias in meters (Bevy's 0.08 m) and its spawn near plane.
pub const TEXEL_BIAS: Def<bool> = def!(bool "shadow.lamp.bias.texel" = true)
    .help("Lamp shadow bias scaled by the texel size of the lamp's tile (constant + receiver slope), near plane shadow.lamp.near_m, the lamp's own fixture out of its shadow (off: the light's own meter bias and spawn near plane)")
    .source(Source::Owner(
        "2026-11-30 SH-48 PASS (BG-79 fixed: the old arm's table shadows botched, its lanterns shadowed their own light; SH-43's lost shadows were the street lantern's own). On = HDRP: punctual-light normal bias in world texels of the light's map times the receiver distance, a fixed tiny constant, a slope-scaled bias (HDShadowAlgorithms.hlsl EvalShadow_NormalBiasProj, Graphics 09e812d2); MJP shadow-maps: bias scaled per cascade so its world size follows the map",
    ))
    .group(Group::Shadows);

/// `shadow.lamp.bias.depth_texels`: constant lamp shadow depth bias, in texels of the tile at
/// the receiver (`shadow.lamp.bias.texel` on).
pub const DEPTH_BIAS_TEXELS: Def<f32> = def!(float "shadow.lamp.bias.depth_texels" = 0.5)
    .range(0.0, 4.0)
    .unit(Unit::Texels)
    .help("Constant lamp shadow depth bias toward the light, in texels of the lamp's tile at the receiver's distance")
    .group(Group::Shadows);

/// `shadow.lamp.bias.slope`: receiver slope term of the lamp shadow bias: `tan` of the angle to
/// the light times the texels a lookup spans (half a texel plus the tile's PCF radius), times
/// this (`shadow.lamp.bias.texel` on).
pub const SLOPE_BIAS: Def<f32> = def!(float "shadow.lamp.bias.slope" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Lamp shadow slope bias: tan(angle to the light) x (half a texel + the tile's PCF radius) x this, in texels of the tile")
    .source(Source::Industry(
        "HDRP Slope-Scale Depth Bias, proportional to the slope of the polygons in the shadow map, default 0.5 (HDAdditionalLightData.cs m_SlopeBias, Graphics 09e812d2); here at the receiver so a cached tile needs no recapture",
    ))
    .group(Group::Shadows);

/// `shadow.lamp.bias.slope_max_texels`: cap of the slope term (grazing receivers; the normal
/// offset covers those).
pub const SLOPE_BIAS_MAX_TEXELS: Def<f32> = def!(float "shadow.lamp.bias.slope_max_texels" = 4.0)
    .range(0.0, 16.0)
    .unit(Unit::Texels)
    .help("Largest slope term of the lamp shadow bias, in texels of the tile (grazing receivers)")
    .group(Group::Shadows);

/// `shadow.lamp.atlas.merge_passes`: the lamp shadow faces redrawn in a frame share one render pass
/// per atlas texture (off: a compute and a render pass per face). Same picture either way.
pub const MERGE_PASSES: Def<bool> = def!(bool "shadow.lamp.atlas.merge_passes" = true)
    .help("Lamp shadow faces redrawn in one frame share one render pass per atlas (off: one each). Same picture")
    .source(Source::Measured("2026-12-23 Balmora walk, Medium: worst encode of a frame 7.5 -> 2.3 ms; docs/ledger/perf.md"))
    .group(Group::Shadows);

/// `shadow.lamp.fixture_out`: a lamp's own model (its cage, candle, torch head) is left out of
/// its own shadow and the near plane comes down to `shadow.lamp.near_m`; the light keeps its depth
/// bias in meters (BG-79: the spawn near plane, 0.25 m, erased every caster that close). Also on
/// under `shadow.lamp.bias.texel`. Off: the spawn near plane, fixture casting.
pub const FIXTURE_OUT: Def<bool> = def!(bool "shadow.lamp.fixture_out" = false)
    .help("Lamp's own model out of its own shadow, near plane shadow.lamp.near_m (off: the spawn near plane, 0.25 m in Bevyrrowind)")
    .source(Source::Industry(
        "per-light caster exclusion: Godot Light3D shadow_caster_mask, HDRP custom shadow layers; near plane HDRP default 0.1 m, Bevy PointLight 0.1 m (bevy_light 0.20.1 point_light.rs:150-154)",
    ))
    .group(Group::Shadows);

/// `shadow.lamp.near_m`: lamp shadow near plane (`shadow.lamp.fixture_out` or
/// `shadow.lamp.bias.texel` on): casters nearer the light than this along a face's axis cast nothing.
pub const NEAR_M: Def<f32> = def!(float "shadow.lamp.near_m" = 0.05)
    .range(0.01, 0.5)
    .unit(Unit::Meters)
    .help("Lamp shadow near plane: casters nearer the light than this cast no shadow (the lamp's own fixture is left out separately)")
    .source(Source::Industry(
        "HDRP shadow Near Plane default 0.1 m, minimum 0.01 m (HDAdditionalLightData.cs m_ShadowNearPlane, HDShadowUtils.cs k_MinShadowNearPlane, Graphics 09e812d2); lower here as the fixture is excluded per lamp",
    ))
    .group(Group::Shadows);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &ENABLED,
    &STATIC_SIZE_PX,
    &LIVE_SIZE_PX,
    &GUARD_TEXELS,
    &SCREEN_TIERS,
    &TEXELS_PER_PIXEL,
    &MAX_TILE_PX,
    &PCF_REF_TILE_PX,
    &TIER_512_M,
    &TIER_256_M,
    &TIER_HYSTERESIS,
    &RESIZE_COOLDOWN_S,
    &MAX_LAMPS,
    &HANDOVER_SPARES,
    &SOFT_PCF_RADIUS,
    &CONTACT_MAX,
    &TEXEL_BIAS,
    &DEPTH_BIAS_TEXELS,
    &SLOPE_BIAS,
    &SLOPE_BIAS_MAX_TEXELS,
    &NEAR_M,
    &FIXTURE_OUT,
    &MERGE_PASSES,
];

/// Shadow atlas policy configuration (one field per tunable except [`ENABLED`]).
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent switches, one field per tunable")]
pub struct ShadowAtlasConfig {
    /// Requested side length of the static shadow atlas in pixels.
    pub static_size_px: u32,
    /// Requested side length of the live shadow atlas in pixels.
    pub live_size_px: u32,
    /// Guard-band texels padded on every edge of an atlas tile.
    pub guard_texels: f32,
    /// Tiers from projected screen size (else from eye distance, the pre-F4 rule).
    pub screen_tiers: bool,
    /// Wanted tile texels per pixel of the lamp's projected radius.
    pub texels_per_pixel: f32,
    /// Largest tile tier in pixels (snapped down to a power of two in `[128, 1024]`).
    pub max_tile_px: u32,
    /// Tile size at which `soft_pcf_radius` holds (others scale it, `screen_tiers` only).
    pub pcf_ref_tile_px: u32,
    /// Effective distance threshold (metres) for the 512 px tile tier.
    pub tier_512_m: f32,
    /// Effective distance threshold (metres) for the 256 px tile tier.
    pub tier_256_m: f32,
    /// Hysteresis multiplier on tier downgrades (`>= 1.0`).
    pub tier_hysteresis: f32,
    /// Minimum seconds between tile-tier resizes for a lamp.
    pub resize_cooldown_s: f32,
    /// Maximum simultaneous lamps tracked by the shadow atlas.
    pub max_lamps: u32,
    /// Number of 6-face 256 px handover spare budgets reserved in the static atlas.
    pub handover_spares: u32,
    /// Rotated 4-tap PCF filter radius in tile texels (`0.0` = 1-tap 2x2 HW PCF).
    pub soft_pcf_radius: f32,
    /// Maximum local lamps casting screen-space contact shadows at once.
    pub contact_max: u32,
    /// Bias in texels of the lamp's tile, [`Self::near_m`], fixture excluded (F8).
    pub texel_bias: bool,
    /// Constant depth bias in tile texels (`texel_bias`).
    pub depth_bias_texels: f32,
    /// Slope bias factor (`texel_bias`).
    pub slope_bias: f32,
    /// Slope term cap in tile texels (`texel_bias`).
    pub slope_bias_max_texels: f32,
    /// Lamp shadow near plane in meters ([`Self::fixture_out`]).
    pub near_m: f32,
    /// The lamp's own model out of its shadow, [`Self::near_m`] (also on under `texel_bias`).
    pub fixture_out: bool,
    /// Faces redrawn in one frame share a pass per atlas.
    pub merge_passes: bool,
}

impl Default for ShadowAtlasConfig {
    /// The defs' defaults.
    fn default() -> Self {
        Self {
            static_size_px: STATIC_SIZE_PX.default_value(),
            live_size_px: LIVE_SIZE_PX.default_value(),
            guard_texels: GUARD_TEXELS.default_value(),
            screen_tiers: SCREEN_TIERS.default_value(),
            texels_per_pixel: TEXELS_PER_PIXEL.default_value(),
            max_tile_px: MAX_TILE_PX.default_value(),
            pcf_ref_tile_px: PCF_REF_TILE_PX.default_value(),
            tier_512_m: TIER_512_M.default_value(),
            tier_256_m: TIER_256_M.default_value(),
            tier_hysteresis: TIER_HYSTERESIS.default_value(),
            resize_cooldown_s: RESIZE_COOLDOWN_S.default_value(),
            max_lamps: MAX_LAMPS.default_value(),
            handover_spares: HANDOVER_SPARES.default_value(),
            soft_pcf_radius: SOFT_PCF_RADIUS.default_value(),
            contact_max: CONTACT_MAX.default_value(),
            texel_bias: TEXEL_BIAS.default_value(),
            depth_bias_texels: DEPTH_BIAS_TEXELS.default_value(),
            slope_bias: SLOPE_BIAS.default_value(),
            slope_bias_max_texels: SLOPE_BIAS_MAX_TEXELS.default_value(),
            near_m: NEAR_M.default_value(),
            fixture_out: FIXTURE_OUT.default_value(),
            merge_passes: MERGE_PASSES.default_value(),
        }
    }
}

impl ShadowAtlasConfig {
    /// The effective values from a registry holding [`TUNABLES`].
    pub fn from_tunables(t: &Tunables) -> Result<Self, RegisterError> {
        Ok(Self {
            static_size_px: t.read(t.id_of(&STATIC_SIZE_PX)?),
            live_size_px: t.read(t.id_of(&LIVE_SIZE_PX)?),
            guard_texels: t.read(t.id_of(&GUARD_TEXELS)?),
            screen_tiers: t.read(t.id_of(&SCREEN_TIERS)?),
            texels_per_pixel: t.read(t.id_of(&TEXELS_PER_PIXEL)?),
            max_tile_px: t.read(t.id_of(&MAX_TILE_PX)?),
            pcf_ref_tile_px: t.read(t.id_of(&PCF_REF_TILE_PX)?),
            tier_512_m: t.read(t.id_of(&TIER_512_M)?),
            tier_256_m: t.read(t.id_of(&TIER_256_M)?),
            tier_hysteresis: t.read(t.id_of(&TIER_HYSTERESIS)?),
            resize_cooldown_s: t.read(t.id_of(&RESIZE_COOLDOWN_S)?),
            max_lamps: t.read(t.id_of(&MAX_LAMPS)?),
            handover_spares: t.read(t.id_of(&HANDOVER_SPARES)?),
            soft_pcf_radius: t.read(t.id_of(&SOFT_PCF_RADIUS)?),
            contact_max: t.read(t.id_of(&CONTACT_MAX)?),
            texel_bias: t.read(t.id_of(&TEXEL_BIAS)?),
            depth_bias_texels: t.read(t.id_of(&DEPTH_BIAS_TEXELS)?),
            slope_bias: t.read(t.id_of(&SLOPE_BIAS)?),
            slope_bias_max_texels: t.read(t.id_of(&SLOPE_BIAS_MAX_TEXELS)?),
            near_m: t.read(t.id_of(&NEAR_M)?),
            fixture_out: t.read(t.id_of(&FIXTURE_OUT)?),
            merge_passes: t.read(t.id_of(&MERGE_PASSES)?),
        })
    }

    /// The lamp's own fixture is out of its shadow and the near plane is [`Self::near_m`]
    /// (`shadow.lamp.fixture_out`, or the texel-bias arm, which always did both).
    #[must_use]
    pub fn fixture_out(&self) -> bool {
        self.fixture_out || self.texel_bias
    }

    /// Static atlas size snapped to the nearest valid power of two in `[1024, 8192]`.
    pub fn clamped_static_size(&self) -> u16 {
        snap_pow2(self.static_size_px, STATIC_MIN_PX, STATIC_MAX_PX)
    }

    /// The largest tile tier: `max_tile_px` snapped down to a power of two in `[128, 1024]`
    /// (`512` with `screen_tiers` off, the pre-F4 ceiling).
    pub fn max_tile(&self) -> u16 {
        if !self.screen_tiers {
            return TILE_512;
        }
        let v = self.max_tile_px.clamp(u32::from(TILE_MIN), u32::from(TILE_MAX));
        let pow = 1u32 << v.ilog2();
        u16::try_from(pow).unwrap_or(TILE_MAX)
    }

    /// The 4-tap PCF radius in texels of a `tile_px` tile: `soft_pcf_radius` scaled by
    /// `tile_px / pcf_ref_tile_px` under `screen_tiers` (a world-size penumbra), else as is;
    /// capped at [`MAX_PCF_RADIUS_TEXELS`] (what the GPU tile record holds).
    #[allow(clippy::cast_precision_loss)]
    pub fn pcf_radius_texels(&self, tile_px: u16) -> f32 {
        let r = if self.screen_tiers && self.pcf_ref_tile_px > 0 {
            self.soft_pcf_radius * f32::from(tile_px) / self.pcf_ref_tile_px as f32
        } else {
            self.soft_pcf_radius
        };
        r.clamp(0.0, MAX_PCF_RADIUS_TEXELS)
    }

    /// The texel bias terms every tile record carries (F8): `(depth texels, slope factor, slope
    /// cap in texels)`, all `0` with `texel_bias` off (the light's own meter bias only).
    pub fn tile_bias(&self) -> (f32, f32, f32) {
        if self.texel_bias {
            (self.depth_bias_texels.max(0.0), self.slope_bias.max(0.0), self.slope_bias_max_texels.max(0.0))
        } else {
            (0.0, 0.0, 0.0)
        }
    }

    /// Live atlas size snapped to the nearest valid power of two in `[512, 4096]`.
    pub fn clamped_live_size(&self) -> u16 {
        snap_pow2(self.live_size_px, LIVE_MIN_PX, LIVE_MAX_PX)
    }
}

fn snap_pow2(value: u32, min_pow2: u16, max_pow2: u16) -> u16 {
    let min_u32 = u32::from(min_pow2);
    let max_u32 = u32::from(max_pow2);
    if value <= min_u32 {
        return min_pow2;
    }
    if value >= max_u32 {
        return max_pow2;
    }
    let hi = value.next_power_of_two();
    if hi == value {
        return u16::try_from(hi).unwrap_or(max_pow2);
    }
    let lo = hi >> 1;
    let chosen = if hi - value <= value - lo { hi } else { lo };
    u16::try_from(chosen).unwrap_or(max_pow2)
}
