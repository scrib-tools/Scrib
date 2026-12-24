// The wind in the trees (big-world-rendering.md "Wind"): the one rule for the near trees' meshes and for their pictures.
// Pure functions, no binding: the caller samples the shared field (`sf_wind_bevy::wind`) once per tree, at its foot and as
// high as it is tall, so a tree never tears.

// `sf_bigworld_bevy::wind::TreeWindLook`, field for field.
struct TreeWindLook {
    // x: the top's lean per m/s of wind (share of the height), y: its swing (share of the lean), z: swings a second along
    // the wind, w: across it
    trunk: vec4<f32>,
    // x: a branch's swing per m/s (share of the height), y: a second, z: a leaf card's per m/s, w: a second
    fine: vec4<f32>,
    // x: the wind (m/s) a tree gives way to at most, y: metres per metre of its height at which a tree stands still, z: share
    // of that over which it comes to rest, w: unused
    limit: vec4<f32>,
}

// How one tree is moved.
struct TreeSway {
    // Metres its top is moved, along x and z.
    top: vec2<f32>,
    // The wind's direction along x and z.
    along: vec2<f32>,
    // The wind it feels (m/s) times its height (m).
    power: f32,
    phase: f32,
    height: f32,
}

const TAU: f32 = 6.28318530718;

// How far (m) a tree of `height` metres still moves.
fn tree_wind_reach(look: TreeWindLook, height: f32) -> f32 {
    return look.limit.y * height;
}

// Its own phase, from its turned x axis: the same for its mesh and its picture.
fn tree_phase(x_axis: vec3<f32>) -> f32 {
    return atan2(x_axis.z, x_axis.x);
}

// The sway of a tree `height` metres tall and `away` metres from the camera, in the wind `v` (m/s) at time `t` (s). Every
// frequency is whole cycles per hour, where the time starts again.
fn tree_sway(look: TreeWindLook, v: vec3<f32>, t: f32, phase: f32, height: f32, away: f32) -> TreeSway {
    let speed = length(v.xz);
    let along = v.xz / max(speed, 0.0001);
    let end = tree_wind_reach(look, height);
    let moves = saturate((end - away) / max(end * look.limit.z, 0.001));
    let power = moves * height * look.limit.x * tanh(speed / look.limit.x);
    let lean = look.trunk.x * power;
    let swing = lean * look.trunk.y;
    // tunables: const (the swing across the wind: weaker, and out of step with the one along it)
    let across = 0.5 * swing * sin(TAU * look.trunk.w * t + 1.7 * phase);
    let top = along * (lean + swing * sin(TAU * look.trunk.z * t + phase)) + vec2<f32>(-along.y, along.x) * across;
    return TreeSway(top, along, power, phase, height);
}

// Metres the trunk line is moved where its bend is the share `bend` of the top's; `drop`: how much of the top's way down goes
// with it, so that the tree keeps its length.
fn trunk_move(s: TreeSway, bend: f32, drop: f32) -> vec3<f32> {
    let down = dot(s.top, s.top) / max(2.0 * s.height, 0.01);
    return vec3<f32>(s.top.x * bend, -down * drop, s.top.y * bend);
}

// Metres a point of the tree is moved at the share `h` of its height: quadratic, on the arc.
fn trunk_move_at(s: TreeSway, h: f32) -> vec3<f32> {
    return trunk_move(s, h * h, h * h * h);
}

// Metres its branches and leaves move on top (`sf_bigworld::wind_paint`).
fn crown_move(look: TreeWindLook, s: TreeSway, paint: vec4<f32>, t: f32) -> vec3<f32> {
    let branch = look.fine.x * s.power * paint.x * sin(TAU * (look.fine.y * t + paint.y) + s.phase);
    let leaf = look.fine.z * s.power * paint.z * sin(TAU * (look.fine.w * t + paint.w) + s.phase);
    // Every card its own way, from its phase: the depth-only passes have no normal.
    let turn = TAU * fract(7.0 * paint.w);
    let way = vec3<f32>(0.8 * cos(turn), 0.6, 0.8 * sin(turn));
    return branch * vec3<f32>(0.5 * s.along.x, 1.0, 0.5 * s.along.y) + leaf * way;
}
