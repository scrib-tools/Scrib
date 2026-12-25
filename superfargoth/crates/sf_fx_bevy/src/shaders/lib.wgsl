/// `v` turned by the unit quaternion `q`.
fn fx_turn(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

/// How far `x` is from each key's time to the next one's, 0 to 1. Mixing the keys one after the other by these runs through them all.
fn fx_ways(times: vec4<f32>, x: f32) -> vec3<f32> {
    return clamp((x - times.xyz) / max(times.yzw - times.xyz, vec3(1e-5)), vec3(0.0), vec3(1.0));
}

/// How far has come what left with the velocity `v` after `t` seconds, and its velocity then: `a` pulls at it
/// steadily, the air `air` (its velocity, its drag) takes it along.
fn fx_flown(v: vec3<f32>, a: vec3<f32>, air: vec4<f32>, t: f32) -> mat2x3<f32> {
    // Under a small drag the exact form divides two tiny numbers.
    if (air.w * t < 1e-2) {
        return mat2x3(v * t + 0.5 * a * t * t, v + a * t);
    }
    let end = air.xyz + a / air.w;
    let left = exp(-air.w * t);
    return mat2x3(end * t + (v - end) * (1.0 - left) / air.w, end + (v - end) * left);
}
