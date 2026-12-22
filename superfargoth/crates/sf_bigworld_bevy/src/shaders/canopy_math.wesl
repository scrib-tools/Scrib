// The far forest's numbers (big-world-rendering.md "T2 in the terrain", rules 1-5): pure functions, no import and no
// binding, plain WGSL, so the CPU twin (`sf_bigworld::canopy_math`) is checked against this very file on a device
// (`sf_bigworld_bevy/tests/canopy_twin.rs`). A change here is a change there.

/// Share of the trees that the instanced tiers still draw at `d` metres: 1 up to `start`, 0 from `end` on (rule 5).
fn canopy_keep(d: f32, start: f32, end: f32) -> f32 {
    let t = saturate((d - start) / max(end - start, 1e-3));
    return 1.0 - t * t * (3.0 - 2.0 * t);
}

/// A tree's place in the order trees leave in, inside (0, 1), from the 16 random bits of its seed: the instanced tiers draw
/// it while `canopy_rank(seed) < canopy_keep(d, start, end)`. One-to-one, so the share that stays is `keep`.
fn canopy_rank(seed: u32) -> f32 {
    var h = seed & 0xffffu;
    h = ((h ^ (h >> 8u)) * 0x88b5u) & 0xffffu;
    h = ((h ^ (h >> 7u)) * 0xdb2du) & 0xffffu;
    h = h ^ (h >> 9u);
    return (f32(h) + 0.5) / 65536.0;
}

/// How far a tree's impostor has come in under its mesh at `d` metres, in sixteenths of its pixels less than all: -16 not at
/// all, 0 whole. The mesh stands up to `mesh_end` and may lag the camera by `lag` metres, so the impostor is whole from
/// `lag` before that end; it comes in over the last `band` (a share) before. `mesh_end` 0: no mesh, always whole.
fn canopy_fade_in_level(d: f32, mesh_end: f32, band: f32, lag: f32) -> i32 {
    let whole = max(mesh_end - lag, 0.0);
    if d >= whole {
        return 0;
    }
    let start = whole * (1.0 - band);
    if d < start {
        return -16;
    }
    return -i32(round(16.0 * (1.0 - saturate((d - start) / max(whole - start, 1e-3)))));
}

/// How much of clipmap level `level` a sample `spacing` metres wide wants: a level whose cells are finer than the
/// sample would shimmer, so it fades out as the sample grows from its cell to twice that. The coarsest always counts.
fn canopy_footprint_weight(level: u32, levels: u32, spacing: f32, finest_texel: f32) -> f32 {
    if level + 1u >= levels {
        return 1.0;
    }
    return saturate(f32(level) + 1.0 - log2(max(spacing / finest_texel, 1e-6)));
}

/// 1 inside a level's window, down to 0 over `band` metres at its `reach` (`away`: the longer of the camera's
/// distances along x and z).
fn canopy_edge_weight(away: f32, reach: f32, band: f32) -> f32 {
    return saturate((reach - away) / max(band, 1e-3));
}

/// Optical depth of the crowns over a point of `cover`: `-ln(1 - cover)`.
fn canopy_tau(cover: f32) -> f32 {
    return -log(1.0 - clamp(cover, 0.0, 0.9999));
}

/// Cover drawn for a view `cos_view` off the ground's normal (rule 1): a slanted ray meets the crowns' sides too
/// (`rho`: their side over their top area). `keep`: the share other tiers draw.
fn canopy_view_cover(tau: f32, rho: f32, cos_view: f32, keep: f32) -> f32 {
    let c = clamp(cos_view, 0.02, 1.0);
    let tan2 = (1.0 - c * c) / (c * c);
    return 1.0 - exp(-tau * sqrt(1.0 + rho * rho * tan2) * (1.0 - keep));
}

/// Crown share of a pixel (rule 2): `height`, uniform over 0..1, against `cover`. The soft edge is symmetric and never
/// wider than the cover allows, so the mean over a stand stays the cover. A crown of 1 pixel and less is the cover.
fn canopy_mask(height: f32, cover: f32, crown_px: f32) -> f32 {
    let width = min(2.0 / max(crown_px, 1e-3), 2.0 * min(cover, 1.0 - cover));
    let edge = saturate((height - (1.0 - cover)) / max(width, 1e-4) + 0.5);
    return mix(cover, edge, canopy_crown_weight(crown_px));
}

/// 0 for a crown of 1 pixel and less, 1 from 2 pixels on.
fn canopy_crown_weight(crown_px: f32) -> f32 {
    return saturate(crown_px - 1.0);
}

/// Light left by the crowns' own shadows (rule 3): `sun_up` the sun's height as a sine, `cos_sun_view` between the
/// directions to the sun and to the eye. With the sun behind the eye every shadow hides behind its crown (the
/// hotspot, `hotspot` radians wide).
fn canopy_light(tau: f32, sun_up: f32, cos_sun_view: f32, strength: f32, dark_floor: f32, hotspot: f32) -> f32 {
    let hidden = exp(-acos(clamp(cos_sun_view, -1.0, 1.0)) / max(hotspot, 1e-3));
    let lit = exp(-strength * tau / max(sun_up, 0.05) * (1.0 - hidden));
    return mix(dark_floor, 1.0, lit);
}

/// Metres the ground rises by (rule 4): `cover_height` the cover times the stand's height.
fn canopy_raise(cover_height: f32, keep: f32, scale: f32) -> f32 {
    return max(cover_height, 0.0) * (1.0 - keep) * scale;
}
