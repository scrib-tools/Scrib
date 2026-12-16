fn spray_hash(p: vec2<f32>) -> f32 {
    return to_float01(pcg_hash(bitcast<u32>(i32(p.x)) ^ pcg_hash(bitcast<u32>(i32(p.y)))));
}

/// Value noise, 0 to 1.
fn spray_noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let w = f * f * (3.0 - 2.0 * f);
    let low = mix(spray_hash(cell), spray_hash(cell + vec2(1.0, 0.0)), w.x);
    let high = mix(spray_hash(cell + vec2(0.0, 1.0)), spray_hash(cell + vec2(1.0, 1.0)), w.x);
    return mix(low, high, w.y);
}
