// Octahedral impostors: bindings and the vertex logic shared by the main
// and prepass shaders. The view mapping is `octa.wesl`. Spec:
// docs/specs/far-field.md.
//
// Mesh: four vertices per instance. @location(0) the capture sphere's
// center (node space), @location(1) the corner in [-1, 1]², @location(2)
// (radius × scale, yaw, atlas layer, 0).

import super::octa::{AtlasLayer, ImpostorSample, blend_frames, frame_basis, frame_uv, rotate_y, sample_blend};
import bevy_pbr::render::{mesh_functions, mesh_view_bindings::view};

struct ImpostorParams {
    // x: frames per side, y: mode (0 hemi, 1 full), z: frame texels, w: unused
    grid: vec4<u32>,
    // rgb: debug tint (white = none), a: alpha cutoff
    tint: vec4<f32>,
    // the far shadow map: (min x, min z, 1 / extent, base height); extent 0 = none
    far: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: ImpostorParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var albedo_atlas: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var atlas_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var normal_depth_atlas: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var far_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var far_sampler: sampler;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) center: vec3<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) data: vec4<f32>,
}

struct Impostor {
    world_position: vec3<f32>,
    // Per frame: uv in [0, 1]² of that frame.
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    weights: vec3<f32>,
    // Per frame: i + j * n.
    frames: vec3<u32>,
    layer: u32,
    yaw: f32,
}

// Builds the camera-facing quad and the three frames to blend.
fn impostor_vertex(v: Vertex) -> Impostor {
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let center = (world_from_local * vec4<f32>(v.center, 1.0)).xyz;
    let radius = v.data.x;
    let yaw = v.data.y;
    let n = params.grid.x;
    let mode = params.grid.y;

    // Toward the viewer: from the camera position, or the view's +Z for
    // orthographic (shadow) views.
    let ortho = view.clip_from_view[3].w == 1.0;
    let to_cam = view.world_position - center;
    let dir = select(normalize(to_cam), normalize(view.world_from_view[2].xyz), ortho);
    let quad = frame_basis(dir);
    var out: Impostor;
    out.world_position = center + (quad[0] * v.corner.x + quad[1] * v.corner.y) * radius;

    // Model space: undo the instance's yaw.
    let dm = rotate_y(dir, -yaw);
    let q = rotate_y(out.world_position - center, -yaw) / radius;

    let blend = blend_frames(mode, n, dm);
    out.weights = blend.weights;
    out.uv0 = frame_uv(mode, n, blend.a, q, dm);
    out.uv1 = frame_uv(mode, n, blend.b, q, dm);
    out.uv2 = frame_uv(mode, n, blend.c, q, dm);
    out.frames = vec3<u32>(blend.a.x + blend.a.y * n, blend.b.x + blend.b.y * n, blend.c.x + blend.c.y * n);
    out.layer = u32(v.data.z + 0.5);
    out.yaw = yaw;
    return out;
}

fn impostor_sample(uv0: vec2<f32>, uv1: vec2<f32>, uv2: vec2<f32>, weights: vec3<f32>, frames: vec3<u32>, layer: u32) -> ImpostorSample {
    let at = AtlasLayer(params.grid.x, params.grid.z, layer);
    return sample_blend(albedo_atlas, normal_depth_atlas, atlas_sampler, at, uv0, uv1, uv2, weights, frames);
}
