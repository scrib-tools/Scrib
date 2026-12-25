// sf_water_bevy: the light through a wave's crest (`crest_light.rs`; storm-sea.md slice 7). Ported from Crest's "Approximate
// subsurface scattering" (`OceanEmission.hlsl` at 03cad68, MIT): toward the sun, by how pinched the water is, less looking down.
// Ours: only over the sea's level, against the sea's own height, and nothing on flat water.
// `slots`: (strength; 1 / the height of a full crest, 1/m; 1 / the pinch of a breaking crest; how narrow round the sun, 0 = off).

// How much of a crest this is, 0-1, by the surface's fold (1 = flat) and its height over the sea's level, m.
fn crest_share(slots: vec4<f32>, fold: f32, height: f32) -> f32 {
    return saturate((1.0 - fold) * slots.z) * saturate(height * slots.y);
}

// The share of the sun's irradiance a full crest sends to the eye. `to_eye`, `to_light`: unit. (1 / pi: Unity's light, which
// Crest's strength is meant for, is already divided by it.)
fn crest_toward(slots: vec4<f32>, to_eye: vec3<f32>, to_light: vec3<f32>) -> f32 {
    let toward = pow(max(dot(to_light, -to_eye), 0.0), slots.w);
    return slots.x * toward * (1.0 - to_eye.y * to_eye.y) / 3.14159265;
}
