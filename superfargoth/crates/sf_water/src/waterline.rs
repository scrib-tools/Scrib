//! The waterline across the lens, the CPU reference of the waterline grid (`water-underwater.md`
//! "U4a: waterline in the post", slice U4a1). `sf_water_bevy`'s grid compute does the same per texel.
//!
//! When the near plane straddles the surface (`MediumState::Split`), each pixel needs to know which
//! side it is on. A coarse grid over the near plane stores, per texel, the signed height of its
//! near-plane point `P0` over the displaced surface straight below or above it: `s = P0.y - h(P0.xz)`.
//! The surface is a displaced grid (choppy waves move points sideways), so the undisplaced point
//! `x0` whose displaced position lies under `P0` is found by fixed-point steps `x0 <- P0.xz - D(x0).xz`,
//! as the CPU twin does (`twin.rs` `WaveTwin::sample_iterations`). `P0.y` is linear across the near
//! plane, so bilinear `s` between texels is exact up to the surface's curvature; storing `s` and not
//! `h` keeps half floats most precise at the line (`s ~ 0`).
//!
//! The soft line (U4e: [`soft_band_px`], [`soft_wet`], [`soft_mix`], [`soft_shade`]) is ported from Sierra
//! Water (`https://git.patch.gg/rehan/sierra-water.git` at `f154e61`, MIT, `src/waterline.js` `glassLine`);
//! its wetness there comes from reads of a coverage mask, here from the distance to the line.
//!
//! Industry: Crest and HDRP's water both find the waterline from the near plane's points against the
//! displaced surface, inverting the horizontal displacement by a few fixed-point steps (spec
//! "Canonical technique"); the grid's `s` is what HDRP's water line texture holds per column.

use glam::{Vec2, Vec3};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

/// `water.waterline.grid`: texels across the waterline grid (its height follows the aspect).
pub const WATERLINE_GRID: Def<u32> = def!("water.waterline.grid" = 64_u32)
    .range(16, 256)
    .unit(Unit::Count)
    .help("Waterline grid: texels across the near plane (rows follow the aspect); more = a finer line on rough water")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.iterations`: fixed-point steps inverting the horizontal displacement per texel.
pub const WATERLINE_ITERATIONS: Def<u32> = def!("water.waterline.iterations" = 3_u32)
    .range(1, 4)
    .unit(Unit::Count)
    .help("Waterline grid: fixed-point steps that find the wave point under each near-plane point (choppy waves)")
    .source(Source::Industry("HDRP water and Crest invert the displacement by a few fixed-point steps; the CPU twin uses 3"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.meniscus_px`: width of the bright film on the line, pixels each side (U4c).
