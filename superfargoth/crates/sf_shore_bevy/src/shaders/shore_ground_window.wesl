// The terrain's ground window (layer 3, `shore-sim.md` C3): `sf_shore_bevy` publishes the sand's height change and
// wetness into the terrain's `GroundWindow` textures after its sand step (`ground_window.rs`). Both targets cover the
// same square and the same normalized texel grid as the sand grid, so the pass only resamples:
//   delta (r32float): sand height minus the undisturbed bed, metres;
//   wet   (rgba16float): the sand state (moisture, film, ripple strength, packing).
// The terrain applies the window's fade and its 3 m edge mask (`sf_terrain_bevy` `common.wesl` `ground_window_at`).
// Bindings (group 0): 0 the sand's linear sampler, 1 sand height (r32float), 2 sand state (rgba16float), 3 the scene
// map (rgba32float: x the undisturbed bed, y the signed shore distance; `shore-sim.md` C2).

@group(0) @binding(0) var smp: sampler;
@group(0) @binding(1) var sand_height: texture_2d<f32>;
@group(0) @binding(2) var sand_state: texture_2d<f32>;
@group(0) @binding(3) var scene: texture_2d<f32>;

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
    out.delta = vec4<f32>(select(0.0, d, abs(d) < 1.0e4), 0.0, 0.0, 0.0);
    out.wet = s;
    return out;
}
