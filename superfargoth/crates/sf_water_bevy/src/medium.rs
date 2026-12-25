//! The camera medium on the Bevy side (water.md "Underwater", slice U1): each [`WaterCamera`]'s
//! [`WaterMedium`] (above, split or under the water; the body; the depth below the surface), the
//! [`WaterMediumCue`] messages for audio and gameplay, and the [`WaterMediumUniform`] the render
//! world gets on the camera's render entity.
//!
//! Slice U3 (the underwater post): a camera fully under the water also gets an
//! [`UnderwaterUniform`] (its body's optics, the light at the surface, its depth) and
//! [`bevy_pbr::SkyOccluded`] on its render entity, so the post draws (`render.rs`
//! `underwater_pass`) and the sky, the aerial perspective and the `sf_atmos` composite skip it
//! ([`post_on`]). Slice U4a (the waterline): a camera split by the surface gets the uniform too,
//! without [`bevy_pbr::SkyOccluded`] ([`sky_occluded`]); the post fogs only below the line.
//!
//! The CPU water query belongs to the host (it steps it with its physics), so the host runs the
//! update: a system in [`crate::WaterSystems::Medium`] taking [`WaterMediums`] and calling
//! [`WaterMediums::update`] with its active worldspace's `sf_water::WaterQuery::sample`. The decision
//! itself is `sf_water::CameraMedium` (Bevy-free, tested there).

use bevy_app::{App, PostUpdate};
use bevy_camera::visibility::InheritedVisibility;
use bevy_camera::Projection;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_light::{AmbientLight, DirectionalLight, DirectionalLightTexture, GlobalAmbientLight};
use bevy_math::{IVec3, Vec3, Vec4};
use bevy_pbr::SkyOccluded;
use bevy_render::render_resource::ShaderType;
use bevy_render::sync_world::RenderEntity;
use bevy_render::{Extract, ExtractSchedule, RenderApp};
use bevy_transform::components::GlobalTransform;
use bevy_transform::TransformSystems;
use sf_coords::WorldPos;
use sf_render_order_bevy::{medium_texels, view_ambient, EyeMedium, ViewMedium, MEDIUM_PLANE, MEDIUM_WHOLE, NO_MEDIUM};
use sf_tunables::{def, Cost, Def, Effect, FeatureSwitch, Group, Scope, Source, Unit};
use sf_water::waterline::Drive;
use sf_water::{optics_index_at, sun_term, CameraMedium, MediumState, NearPlane, WaterKind, WaterSample};

use crate::{CausticsBody, UnderwaterCaustics, WaterCamera, WaterFrame, WaterLightTransmittance, WaterLook, WaterQuality, WaterRegionsInput, WaterSurface, WaterSystems};

/// `water.underwater`: track each water camera's medium (the underwater pass's switch; off = always above).
pub const WATER_UNDERWATER: Def<bool> = def!(bool "water.underwater" = true)
    .help("Track whether each water camera is above, split by or under the water; off = always above")
    .source(Source::Owner("2026-11-17: underwater pass, water.md \"Underwater\" Plan"))
    .group(Group::Water);

/// The feature switch on [`WATER_UNDERWATER`] (slice FS-2b; the host registers it beside the
/// tunable). Off: every camera is above, so the underwater post never runs.
pub const UNDERWATER: FeatureSwitch = FeatureSwitch::new(&WATER_UNDERWATER)
    .label("Underwater view")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("water_underwater")])
    .at(file!(), line!());

/// `water.waterline`: [`WaterMediumSettings::waterline`], the waterline in the post (U4a) on a camera
/// split by the water surface.
pub const WATER_WATERLINE: Def<bool> = def!(bool "water.waterline" = true)
    .help("Draw the underwater fog below the waterline on a camera split by the surface; off = a split camera draws as above the water")
    .source(Source::Industry("HDRP / Crest underwater: per-pixel mask from the surface height at the near plane (water-underwater.md U4a)"))
    .group(Group::Water);

/// The feature switch on [`WATER_WATERLINE`] (the host registers it beside the tunable; live).
/// Off: today's per-view rule, a split camera draws nothing under the water.
pub const WATERLINE: FeatureSwitch = FeatureSwitch::new(&WATER_WATERLINE)
    .label("Waterline")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("water_underwater"), Cost::Gpu("water_waterline")])
    .at(file!(), line!());

/// `water.waterline.soft`: [`WaterMediumSettings::soft`], the soft line across the lens (U4e).
pub const WATER_WATERLINE_SOFT: Def<bool> = def!(bool "water.waterline.soft" = true)
    .help("Draw the waterline as a soft bent band of the picture around it, after the upscaler; off = the thin bright film")
    .source(Source::Owner("2026-11-29: a hard white line, not a soft blurry waterline (BG-87); water-underwater.md U4e"))
    .group(Group::Water);