pub const MENISCUS_PX: Def<f32> = def!(float "water.waterline.meniscus_px" = 3.0)
    .range(0.0, 8.0)
    .unit(Unit::Pixels)
    .help("Waterline: width of the bright film along the line, pixels each side; 0 = no film")
    .source(Source::Industry("Crest's meniscus band is 3 px wide"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.film_strength`: how much the film replaces the colour at the line itself.
pub const FILM_STRENGTH: Def<f32> = def!(float "water.waterline.film_strength" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Waterline: the bright film's opacity at the line (owner: a bright thin film)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.film_tint`: how much the film takes the water's albedo (0 = white light).
pub const FILM_TINT: Def<f32> = def!(float "water.waterline.film_tint" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Waterline: the film's tint toward the water's colour (0 = the light's own colour)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.refract_px`: how far the film pulls the strip above the line, pixels at the line.
/// The water quality tier zeroes it below High (`sg.water`, spec "Tunables").
pub const REFRACT_PX: Def<f32> = def!(float "water.waterline.refract_px" = 2.0)
    .range(0.0, 6.0)
    .unit(Unit::Pixels)
    .help("Waterline: the film's refraction of the strip just above the line, pixels at the line (High and Ultra water only)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.refract_band_px`: height of the refracted strip above the line, pixels.
pub const REFRACT_BAND_PX: Def<f32> = def!(float "water.waterline.refract_band_px" = 8.0)
    .range(0.0, 24.0)
    .unit(Unit::Pixels)
    .help("Waterline: height of the strip above the line the film refracts, pixels")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.soft_band`: the soft line's band, a share of the screen height (U4e).
pub const SOFT_BAND: Def<f32> = def!(float "water.waterline.soft_band" = 0.019)
    .range(0.002, 0.05)
    .unit(Unit::Ratio)
    .help("Soft waterline: width of the blurred band across the line, as a share of the screen height")
    .source(Source::Owner("2026-12-16: tuned in scene wa-waterline (\"they work best\"); shape from Sierra Water f154e61 glassLine"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.soft_dark`: how dark the stripe on the water side of the soft line is (U4e).
pub const SOFT_DARK: Def<f32> = def!(float "water.waterline.soft_dark" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Soft waterline: darkness of the stripe on the water side of the line; 0 = none")
    .source(Source::Owner("2026-12-16: tuned in scene wa-waterline (\"they work best\"); shape from Sierra Water f154e61 glassLine"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.soft_sky`: the soft line's rim on the air side, a share of the picture just above it (U4e).
pub const SOFT_SKY: Def<f32> = def!(float "water.waterline.soft_sky" = 0.22)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Soft waterline: strength of the faint rim on the air side, in the colour of the picture just above the line; 0 = none")
    .source(Source::Owner("2026-12-16: tuned in scene wa-waterline (\"they work best\"); shape from Sierra Water f154e61 glassLine"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.crest_hs`: the drive band's wave part, in significant wave heights (U4d).
pub const CREST_HS: Def<f32> = def!(float "water.waterline.crest_hs" = 1.0)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("Waterline: how far from the CPU surface the lens still runs the waterline post, in significant wave heights (crests the CPU twin does not model)")
    .source(Source::Industry("Rayleigh crest statistics: the highest of ~1000 waves is about 0.93 Hs above the mean level"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.waterline.margin_m`: the drive band's fixed part, metres (all a flat body gets; U4d).
pub const MARGIN_M: Def<f32> = def!(float "water.waterline.margin_m" = 0.1)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("Waterline: extra metres past the wave band before the post turns off above or goes fully under (flat water: the whole band)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The waterline tunables (the host registers and binds them with the grid pass, slice U4a3, the
/// meniscus, U4c, the soft line, U4e, and the drive band, U4d).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] =
    &[&WATERLINE_GRID, &WATERLINE_ITERATIONS, &MENISCUS_PX, &FILM_STRENGTH, &FILM_TINT, &REFRACT_PX, &REFRACT_BAND_PX, &SOFT_BAND, &SOFT_DARK, &SOFT_SKY, &CREST_HS, &MARGIN_M];

/// What the picture does for one camera this frame (U4d "Drive"): the GPU's waterline test is the
/// truth for the picture, so the post runs wherever the surface may cross the lens, not only where
/// the CPU height says it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Drive {
    /// The whole near plane is more than the band above the surface: no post.
    #[default]
    Off,
    /// The surface may cross the lens: the waterline grid and the per-pixel post, the sky drawn.
    Waterline,
    /// The whole near plane is more than the band below the surface: the U3 post, the sky occluded.
    Deep,
}

impl Drive {
    /// The GPU's code (`MediumState`'s): 0 off (above), 1 waterline (split), 2 deep (under).
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Waterline => 1,
            Self::Deep => 2,
        }
    }
}

/// The drive from the near plane's gaps (U4d): `gap_lo` / `gap_hi` = the lowest / highest
/// near-plane point's height over the CPU surface (`+inf` where there is no water). Above the band
/// (`gap_lo > band`) the post is off; below it (`gap_hi < -band`) fully under; else the waterline.
/// A NaN gap counts as on the band (the waterline: its per-pixel test decides).
#[must_use]
pub fn drive(gap_lo: f32, gap_hi: f32, band: f32) -> Drive {
    if gap_lo > band {
        Drive::Off
    } else if gap_hi < -band {
        Drive::Deep
    } else {
        Drive::Waterline
    }
}

/// The drive band, metres (U4d "Band"): `crest_hs × hs + shore_amp + margin`, each term at least 0.
/// A flat body passes `hs = shore_amp = 0` and gets the margin alone.
#[must_use]
pub fn band(hs: f32, shore_amp: f32, crest_hs: f32, margin: f32) -> f32 {
    crest_hs.max(0.0) * hs.max(0.0) + shore_amp.max(0.0) + margin.max(0.0)
}

/// Significant wave height `Hs = 4·√m0`, metres, from the height variance `m0` (m²) the cascades
/// produce (the sum of `crate::H0::realized_variance` over them; the spectrum's amplitude scale is
/// already in `h0`). A negative or non-finite variance gives 0.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // metres of wave height
pub fn significant_height(m0: f64) -> f32 {
    if m0.is_finite() && m0 > 0.0 { (4.0 * m0.sqrt()) as f32 } else { 0.0 }
}

/// The film's weight at `d_px` pixels from the line (either side; U4c "Film"):
/// `(1 - smoothstep(0, w, |d_px|)) × strength`, so `strength` on the line, half of it at `w/2`, 0
/// from `w` on. `w <= 0` (or a non-finite `d_px`) = no film. The post mixes the film over the fogged
/// colour by this weight.
pub fn meniscus_weight(d_px: f32, w: f32, strength: f32) -> f32 {
    if w <= 0.0 || !d_px.is_finite() {
        return 0.0;
    }
    let t = (d_px.abs() / w).clamp(0.0, 1.0);
    (1.0 - t * t * (3.0 - 2.0 * t)) * strength
}

/// How far the source is pulled for a pixel `d_px` above the line (U4c "Refraction"), pixels away
/// from the line: `px × (1 - d_px / band)²` inside `0 < d_px < band`, else 0 (none below the line,
/// none from the band's top on). The strip `[0, band]` then reads `[px, band]`: magnified, and
/// never the pixels below the line (`d + offset(d)` rises with `d` while `px < band / 2`).
pub fn refract_offset(d_px: f32, band: f32, px: f32) -> f32 {
    if !(d_px > 0.0 && d_px < band) {
        return 0.0;
    }
    let k = 1.0 - d_px / band;
    px * k * k
}

/// The least width of the soft line's band, output pixels: narrower, its reads fall on the same pixels.
// tunables: const (maths: filter footprint floor)
pub const SOFT_MIN_PX: f32 = 4.5;

/// The soft line reaches this many bands each side of the line (the span of the source's coverage reads).
// tunables: const (format: the ported filter's footprint, the width is water.waterline.soft_band)
pub const SOFT_REACH: f32 = 0.707;

/// The soft line's band in output pixels (U4e): `band` screen heights, at least [`SOFT_MIN_PX`].
#[must_use]
pub fn soft_band_px(screen_height_px: f32, band: f32) -> f32 {
    (screen_height_px * band).max(SOFT_MIN_PX)
}

/// How far the lens is under water at `d_px` output pixels from the line (> 0 above), 0 to 1 (U4e):
/// 0.5 on the line, 0 from [`SOFT_REACH`] bands above it, 1 from as far below.
#[must_use]
pub fn soft_wet(d_px: f32, band_px: f32) -> f32 {
    (0.5 - d_px / (2.0 * SOFT_REACH * band_px)).clamp(0.0, 1.0)
}

/// How much the soft line replaces the frame at `wet` (U4e): 0 at 0 and 1 (the frame untouched), 1 around
/// the line.
#[must_use]
pub fn soft_mix(wet: f32) -> f32 {
    smoothstep(0.014, 0.47, 1.0 - (2.0 * wet - 1.0).abs())
}

/// The soft line's (dark stripe, rim) weights at `wet` (U4e): the stripe on the water side, the rim on the
/// air side, both 0 at the band's ends.
#[must_use]
pub fn soft_shade(wet: f32) -> (f32, f32) {
    (smoothstep(0.2, 0.64, wet) * (1.0 - smoothstep(0.64, 0.98, wet)), smoothstep(0.025, 0.245, wet) * (1.0 - smoothstep(0.245, 0.535, wet)))
}

/// WGSL's `smoothstep`.
fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Signed height of the near-plane point `p0` over the displaced surface at its XZ: `> 0` above the
/// water, `< 0` under it. `displaced(x0)` is the surface point of the undisplaced grid point `x0`
/// minus `x0` itself on the horizontal axes: `(dx, height, dz)`, the height absolute (level included).
/// `iterations` fixed-point steps `x0 <- p0.xz - D(x0).xz` find the `x0` under `p0` (0 = no inversion:
/// the height at `p0.xz` as if the waves did not move sideways).
pub fn waterline_s(p0: Vec3, iterations: u32, displaced: impl Fn(Vec2) -> Vec3) -> f32 {
    let p = Vec2::new(p0.x, p0.z);
    let mut x0 = p;
    for _ in 0..iterations {
        let d = displaced(x0);
        x0 = p - Vec2::new(d.x, d.z);
    }
    p0.y - displaced(x0).y
}

/// NDC coordinate of texel `i` of a grid axis `w` texels long: `-1 + 2 i / (w - 1)`, edges inclusive
/// (texel 0 at -1, texel `w - 1` at +1) so bilinear filtering covers the whole screen. `w < 2` is
/// taken as 2.
#[allow(clippy::cast_precision_loss)] // grid sizes are at most a few hundred texels
pub fn grid_ndc(i: u32, w: u32) -> f32 {
    let w = w.max(2);
    -1.0 + 2.0 * i as f32 / (w - 1) as f32
}

/// Grid size for `grid` texels across a screen of `aspect` (width / height): `(grid, ceil(grid /
/// aspect))`, both at least 2. A non-finite or non-positive aspect is taken as 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn grid_dims(grid: u32, aspect: f32) -> (u32, u32) {
    let w = grid.max(2);
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
    let h = (w as f32 / aspect).ceil() as u32;
    (w, h.max(2))
}
