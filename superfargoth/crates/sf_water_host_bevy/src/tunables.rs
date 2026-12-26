//! The tunables of the drawn water (`sf_water_bevy`, the looks of `sf_water`), bound live into its settings.

use bevy_app::App;
use bevy_math::Vec2;
use sf_tunables_bevy::sf_tunables::AnyDef;
use sf_water::{ShoreSettings, WindInput};
use sf_water_bevy::{WaterReflections, WaterWind};

/// Every list [`bind`] registers.
pub const LISTS: &[&[&dyn AnyDef]] = &[
    sf_water_bevy::TUNABLES,
    sf_water_bevy::CAUSTICS_TUNABLES,
    sf_water_bevy::SHAFTS_TUNABLES,
    sf_water::lens::TUNABLES,
    sf_water::waterline::TUNABLES,
    sf_water::caustics::TUNABLES,
    sf_water::shafts::TUNABLES,
    sf_water::level_map::TUNABLES,
];

/// All of them but the quality tier and the rain, which a game binds beside its presets and its weather.
pub fn bind(app: &mut App) {
    bind_gate(app);
    bind_passes(app);
    bind_level_map(app);
    bind_clipmap(app);
    bind_medium(app);
    bind_flow(app);
}

/// The water chain's visibility gate (CW-10a, `sf_water_bevy::gate`): `water.gate.visible` (off by
/// default), its box margin and the idle FFT period, live both ways into `WaterGateSettings`.
pub fn bind_gate(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{WaterGateSettings, WATER_GATE_IDLE_FFT_S, WATER_GATE_MARGIN_M, WATER_GATE_VISIBLE};
    let _on = app.add_tunable(&WATER_GATE_VISIBLE).bind_resource(|g: &mut WaterGateSettings, v| g.enabled = v);
    let _margin = app.add_tunable(&WATER_GATE_MARGIN_M).bind_resource(|g: &mut WaterGateSettings, v| g.margin_m = v);
    let _idle = app.add_tunable(&WATER_GATE_IDLE_FFT_S).bind_resource(|g: &mut WaterGateSettings, v| g.idle_fft_s = v);
}

/// How the water's screen passes run (`sf_water_bevy::WaterPassSettings`; cost switches, same
/// picture): `water.velocity.depth_test` and `water.targets.render_resolution`, live.
pub fn bind_passes(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{WaterPassSettings as P, WATER_TARGETS_RENDER_RESOLUTION, WATER_VELOCITY_DEPTH_TEST};
    let _velocity = app.add_tunable(&WATER_VELOCITY_DEPTH_TEST).bind_resource(|p: &mut P, v| p.velocity_depth_test = v);
    let _targets = app.add_tunable(&WATER_TARGETS_RENDER_RESOLUTION).bind_resource(|p: &mut P, v| p.targets_render_resolution = v);
}

/// The water level map's layout (`sf_water::level_map::{LEVELS, TEXELS, FINEST_M}`, M1-M2): live into
/// `sf_water_bevy::LevelMapSettings`; the render world rebuilds the map's textures when it changes.
pub fn bind_level_map(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::level_map::{FINEST_M, LEVELS, TEXELS};
    use sf_water_bevy::LevelMapSettings as L;
    let _levels = app.add_tunable(&LEVELS).bind_resource(|s: &mut L, v| s.levels = v);
    let _texels = app.add_tunable(&TEXELS).bind_resource(|s: &mut L, v| s.texels = v);
    let _finest = app.add_tunable(&FINEST_M).bind_resource(|s: &mut L, v| s.finest_m = v);
}

/// The clipmap's shape (M4, `sf_water_bevy::{WATER_CLIPMAP_BASE_SPACING, WATER_CLIPMAP_RINGS}`):
/// read at start into `ClipmapSettings` (the mesh is built once from it, the shader reads it live).
pub fn bind_clipmap(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{ClipmapSettings, WATER_CLIPMAP_BASE_SPACING, WATER_CLIPMAP_RINGS};
    let _base = app.add_tunable(&WATER_CLIPMAP_BASE_SPACING).bind_resource(|c: &mut ClipmapSettings, v| c.base_spacing = v);
    let _rings = app.add_tunable(&WATER_CLIPMAP_RINGS).bind_resource(|c: &mut ClipmapSettings, v| c.rings = v);
}