/// The feature switch on [`WATER_WATERLINE_SOFT`] (the host registers it beside the tunable; live). Off: the
/// post's film and refraction (U4c).
pub const WATERLINE_SOFT: FeatureSwitch = FeatureSwitch::new(&WATER_WATERLINE_SOFT)
    .label("Soft waterline")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("water_lens")])
    .at(file!(), line!());

/// `water.below`: [`WaterMediumSettings::below`], the surface seen from below (U2): Snell's window
/// and total internal reflection on the water draw's back faces.
pub const WATER_BELOW: Def<bool> = def!(bool "water.below" = true)
    .help("Shade the water surface seen from below with Snell's window and total internal reflection; off = the back face shaded as the front")
    .source(Source::Owner("2026-11-17: underwater pass, water.md \"Underwater\" Plan U2"))
    .group(Group::Water);

/// The feature switch on [`WATER_BELOW`] (the host registers it beside the tunable; live). Off:
/// the back face keeps the flipped-normal front shading (the A/B arm). Costs nothing apart: it
/// replaces the back face's lighting inside the water draw.
pub const BELOW: FeatureSwitch = FeatureSwitch::new(&WATER_BELOW).label("Water surface from below").effect(Effect::Skips).at(file!(), line!());

/// `water.translucent_fog.enabled`: [`WaterMediumSettings::translucent_fog`], the water fog on
/// translucents (`water-translucents.md` "Writer"): the extract writes the view medium they bind
/// (`sf_render_order_bevy::ViewMedium`, [`view_medium_texels`]) for the first camera the post draws for.
pub const WATER_TRANSLUCENT_FOG: Def<bool> = def!(bool "water.translucent_fog.enabled" = true)
    .help("Under water, particles and other see-through surfaces fade into the water like the scene behind them; off = they keep the air's fog")
    .source(Source::Guess)
    .group(Group::Water)
    .scope(Scope::Player);

/// The feature switch on [`WATER_TRANSLUCENT_FOG`] (the host registers it beside the tunable; live).
/// Off: the view medium is `NO_MEDIUM`, translucents keep the froxel fog under water (the A/B arm).
/// Costs nothing apart: three texel reads inside each translucent's own fog.
pub const TRANSLUCENT_FOG: FeatureSwitch = FeatureSwitch::new(&WATER_TRANSLUCENT_FOG).label("Water fog on translucents").effect(Effect::Skips).at(file!(), line!());

/// [`UnderwaterUniform::line`]`.x`: the whole view is under the water (state 2).
pub const LINE_WHOLE: f32 = 0.0; // tunables: const (format: shader mode code)
/// [`UnderwaterUniform::line`]`.x`: split, the signed height comes from the waterline grid (waves).
pub const LINE_GRID: f32 = 1.0; // tunables: const (format: shader mode code)
/// [`UnderwaterUniform::line`]`.x`: split by a flat body, the signed height is `P0.y - line.y`.
pub const LINE_FLAT: f32 = 2.0; // tunables: const (format: shader mode code)

/// `water.medium.hysteresis_m`: a near-plane point flips above or under only this far past the surface.
pub const WATER_MEDIUM_HYSTERESIS_M: Def<f32> = def!(float "water.medium.hysteresis_m" = 0.01)
    .range(0.0, 0.1)
    .unit(Unit::Meters)
    .help("The camera's medium flips only once a near-plane point is this far past the water surface")
    .source(Source::Industry("Crest underwater: 1 cm (water.md \"Underwater\")"))
    .group(Group::Water);

/// `water.underwater.kd_scale`: how fast the light dims with the camera's depth (U3 post).
pub const WATER_UNDERWATER_KD_SCALE: Def<f32> = def!(float "water.underwater.kd_scale" = 1.0)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("Under water, the surface light dims with the camera's depth as exp(-Kd z), Kd = this x the body's extinction")
    .source(Source::Industry("diffuse attenuation Kd ~ a + b_b (Mobley, Light and Water); Crest's underwater out-scattering by depth"))
    .group(Group::Water);

