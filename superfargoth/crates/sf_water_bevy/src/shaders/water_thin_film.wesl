// sf_water_bevy: the thin film of mapped water on its ground (audit 2026-12-20 W2, `water-seams.md` "2. The draw"):
// where the water level map holds water only millimetres deep (the swash on a beach, a drying bank), the surface rides
// a hair above the ground and covers it by its depth, so dry ground shows itself and the water never lies on it as a
// sheet. Verbatim from Swash `src/render/materials/water.wgsl` (`water_vertex` :130, `water_fragment` :167, :171) at
// commit `339d120` (MIT, Copyright (c) 2026 Zicore). No imports: the GPU twin test links it alone. CPU twin:
// `sf_water::level_map::{film_level, film_cover, film_shows}`.

// Depth under which the water is a film riding `FILM_LIFT` above its ground, m.
// tunables: const (Swash verbatim, render/materials/water.wgsl:130)
const FILM_THIN: f32 = 0.02;
// tunables: const (Swash verbatim, render/materials/water.wgsl:130)
const FILM_LIFT: f32 = 0.0008;
// Depths over which the cover fades in, m.
// tunables: const (Swash verbatim, render/materials/water.wgsl:167)
const FILM_COVER_LO: f32 = 0.0012;
// tunables: const (Swash verbatim, render/materials/water.wgsl:167)
const FILM_COVER_HI: f32 = 0.0045;
// Cover and foam under which nothing draws.
// tunables: const (Swash verbatim, render/materials/water.wgsl:171)
const FILM_MIN: f32 = 0.004;

// The drawn level of water at `level` over `ground` (render-space Y).
fn film_level(level: f32, ground: f32) -> f32 {
    return select(level, max(level, ground + FILM_LIFT), level - ground < FILM_THIN);
}

// Whether water `depth` m deep is a thin film.
fn film_thin(depth: f32) -> bool {
    return depth < FILM_THIN;
}

// How much of its ground water `depth` m deep covers, 0-1.
fn film_cover(depth: f32) -> f32 {
    return smoothstep(FILM_COVER_LO, FILM_COVER_HI, depth);
}

// Whether a pixel with `cover` and `foam` draws at all.
fn film_shows(cover: f32, foam: f32) -> bool {
    return cover >= FILM_MIN || foam >= FILM_MIN;
}