/// The camera medium (underwater U1, `sf_water_bevy::WaterMedium`): `water.underwater` (on by
/// default; off = always above) and its 1 cm hysteresis, live into `WaterMediumSettings`; the
/// underwater post's light falloff and sky fill (U3), live too.
pub fn bind_medium(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::waterline::{CREST_HS, FILM_STRENGTH, FILM_TINT, MARGIN_M, MENISCUS_PX, REFRACT_BAND_PX, REFRACT_PX, SOFT_BAND, SOFT_DARK, SOFT_SKY};
    use sf_water_bevy::{WaterMediumSettings, WATER_MEDIUM_HYSTERESIS_M, WATER_UNDERWATER, WATER_UNDERWATER_KD_SCALE, WATER_UNDERWATER_SKY_FILL};
    let _on = app.add_tunable(&WATER_UNDERWATER).bind_resource(|m: &mut WaterMediumSettings, v| m.enabled = v);
    app.add_feature_switch(&sf_water_bevy::UNDERWATER);
    let _band = app.add_tunable(&WATER_MEDIUM_HYSTERESIS_M).bind_resource(|m: &mut WaterMediumSettings, v| m.hysteresis_m = v);
    let _kd = app.add_tunable(&WATER_UNDERWATER_KD_SCALE).bind_resource(|m: &mut WaterMediumSettings, v| m.kd_scale = v);
    let _fill = app.add_tunable(&WATER_UNDERWATER_SKY_FILL).bind_resource(|m: &mut WaterMediumSettings, v| m.sky_fill = v);
    // U4a: the waterline on a split camera (live switch; `--off waterline` writes it off), its grid.
    let _line = app.add_tunable(&sf_water_bevy::WATER_WATERLINE).bind_resource(|m: &mut WaterMediumSettings, v| m.waterline = v);
    app.add_feature_switch(&sf_water_bevy::WATERLINE);
    // U2: the surface seen from below (live switch; `--off waterbelow` writes it off).
    let _below = app.add_tunable(&sf_water_bevy::WATER_BELOW).bind_resource(|m: &mut WaterMediumSettings, v| m.below = v);
    app.add_feature_switch(&sf_water_bevy::BELOW);
    // WT-3b: the water fog on translucents (live switch; off = they keep the air's fog under water).
    let _translucents = app.add_tunable(&sf_water_bevy::WATER_TRANSLUCENT_FOG).bind_resource(|m: &mut WaterMediumSettings, v| m.translucent_fog = v);
    app.add_feature_switch(&sf_water_bevy::TRANSLUCENT_FOG);
    let _grid = app.add_tunable(&sf_water::waterline::WATERLINE_GRID).bind_resource(|m: &mut WaterMediumSettings, v| m.waterline_grid = v);
    let _steps = app.add_tunable(&sf_water::waterline::WATERLINE_ITERATIONS).bind_resource(|m: &mut WaterMediumSettings, v| m.waterline_iterations = v);
    // U4c: the meniscus film and its refraction above the line (the water quality tier zeroes the
    // refraction below High in the render world).
    let _film_w = app.add_tunable(&MENISCUS_PX).bind_resource(|m: &mut WaterMediumSettings, v| m.meniscus_px = v);
    let _film_k = app.add_tunable(&FILM_STRENGTH).bind_resource(|m: &mut WaterMediumSettings, v| m.film_strength = v);
    let _film_tint = app.add_tunable(&FILM_TINT).bind_resource(|m: &mut WaterMediumSettings, v| m.film_tint = v);
    let _refract = app.add_tunable(&REFRACT_PX).bind_resource(|m: &mut WaterMediumSettings, v| m.refract_px = v);
    let _band = app.add_tunable(&REFRACT_BAND_PX).bind_resource(|m: &mut WaterMediumSettings, v| m.refract_band_px = v);
    // U4e: the soft line across the lens (live switch; off = the film above).
    let _soft = app.add_tunable(&sf_water_bevy::WATER_WATERLINE_SOFT).bind_resource(|m: &mut WaterMediumSettings, v| m.soft = v);
    app.add_feature_switch(&sf_water_bevy::WATERLINE_SOFT);
    let _soft_band = app.add_tunable(&SOFT_BAND).bind_resource(|m: &mut WaterMediumSettings, v| m.soft_band = v);
    let _soft_dark = app.add_tunable(&SOFT_DARK).bind_resource(|m: &mut WaterMediumSettings, v| m.soft_dark = v);
    let _soft_sky = app.add_tunable(&SOFT_SKY).bind_resource(|m: &mut WaterMediumSettings, v| m.soft_sky = v);
    // U4d: the drive band (the post runs wherever a wave may cross the lens).
    let _crest = app.add_tunable(&CREST_HS).bind_resource(|m: &mut WaterMediumSettings, v| m.crest_hs = v);
    let _margin = app.add_tunable(&MARGIN_M).bind_resource(|m: &mut WaterMediumSettings, v| m.margin_m = v);
    // W-LENS2: the lens droplets after surfacing.
    bind_lens(app);
    // U5b2: the caustics under the water.
    bind_caustics(app);
    // U6b2: the light shafts under the water.
    bind_shafts(app);
}

/// W-LENS2: the lens droplets after surfacing (live switch; `--off lensdrops` writes it off), the
/// wetness rule and the drops' look, live into `WaterLensSettings`.
pub fn bind_lens(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::lens::{BLUR, DENSITY, DURATION_S, FULL_AFTER_S, MIN_WET, REFRACT, TRAIL_SPEED};
    use sf_water_bevy::WaterLensSettings as L;
    let _on = app.add_tunable(&sf_water_bevy::WATER_LENS).bind_resource(|l: &mut L, v| l.lens.enabled = v);
    app.add_feature_switch(&sf_water_bevy::LENS);
    let _dry = app.add_tunable(&DURATION_S).bind_resource(|l: &mut L, v| l.lens.duration_s = v);
    let _full = app.add_tunable(&FULL_AFTER_S).bind_resource(|l: &mut L, v| l.lens.full_after_s = v);
    let _dip = app.add_tunable(&MIN_WET).bind_resource(|l: &mut L, v| l.lens.min_wet = v);
    let _cells = app.add_tunable(&DENSITY).bind_resource(|l: &mut L, v| l.density = v);
    let _refract = app.add_tunable(&REFRACT).bind_resource(|l: &mut L, v| l.refract = v);
    let _blur = app.add_tunable(&BLUR).bind_resource(|l: &mut L, v| l.blur = v);
    let _speed = app.add_tunable(&TRAIL_SPEED).bind_resource(|l: &mut L, v| l.trail_speed = v);
    bind_lens_rain(app);
}