/// `water.underwater.sky_fill`: the sky's light under water, a share of the sun's (U3 post).
pub const WATER_UNDERWATER_SKY_FILL: Def<f32> = def!(float "water.underwater.sky_fill" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Under water, the sky's diffuse light as a share of the sun's (the environment map is not sampled by the post)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.underwater.post`: [`WaterMediumSettings::post`], the underwater post (U3) on a camera fully
/// under the water. Not in [`crate::TUNABLES`]: the host drives the field from its A/B switches
/// (`--off underwater`), so a live binding would fight them.
// tunables: not in the catalog (the host's `--off underwater` switch drives it, a stored value would fight that)
pub const WATER_UNDERWATER_POST: Def<bool> = def!(bool "water.underwater.post" = true)
    .help("Draw the underwater post on a camera fully under the water; off = drawn as above the water (an A/B)")
    .source(Source::Owner("2026-11-17: underwater pass, water.md \"Underwater\" Plan"))
    .scope(Scope::Dev)
    .group(Group::Water);

/// The uniform's stand-in for "no water here" and "bed unknown" depths (metres; ±∞ on the CPU).
pub const NO_WATER_DEPTH_M: f32 = 1.0e4; // tunables: const (format: a finite ∞ for the GPU)

/// The medium's settings (bound from [`WATER_UNDERWATER`], [`WATER_MEDIUM_HYSTERESIS_M`],
/// [`WATER_UNDERWATER_KD_SCALE`] and [`WATER_UNDERWATER_SKY_FILL`] by the host; live).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // independent feature switches (the tunables' mirrors), not a state enum
pub struct WaterMediumSettings {
    pub enabled: bool,
    pub hysteresis_m: f32,
    /// The underwater post (U3) on a camera fully under the water. Off (the host's `--off
    /// underwater`): the medium is still tracked, but the frame is drawn as above the water (sky,
    /// aerial perspective and the `sf_atmos` composite included: the old look, an A/B).
    pub post: bool,
    /// `Kd` = this × the body's extinction ([`WATER_UNDERWATER_KD_SCALE`]).
    pub kd_scale: f32,
    /// Sky light as a share of the sun's ([`WATER_UNDERWATER_SKY_FILL`]).
    pub sky_fill: f32,
    /// The waterline in the post (U4a, [`WATER_WATERLINE`]): a split camera fogs the pixels below the line.
    pub waterline: bool,
    /// Waterline grid texels across the near plane (`sf_water::waterline::WATERLINE_GRID`).
    pub waterline_grid: u32,
    /// Fixed-point steps of the grid's inversion (`sf_water::waterline::WATERLINE_ITERATIONS`).
    pub waterline_iterations: u32,
    /// The meniscus film (U4c): its width each side of the line, px (`sf_water::waterline::MENISCUS_PX`).
    pub meniscus_px: f32,
    /// The film's opacity at the line (`sf_water::waterline::FILM_STRENGTH`).
    pub film_strength: f32,
    /// The film's tint toward the medium's albedo (`sf_water::waterline::FILM_TINT`).
    pub film_tint: f32,
    /// The film's refraction above the line, px at the line (`sf_water::waterline::REFRACT_PX`; the
    /// water quality tier zeroes it below High, [`UnderwaterUniform::with_quality`]).
    pub refract_px: f32,
    /// The refracted strip's height above the line, px (`sf_water::waterline::REFRACT_BAND_PX`).
    pub refract_band_px: f32,
    /// The soft line across the lens (U4e, [`WATER_WATERLINE_SOFT`]), drawn by the lens pass: the post's
    /// film and refraction are off while it is on.
    pub soft: bool,
    /// The soft line's band, screen heights (`sf_water::waterline::SOFT_BAND`).
    pub soft_band: f32,
    /// The dark stripe on its water side (`sf_water::waterline::SOFT_DARK`).
    pub soft_dark: f32,
    /// The rim on its air side (`sf_water::waterline::SOFT_SKY`).
    pub soft_sky: f32,
    /// The drive band's share of the significant wave height (U4d, `sf_water::waterline::CREST_HS`).
    pub crest_hs: f32,
    /// The drive band's fixed metres (U4d, `sf_water::waterline::MARGIN_M`).
    pub margin_m: f32,
    /// The surface seen from below (U2, [`WATER_BELOW`]): Snell's window and TIR on the back faces.
    pub below: bool,
    /// The water fog on translucents ([`WATER_TRANSLUCENT_FOG`]): the view medium is written.
    pub translucent_fog: bool,
}

/// The sea's wave height for the waterline drive (U4d "Band"), kept by the water plugin: `hs` the
/// significant wave height of the generated cascades (`sf_water::waterline::significant_height` of
/// their realized variance; through a sea-state transition the larger of both ends), `shore_amp`
/// the shore waves' offshore amplitude (0 with no shore field). Metres.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterWaveHeight {
    pub hs: f32,
    pub shore_amp: f32,
}

impl WaterWaveHeight {
    /// The drive band of a body of `kind` (`sf_water::waterline::band`): the ocean's from the
    /// waves, any other body's (the waterline draws it flat) the margin alone.
    #[must_use]
    pub fn band(&self, kind: Option<WaterKind>, settings: &WaterMediumSettings) -> f32 {
        let (hs, shore) = if kind == Some(WaterKind::Ocean) { (self.hs, self.shore_amp) } else { (0.0, 0.0) };
        sf_water::waterline::band(hs, shore, settings.crest_hs, settings.margin_m)
    }
}

