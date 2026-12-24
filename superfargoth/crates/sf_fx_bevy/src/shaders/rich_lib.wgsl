/// Two random numbers, 0 to 1, of a grid point (a hash of whole numbers: the same on every card).
fn fx_grid(at: vec2<i32>, seed: u32) -> vec2<f32> {
    var h = (bitcast<u32>(at.x) * 2654435761u) ^ (bitcast<u32>(at.y) * 2246822519u + seed);
    h = (h ^ (h >> 15u)) * 739982445u;
    h = (h ^ (h >> 12u)) * 695872825u;
    h ^= h >> 15u;
    return vec2(f32(h & 0xffffu), f32(h >> 16u)) / 65535.0;
}

/// Two smooth fields over the plane, 0 to 1, a blob to each unit.
fn fx_blobs(at: vec2<f32>, seed: u32) -> vec2<f32> {
    let cell = vec2<i32>(floor(at));
    let in_cell = at - floor(at);
    let way = in_cell * in_cell * (3.0 - 2.0 * in_cell);
    let below = mix(fx_grid(cell, seed), fx_grid(cell + vec2(1, 0), seed), way.x);
    let above = mix(fx_grid(cell + vec2(0, 1), seed), fx_grid(cell + vec2(1, 1), seed), way.x);
    return mix(below, above, way.y);
}