/// Rain on the screen (`screen-rain.md`): its live switch, the rule and the drops, live into `WaterLensSettings::rain`.
fn bind_lens_rain(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::lens_rain::{BUSY_FADE_S, CENTRE_CLEAR, FILL_S, FILM_S, FROM, FULL, RUN_SPEED, SIDE_SHARE, STRENGTH};
    use sf_water_bevy::WaterLensSettings as L;
    let _on = app.add_tunable(&sf_water_bevy::WATER_LENS_RAIN).bind_resource(|l: &mut L, v| l.rain.enabled = v);
    app.add_feature_switch(&sf_water_bevy::LENS_RAIN);
    let _strength = app.add_tunable(&STRENGTH).bind_resource(|l: &mut L, v| l.rain.strength = v);
    let _from = app.add_tunable(&FROM).bind_resource(|l: &mut L, v| l.rain.from = v);
    let _full = app.add_tunable(&FULL).bind_resource(|l: &mut L, v| l.rain.full = v);
    let _side = app.add_tunable(&SIDE_SHARE).bind_resource(|l: &mut L, v| l.rain.side_share = v);
    let _fill = app.add_tunable(&FILL_S).bind_resource(|l: &mut L, v| l.rain.fill_s = v);
    let _busy = app.add_tunable(&BUSY_FADE_S).bind_resource(|l: &mut L, v| l.rain.busy_fade_s = v);
    let _clear = app.add_tunable(&CENTRE_CLEAR).bind_resource(|l: &mut L, v| l.rain.centre_clear = v);
    let _run = app.add_tunable(&RUN_SPEED).bind_resource(|l: &mut L, v| l.rain.run_speed = v);
    let _film = app.add_tunable(&FILM_S).bind_resource(|l: &mut L, v| l.rain.film_s = v);
}

/// U5b2: the caustics raster (`sf_water_bevy::caustics`): `water.caustics` (live switch; `--off caustics`
/// writes it off), its planes, fold clamp and landing margin, and the plane depths and fades
/// (`sf_water::caustics`), live into `WaterCausticsSettings`. The tier is `WaterQuality`, which the pass reads in extract (Low: none; it caps the planes).
pub fn bind_caustics(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::caustics::{DEPTH_MAX_M, DEPTH_MIN_M, FADE_IN_M, FADE_START_M, MIP_BLEND_M, MIP_PLANE_M, SUN_DISC_DEG, VIEW_FADE_END_M, VIEW_FADE_START_M};
    use sf_water_bevy::{
        WaterCausticsSettings as C, WATER_CAUSTICS, WATER_CAUSTICS_LAND_ONCE, WATER_CAUSTICS_MARGIN_M, WATER_CAUSTICS_MAX_RATIO, WATER_CAUSTICS_PLANES, WATER_CAUSTICS_EVERY_PLANE,
        WATER_CAUSTICS_STRENGTH, WATER_CAUSTICS_DEPTH_MODE, WATER_CAUSTICS_MIP_DOWNSAMPLE,
    };
    let _on = app.add_tunable(&WATER_CAUSTICS).bind_resource(|c: &mut C, v| c.enabled = v);
    app.add_feature_switch(&sf_water_bevy::CAUSTICS);
    let _planes = app.add_tunable(&WATER_CAUSTICS_PLANES).bind_resource(|c: &mut C, v| c.planes = v);
    let _clamp = app.add_tunable(&WATER_CAUSTICS_MAX_RATIO).bind_resource(|c: &mut C, v| c.max_ratio = v);
    let _margin = app.add_tunable(&WATER_CAUSTICS_MARGIN_M).bind_resource(|c: &mut C, v| c.margin_m = v);
    let _strength = app.add_tunable(&WATER_CAUSTICS_STRENGTH).bind_resource(|c: &mut C, v| c.strength = v);
    let _land = app.add_tunable(&WATER_CAUSTICS_LAND_ONCE).bind_resource(|c: &mut C, v| c.land_once = v);
    let _every = app.add_tunable(&WATER_CAUSTICS_EVERY_PLANE).bind_resource(|c: &mut C, v| c.every_plane = v);
    app.add_feature_switch(&sf_water_bevy::CAUSTICS_EVERY_PLANE);
    let _mode = app.add_tunable(&WATER_CAUSTICS_DEPTH_MODE).bind_resource(|c: &mut C, v| c.depth_mode = sf_water_bevy::CausticsDepthMode::from_name(v));
    let _plane = app.add_tunable(&MIP_PLANE_M).bind_resource(|c: &mut C, v| c.look.mip_plane_m = v);
    let _blend = app.add_tunable(&MIP_BLEND_M).bind_resource(|c: &mut C, v| c.look.mip_blend_m = v);
    let _disc = app.add_tunable(&SUN_DISC_DEG).bind_resource(|c: &mut C, v| c.look.sun_disc_deg = v);
    let _chain = app.add_tunable(&WATER_CAUSTICS_MIP_DOWNSAMPLE).bind_resource(|c: &mut C, v| c.mip_downsample = v);
    let _min = app.add_tunable(&DEPTH_MIN_M).bind_resource(|c: &mut C, v| c.look.depth_min_m = v);
    let _max = app.add_tunable(&DEPTH_MAX_M).bind_resource(|c: &mut C, v| c.look.depth_max_m = v);
    let _in = app.add_tunable(&FADE_IN_M).bind_resource(|c: &mut C, v| c.look.fade_in_m = v);
    let _out = app.add_tunable(&FADE_START_M).bind_resource(|c: &mut C, v| c.look.fade_start_m = v);
    let _near = app.add_tunable(&VIEW_FADE_START_M).bind_resource(|c: &mut C, v| c.look.view_fade_start_m = v);
    let _far = app.add_tunable(&VIEW_FADE_END_M).bind_resource(|c: &mut C, v| c.look.view_fade_end_m = v);
}