impl Default for WaterMediumSettings {
    fn default() -> Self {
        Self {
            enabled: WATER_UNDERWATER.default_value(),
            hysteresis_m: WATER_MEDIUM_HYSTERESIS_M.default_value(),
            post: WATER_UNDERWATER_POST.default_value(),
            kd_scale: WATER_UNDERWATER_KD_SCALE.default_value(),
            sky_fill: WATER_UNDERWATER_SKY_FILL.default_value(),
            waterline: WATER_WATERLINE.default_value(),
            waterline_grid: sf_water::waterline::WATERLINE_GRID.default_value(),
            waterline_iterations: sf_water::waterline::WATERLINE_ITERATIONS.default_value(),
            meniscus_px: sf_water::waterline::MENISCUS_PX.default_value(),
            film_strength: sf_water::waterline::FILM_STRENGTH.default_value(),
            film_tint: sf_water::waterline::FILM_TINT.default_value(),
            refract_px: sf_water::waterline::REFRACT_PX.default_value(),
            refract_band_px: sf_water::waterline::REFRACT_BAND_PX.default_value(),
            soft: WATER_WATERLINE_SOFT.default_value(),
            soft_band: sf_water::waterline::SOFT_BAND.default_value(),
            soft_dark: sf_water::waterline::SOFT_DARK.default_value(),
            soft_sky: sf_water::waterline::SOFT_SKY.default_value(),
            crest_hs: sf_water::waterline::CREST_HS.default_value(),
            margin_m: sf_water::waterline::MARGIN_M.default_value(),
            below: WATER_BELOW.default_value(),
            translucent_fog: WATER_TRANSLUCENT_FOG.default_value(),
        }
    }
}

/// One [`WaterCamera`]'s medium this frame (required by `WaterCamera`).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct WaterMedium {
    /// State, body, depth below the surface at the near plane's centre, whether the state changed.
    pub medium: CameraMedium,
    /// The optics table index ([`WaterRegionsInput::looks`]) at the near plane's centre: the region's
    /// in the ocean, 0 in other bodies (their look is their `WaterSurface::look`) or with no map.
    pub optics: u32,
    /// What the picture does (U4d, `sf_water::waterline::drive` of the near plane's gaps against the
    /// body's band): the post and its sky gate follow it, not [`Self::state`] (audio, optics, cues).
    pub drive: Drive,
}

impl WaterMedium {
    #[must_use]
    pub fn state(&self) -> MediumState {
        self.medium.state
    }
}

/// A cue for audio and gameplay (water.md "Exposure and cues").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediumCue {
    /// `underwater`: the camera's eye went under (`true`) or came out (`false`); a low-pass follows it.
    Underwater { entered: bool },
    /// `surface_break`: the eye crossed the surface this frame (`downward` going in).
    SurfaceBreak { downward: bool },
}

/// A [`MediumCue`] of one water camera.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterMediumCue {
    pub camera: Entity,
    pub cue: MediumCue,
}

/// What the render world reads (on the camera's render entity, extracted every frame). The
/// underwater post (U3, U4) is gated on its `state` ([`post_on`]).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct WaterMediumUniform {
    /// The picture's drive ([`WaterMedium::drive`], [`Drive::as_u32`]): 0 off, 1 waterline, 2 deep.
    pub state: u32,
    /// Optics table index ([`WaterMedium::optics`]).
    pub optics: u32,
    /// Metres below the surface at the near plane's centre (negative above; −[`NO_WATER_DEPTH_M`]: no water).
    pub depth: f32,
    /// Water column at the centre, metres ([`NO_WATER_DEPTH_M`]: bed unknown, a deep-water colour).
    pub column: f32,
}

impl From<&WaterMedium> for WaterMediumUniform {
    fn from(m: &WaterMedium) -> Self {
        Self {
            state: m.drive.as_u32(),
            optics: m.optics,
            depth: m.medium.depth.clamp(-NO_WATER_DEPTH_M, NO_WATER_DEPTH_M),
            column: m.medium.column.clamp(0.0, NO_WATER_DEPTH_M),
        }
    }
}

/// The underwater post's uniform (`water_underwater.wesl` `Underwater`; field order is the layout),
/// on the render entity of a camera the post draws for ([`post_on`]). The CPU reference of what
/// the shader does with it is `sf_water::underwater_colour`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct UnderwaterUniform {
    /// The body's absorption per metre, linear RGB (w unused).
    pub absorption: Vec4,
    /// The body's scattering per metre, linear RGB (w unused).
    pub scattering: Vec4,
    /// Σ `sf_water::sun_term` over the directional lights (w unused).
    pub sun: Vec4,
    /// The view's ambient (camera `AmbientLight`, else `GlobalAmbientLight`) plus the sky fill × `sun`.
    pub ambient: Vec4,
    /// (camera depth below the surface m, 0 to [`NO_WATER_DEPTH_M`]; `Kd` scale; the body's phase
    /// asymmetry `WaterLook::phase_g` (U6c, the shafts); 0).
    pub params: Vec4,
    /// The waterline (U4a): (mode [`LINE_WHOLE`] / [`LINE_GRID`] / [`LINE_FLAT`]; a flat body's level,
    /// render-space y; the grid's fixed-point steps; the grid's texels across).
    pub line: Vec4,
    /// The grid's size (w, h, 1/(w−1), 1/(h−1)); the render world fills it from the view's aspect.
    pub grid: Vec4,
    /// The meniscus film (U4c): (width each side px, 0 with the soft line on; strength, tint toward the albedo, 0).
    pub meniscus: Vec4,
    /// The film's refraction above the line (U4c): (px at the line, 0 below High water; band px; 0; 0).
    pub refract: Vec4,
}

