/// What a small white body at `at` sends to the eye, `to_eye`: of a lamp at `lamp` (its range in w) of `candela`, as `lamp_light` (`light.rs`)
/// reckons it. No imports: `lamp_light_text` hands it to shaders that are put together from text.
fn lamp_on(lamp: vec4<f32>, candela: vec3<f32>, at: vec3<f32>, to_eye: vec3<f32>) -> vec3<f32> {
    let way = lamp.xyz - at;
    let d2 = dot(way, way);
    let share = d2 / max(lamp.w * lamp.w, 1e-6);
    if (share >= 1.0) { return vec3(0.0); }
    let window = (1.0 - share * share) * (1.0 - share * share);
    let forward = -dot(way, to_eye) / sqrt(max(d2, 1e-8));
    let lobe = 0.51 / (12.566371 * pow(max(1.49 - 1.4 * forward, 1e-3), 1.5));
    return candela * (window / max(d2, 1e-2) * (0.15915494 + 0.25 * lobe));
}