/// U6b2: the shafts volume (`sf_water_bevy::shafts`): `water.shafts` (live switch; `--off watershafts`
/// writes it off), its slices and history weight, and its near, far and strength (`sf_water::shafts`),
/// live into `WaterShaftsSettings`. The tier comes from the game's `WaterQuality`, which the
/// pass reads in extract (Low and Medium: none).
pub fn bind_shafts(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::shafts::{FAR_M, NEAR_M, STRENGTH};
    use sf_water_bevy::{WaterShaftsSettings as S, WATER_SHAFTS, WATER_SHAFTS_HISTORY, WATER_SHAFTS_SLICES};
    let _on = app.add_tunable(&WATER_SHAFTS).bind_resource(|s: &mut S, v| s.enabled = v);
    app.add_feature_switch(&sf_water_bevy::SHAFTS);
    let _slices = app.add_tunable(&WATER_SHAFTS_SLICES).bind_resource(|s: &mut S, v| s.slices = v);
    let _history = app.add_tunable(&WATER_SHAFTS_HISTORY).bind_resource(|s: &mut S, v| s.history = v);
    let _near = app.add_tunable(&NEAR_M).bind_resource(|s: &mut S, v| s.core.near_m = v);
    let _far = app.add_tunable(&FAR_M).bind_resource(|s: &mut S, v| s.core.far_m = v);
    let _strength = app.add_tunable(&STRENGTH).bind_resource(|s: &mut S, v| s.core.strength = v);
}

/// Falling water (`sf_water_bevy::fall`): `water.falls` and `water.fall.*` live into `WaterFallSettings`.
pub fn bind_falls(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::fall_foot::{WaterFootSettings as T, WATER_FALL_FOAM, WATER_FALL_FOAM_WIDTH, WATER_FALL_NEAR, WATER_FALL_PLUNGE, WATER_FALL_PULSE_S};
    use sf_water_bevy::fall::{WATER_FALL_HOLES, WATER_FALL_RELIEF, WATER_FALL_STRAND_M, WATER_FALL_STREAK, WATER_FALL_WHITE, WATER_FALLS, WaterFallSettings as F};
    app.init_resource::<F>();
    let _shown = app.add_tunable(&WATER_FALLS).bind_resource(|f: &mut F, v| f.shown = v);
    let _white = app.add_tunable(&WATER_FALL_WHITE).bind_resource(|f: &mut F, v| f.white = v);
    let _holes = app.add_tunable(&WATER_FALL_HOLES).bind_resource(|f: &mut F, v| f.holes = v);
    let _strand = app.add_tunable(&WATER_FALL_STRAND_M).bind_resource(|f: &mut F, v| f.strand_m = v);
    let _streak = app.add_tunable(&WATER_FALL_STREAK).bind_resource(|f: &mut F, v| f.streak = v);
    let _relief = app.add_tunable(&WATER_FALL_RELIEF).bind_resource(|f: &mut F, v| f.relief = v);
    // Where it lands: foam and rings.
    app.init_resource::<T>();
    let _foam = app.add_tunable(&WATER_FALL_FOAM).bind_resource(|f: &mut T, v| f.foam = v);
    let _plunge = app.add_tunable(&WATER_FALL_PLUNGE).bind_resource(|f: &mut T, v| f.plunge = v);
    let _pulse = app.add_tunable(&WATER_FALL_PULSE_S).bind_resource(|f: &mut T, v| f.pulse_s = v);
    let _width = app.add_tunable(&WATER_FALL_FOAM_WIDTH).bind_resource(|f: &mut T, v| f.foam_width = v);
    let _near = app.add_tunable(&WATER_FALL_NEAR).bind_resource(|f: &mut T, v| f.near = usize::try_from(v).unwrap_or(0));
}