impl UnderwaterUniform {
    /// From the camera's medium, its body's look, the light at the surface and the settings. A camera
    /// on the waterline drive (U4a, U4d) gets the waterline: the grid over the ocean (waves), a flat line at the surface
    /// over any other body (`eye_y` + the depth below it).
    #[must_use]
    pub fn new(m: &WaterMedium, look: &WaterLook, sun: Vec3, ambient: Vec3, settings: &WaterMediumSettings, eye_y: f32) -> Self {
        let depth = if m.medium.depth > 0.0 { m.medium.depth.min(NO_WATER_DEPTH_M) } else { 0.0 };
        let split = m.drive == Drive::Waterline;
        let mode = match (split, m.medium.kind) {
            (false, _) => LINE_WHOLE,
            (true, Some(WaterKind::Ocean)) => LINE_GRID,
            (true, _) => LINE_FLAT,
        };
        // U4e: the soft line replaces the film and its refraction.
        let (film, pull) = if settings.soft { (0.0, 0.0) } else { (settings.meniscus_px.max(0.0), settings.refract_px.max(0.0)) };
        #[allow(clippy::cast_precision_loss)] // small counts
        let line = Vec4::new(mode, eye_y + m.medium.depth.clamp(-NO_WATER_DEPTH_M, NO_WATER_DEPTH_M), settings.waterline_iterations as f32, settings.waterline_grid as f32);
        Self {
            absorption: look.absorption.extend(0.0),
            scattering: look.scattering.extend(0.0),
            sun: sun.extend(0.0),
            ambient: (ambient + sun * settings.sky_fill.max(0.0)).extend(0.0),
            params: Vec4::new(depth, settings.kd_scale.max(0.0), look.phase_g, 0.0),
            line,
            grid: Vec4::ZERO,
            meniscus: Vec4::new(film, settings.film_strength.clamp(0.0, 1.0), settings.film_tint.clamp(0.0, 1.0), 0.0),
            refract: Vec4::new(pull, settings.refract_band_px.max(0.0), 0.0, 0.0),
        }
    }

    /// The water quality tier's share (U4c): the film refracts the strip above the line on High and
    /// Ultra only ([`WaterQuality::waterline_refraction`]).
    #[must_use]
    pub fn with_quality(mut self, quality: WaterQuality) -> Self {
        if !quality.waterline_refraction() {
            self.refract.x = 0.0;
        }
        self
    }

    /// The grid's size for a view of `aspect` (width / height): `sf_water::waterline::grid_dims` of
    /// `line.w`, stored in [`Self::grid`]; returns (w, h).
    #[must_use]
    pub fn with_grid(mut self, aspect: f32) -> (Self, (u32, u32)) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a positive count
        let (w, h) = sf_water::waterline::grid_dims(self.line.w.max(0.0) as u32, aspect);
        #[allow(clippy::cast_precision_loss)]
        let (fw, fh) = (w as f32, h as f32);
        self.grid = Vec4::new(fw, fh, 1.0 / (fw - 1.0), 1.0 / (fh - 1.0));
        (self, (w, h))
    }

    /// The post draws the waterline grid first (split camera over waves).
    #[must_use]
    pub fn uses_grid(&self) -> bool {
        self.line.x == LINE_GRID
    }

    /// The same medium for the CPU reference (`sf_water::underwater_colour`).
    #[must_use]
    pub fn optics(&self) -> sf_water::UnderwaterOptics {
        sf_water::UnderwaterOptics { absorption: self.absorption.truncate(), scattering: self.scattering.truncate(), kd_scale: self.params.y }
    }
}

/// The view medium the translucents fog with (`water-translucents.md` "Writer"), from the uniform
/// of a camera the post draws for: σt = the optics' floored extinction, `L∞ = albedo·(ambient +
/// sun)·exp(−σt·Kd·z)` (the post's analytic in-scatter, `ambient` already holds the sky fill; the
/// shader applies the exposure), mode `MEDIUM_WHOLE` on a whole-under view ([`LINE_WHOLE`]), else
/// `MEDIUM_PLANE` at the waterline's level (`line.y`, the eye plus its depth below the surface).
#[must_use]
pub fn view_medium_texels(u: &UnderwaterUniform) -> [Vec4; 3] {
    let optics = u.optics();
    let light = optics.albedo() * (u.ambient + u.sun).truncate() * optics.light_at_depth(u.params.x);
    let mode = if u.line.x == LINE_WHOLE { MEDIUM_WHOLE } else { MEDIUM_PLANE };
    medium_texels(optics.extinction(), light, mode, u.line.y)
}

/// The same medium for what is drawn in it and reads no texture (the particles under water).
#[must_use]
pub fn eye_medium(u: &UnderwaterUniform) -> EyeMedium {
    let [takes, light, _] = view_medium_texels(u);
    EyeMedium { sigma_t: takes.truncate(), light: light.truncate(), kd_scale: u.params.y, depth_m: u.params.x }
}

