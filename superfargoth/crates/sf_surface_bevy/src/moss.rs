//! Moss (moss.md): the live values, the look's slots in the uniform and the side of the sky the sun never reaches.
//! The mask is `surface_moss_*` in `layer.wesl` (twin `sf_surface::moss`); how mossy a cell is goes into the cells
//! texture's second layer ([`crate::cells`]). Every slot is zero while it is off or no moss look is loaded.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Vec3, Vec4};
use sf_sky_bevy::SkyConfig;
use sf_surface::cover::CoverChannel;
use sf_surface::moss::{MOSS_AGE_SCALE, MOSS_PATCH_CELLS, MossLook};
use sf_tunables::{Def, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::{CoverLayers, SurfaceOrigin, SurfaceUniform};

/// `surface.moss.enabled`: [`MossSettings::on`].
// spec: superfargoth/docs/specs/moss.md
pub const MOSS_ENABLED: Def<bool> = def!(bool "surface.moss.enabled" = false)
    .help("Moss on the top and the shady side of stones, walls and trunks in damp places")
    .source(Source::Owner("2026-12-25"));

/// `surface.moss.amount`: [`MossLook::amount`].
pub const MOSS_AMOUNT: Def<f32> = def!(float "surface.moss.amount" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("How much moss grows, against what each region's climate says (1: as it says; under it a touch, over it overgrown)")
    .source(Source::Guess);

/// `surface.moss.threshold`: [`MossLook::threshold`].
pub const MOSS_THRESHOLD: Def<f32> = def!(float "surface.moss.threshold" = 0.2)
    .range(0.0, 0.9)
    .unit(Unit::Ratio)
    .help("How damp a spot must be before any moss grows there: higher leaves more bare gaps")
    .source(Source::Guess);

/// `surface.moss.side_share`: [`MossLook::side_share`].
pub const MOSS_SIDE_SHARE: Def<f32> = def!(float "surface.moss.side_share" = 0.7)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much grows on the shady side against the top (0: tops only)")
    .source(Source::Guess);

/// `surface.moss.leaf_gain`: [`MossLook::leaf_gain`].
pub const MOSS_LEAF_GAIN: Def<f32> = def!(float "surface.moss.leaf_gain" = 0.5)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("How much more moss grows under trees (0: no more, 1: twice as much)")
    .source(Source::Guess);

/// `surface.moss.patch_m`: [`MossSettings::patch_m`].
pub const MOSS_PATCH_M: Def<f32> = def!(float "surface.moss.patch_m" = 0.6)
    .range(0.1, 8.0)
    .unit(Unit::Meters)
    .help("Size of the patches moss grows in")
    .source(Source::Guess);

/// The live values of this module's tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MossSettings {
    pub on: bool,
    pub look: MossLook,
    pub patch_m: f32,
}

impl Default for MossSettings {
    fn default() -> Self {
        Self {
            on: MOSS_ENABLED.default_value(),
            look: MossLook {
                amount: MOSS_AMOUNT.default_value(),
                threshold: MOSS_THRESHOLD.default_value(),
                side_share: MOSS_SIDE_SHARE.default_value(),
                leaf_gain: MOSS_LEAF_GAIN.default_value(),
            },
            patch_m: MOSS_PATCH_M.default_value(),
        }
    }
}

/// `at` in repeats of `size_m`, wrapped every `wrap` repeats: exact far from the world's origin.
#[allow(clippy::cast_possible_truncation)]
fn repeats(at: DVec3, size_m: f32, wrap: f32) -> Vec3 {
    (at / f64::from(size_m)).rem_euclid(DVec3::splat(f64::from(wrap))).as_vec3()
}

/// Writes the slots, before the cells read whether moss is on.
pub(crate) fn update(settings: Res<MossSettings>, layers: Option<Res<CoverLayers>>, origin: Res<SurfaceOrigin>, sky: Option<Res<SkyConfig>>, mut uniform: ResMut<SurfaceUniform>) {
    let look = layers.as_deref().and_then(|l| l.0[CoverChannel::Moss.index()].as_ref()).map(|s| &s.layer).filter(|l| settings.on && l.tiling_m > 0.0);
    let slots = look.map_or([Vec4::ZERO; 5], |layer| {
        let at = origin.0.to_f64();
        let tile_m = MOSS_PATCH_CELLS * settings.patch_m.max(0.01);
        let orbit = sky.as_deref().map(|s| s.0.orbit).unwrap_or_default();
        // Toward the pole of this half of the planet.
        let shade = orbit.horizontal(Vec3::Y * if orbit.latitude_deg < 0.0 { -1.0 } else { 1.0 }).direction;
        let l = settings.look;
        [
            Vec4::new(1.0 / layer.tiling_m, layer.ground_share, layer.contrast, 0.0),
            repeats(at, layer.tiling_m, 1.0).extend(0.0),
            repeats(at, tile_m, MOSS_AGE_SCALE).extend(1.0 / tile_m),
            Vec4::new(l.amount, l.threshold, l.side_share, l.leaf_gain),
            Vec4::new(shade.x, shade.z, 0.0, 0.0),
        ]
    });
    if uniform.moss != slots {
        uniform.moss = slots;
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<MossSettings>();
    let _ = app.add_tunable(&MOSS_ENABLED).bind_resource(|s: &mut MossSettings, v| s.on = v);
    let _ = app.add_tunable(&MOSS_AMOUNT).bind_resource(|s: &mut MossSettings, v| s.look.amount = v);
    let _ = app.add_tunable(&MOSS_THRESHOLD).bind_resource(|s: &mut MossSettings, v| s.look.threshold = v);
    let _ = app.add_tunable(&MOSS_SIDE_SHARE).bind_resource(|s: &mut MossSettings, v| s.look.side_share = v);
    let _ = app.add_tunable(&MOSS_LEAF_GAIN).bind_resource(|s: &mut MossSettings, v| s.look.leaf_gain = v);
    let _ = app.add_tunable(&MOSS_PATCH_M).bind_resource(|s: &mut MossSettings, v| s.patch_m = v);
}