/// River flow shading (`sf_water_bevy::flow`): `water.flow.*` live both ways into `WaterFlowSettings` (the
/// advected normals and speed foam of meshes with a flow attribute, the generated world's rivers), and
/// `water.join.fade` (FL-4b: the ribbon thinning out at a join; 0 = the hard end).
pub fn bind_flow(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{
        WaterFlowSettings as F, WATER_FLOW_ADVECT_SCALE, WATER_FLOW_CYCLE_S, WATER_FLOW_FOAM, WATER_FLOW_FOAM_FULL_MPS, WATER_FLOW_FOAM_START_MPS,
        WATER_FLOW_ANISOTROPY, WATER_FLOW_DIRECTIONS, WATER_FLOW_DRIFT_MPS, WATER_FLOW_FINE_RATIO, WATER_FLOW_NOISE_CELL_M, WATER_FLOW_NORMAL_GAIN, WATER_FLOW_PHASE_NOISE,
        WATER_FLOW_RIPPLES, WATER_FLOW_RIPPLE_FULL_MPS, WATER_FLOW_RIPPLE_SLOPE, WATER_FLOW_RIPPLE_TILE_M, WATER_FLOW_STREAK, WATER_JOIN_FADE, WATER_JOIN_LOOK,
    };
    let _cycle = app.add_tunable(&WATER_FLOW_CYCLE_S).bind_resource(|f: &mut F, v| f.cycle_s = v);
    let _advect = app.add_tunable(&WATER_FLOW_ADVECT_SCALE).bind_resource(|f: &mut F, v| f.advect_scale = v);
    let _noise = app.add_tunable(&WATER_FLOW_PHASE_NOISE).bind_resource(|f: &mut F, v| f.phase_noise = v);
    let _cell = app.add_tunable(&WATER_FLOW_NOISE_CELL_M).bind_resource(|f: &mut F, v| f.noise_cell_m = v);
    let _gain = app.add_tunable(&WATER_FLOW_NORMAL_GAIN).bind_resource(|f: &mut F, v| f.normal_gain = v);
    let _start = app.add_tunable(&WATER_FLOW_FOAM_START_MPS).bind_resource(|f: &mut F, v| f.foam_start_mps = v);
    let _full = app.add_tunable(&WATER_FLOW_FOAM_FULL_MPS).bind_resource(|f: &mut F, v| f.foam_full_mps = v);
    let _foam = app.add_tunable(&WATER_FLOW_FOAM).bind_resource(|f: &mut F, v| f.foam = v);
    let _join = app.add_tunable(&WATER_JOIN_FADE).bind_resource(|f: &mut F, v| f.join_fade = v);
    let _join_look = app.add_tunable(&WATER_JOIN_LOOK).bind_resource(|f: &mut F, v| f.join_look = v);
    // FL-2 + RF-3: the rivers' own ripples.
    let _own = app.add_tunable(&WATER_FLOW_RIPPLES).bind_resource(|f: &mut F, v| f.ripples = v);
    let _slope = app.add_tunable(&WATER_FLOW_RIPPLE_SLOPE).bind_resource(|f: &mut F, v| f.ripple_slope = v);
    let _tile = app.add_tunable(&WATER_FLOW_RIPPLE_TILE_M).bind_resource(|f: &mut F, v| f.ripple_tile_m = v);
    let _fine = app.add_tunable(&WATER_FLOW_FINE_RATIO).bind_resource(|f: &mut F, v| f.fine_ratio = v);
    let _streak = app.add_tunable(&WATER_FLOW_STREAK).bind_resource(|f: &mut F, v| f.streak = v);
    let _drift = app.add_tunable(&WATER_FLOW_DRIFT_MPS).bind_resource(|f: &mut F, v| f.drift_mps = v);
    let _aniso = app.add_tunable(&WATER_FLOW_ANISOTROPY).bind_resource(|f: &mut F, v| f.anisotropy = v);
    // RF-6b: the same ripples on a network's one mesh.
    let _directions = app.add_tunable(&WATER_FLOW_DIRECTIONS).bind_resource(|f: &mut F, v| f.directions = v);
    let _calm = app.add_tunable(&WATER_FLOW_RIPPLE_FULL_MPS).bind_resource(|f: &mut F, v| f.ripple_full_mps = v);
    bind_falls(app);
    bind_foam(app);
    bind_whitecaps(app);
    bind_reactive(app);
    // What a ripple that reflects downwards shows, on every water.
    let _slip = app.add_tunable(&sf_water_bevy::WATER_REFLECTION_SLIP).bind_resource(|r: &mut WaterReflections, v| r.slip = v);
    let _blend = app.add_tunable(&sf_water_bevy::WATER_REFLECTION_BLEND).bind_resource(|r: &mut WaterReflections, v| r.blend = v);
    let _bounce = app.add_tunable(&sf_water_bevy::WATER_REFLECTION_SECOND_BOUNCE).bind_resource(|r: &mut WaterReflections, v| r.second_bounce = v);
    let _show = app.add_tunable(&sf_water_bevy::WATER_SHOW).bind_resource(|s: &mut sf_water_bevy::WaterShow, v| *s = sf_water_bevy::WaterShow::named(v));
}

