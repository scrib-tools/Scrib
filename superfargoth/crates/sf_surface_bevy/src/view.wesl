// Surface weather on the view (`sf_surface_bevy::view`; surface-weather.md "Shader
// integration"): the mesh-view bindings 43-53, 57 and 58 that the vendored bevy_pbr patch "SW" adds to
// views with a `bevy_pbr::SurfaceWeatherView` (render/surface_weather.rs; numbers checked by a
// test), and the entry points every lit material calls under `@if(SURFACE_WEATHER)`:
// `apply_surface_weather_standard` from bevy_pbr's `render/pbr.wesl`, `apply_surface_weather`
// from terrain and far proxies. The def is set in the forward main pass only; prepass pipelines of
// the same views get `SURFACE_WEATHER_PREPASS` and the same bindings (W6b: `surface_raise_at`).

import bevy_pbr::render::pbr_types::{
    PbrInput,
    STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS,
    STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE,
    STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK,
    STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ALPHA_TO_COVERAGE,
};
import bevy_pbr::render::mesh_types::MESH_FLAGS_SURFACE_GROWTH_BIT;
import sf_surface_bevy::layer::{
    SurfaceUniform, SurfaceInput, CLASS_STATIC, CLASS_DYNAMIC, FLAG_PUDDLE, FLAG_RAISE, apply_surface_layer,
    surface_porosity, surface_height_of, surface_raise_amounts, surface_raise_tops, surface_raise_of,
    surface_raise_filter_m,
    surface_ring_at, surface_press_slope_at,
};

@group(0) @binding(43) var<uniform> surface_uniform: SurfaceUniform;
@group(0) @binding(44) var surface_cells: texture_2d_array<f32>;
@group(0) @binding(45) var surface_shelter: texture_2d<f32>;
@group(0) @binding(46) var surface_noise: texture_2d<f32>;
@group(0) @binding(47) var surface_sampler: sampler;
@group(0) @binding(48) var surface_shelter_sampler: sampler;
// The far shelter level's exposure pack (SW-5e; the binding the raw canopy map held until SW-5
// moved the leaves into the pack's G).
@group(0) @binding(49) var surface_far_shelter: texture_2d<f32>;
// The cover layer array (W5a; `cover.rs`: slices 2c albedo (sRGB bytes) + height, 2c + 1 normal
// XY + roughness + AO, c = 0 snow, 1 ash) and its trilinear, anisotropic, repeating sampler.
@group(0) @binding(50) var surface_cover: texture_2d_array<f32>;
@group(0) @binding(51) var surface_cover_sampler: sampler;
// The trail ring (W6a; `trail.rs`: R depression, G lip, m; a torus sampled with `surface_sampler`).
@group(0) @binding(52) var surface_trail: texture_2d<f32>;
// Last frame's ring (W6b: motion vectors of the raised cover; the same ring when no pass ran).
@group(0) @binding(53) var surface_trail_previous: texture_2d<f32>;
// Sky visibility at reduced resolution (gi.md O1; `sky_visibility.wesl`): R 0..1, G view depth (m) of
// the prepass's points; B, A the same of the refractive layer (water, BG-279).
@group(0) @binding(57) var surface_sky: texture_2d<f32>;
// The fine ring of shaped prints (foot-shapes.md, `prints.rs`; 1x1 until one is near).
@group(0) @binding(58) var surface_prints: texture_2d<f32>;

/// The share of the sky's light that reaches the fragment at `frag_coord`, for `apply_pbr_lighting`:
/// the sky it sees (four texels of the reduced map, weighted by how close their view depth is to the
/// fragment's `view_z`, m) to the strength's power, over the floor. `viewport`: the main pass's. 1 while off.
/// A refractive draw (water: def `REFRACTIVE_LAYER`, `sf_render_order_bevy`) is in no depth prepass and
/// reads the layer of its own surface, not the one of the scene behind it.
fn surface_sky_visibility(frag_coord: vec2<f32>, viewport: vec4<f32>, view_z: f32) -> f32 {
    let sky = surface_uniform.sky;
    if sky.x <= 0.0 {
        return 1.0;
    }
    let last = vec2<i32>(ceil(viewport.zw / sky.z)) - 1;
    // Texel i holds pixel i * divisor + divisor / 2.
    let c = (frag_coord - viewport.xy - floor(0.5 * sky.z) - 0.5) / sky.z;
    let i0 = floor(c);
    let f = c - i0;
    var sum = 0.0;
    var weight = 0.0;
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let texel = textureLoad(surface_sky, clamp(vec2<i32>(i0) + vec2(x, y), vec2<i32>(0), last), 0);
            @if(REFRACTIVE_LAYER)
            let s = texel.zw;
            @else
            let s = texel.xy;
            let b = select(1.0 - f.x, f.x, x == 1) * select(1.0 - f.y, f.y, y == 1);
            let w = (b + 0.01) / (0.005 + abs(s.y - view_z) / view_z);
            sum += s.x * w;
            weight += w;
        }
    }
    return mix(sky.y, 1.0, pow(clamp(sum / weight, 1.0e-4, 1.0), sky.x));
}

