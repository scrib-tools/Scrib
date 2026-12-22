/// `v` turned by the unit quaternion `q`.
fn fx_turn(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

/// How far `x` is from each key's time to the next one's, 0 to 1. Mixing the keys one after the other by these runs through them all.
fn fx_ways(times: vec4<f32>, x: f32) -> vec3<f32> {
    return clamp((x - times.xyz) / max(times.yzw - times.xyz, vec3(1e-5)), vec3(0.0), vec3(1.0));
}