/// The foam's look (FO-1, `sf_water_bevy::foam`): `water.foam.*` live both ways into `WaterFoamSettings`.
pub fn bind_foam(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::foam::{self as f, WaterFoamSettings as F};
    let _look = app.add_tunable(&f::WATER_FOAM_LOOK).bind_resource(|s: &mut F, v| s.look = v);
    let _texture = app.add_tunable(&f::WATER_FOAM_TEXTURE).bind_resource(|s: &mut F, v| v.clone_into(&mut s.texture));
    let _amount = app.add_tunable(&f::WATER_FOAM_AMOUNT).bind_resource(|s: &mut F, v| s.amount = v);
    let _tile = app.add_tunable(&f::WATER_FOAM_TILE_M).bind_resource(|s: &mut F, v| s.tile_m = v);
    let _patch = app.add_tunable(&f::WATER_FOAM_PATCH_M).bind_resource(|s: &mut F, v| s.patch_m = v);
    let _soft = app.add_tunable(&f::WATER_FOAM_SOFT_FRESH).bind_resource(|s: &mut F, v| s.soft_fresh = v);
    let _aged = app.add_tunable(&f::WATER_FOAM_SOFT_AGED).bind_resource(|s: &mut F, v| s.soft_aged = v);
    let _blur = app.add_tunable(&f::WATER_FOAM_BLUR_MIPS).bind_resource(|s: &mut F, v| s.blur_mips = v);
    let _relief = app.add_tunable(&f::WATER_FOAM_RELIEF_M).bind_resource(|s: &mut F, v| s.relief_m = v);
    let _albedo = app.add_tunable(&f::WATER_FOAM_ALBEDO).bind_resource(|s: &mut F, v| s.albedo = v);
    let _albedo_aged = app.add_tunable(&f::WATER_FOAM_ALBEDO_AGED).bind_resource(|s: &mut F, v| s.albedo_aged = v);
    let _tint = app.add_tunable(&f::WATER_FOAM_AGED_TINT).bind_resource(|s: &mut F, v| s.aged_tint = v);
    let _rough = app.add_tunable(&f::WATER_FOAM_ROUGHNESS).bind_resource(|s: &mut F, v| s.roughness = v);
    let _air = app.add_tunable(&f::WATER_FOAM_AIR).bind_resource(|s: &mut F, v| s.air = v);
    let _depth = app.add_tunable(&f::WATER_FOAM_AIR_DEPTH_M).bind_resource(|s: &mut F, v| s.air_depth_m = v);
    let _exponent = app.add_tunable(&f::WATER_FOAM_BLEND_EXPONENT).bind_resource(|s: &mut F, v| s.blend_exponent = v);
    let _grain = app.add_tunable(&f::WATER_FOAM_GRAIN).bind_resource(|s: &mut F, v| s.grain = v);
    let _style = app.add_tunable(&f::WATER_FOAM_STYLE).bind_resource(|s: &mut F, v| {
        s.rayengine = v == "rayengine";
        s.swash = v == "swash";
    });
    let _bubble = app.add_tunable(&f::WATER_FOAM_BUBBLE_M).bind_resource(|s: &mut F, v| s.bubble_m = v);
    let _color = app.add_tunable(&f::WATER_FOAM_COLOR).bind_resource(|s: &mut F, v| s.color = v);
    let _whitewater = app.add_tunable(&f::WATER_FOAM_WHITEWATER_M).bind_resource(|s: &mut F, v| s.whitewater_m = v);
    let _cover_rough = app.add_tunable(&f::WATER_FOAM_COVER_ROUGHNESS).bind_resource(|s: &mut F, v| s.cover_roughness = v);
    bind_foam_field(app);
}

/// The sea's whitecaps, the sharpness of its crests (`water.whitecaps*`, `water.choppiness`), its waves far out
/// (`water.sea_far_waves`), the light through its crests (`water.crest_light*`), its long swell (`water.sea_long_swell`) and how it meets a simulated shore
/// (`water.sea_even_join`, `water.sea_outer_surf`), live into their settings.
pub fn bind_whitecaps(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::crest_light::{self as c, CrestLightSettings as C};
    use sf_water_bevy::whitecaps::{self as w, WhitecapSettings as S};
    let _on = app.add_tunable(&w::WATER_WHITECAPS).bind_resource(|s: &mut S, v| s.on = v);
    let _threshold = app.add_tunable(&w::WATER_WHITECAPS_THRESHOLD).bind_resource(|s: &mut S, v| s.threshold = v);
    let _gain = app.add_tunable(&w::WATER_WHITECAPS_GAIN).bind_resource(|s: &mut S, v| s.gain = v);
    let _decay = app.add_tunable(&w::WATER_WHITECAPS_DECAY_S).bind_resource(|s: &mut S, v| s.decay_s = v);
    let _chop = app.add_tunable(&w::WATER_CHOPPINESS).bind_resource(|s: &mut S, v| s.choppiness = v);
    let _far = app.add_tunable(&sf_water_bevy::far_waves::WATER_SEA_FAR_WAVES).bind_resource(|s: &mut sf_water_bevy::far_waves::FarWaveSettings, v| s.on = v);
    let _crests = app.add_tunable(&c::WATER_CREST_LIGHT).bind_resource(|s: &mut C, v| s.on = v);
    let _crest_strength = app.add_tunable(&c::WATER_CREST_LIGHT_STRENGTH).bind_resource(|s: &mut C, v| s.strength = v);
    let _crest_falloff = app.add_tunable(&c::WATER_CREST_LIGHT_FALLOFF).bind_resource(|s: &mut C, v| s.falloff = v);
    let _long = app.add_tunable(&sf_water_bevy::long_swell::WATER_SEA_LONG_SWELL).bind_resource(|s: &mut sf_water_bevy::long_swell::LongSwellSettings, v| s.on = v);
    let _even = app.add_tunable(&sf_water_bevy::sea_join::WATER_SEA_EVEN_JOIN).bind_resource(|s: &mut sf_water_bevy::sea_join::SeaJoinSettings, v| s.even = v);
    let _surf = app.add_tunable(&sf_water_bevy::sea_join::WATER_SEA_OUTER_SURF).bind_resource(|s: &mut sf_water_bevy::sea_join::SeaJoinSettings, v| s.outer_surf = v);
}