/// The underwater post draws for this camera: the post is on and the camera's drive (U4d) is
/// [`Drive::Deep`] (uniform state 2), or [`Drive::Waterline`] (1) with the waterline on (U4a: the
/// post fogs the pixels below the line); off (0) nothing.
#[must_use]
pub fn post_on(settings: &WaterMediumSettings, medium: &WaterMediumUniform) -> bool {
    settings.post && (medium.state == Drive::Deep.as_u32() || (settings.waterline && medium.state == Drive::Waterline.as_u32()))
}

/// The soft line (U4e) is drawn on this camera's lens: the switch is on and the post draws a waterline
/// ([`post_on`] on the waterline drive).
#[must_use]
pub fn soft_line_on(settings: &WaterMediumSettings, medium: &WaterMediumUniform) -> bool {
    settings.soft && medium.state == Drive::Waterline.as_u32() && post_on(settings, medium)
}

/// The sky, the aerial perspective and the `sf_atmos` composite skip this camera
/// ([`SkyOccluded`]): only on the deep drive; a waterline camera may see the sky above the line.
#[must_use]
pub fn sky_occluded(medium: &WaterMediumUniform) -> bool {
    medium.state == Drive::Deep.as_u32()
}

/// The light at the surface: Σ of `sf_water::sun_term` over the directional lights' pairs
/// ([`crate::caustics::light_pairs`]: illuminance × linear colour × the atmosphere's share, toward
/// the light = its +Z).
pub(crate) fn surface_sun(pairs: &[(Vec3, Vec3)]) -> Vec3 {
    pairs.iter().map(|&(light, to_light)| sun_term(light, to_light)).sum()
}

/// The surface seen from below this frame (U2), for the water draw (`WaterParams::below`): the
/// switch, and the light at the surface the medium in-scatters (before exposure), the same as the
/// underwater post's `sun + ambient` ([`surface_light`]), for the first water camera's ambient.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterBelow {
    pub on: bool,
    pub light: Vec3,
}

impl WaterBelow {
    /// The uniform slot (`water_common.wesl` `WaterParams::below`): (light rgb, on 0/1).
    #[must_use]
    pub fn slot(&self) -> Vec4 {
        self.light.extend(f32::from(u8::from(self.on)))
    }
}

/// The light the medium in-scatters at the surface (U2 "Reflected", U3): the ambient, the sun and
/// the sky fill's share of it, `ambient + sun × (1 + sky_fill)` ([`UnderwaterUniform`]'s
/// `ambient + sun`). Radiance-like linear RGB before exposure.
#[must_use]
pub fn surface_light(sun: Vec3, ambient: Vec3, settings: &WaterMediumSettings) -> Vec3 {
    ambient + sun * (1.0 + settings.sky_fill.max(0.0))
}

/// Keeps [`WaterBelow`] (U2): the switch and, while on, the light at the surface.
pub(crate) fn below_light(
    settings: Res<WaterMediumSettings>,
    lights: Query<crate::caustics::LightItem, Without<sf_view_bevy::Offscreen>>,
    global: Option<Res<GlobalAmbientLight>>,
    cameras: Query<Option<&AmbientLight>, With<WaterCamera>>,
    mut below: ResMut<WaterBelow>,
) {
    let light = if settings.below { surface_light(surface_sun(&crate::caustics::light_pairs(lights.iter())),view_ambient(cameras.iter().next().flatten(), global.as_deref()), &settings) } else { Vec3::ZERO };
    below.set_if_neq(WaterBelow { on: settings.below, light });
}

/// A water body as [`camera_body`] looks for it: a mesh body holds what is over and under its box. A fall holds nobody.
fn held_by(surface: Option<&WaterSurface>, mesh: (Option<&crate::WaterMeshSurface>, Option<(&bevy_camera::primitives::Aabb, &GlobalTransform)>)) -> Option<WaterSurface> {
    match crate::WaterBody::of(surface, false, mesh) {
        crate::WaterBody::Surface(s) => Some(s),
        crate::WaterBody::Mesh(s, [lo, hi]) => Some(WaterSurface { bounds: Some([bevy_math::Vec2::new(lo.x, lo.z), bevy_math::Vec2::new(hi.x, hi.z)]), ..s }),
        _ => None,
    }
}