/// The raise's filter width (m; SW-6 `surface_raise_filter_m`) for this view's covers: their
/// depths summed (each channel with a look, whether or not it lies anywhere now, so the width holds
/// still while snow comes and goes), the repose `tan_repose`, at least `min_m`, the caller's
/// high-point texel `base_texel_m` (terrain: its coarsest layer level).
fn surface_raise_filter(tan_repose: f32, min_m: f32, base_texel_m: f32) -> f32 {
    let u = surface_uniform;
    let depth = select(0.0, u.snow_layer.y, u.snow_layer.x > 0.0) + select(0.0, u.ash_layer.y, u.ash_layer.x > 0.0);
    return surface_raise_filter_m(depth, tan_repose, min_m, base_texel_m);
}

/// The raised cover over the ground point `p` (render space, ground normal `n`, the surface's
/// high point `top` 0..1 on the shading's `SurfaceInput.height` scale, smooth: terrain's layers'
/// p90, bilinear), the tops prefiltered to `filter_m` m (`surface_raise_filter`; one world scale on
/// every LOD, SW-5c; W6b, SW-6): x this frame's raise (m), y the same without the trail (the cover's own slope, for
/// normals), z last frame's (last frame's ring and placement; the cells and shelter as now). It
/// rises with the bury depth (`surface_raise_tops`: the amount past the relief's high point,
/// swung by the drift patches): a thin cover in the grout stays shading only, and the trail-free
/// raise stands no steeper than the repose angle over any tops (amount edges keep their own ramp).
/// Both terrain passes (main and prepass, `SURFACE_WEATHER` / `SURFACE_WEATHER_PREPASS`) call this
/// one function.
fn surface_raise_at(p: vec3<f32>, n: vec3<f32>, top: f32, filter_m: f32) -> vec3<f32> {
    let u = surface_uniform;
    let a = surface_raise_amounts(u, surface_cells, surface_sampler, surface_shelter, surface_far_shelter, surface_shelter_sampler, p, n);
    if a.x <= 0.0 && a.y <= 0.0 {
        return vec3(0.0);
    }
    let c = surface_raise_tops(u, surface_noise, surface_sampler, surface_cover, surface_cover_sampler, a, p.xz, top, filter_m);
    if a.x <= c.x && a.y <= c.y {
        return vec3(0.0);
    }
    let now = surface_ring_at(surface_trail, surface_sampler, u.trail, u.trail_cells, p.xz);
    let then = surface_ring_at(surface_trail_previous, surface_sampler, u.trail_prev, u.trail_prev_cells, p.xz);
    return vec3(
        surface_raise_of(u, a, c, now, u.trail.w),
        surface_raise_of(u, a, c, vec3(0.0), 0.0),
        surface_raise_of(u, a, c, then, u.trail_prev.w),
    );
}

/// The trail ring's press (A, GC-T1) at render XZ `xz` with its forward differences one ring texel to
/// +X and +Z (`surface_press_slope_at`): this frame's ring and placement. Reads the press-only ring
/// (GC-T2a, depth 0) too; 0 where no ring is placed. Mesh groundcover's trample (GC-M3).
fn surface_press_now(xz: vec2<f32>) -> vec3<f32> {
    let u = surface_uniform;
    return surface_press_slope_at(surface_trail, surface_sampler, u.trail, u.trail_cells, xz);
}

/// `surface_press_now` on last frame's ring and placement (motion vectors; the cells and shelter as
/// now, the rule of `surface_raise_at`'s z).
fn surface_press_then(xz: vec2<f32>) -> vec3<f32> {
    let u = surface_uniform;
    return surface_press_slope_at(surface_trail_previous, surface_sampler, u.trail_prev, u.trail_prev_cells, xz);
}