/// Binds the reacting water's tunables (`water.reactive*`, RF-5).
pub fn bind_reactive(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::reactive::{self as r, WaterReactiveSettings as S};
    let _on = app.add_tunable(&r::WATER_REACTIVE).bind_resource(|s: &mut S, v| s.on = v);
    let _strength = app.add_tunable(&r::WATER_REACTIVE_STRENGTH).bind_resource(|s: &mut S, v| s.strength = v);
    let _lasts_s = app.add_tunable(&r::WATER_REACTIVE_LASTS_S).bind_resource(|s: &mut S, v| s.lasts_s = v);
    let _wave_m = app.add_tunable(&r::WATER_REACTIVE_WAVE_M).bind_resource(|s: &mut S, v| s.wave_m = v);
    let _splash = app.add_tunable(&r::WATER_REACTIVE_SPLASH).bind_resource(|s: &mut S, v| s.splash = v);
    let _max_height_m = app.add_tunable(&r::WATER_REACTIVE_MAX_HEIGHT_M).bind_resource(|s: &mut S, v| s.max_height_m = v);
    let _texel_m = app.add_tunable(&r::WATER_REACTIVE_TEXEL_M).bind_resource(|s: &mut S, v| s.texel_m = v);
    let _across = app.add_tunable(&r::WATER_REACTIVE_ACROSS).bind_resource(|s: &mut S, v| s.across = u32::try_from(v).unwrap_or(1));
    let _rim_m = app.add_tunable(&r::WATER_REACTIVE_RIM_M).bind_resource(|s: &mut S, v| s.rim_m = v);
    let _smooth = app.add_tunable(&r::WATER_REACTIVE_SMOOTH).bind_resource(|s: &mut S, v| s.smooth = v);
    let _bodies = app.add_tunable(&r::WATER_REACTIVE_BODIES).bind_resource(|s: &mut S, v| s.bodies = usize::try_from(v).unwrap_or(1));
    let _rest_mps = app.add_tunable(&r::WATER_REACTIVE_REST_MPS).bind_resource(|s: &mut S, v| s.rest_mps = v);
    let _settle_s = app.add_tunable(&r::WATER_REACTIVE_SETTLE_S).bind_resource(|s: &mut S, v| s.settle_s = v);
    let _max_ticks = app.add_tunable(&r::WATER_REACTIVE_MAX_TICKS).bind_resource(|s: &mut S, v| s.max_ticks = u32::try_from(v).unwrap_or(1));
    let _foam = app.add_tunable(&r::WATER_REACTIVE_FOAM).bind_resource(|s: &mut S, v| s.foam = v);
    let _foam_start_mps = app.add_tunable(&r::WATER_REACTIVE_FOAM_START_MPS).bind_resource(|s: &mut S, v| s.foam_start_mps = v);
    let _foam_full_mps = app.add_tunable(&r::WATER_REACTIVE_FOAM_FULL_MPS).bind_resource(|s: &mut S, v| s.foam_full_mps = v);
    let _foam_current = app.add_tunable(&r::WATER_REACTIVE_FOAM_CURRENT).bind_resource(|s: &mut S, v| s.foam_current = v);
    let _clear_m = app.add_tunable(&r::WATER_REACTIVE_CLEAR_M).bind_resource(|s: &mut S, v| s.clear_m = v);
    let _held_lift = app.add_tunable(&r::WATER_REACTIVE_HELD_LIFT).bind_resource(|s: &mut S, v| s.held_lift = v);
}

/// The carried foam (FO-2, `sf_water_bevy::foam_field`) and the water's map it reads.
pub fn bind_foam_field(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::foam_field::{self as f, FoamFieldSettings as F};
    let _on = app.add_tunable(&f::WATER_FOAM_FIELD).bind_resource(|s: &mut F, v| s.on = v);
    let _near = app.add_tunable(&f::WATER_FOAM_TEXEL_M).bind_resource(|s: &mut F, v| s.texel_m[0] = v);
    let _far = app.add_tunable(&f::WATER_FOAM_FAR_TEXEL_M).bind_resource(|s: &mut F, v| s.texel_m[1] = v);
    let _every = app.add_tunable(&f::WATER_FOAM_FAR_EVERY_S).bind_resource(|s: &mut F, v| s.far_every_s = v);
    let _settled = app.add_tunable(&f::WATER_FOAM_SETTLED_S).bind_resource(|s: &mut F, v| s.rates.settled_s = v);
    let _fresh = app.add_tunable(&f::WATER_FOAM_FRESH_S).bind_resource(|s: &mut F, v| s.rates.fresh_s = v);
    let _crests = app.add_tunable(&f::WATER_FOAM_CRESTS).bind_resource(|s: &mut F, v| s.rates.crests = v);
    let _shore = app.add_tunable(&f::WATER_FOAM_SHORE).bind_resource(|s: &mut F, v| s.rates.shore = v);
    let _churn = app.add_tunable(&f::WATER_FOAM_CHURN).bind_resource(|s: &mut F, v| s.rates.agitation = v);
    let _start = app.add_tunable(&f::WATER_FOAM_CHURN_START_MPS).bind_resource(|s: &mut F, v| s.rates.agitation_start = v);
    let _full = app.add_tunable(&f::WATER_FOAM_CHURN_FULL_MPS).bind_resource(|s: &mut F, v| s.rates.agitation_full = v);
    let _wash = app.add_tunable(&f::WATER_FOAM_WASH_M).bind_resource(|s: &mut F, v| s.rates.wash_m = v);
    let _contact = app.add_tunable(&f::WATER_FOAM_CONTACT).bind_resource(|s: &mut F, v| s.rates.contact = v);
    let _still = app.add_tunable(&f::WATER_FOAM_CONTACT_STILL).bind_resource(|s: &mut F, v| s.rates.contact_still = v);
    let _rate = app.add_tunable(&f::WATER_FOAM_CONTACT_RATE).bind_resource(|s: &mut F, v| s.rates.contact_rate = v);
    let _cover = app.add_tunable(&f::WATER_FOAM_CONTACT_COVER).bind_resource(|s: &mut F, v| s.rates.contact_cover = v);
    let _slope = app.add_tunable(&f::WATER_FOAM_CONTACT_SLOPE).bind_resource(|s: &mut F, v| s.contact_slope = v);
    let _moves = app.add_tunable(&f::WATER_FOAM_CONTACT_FULL_MPS).bind_resource(|s: &mut F, v| s.rates.contact_full_mps = v);
    let _map = app.add_tunable(&sf_water_bevy::water_map::WATER_MAP_REFRESH_S).bind_resource(|s: &mut F, v| s.map_refresh_s = v);
}

