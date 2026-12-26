/// Smooth noise of the tiling texture, 0 to 1; 16 blobs to its side (`noise.rs`).
fn fx_noise(at: vec3<f32>) -> f32 {
    return textureSampleLevel(material_texture_1, material_sampler_1, at / 16.0, 0.0).r;
}

/// How hot a flame is at `p`, in flame heights from its foot; 0 outside. `own`: 0 to 1, another flame for each; `rise`: how far its
/// noise has climbed.
fn fx_flame(p: vec3<f32>, own: f32, rise: f32, calm: f32, fat: f32) -> f32 {
    let up = p.y;
    if (up < 0.0 || up > 1.0) { return 0.0; }
    let s = own * 61.0;
    let sway = vec2(fx_noise(vec3(s, 0.3, up * 1.2 - rise * 0.33)), fx_noise(vec3(s + 3.0, 5.1, up * 1.2 - rise * 0.33))) - 0.5;
    let aside = p.xz - sway * (0.34 * up * up * calm);
    // It swells and thins as it climbs.
    let puff = 0.86 + 0.3 * fx_noise(vec3(s, 9.0, up * 2.2 - rise * 0.8));
    let radius = 0.31 * fat * puff * pow(smoothstep(-0.12, 0.17, up), 0.62) * pow(1.0 - up, 0.62);
    let blobs = vec3(aside.x * 9.0, up * 3.4 - rise, aside.y * 9.0) + s;
    let torn = 0.6 * fx_noise(blobs) + 0.4 * fx_noise(blobs * 2.7 - vec3(0.0, rise * 0.6, 0.0));
    let inside = 1.0 - length(aside) / max(radius, 0.004) + (torn - 0.5) * (0.9 + 2.9 * up) * calm;
    return clamp(inside * 1.5, 0.0, 1.0) * smoothstep(1.0, 0.6, up + (torn - 0.5) * 0.7 * calm);
}
