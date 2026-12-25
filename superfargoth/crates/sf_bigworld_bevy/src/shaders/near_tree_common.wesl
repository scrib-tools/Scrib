// The near trees in the wind: what their main and prepass vertex stages share (`TreeWind`, a non-bindless extension of the
// standard material).

import super::tree_wind::{TreeWindLook, crown_move, tree_phase, tree_sway, tree_wind_reach, trunk_move_at};
import sf_wind_bevy::wind::{wind_sample, wind_sample_prev};
import bevy_pbr::render::mesh_view_bindings::view;

struct TreeWindParams {
    look: TreeWindLook,
    // At the model's own size: x: metres the foot is under its origin, y: the height, zw: unused
    tree: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> tree_wind: TreeWindParams;

// Metres a vertex at height `y` of the model `m` is moved at time `t`, in this frame's wind or in the last's.
fn near_move(m: mat4x4<f32>, y: f32, paint: vec4<f32>, t: f32, last: bool) -> vec3<f32> {
    let height = tree_wind.tree.y * length(m[0].xyz);
    let foot = m[3].xyz - m[1].xyz * tree_wind.tree.x;
    // The camera's place in shadow views too.
    let away = distance(view.lod_view_world_position.xyz, foot);
    if away >= tree_wind_reach(tree_wind.look, height) {
        return vec3<f32>(0.0);
    }
    var v: vec3<f32>;
    if last {
        v = wind_sample_prev(foot, height);
    } else {
        v = wind_sample(foot, height);
    }
    let s = tree_sway(tree_wind.look, v, t, tree_phase(m[0].xyz), height, away);
    let h = saturate((y + tree_wind.tree.x) / max(tree_wind.tree.y, 0.001));
    return trunk_move_at(s, h) + crown_move(tree_wind.look, s, paint, t);
}
