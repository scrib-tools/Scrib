// The valley fog's optical depth along every fog tile's ray (weather/fog.md "Valley fog"), from the
// camera to each slice's end: no scene depth, no jitter and no light, so solid and blended surfaces,
// the sun visibility and the clouds read one column at their own distance (`valley_read`). CPU twin:
// `sf_atmos::valley_fog::column`.

import super::valley_fog::{valley_texel, valley_segment, valley_slice_end};

// Field order is the layout: it matches `ValleyMarchUniform` (fog_map.rs).
struct ValleyMarch {
    world_from_clip: mat4x4<f32>,
    camera: vec3<f32>,
    // The camera's altitude.
    h_cam: f32,
    up: vec3<f32>,
    reach: f32,
    // The fog map's corner (x, z), 1 / its extent.
    place: vec4<f32>,
};

// Segments per slice, as `valley_fog_tests.rs` marches.
const STEPS: u32 = 2u; // tunables: const (the march's quadrature, checked against a fine one)

@group(0) @binding(0) var<uniform> vm: ValleyMarch;
@group(0) @binding(1) var fog_map: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var depth_out: texture_storage_3d<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(depth_out);
    if any(id.xy >= size.xy) {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size.xy);
    let clip = vm.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let rd = normalize(clip.xyz / clip.w - vm.camera);
    let mu = dot(rd, vm.up);
    var tau = 0.0;
    var start = 0.0;
    for (var s = 0u; s < size.z; s += 1u) {
        let len = (valley_slice_end(s, size.z, vm.reach) - start) / f32(STEPS);
        for (var i = 0u; i < STEPS; i += 1u) {
            let end = start + len;
            let t = valley_texel(fog_map, linear_sampler, vm.place, vm.camera + rd * (0.5 * (start + end)));
            tau += valley_segment(t, vm.h_cam + mu * start, vm.h_cam + mu * end, len);
            start = end;
        }
        textureStore(depth_out, vec3<i32>(vec3(id.xy, s)), vec4(tau, 0.0, 0.0, 0.0));
    }
}
