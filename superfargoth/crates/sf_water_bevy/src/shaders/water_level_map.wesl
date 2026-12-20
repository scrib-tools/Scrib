// sf_water_bevy: the water level map's compose passes (`water-seams.md` "1. The map", M2). The map is a
// camera-centred toroidal clipmap of `levels` levels of `texels`^2 texels (`sf_water::LevelMapLayout`, M1).
// Channel A (Rgba32Float) is (level, ground, weight, mesh share) relative to the sea level uniform
// (`LevelMapUniform::shape.w`); channel B (Rgba16Float) is (flow x, flow z, foam, sea share S). Weight 0
// is the sea's analytic function (the default texel: level 0, ground from the sea's shore field, sea
// share 1, mesh share 0); weight 1 is the map's water. Inputs (`sf_water_bevy::LevelMapInput`, M3 the shore
// window) overwrite whole texels in ascending priority after the default.
//
// Two entry points in one module, so their bindings are disjoint: `compose_default` at 0-7 and
// `shift_level` at 8-12 (the toroidal copy-shift of a level's texels when the eye moves, `LevelMapLayout::toroidal_shift`).

import super::water_common::{WaterParams, shore_at, shore_slope};

struct LevelMapUniform {
    // Per level: render-space XZ of the low corner of local texel (0, 0), its texel size in metres, its side
    // in metres (`texels * texel size`). 14 = the `water.level_map.levels` maximum (`MAX_LEVELS`).
    origins: array<vec4<f32>, 14>,
    // (levels, texels, finest m, sea level render-space Y)
    shape: vec4<f32>,
}

struct LevelMapStrip {
    // (level, axis: 0 = X column strip, 1 = Z row strip, start, count) in the level's local texels.
    job: vec4<u32>,
}

struct LevelMapShift {
    // (level, delta x texels, delta z texels, 0): the level's origin moved by delta (`LevelMapLayout::shift`).
    job: vec4<i32>,
}

// Render-space XZ of local texel `texel`'s centre at `level` (a local cell, not yet wrapped).
fn texel_centre(map: LevelMapUniform, level: u32, texel: vec2<u32>) -> vec2<f32> {
    let o = map.origins[level];
    return o.xy + (vec2<f32>(texel) + 0.5) * o.z;
}

// Ground height relative to the sea level at render-space `xz`: the sea's shore field (`shore-sim.md`
// "Today's build": bed = -slope * signed shore distance, clamped to the field's range). The terrain's
// base height replaces it in C2 (`shore-sim.md` C2).
fn level_map_ground(water: WaterParams, shore_tex: texture_2d<f32>, shore_smp: sampler, bed_tex: texture_2d<f32>, xz: vec2<f32>) -> f32 {
    let d = clamp(shore_at(water, shore_tex, shore_smp, xz).x, -water.shore2.x, water.shore2.x);
    return -shore_slope(water, bed_tex, shore_smp, xz) * d;
}

@group(0) @binding(0) var<uniform> map: LevelMapUniform;
@group(0) @binding(1) var<uniform> water: WaterParams;
@group(0) @binding(2) var shore_tex: texture_2d<f32>;
@group(0) @binding(3) var shore_smp: sampler;
@group(0) @binding(4) var bed_tex: texture_2d<f32>;
@group(0) @binding(5) var map_a: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(6) var map_b: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(7) var<uniform> strip: LevelMapStrip;

// Writes the sea's default texel over one dirty strip of one level: weight 0 (the sea's function
// answers), level 0 relative to the sea level, ground from the shore field (else the terrain in C2),
// no body, sea share 1.
@compute @workgroup_size(8, 8, 1)
fn compose_default(@builtin(global_invocation_id) id: vec3<u32>) {
    let level = strip.job.x;
    let axis = strip.job.y;
    let start = strip.job.z;
    let count = strip.job.w;
    let n = u32(map.shape.y);
    if (id.x >= count || id.y >= n) { return; }
    let along = start + id.x;
    var texel: vec2<u32>;
    if (axis == 0u) { texel = vec2<u32>(along, id.y); } else { texel = vec2<u32>(id.y, along); }
    let xz = texel_centre(map, level, texel);
    let ground = level_map_ground(water, shore_tex, shore_smp, bed_tex, xz);
    let cell = vec2<i32>(i32(texel.x), i32(texel.y));
    textureStore(map_a, cell, i32(level), vec4<f32>(0.0, ground, 0.0, 0.0));
    textureStore(map_b, cell, i32(level), vec4<f32>(0.0, 0.0, 0.0, 1.0));
}

@group(0) @binding(8) var<uniform> shift: LevelMapShift;
@group(0) @binding(9) var shift_src_a: texture_2d<f32>;
@group(0) @binding(10) var shift_dst_a: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(11) var shift_src_b: texture_2d<f32>;
@group(0) @binding(12) var shift_dst_b: texture_storage_2d_array<rgba16float, write>;

// Moves a level's stored texels toroidally when its origin moved by `job.yz`: the texel now at `cell`
// is the one from `cell + job.yz` (wrapped), `LevelMapLayout::toroidal_shift` read the other way round.
// `job.x` is the level layer; the sources are a copy of that one layer (a texture cannot be sampled
// and written in one pass). |delta| < texels; a move of a whole side or more refreshes the level whole.
@compute @workgroup_size(8, 8, 1)
fn shift_level(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = i32(textureDimensions(shift_src_a).x);
    let level = shift.job.x;
    if (id.x >= u32(n) || id.y >= u32(n)) { return; }
    let cell = vec2<i32>(i32(id.x), i32(id.y));
    let from_cell = (cell + shift.job.yz + vec2<i32>(n)) % vec2<i32>(n);
    let a = textureLoad(shift_src_a, from_cell, 0);
    let b = textureLoad(shift_src_b, from_cell, 0);
    textureStore(shift_dst_a, cell, level, a);
    textureStore(shift_dst_b, cell, level, b);
}