/// The shore product's tunables (TUN-W), registered so the console and `--set` reach them: the surf
/// shape (`water.surf.*`) and the shore foam band (`water.shore.foam_full_breaking`) are baked into the
/// shore field, so they are read here once (Restart); the breaker foam (`water.surf_foam.*`) is uploaded
/// every frame from [`sf_water_bevy::WaterSurfFoam`], so it is also bound live.
pub fn bind_shore(app: &mut App, s: &mut ShoreSettings) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::shore as sh;
    type F = sf_water_bevy::WaterSurfFoam;
    let mut read = |def: &sf_tunables_bevy::sf_tunables::Def<f32>| {
        let id = app.add_tunable(def).id();
        app.world().resource::<sf_tunables_bevy::Tunables>().read(id)
    };
    s.surf_shape.height_gain = read(&sh::SURF_HEIGHT_GAIN);
    s.surf_shape.break_crest_min_m = read(&sh::SURF_BREAK_CREST_MIN_M);
    s.surf_shape.break_sharpness = read(&sh::SURF_BREAK_SHARPNESS);
    s.surf_shape.gap_cell_m = read(&sh::SURF_GAP_CELL_M);
    s.foam_full_breaking = read(&sh::SHORE_FOAM_FULL_BREAKING);
    let f = &mut s.surf_foam;
    f.bore_decay_rad = read(&sh::SURF_FOAM_BORE_DECAY_RAD);
    f.front_rad = read(&sh::SURF_FOAM_FRONT_RAD);
    f.lace_cell_m = read(&sh::SURF_FOAM_LACE_CELL_M);
    f.lace_aged = read(&sh::SURF_FOAM_LACE_AGED);
    f.albedo_aged = read(&sh::SURF_FOAM_ALBEDO_AGED);
    f.aged_tint = read(&sh::SURF_FOAM_AGED_TINT);
    f.aged_opacity = read(&sh::SURF_FOAM_AGED_OPACITY);
    f.bump_m = read(&sh::SURF_FOAM_BUMP_M);
    f.swash_residue_rad = read(&sh::SURF_FOAM_SWASH_RESIDUE_RAD);
    f.swash_spread = read(&sh::SURF_FOAM_SWASH_SPREAD);
    let _decay = app.add_tunable(&sh::SURF_FOAM_BORE_DECAY_RAD).bind_resource(|r: &mut F, v| r.0.bore_decay_rad = v);
    let _front = app.add_tunable(&sh::SURF_FOAM_FRONT_RAD).bind_resource(|r: &mut F, v| r.0.front_rad = v);
    let _cell = app.add_tunable(&sh::SURF_FOAM_LACE_CELL_M).bind_resource(|r: &mut F, v| r.0.lace_cell_m = v);
    let _lace = app.add_tunable(&sh::SURF_FOAM_LACE_AGED).bind_resource(|r: &mut F, v| r.0.lace_aged = v);
    let _albedo = app.add_tunable(&sh::SURF_FOAM_ALBEDO_AGED).bind_resource(|r: &mut F, v| r.0.albedo_aged = v);
    let _tint = app.add_tunable(&sh::SURF_FOAM_AGED_TINT).bind_resource(|r: &mut F, v| r.0.aged_tint = v);
    let _opacity = app.add_tunable(&sh::SURF_FOAM_AGED_OPACITY).bind_resource(|r: &mut F, v| r.0.aged_opacity = v);
    let _bump = app.add_tunable(&sh::SURF_FOAM_BUMP_M).bind_resource(|r: &mut F, v| r.0.bump_m = v);
    let _residue = app.add_tunable(&sh::SURF_FOAM_SWASH_RESIDUE_RAD).bind_resource(|r: &mut F, v| r.0.swash_residue_rad = v);
    let _spread = app.add_tunable(&sh::SURF_FOAM_SWASH_SPREAD).bind_resource(|r: &mut F, v| r.0.swash_spread = v);
}

/// `water.sea_wind_mps` pins the sea's wind toward `toward` when above 0, else `pinned` (the command line's, or none: the
/// weather's). A level's own wind (`own`) is its starting point at the preset layer; the command line or the console wins.
pub fn bind_sea_wind(app: &mut App, toward: Vec2, pinned: Option<WindInput>, own: Option<WindInput>) {
    use sf_tunables_bevy::TunablesAppExt;
    let id = app
        .add_tunable(&sf_water::sea_wind::SEA_WIND_MPS)
        .bind_resource(move |w: &mut WaterWind, v| {
            if let Some(sea) = w.sea.as_mut() {
                sea.fixed = if v > 0.0 { Some(WindInput { speed: v, toward }) } else { pinned };
            }
        })
        .id();
    if let Some(own) = own {
        let _ = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>().0.write(id, own.speed, sf_tunables_bevy::SetBy::Preset);
    }
}
