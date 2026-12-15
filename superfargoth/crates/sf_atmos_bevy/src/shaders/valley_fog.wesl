// Valley fog (weather/fog.md "Valley fog"): the fog map around the player (start height, density,
// falloff per place, `fog_map.wesl`) and the optical depth of every view ray through it
// (`valley_march.wesl`), shared by their writers and by every reader of the fog: `fog_column`
// (solid and blended surfaces), the sun visibility's weights and the froxels. CPU twin:
// `sf_atmos::valley_fog` (change both together).

// Extinction at altitude `h` over a texel (start altitude, density, falloff).
fn valley_density(t: vec3<f32>, h: f32) -> f32 {
    return t.y * exp(-max(h - t.x, 0.0) / max(t.z, 1.0));
}

// The antiderivative of min(1, e^(-(h - start) / k)), 0 at `start`.
fn valley_sum(x: f32, k: f32) -> f32 {
    return select(k * (1.0 - exp(-x / k)), x, x <= 0.0);
}

// Optical depth of a straight segment of `len` meters from altitude `h0` to `h1` over one texel.
fn valley_segment(t: vec3<f32>, h0: f32, h1: f32, len: f32) -> f32 {
    if t.y <= 0.0 || len <= 0.0 {
        return 0.0;
    }
    let k = max(t.z, 1.0);
    if abs(h1 - h0) < 0.01 * k {
        return valley_density(t, 0.5 * (h0 + h1)) * len;
    }
    return t.y * len * max((valley_sum(h1 - t.x, k) - valley_sum(h0 - t.x, k)) / (h1 - h0), 0.0);
}

// The fog map's texel at render-space `p`; `place`: its corner (x, z) and 1 / its extent (m).
fn valley_texel(fog_map: texture_2d<f32>, samp: sampler, place: vec4<f32>, p: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(fog_map, samp, (p.xz - place.xy) * place.z, 0.0).xyz;
}

// Distance of the far end of slice `s`: quadratic, fine near the camera.
fn valley_slice_end(s: u32, slices: u32, reach: f32) -> f32 {
    let u = f32(s + 1u) / f32(slices);
    return reach * u * u;
}

// The optical depth of the valley fog from the camera to `d` along screen `uv`'s ray; `reach` 0: none.
fn valley_read(volume: texture_3d<f32>, samp: sampler, uv: vec2<f32>, reach: f32, d: f32) -> f32 {
    if reach <= 0.0 || d <= 0.0 {
        return 0.0;
    }
    let n = f32(textureDimensions(volume).z);
    let slice = sqrt(saturate(d / reach)) * n;
    let z = clamp(slice - 0.5, 0.5, n - 0.5) / n;
    return textureSampleLevel(volume, samp, vec3(uv, z), 0.0).x * min(slice, 1.0);
}