/// The layer on the view's resources. Returns the standing water (0..1): what lies under it has no
/// occlusion of its own.
fn apply_surface_weather(pbr: ptr<function, PbrInput>, s: SurfaceInput) -> f32 {
    return apply_surface_layer(pbr, s, surface_uniform, surface_cells, surface_sampler, surface_shelter, surface_shelter_sampler, surface_noise, surface_far_shelter, surface_cover, surface_cover_sampler, surface_trail, surface_prints);
}

/// A layer input for `pbr` of class `surface_class`: porosity from the material (Lagarde's
/// heuristic until a material carries its own, open question 3), height from the albedo (dark
/// grout fills first), no basin (terrain only), the level gate on the shading normal and no
/// footprint (no rain rings; callers that know their screen derivatives set both).
fn surface_input_of(pbr: PbrInput, surface_class: u32) -> SurfaceInput {
    var s: SurfaceInput;
    s.world_pos = pbr.world_position.xyz;
    s.height = surface_height_of(pbr.material.base_color.rgb);
    s.relief = s.height;
    s.basin = 0.0;
    s.level_up = pbr.world_normal.y;
    s.ground_n = pbr.world_normal;
    s.porosity = surface_porosity(pbr.material.metallic, pbr.material.perceptual_roughness);
    s.surface_class = surface_class;
    s.instance_wet = 0.0;
    s.grows = false;
    s.footprint = 0.0;
    s.dpdx = vec3(0.0);
    s.dpdy = vec3(0.0);
    return s;
}

/// StandardMaterial (bevy_pbr `render/pbr.wesl`, patch "SW"): statics, held items and fades as
/// STATIC, skinned meshes as DYNAMIC (dry until W8 feeds `instance_wet`). Unlit and
/// alpha-blended materials (glass, fog translucents) are left alone. Called in the fragment's
/// uniform control flow: the derivatives come first, before any branch.
fn apply_surface_weather_standard(pbr: ptr<function, PbrInput>) {
    let p = (*pbr).world_position.xyz;
    let dx = dpdx(p);
    let dy = dpdy(p);
    let footprint = max(length(dx), length(dy));
    let flags = (*pbr).material.flags;
    if (flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u {
        return;
    }
    let alpha = flags & STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if alpha != STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE
        && alpha != STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK
        && alpha != STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ALPHA_TO_COVERAGE {
        return;
    }
    var surface_class = CLASS_STATIC;
@if(SKINNED)
    surface_class = CLASS_DYNAMIC;
    var s = surface_input_of(*pbr, surface_class);
    s.footprint = footprint;
    s.dpdx = dx;
    s.dpdy = dy;
    s.level_up = surface_face_up(dx, dy, (*pbr).world_normal);
    // Moss: only what is marked as standing still, and no cut-out leaves.
    s.grows = ((*pbr).flags & MESH_FLAGS_SURFACE_GROWTH_BIT) != 0u && alpha == STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE;
    apply_surface_weather(pbr, s);
}

/// Whether puddles are on in the cell window (terrain computes its basin only then).
fn surface_puddles_on() -> bool {
    return (surface_uniform.misc.x & FLAG_PUDDLE) != 0u;
}

/// Whether the raised cover is on (SW-5c `FLAG_RAISE`: a snow or ash channel in the window and
/// the `raise` A/B on): terrain skips the raise's per-vertex work otherwise.
fn surface_raise_on() -> bool {
    return (surface_uniform.misc.x & FLAG_RAISE) != 0u;
}

/// The puddle gate's up (`SurfaceInput.level_up`) of a mesh: Y of the triangle's face normal from
/// the world position's screen derivatives `dx`/`dy` (exact per triangle: helper lanes extrapolate
/// the same plane), turned to the side of the shading normal `n`. Smoothed vertex normals read a
/// ramp or the edge of a step as level; the face does not. Degenerate derivatives (sub-pixel
/// triangles seen edge-on) keep `n`.
fn surface_face_up(dx: vec3<f32>, dy: vec3<f32>, n: vec3<f32>) -> f32 {
    let f = cross(dy, dx);
    let len = length(f);
    if len <= 1e-12 {
        return n.y;
    }
    return select(-f.y, f.y, dot(f, n) >= 0.0) / len;
}
