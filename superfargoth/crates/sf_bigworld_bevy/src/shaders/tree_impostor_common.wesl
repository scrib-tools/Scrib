// Tree impostors (big-world-rendering.md "Tiers", T1): bindings, vertex logic and sampling shared by the main pass and the
// prepass. A slot of the instance batch draws one cluster of cards; its trees are 16-byte instances in `trees`.
//
// Mesh (`cluster_mesh`): four vertices per card. POSITION is the cluster's box for culling and not read here, @location(0)
// the corner in [-1, 1]^2, @location(1).x the card's number in the cluster.

import super::canopy_math::{canopy_fade_in_level, canopy_keep, canopy_rank};
import super::packed_instance::{tree_turn, turned, turned_back, unpack_instance};
import super::tree_wind::{TreeWindLook, tree_phase, tree_sway, tree_wind_reach, trunk_move};
@if(TREE_WIND)
import sf_wind_bevy::wind::{wind_sample, wind_sample_prev};
import sf_lod_bevy::shaders::octa::{AtlasLayer, ImpostorSample, blend_frames, frame_basis, frame_uv, sample_blend};
import bevy_pbr::render::{mesh_functions, mesh_view_bindings::view, view_transformations::position_world_to_clip};

struct TreeImpostorParams {
    // x: frames per side, y: mode (0 hemi, 1 full), z: frame texels, w: 1 = the pictures' own colour without light (tests)
    atlas: vec4<u32>,
    // x: entries of `trees` per cluster (its header and its trees), yzw: unused
    pool: vec4<u32>,
    // x: edge of a tile (m), y: alpha cutoff, z: 1 = lit as the meshes are, w: unused
    look: vec4<f32>,
    // Metres from the camera. x, y: the trees leave for the far forest between them. z: how far a mesh reaches per metre of
    // the tree's height (0: no meshes), w: how far the meshes may lag the camera
    reach: vec4<f32>,
    // x: share of the mesh's reach over which a card comes in under it, y: metres within which no mesh is missing, zw: unused
    fade: vec4<f32>,
    // Read under TREE_WIND only, as the near trees' (`near_tree_common.wesl`).
    wind: TreeWindLook,
}

struct Species {
    // At scale 1: height of the pictured sphere's centre over the foot, its radius (0: not drawn), the tree's height, 0.
    shape: vec4<f32>,
    // The near trees' materials: roughness, reflectance, share of light through it, thickness (m).
    leaf: vec4<f32>,
    bark: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: TreeImpostorParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> species: array<Species>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var albedo_atlas: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var atlas_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var normal_depth_atlas: texture_2d_array<f32>;
// Clusters of a header (lowest and highest foot of the tile over the box's centre as f32 bits, tree count, 0) and its trees.
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<storage, read> trees: array<vec4<u32>>;
// `sf_lod::shade`: read under CROWN_SHADE only.
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var shade_atlas: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var shade_sampler: sampler;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) corner: vec2<f32>,
    @location(1) card: vec2<f32>,
}

struct Card {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) uv01: vec4<f32>,
    @location(2) uv2: vec2<f32>,
    @location(3) @interpolate(flat) weights: vec3<f32>,
    // Per frame: i + j * n.
    @location(4) @interpolate(flat) frames: vec3<u32>,
    // The atlas layer (= species), the instance.
    @location(5) @interpolate(flat) layer_instance: vec2<u32>,
    // Model to world.
    @location(6) @interpolate(flat) turn: vec4<f32>,
    // `canopy_fade_in_level`.
    @location(7) @interpolate(flat) level: i32,
    // Metres from where the tree's own motion has this point now to where it had it last frame.
@if(TREE_WIND && MOTION_VECTOR_PREPASS && PREPASS_PIPELINE)
    @location(8) moved: vec3<f32>,
}

// Metres the wind moves a point `up` metres over the foot of a tree, at time `t`: linear in the height, so a card stays flat
// and the foot stays. It is a mesh's move at the foot and at the top, and up to a quarter of the lean off between them.
@if(TREE_WIND)
fn card_move(v: vec3<f32>, t: f32, phase: f32, height: f32, away: f32, up: f32) -> vec3<f32> {
    let share = up / max(height, 0.001);
    return trunk_move(tree_sway(params.wind, v, t, phase, height, away), share, share);
}

