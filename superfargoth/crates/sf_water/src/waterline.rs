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

/// The waterline tunables (the host registers and binds them with the grid pass, slice U4a3, and
/// the meniscus, U4c).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] =
    &[&WATERLINE_GRID, &WATERLINE_ITERATIONS, &MENISCUS_PX, &FILM_STRENGTH, &FILM_TINT, &REFRACT_PX, &REFRACT_BAND_PX];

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