/// The look of the body the camera is in: in the ocean the optics map's entry at the near plane's
/// centre (nearest cell; the surface blends them) or the ocean's [`WaterLook`]; in another body the
/// visible [`WaterSurface`] whose bounds hold the eye (render space) and whose level is nearest the
/// surface above it (`eye.y` + the depth below it), else the ocean's. With it the body's share of
/// the caustics from below (U5d): its rest level (the ocean's `ocean_level`, the surface's level;
/// with no surface found the surface above the eye), swell and chop scales.
fn camera_body<'a>(m: &WaterMedium, eye: Vec3, (ocean, ocean_level): (&WaterLook, f32), regions: &WaterRegionsInput, surfaces: impl Iterator<Item = (WaterSurface, &'a InheritedVisibility)>) -> (WaterLook, CausticsBody) {
    let body = |look: &WaterLook, level: f32, swell: f32, chop: f32| (*look, CausticsBody { caustics: look.caustics, level, swell, chop });
    if m.medium.kind.is_none_or(|k| k == WaterKind::Ocean) {
        if regions.map.is_some() && !regions.looks.is_empty() {
            let i = (m.optics as usize).min(crate::MAX_LOOKS - 1).min(regions.looks.len() - 1);
            return body(&regions.looks[i], ocean_level, 1.0, 1.0);
        }
        return body(ocean, ocean_level, 1.0, 1.0);
    }
    let level = eye.y + m.medium.depth;
    let holds = |s: &WaterSurface| s.bounds.is_none_or(|[lo, hi]| eye.x >= lo.x && eye.x <= hi.x && eye.z >= lo.y && eye.z <= hi.y);
    surfaces
        .filter(|(s, v)| v.get() && holds(s))
        .min_by(|a, b| (a.0.level - level).abs().total_cmp(&(b.0.level - level).abs()))
        .map_or_else(|| body(ocean, level, 1.0, 1.0), |(s, _)| body(&s.look, s.level, s.swell, s.chop))
}

/// The host's handle on the water cameras' media: call [`Self::update`] once a frame from a
/// system in [`WaterSystems::Medium`].
#[derive(SystemParam)]
pub struct WaterMediums<'w, 's> {
    settings: Res<'w, WaterMediumSettings>,
    regions: Res<'w, WaterRegionsInput>,
    height: Res<'w, WaterWaveHeight>,
    cameras: Query<'w, 's, (Entity, &'static GlobalTransform, Option<&'static Projection>, &'static mut WaterMedium), With<WaterCamera>>,
    cues: MessageWriter<'w, WaterMediumCue>,
}

impl WaterMediums<'_, '_> {
    /// Every water camera's medium from its near plane (render space + `origin_cell`: the floating
    /// origin's cell, as in [`crate::WaterFrame::origin_cell`]) and `sample`, the active worldspace's
    /// water query in world coordinates.
    pub fn update(&mut self, origin_cell: IVec3, sample: impl Fn(WorldPos) -> Option<WaterSample>) {
        let settings = *self.settings;
        for (camera, transform, projection, mut medium) in &mut self.cameras {
            let cues = if settings.enabled {
                let eye = WorldPos::new(origin_cell, transform.translation());
                let plane = projection.map_or_else(
                    || NearPlane::point(eye),
                    |p| {
                        // The near plane is NDC z = 1 (Bevy's reverse Z), for any projection.
                        let view_from_clip = p.get_clip_from_view().inverse();
                        let corners = [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].map(|(x, y)| view_from_clip.project_point3(Vec3::new(x, y, 1.0)));
                        NearPlane::from_view(eye, transform.rotation(), corners)
                    },
                );
                medium.medium.update(&plane, &sample, settings.hysteresis_m)
            } else {
                medium.medium.force_above()
            };
            let map = self.regions.map.as_ref().filter(|_| medium.medium.kind == Some(WaterKind::Ocean));
            let optics = map.map_or(0, |m| u32::from(optics_index_at(m, medium.medium.centre_xz)));
            medium.optics = optics;
            // U4d: the picture runs wherever the surface may cross the lens (gaps vs the band).
            let band = self.height.band(medium.medium.kind, &settings);
            medium.drive = sf_water::waterline::drive(medium.medium.gap_lo, medium.medium.gap_hi, band);
            if let Some(entered) = cues.underwater {
                self.cues.write(WaterMediumCue { camera, cue: MediumCue::Underwater { entered } });
            }
            if let Some(downward) = cues.surface_break {
                self.cues.write(WaterMediumCue { camera, cue: MediumCue::SurfaceBreak { downward } });
            }
        }
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WaterMediumSettings>()
        .init_resource::<WaterBelow>()
        .add_message::<WaterMediumCue>()
        .configure_sets(PostUpdate, WaterSystems::Medium.after(TransformSystems::Propagate).before(WaterSystems::Drive))
        .add_systems(PostUpdate, (below_light.in_set(WaterSystems::Medium), tell_eye.after(WaterSystems::Medium).before(WaterSystems::Drive)));
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.add_systems(ExtractSchedule, extract);
    }
}

/// Keeps [`EyeMedium`]: the water round the first camera wholly or partly under it, as [`extract`] tells the render world; none, and
/// the light is not looked up.
#[allow(clippy::type_complexity, clippy::too_many_arguments, clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tell_eye(
    mut commands: Commands,
    settings: Res<WaterMediumSettings>,
    (ocean, frame, regions): (Res<WaterLook>, Res<WaterFrame>, Res<WaterRegionsInput>),
    global: Option<Res<GlobalAmbientLight>>,
    lights: Query<crate::caustics::LightItem, Without<sf_view_bevy::Offscreen>>,
    surfaces: Query<(Option<&WaterSurface>, crate::BodyMesh, &InheritedVisibility)>,
    cameras: Query<(&WaterMedium, &GlobalTransform, Option<&AmbientLight>), (With<WaterCamera>, With<bevy_camera::Camera3d>)>,
    told: Option<ResMut<EyeMedium>>,
) {
    let under = cameras.iter().find(|&(m, ..)| m.medium.depth > 0.0 && post_on(&settings, &WaterMediumUniform::from(m)));
    let Some((m, at, ambient)) = under else {
        if told.is_some() {
            commands.remove_resource::<EyeMedium>();
        }
        return;
    };
    let eye = at.translation();
    let (look, _) = camera_body(m, eye, (&ocean, frame.level), &regions, surfaces.iter().filter_map(|(s, mesh, v)| Some((held_by(s, mesh)?, v))));
    let sun = surface_sun(&crate::caustics::light_pairs(lights.iter()));
    let now = eye_medium(&UnderwaterUniform::new(m, &look, sun, view_ambient(ambient, global.as_deref()), &settings, eye.y));
    match told {
        Some(mut told) => _ = told.set_if_neq(now),
        None => commands.insert_resource(now),
    }
}