// The camera-facing card of one tree, or four corners in one point: nothing is rasterised. Both passes run exactly this, so
// the main pass can test depth-equal. `times`: this frame's and the last one's (s), for the wind.
fn card_vertex(v: Vertex, times: vec2<f32>) -> Card {
    var out: Card;
    out.position = vec4<f32>(0.0, 0.0, 0.0, 1.0);

    let cluster = mesh_functions::get_tag(v.instance_index) * params.pool.x;
    let index = u32(v.card.x + 0.5);
    let header = trees[cluster];
    if index >= header.z {
        return out;
    }
    let tile_m = params.look.x;
    let tree = unpack_instance(trees[cluster + 1u + index], tile_m, bitcast<f32>(header.x), bitcast<f32>(header.y));
    if tree.species >= arrayLength(&species) {
        return out;
    }
    let shape = species[tree.species].shape;
    let middle = mesh_functions::get_world_from_local(v.instance_index)[3].xyz;
    let foot = middle + tree.pos - vec3<f32>(0.5 * tile_m, 0.0, 0.5 * tile_m);
    let away = distance(view.world_position, foot);
    let mesh_end = min(params.reach.z * shape.z * tree.scale, params.fade.y);
    out.level = canopy_fade_in_level(away, mesh_end, params.fade.x, params.reach.w);
    if shape.y <= 0.0 || out.level <= -16 || canopy_rank(tree.seed) >= canopy_keep(away, params.reach.x, params.reach.y) {
        return out;
    }

    let turn = tree_turn(tree.up, tree.yaw);
    let center = foot + turned(turn, vec3<f32>(0.0, shape.x * tree.scale, 0.0));
    let radius = shape.y * tree.scale;
    // Toward the camera, or an orthographic view's +Z.
    let ortho = view.clip_from_view[3].w == 1.0;
    let dir = select(normalize(view.world_position - center), normalize(view.world_from_view[2].xyz), ortho);
    let quad = frame_basis(dir);
    let world = center + (quad[0] * v.corner.x + quad[1] * v.corner.y) * radius;
    var moved = vec3<f32>(0.0);
@if(TREE_WIND) {
    let height = shape.z * tree.scale;
    if away < tree_wind_reach(params.wind, height) {
        let phase = tree_phase(turned(turn, vec3<f32>(1.0, 0.0, 0.0)));
        let up = world.y - foot.y;
        moved = card_move(wind_sample(foot, height), times.x, phase, height, away, up);
@if(MOTION_VECTOR_PREPASS && PREPASS_PIPELINE)
        out.moved = card_move(wind_sample_prev(foot, height), times.y, phase, height, away, up) - moved;
    }
}

    let n = params.atlas.x;
    let mode = params.atlas.y;
    let dm = turned_back(turn, dir);
    let q = turned_back(turn, world - center) / radius;
    let blend = blend_frames(mode, n, dm);
    out.position = position_world_to_clip(world + moved);
    out.world_position = vec4<f32>(world + moved, 1.0);
    out.uv01 = vec4<f32>(frame_uv(mode, n, blend.a, q, dm), frame_uv(mode, n, blend.b, q, dm));
    out.uv2 = frame_uv(mode, n, blend.c, q, dm);
    out.weights = blend.weights;
    out.frames = vec3<u32>(blend.a.x + blend.a.y * n, blend.b.x + blend.b.y * n, blend.c.x + blend.c.y * n);
    out.layer_instance = vec2<u32>(tree.species, v.instance_index);
    out.turn = turn;
    return out;
}

fn card_sample(in: Card) -> ImpostorSample {
    let at = AtlasLayer(params.atlas.x, params.atlas.z, in.layer_instance.x);
    var s = sample_blend(albedo_atlas, normal_depth_atlas, atlas_sampler, at, in.uv01.xy, in.uv01.zw, in.uv2, in.weights, in.frames);
    s.normal = turned(in.turn, s.normal);
    return s;
}

// Copied from `bevy_pbr::render::pbr_functions` (`DITHER_THRESHOLD_MAP`, `visibility_range_dither`), which compiles only for
// meshes with a `VisibilityRange`: 4x4 ordered dither, https://en.wikipedia.org/wiki/Ordered_dithering#Threshold_map
// tunables: const (the 4x4 Bayer matrix)
const DITHER_THRESHOLD_MAP: vec4<u32> = vec4<u32>(0x0a020800u, 0x060e040cu, 0x09010b03u, 0x050d070fu);

// Whether this pixel of the card is not there: still the mesh's (`level`), or not the tree.
fn card_hole(position: vec4<f32>, level: i32, alpha: f32) -> bool {
    let coords = vec2<u32>(floor(position.xy)) % 4u;
    let threshold = i32((DITHER_THRESHOLD_MAP[coords.y] >> (coords.x * 8u)) & 0xffu);
    return (level < 0 && 1 + level + threshold <= 0) || alpha < params.look.y;
}
