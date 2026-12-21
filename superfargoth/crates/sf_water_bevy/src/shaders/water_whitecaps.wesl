// sf_water_bevy: whitecaps of the open sea (`whitecaps.rs`; CPU twin `sf_water::whitecaps`), after the FFT. The fold is the
// determinant of the displacement's Jacobian over the long cascades summed (each alone hardly folds; as Crest's `UpdateFoam.compute`
// at 03cad68, MIT, read, not copied), over one tile of the longest cascade (every tile size divides it). A fold under the threshold
// is foam, which fades (Dupuy and Bruneton 2012).

struct Fold {
    // Tile sizes of the cascades (m), longest first.
    sizes: vec4<f32>,
    // How many of them count.
    count: u32,
    // Seconds since the last step; seconds a foam lives.
    dt: f32,
    decay: f32,
    threshold: f32,
    gain: f32,
}

@group(0) @binding(0) var<uniform> fold: Fold;
// (Dx, h, Dz, dDx/dz) and (dh/dx, dh/dz, dDx/dx, dDz/dz) per cascade (`water_fft.wesl`).
@group(0) @binding(1) var displacement: texture_2d_array<f32>;
@group(0) @binding(2) var slopes: texture_2d_array<f32>;
@group(0) @binding(3) var wave_sampler: sampler;
@group(0) @binding(4) var<storage, read_write> held: array<f32>;
// (foam, fold, 0, 0).
@group(0) @binding(5) var next: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn whitecap_fold(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = textureDimensions(next).x;
    if any(id.xy >= vec2(n)) {
        return;
    }
    let x = (vec2<f32>(id.xy) + 0.5) / f32(n) * fold.sizes.x;
    var d = vec3(0.0);
    for (var c = 0u; c < fold.count; c++) {
        let uv = fract(x / fold.sizes[c]);
        d += vec3(textureSampleLevel(slopes, wave_sampler, uv, i32(c), 0.0).zw, textureSampleLevel(displacement, wave_sampler, uv, i32(c), 0.0).w);
    }
    let folds = (1.0 + d.x) * (1.0 + d.y) - d.z * d.z;
    let i = id.y * n + id.x;
    let foam = max(held[i] * exp(-fold.dt / max(fold.decay, 1e-3)), saturate((fold.threshold - folds) * fold.gain));
    held[i] = foam;
    textureStore(next, vec2<i32>(id.xy), 0, vec4(foam, folds, 0.0, 0.0));
}
