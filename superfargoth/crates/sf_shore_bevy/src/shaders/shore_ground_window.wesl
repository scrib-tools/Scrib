// The terrain's ground window (layer 3, `shore-sim.md` C3): `sf_shore_bevy` publishes the sand's height change and
// wetness into the terrain's `GroundWindow` textures after its sand step (`ground_window.rs`). Both targets cover the
// same square and the same normalized texel grid as the sand grid, so the pass only resamples:
//   delta (rg32float): sand height minus the undisturbed bed, and the depth of the water on the sand, metres;
//   wet   (rgba16float): the sand state (moisture, film, ripple strength, packing).
// The terrain applies the window's fade and its 3 m edge mask (`sf_terrain_bevy` `common.wesl` `ground_window_at`).
// Bindings (group 0): 0 the sand's linear sampler, 1 sand height (r32float), 2 sand state (rgba16float), 3 the scene
// map (rgba32float: x the undisturbed bed, y the signed shore distance; `shore-sim.md` C2), 4 the water's surface
// (rg32float: level, depth; the solver's finest mip).

import package::shaders::shore_common::sample_smooth;

@group(0) @binding(0) var smp: sampler;
@group(0) @binding(1) var sand_height: texture_2d<f32>;
@group(0) @binding(2) var sand_state: texture_2d<f32>;
@group(0) @binding(3) var scene: texture_2d<f32>;
@group(0) @binding(4) var surface: texture_2d<f32>;

// The depth of the water over sand `h` high (Swash `materials/sand.wgsl` `water_light` at 339d120): the drawn surface
// (B-spline, as the water draws it) over the sand, none where the water is thinner than a film.
fn water_over(uv: vec2<f32>, h: f32) -> f32 {
    let s = sample_smooth(surface, smp, uv).xy;
    let d = max(s.x - h, 0.0) * smoothstep(0.0005, 0.004, s.y);
    return select(0.0, d, d < 1.0e4);
}

struct PublishOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn publish_vs(@builtin(vertex_index) i: u32) -> PublishOut {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var out: PublishOut;
    out.position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

struct PublishTargets {
    @location(0) delta: vec4<f32>,
    @location(1) wet: vec4<f32>,
}

@fragment
fn publish_fs(in: PublishOut) -> PublishTargets {
    let h = textureSampleLevel(sand_height, smp, in.uv, 0.0).x;
    let bed = textureSampleLevel(scene, smp, in.uv, 0.0).x;
    let s = textureSampleLevel(sand_state, smp, in.uv, 0.0);
    let d = h - bed;
    var out: PublishTargets;
    out.delta = vec4<f32>(select(0.0, d, abs(d) < 1.0e4), water_over(in.uv, h), 0.0, 0.0);
    out.wet = s;
    return out;
}
