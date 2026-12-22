// The 16-byte tree instance (`sf_bigworld::PackedInstance`): pure functions, no import and no binding, plain WGSL. The CPU
// packs in f64 (`sf_bigworld/src/instance.rs` holds the format); `sf_bigworld_bevy/tests/canopy_twin.rs` compares the two
// on a device. A change there is a change here.

struct TreeInstance {
    /// x and z from the tile's lowest corner, y between `y_min` and `y_max`, metres.
    pos: vec3<f32>,
    /// Radians about its up axis.
    yaw: f32,
    up: vec3<f32>,
    scale: f32,
    species: u32,
    seed: u32,
    flags: u32,
}

fn unpack_instance(w: vec4<u32>, tile_m: f32, y_min: f32, y_max: f32) -> TreeInstance {
    var out: TreeInstance;
    let q = vec3<f32>(f32(w.x & 0xffffu), f32(w.y & 0xffffu), f32(w.x >> 16u)) / 65535.0;
    out.pos = vec3<f32>(q.x * tile_m, clamp((1.0 - q.y) * y_min + q.y * y_max, y_min, y_max), q.z * tile_m);
    out.yaw = f32((w.y >> 16u) & 0xffu) * (6.283185307179586 / 256.0);
    out.scale = 0.25 * exp2(f32(w.y >> 24u) * (4.0 / 255.0));
    out.up = unpack_up((w.w >> 16u) & 0xffu, w.w >> 24u);
    out.species = w.z & 0xffffu;
    out.seed = w.z >> 16u;
    out.flags = w.w & 0xffffu;
    return out;
}

/// Octahedral with +y as the pole; (127, 127) is +y exactly.
fn unpack_up(u: u32, v: u32) -> vec3<f32> {
    let p = (vec2<f32>(f32(u), f32(v)) - 127.0) / 127.0;
    let y = 1.0 - abs(p.x) - abs(p.y);
    let folded = (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    let xz = select(p, folded, y < 0.0);
    return normalize(vec3<f32>(xz.x, y, xz.y));
}

/// A tree's turn as a quaternion: about +y by `yaw`, then +y leans to `up` the shortest way
/// (`Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(yaw)`). Upside down has no shortest way: `up` must not be -y.
fn tree_turn(up: vec3<f32>, yaw: f32) -> vec4<f32> {
    let lean = normalize(vec3<f32>(up.z, -up.x, 1.0 + up.y));
    let s = sin(0.5 * yaw);
    let c = cos(0.5 * yaw);
    return vec4<f32>(c * lean.x - s * lean.y, s * lean.z, c * lean.y + s * lean.x, c * lean.z);
}

/// `v` turned by the unit quaternion `q`.
fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

/// `v` turned back.
fn turned_back(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return turned(vec4<f32>(-q.xyz, q.w), v);
}
