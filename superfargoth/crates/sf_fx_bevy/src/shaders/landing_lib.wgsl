/// The place, from the anchor, that the map (its rows `x`, `y`, `z`: anchor to clip, orthographic) shows at `clip`.
fn fx_unland(x: vec4<f32>, y: vec4<f32>, z: vec4<f32>, clip: vec3<f32>) -> vec3<f32> {
    return x.xyz * ((clip.x - x.w) / dot(x.xyz, x.xyz)) + y.xyz * ((clip.y - y.w) / dot(y.xyz, y.xyz)) + z.xyz * ((clip.z - z.w) / dot(z.xyz, z.xyz));
}

/// The middle of `texel` in clip space.
fn fx_land_clip(texel: vec2<i32>, edge: f32) -> vec2<f32> {
    return ((vec2<f32>(texel) + 0.5) / edge * 2.0 - 1.0) * vec2(1.0, -1.0);
}

/// A way to within `angle` of `n`, as many to each part of the cap.
fn fx_about(n: vec3<f32>, angle: f32, u: f32, v: f32) -> vec3<f32> {
    let up = mix(1.0, cos(angle), u);
    let side = normalize(cross(n, select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.7)));
    let aside = 6.2831853 * v;
    return n * up + (side * cos(aside) + cross(n, side) * sin(aside)) * sqrt(max(1.0 - up * up, 0.0));
}