type CameraItem = (RenderEntity, Option<&'static WaterMedium>, Has<WaterCamera>, &'static GlobalTransform, Option<&'static AmbientLight>);

/// The medium uniform on every water camera's render entity; on a camera the underwater post
/// draws for ([`post_on`]) also its [`UnderwaterUniform`] and [`SkyOccluded`] (the sky, the aerial
/// perspective and the `sf_atmos` composite skip it), removed again once it is not. Also the
/// render world's `ViewMedium` (WT-3b): the first such camera's [`view_medium_texels`], `NO_MEDIUM`
/// with none or the switch off (`None` without `sf_render_order_bevy`'s plugin).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn extract(
    mut commands: Commands,
    settings: Extract<Res<WaterMediumSettings>>,
    quality: Extract<Res<WaterQuality>>,
    ocean: Extract<Res<WaterLook>>,
    regions: Extract<Res<WaterRegionsInput>>,
    global_ambient: Extract<Option<Res<GlobalAmbientLight>>>,
    (lights, frame): (Extract<Query<(&DirectionalLight, &GlobalTransform, Option<&DirectionalLightTexture>, Option<&WaterLightTransmittance>), Without<sf_view_bevy::Offscreen>>>, Extract<Res<WaterFrame>>),
    surfaces: Extract<Query<(Option<&WaterSurface>, crate::BodyMesh, &InheritedVisibility)>>,
    cameras: Extract<Query<CameraItem, With<bevy_camera::Camera3d>>>,
    view_medium: Option<ResMut<ViewMedium>>,
) {
    // One query for the pairs and the cookie: `nth(key)` indexes the same order as `light_pairs`.
    let plain = || lights.iter().map(|(l, t, _, through)| (l, t, through));
    let mut sun = None;
    // The translucents' view medium: the first camera the post draws for (one view, like the froxel volume).
    let mut view = None;
    for (entity, medium, water, transform, ambient) in &cameras {
        let mut e = commands.entity(entity);
        let Some(m) = medium.filter(|_| water) else {
            e.remove::<(WaterMediumUniform, UnderwaterUniform, UnderwaterCaustics, SkyOccluded, crate::render::UnderwaterBindings)>();
            continue;
        };
        let uniform = WaterMediumUniform::from(m);
        e.insert(uniform);
        if post_on(&settings, &uniform) {
            let (sun, key_texture) = *sun.get_or_insert_with(|| {
                // The key light's texture (U5d: the cloud shadow on the bed), the light `caustics.rs` keys on.
                let pairs = crate::caustics::light_pairs(plain());
                let key = sf_water::caustics::key_light(&pairs);
                let texture = key.and_then(|k| lights.iter().nth(k)).and_then(|(_, t, x, _)| x.map(|x| (x, t)));
                (surface_sun(&pairs), texture)
            });
            let eye = transform.translation();
            let (look, body) = camera_body(m, eye, (&ocean, frame.level), &regions, surfaces.iter().filter_map(|(s, mesh, v)| Some((held_by(s, mesh)?, v))));
            let ambient = view_ambient(ambient, global_ambient.as_deref());
            let under = UnderwaterUniform::new(m, &look, sun, ambient, &settings, eye.y).with_quality(**quality);
            if settings.translucent_fog && view.is_none() {
                view = Some(view_medium_texels(&under));
            }
            e.insert((under, UnderwaterCaustics::new(body, key_texture)));
            if sky_occluded(&uniform) {
                e.insert(SkyOccluded);
            } else {
                e.remove::<SkyOccluded>();
            }
        } else {
            e.remove::<(UnderwaterUniform, UnderwaterCaustics, SkyOccluded, crate::render::UnderwaterBindings)>();
        }
    }
    // Every frame (no change tracking, `upload_view_medium` writes it every frame anyway).
    if let Some(mut medium) = view_medium {
        medium.0 = view.unwrap_or(NO_MEDIUM);
    }
}
