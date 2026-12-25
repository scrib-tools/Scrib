// sf_cloth_bevy: what the cloth vertex stages share (cloth.md "Drawing"; `ClothWind`, `material.rs`): the uniform of one kind of
// cloth in one size and look, how the mesh's transform hangs it, its wind, and its shape (`sf_cloth::shape`).
// Not bindless: the uniform is material binding 100, the wind buffer 101 (`SF_WIND_BINDING`), the near cloths' 102.
//
// The mesh's own vertex positions are not used: a vertex is its cloth coordinates (u, v, metres off the sheet).

import sf_cloth::shape::{CLOTH_NORMAL_STEP, ClothAir, ClothFrame, ClothParams, ClothPatch, ClothPoint, cloth_bend, cloth_off_sheet, cloth_patch};
import sf_wind_bevy::wind::{wind_sample, wind_sample_prev};

struct ClothHung {
    cloth: ClothParams,
    // The sheet in the mesh's own space: its corner (u, v) = (0, 0); w: metres per unit of the mesh (the uniform scale).
    corner: vec4<f32>,
    // Its unit axes; w unused.
    across: vec4<f32>,
    down: vec4<f32>,
    normal: vec4<f32>,
    // Where on the cloth the wind is read (u, v), at which height above the ground (m), how strongly it answers.
    hold: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> hung: ClothHung;

// How the transform hangs the flat sheet in the world. Its scale is already in the cloth's size.
struct ClothPlace {
    corner: vec3<f32>,
    frame: ClothFrame,
}

fn cloth_place(world_from_local: mat4x4<f32>) -> ClothPlace {
    var place: ClothPlace;
    place.corner = (world_from_local * vec4<f32>(hung.corner.xyz, 1.0)).xyz;
    place.frame.across = normalize((world_from_local * vec4<f32>(hung.across.xyz, 0.0)).xyz);
    place.frame.down = normalize((world_from_local * vec4<f32>(hung.down.xyz, 0.0)).xyz);
    place.frame.normal = normalize((world_from_local * vec4<f32>(hung.normal.xyz, 0.0)).xyz);
    return place;
}

// `sf_cloth_bevy::tag`: bits 0-15 the seed, 16-23 a simulation slot (0 = none).
fn cloth_seed(tag: u32) -> f32 {
    return f32(tag & 0xffffu) / 65536.0;
}

// One wind for the whole cloth, at what holds it: read per vertex it would pull the cloth apart.
fn cloth_held_at(place: ClothPlace) -> vec3<f32> {
    let size = hung.cloth.size.xy;
    return place.corner + place.frame.across * (hung.hold.x * size.x) + place.frame.down * (hung.hold.y * size.y);
}

fn cloth_air_now(place: ClothPlace, tag: u32, time: f32) -> ClothAir {
    return ClothAir(wind_sample(cloth_held_at(place), hung.hold.z), hung.hold.w, time, cloth_seed(tag));
}

// Last frame's wind; `place` from last frame's transform, `time` last frame's.
fn cloth_air_then(place: ClothPlace, tag: u32, time: f32) -> ClothAir {
    return ClothAir(wind_sample_prev(cloth_held_at(place), hung.hold.z), hung.hold.w, time, cloth_seed(tag));
}

fn cloth_coordinates(cloth: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(cloth.xy, cloth.z * hung.corner.w);
}

// The near cloths (`near.rs`), each: points across and down, the weight now, last frame's; the points now, metres from the corner in world
// axes, row by row; last frame's.
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<storage, read> cloth_slots: array<vec4<f32>>;
const CLOTH_SLOT_POINTS: u32 = 256u;

// A cloth's simulation in one frame. Weight 0: there is none.
struct ClothNear {
    first: u32,
    points: vec2<i32>,
    weight: f32,
}

fn cloth_near(tag: u32, then: u32) -> ClothNear {
    let slot = (tag >> 16u) & 0xffu;
    if slot == 0u {
        return ClothNear(0u, vec2<i32>(0, 0), 0.0);
    }
    let head = (slot - 1u) * (1u + 2u * CLOTH_SLOT_POINTS);
    let has = cloth_slots[head];
    return ClothNear(head + 1u + then * CLOTH_SLOT_POINTS, vec2<i32>(has.xy), select(has.z, has.w, then == 1u));
}

fn cloth_near_now(tag: u32) -> ClothNear {
    return cloth_near(tag, 0u);
}

fn cloth_near_then(tag: u32) -> ClothNear {
    return cloth_near(tag, 1u);
}

// A point beyond an edge goes on straight: its share goes to the last two.
fn cloth_inside(w: vec4<f32>, first: bool, last: bool) -> vec4<f32> {
    var out = w;
    if first {
        out = vec4<f32>(0.0, w.y + 2.0 * w.x, w.z - w.x, w.w);
    }
    if last {
        out = vec4<f32>(out.x, out.y - w.w, out.z + 2.0 * w.w, 0.0);
    }
    return out;
}

// The simulated sheet through its points, smooth in place and slope (Catmull-Rom): straight lines between them would show the grid in the
// light.
fn cloth_swung(near: ClothNear, uv: vec2<f32>) -> ClothPatch {
    let cells = near.points - 1;
    let place = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(cells);
    let cell = min(vec2<i32>(place), cells - 1);
    let t = place - vec2<f32>(cell);
    let first = cell == vec2<i32>(0);
    let last = cell == cells - 1;
    var share: array<vec4<f32>, 2>;
    var slope: array<vec4<f32>, 2>;
    for (var axis = 0; axis < 2; axis++) {
        let x = t[axis];
        let w = 0.5 * vec4<f32>(((2.0 - x) * x - 1.0) * x, (3.0 * x - 5.0) * x * x + 2.0, ((4.0 - 3.0 * x) * x + 1.0) * x, (x - 1.0) * x * x);
        let d = 0.5 * vec4<f32>((4.0 - 3.0 * x) * x - 1.0, (9.0 * x - 10.0) * x, (8.0 - 9.0 * x) * x + 1.0, (3.0 * x - 2.0) * x);
        share[axis] = cloth_inside(w, first[axis], last[axis]);
        slope[axis] = cloth_inside(d, first[axis], last[axis]);
    }
    var out = ClothPatch(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    for (var j = 0; j < 4; j++) {
        var row = vec3<f32>(0.0);
        var along = vec3<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            let at = clamp(cell + vec2<i32>(i, j) - 1, vec2<i32>(0), cells);
            let point = cloth_slots[near.first + u32(at.y * near.points.x + at.x)].xyz;
            row += point * share[0][i];
            along += point * slope[0][i];
        }
        out.here += row * share[1][j];
        out.across += along * share[1][j];
        out.down += row * slope[1][j];
    }
    out.across *= f32(cells.x) * CLOTH_NORMAL_STEP;
    out.down *= f32(cells.y) * CLOTH_NORMAL_STEP;
    return out;
}

// World position and the sheet's normal: the bend, the simulation, or the way from one to the other.
fn cloth_vertex(cloth: vec3<f32>, place: ClothPlace, air: ClothAir, near: ClothNear) -> ClothPoint {
    var sheet: ClothPatch;
    if near.weight < 1.0 {
        sheet = cloth_patch(hung.cloth, cloth.xy, place.frame, air);
    }
    if near.weight > 0.0 {
        let swung = cloth_swung(near, cloth.xy);
        let w = near.weight;
        sheet = ClothPatch(mix(sheet.here, swung.here, w), mix(sheet.across, swung.across, w), mix(sheet.down, swung.down, w));
    }
    let at = cloth_off_sheet(sheet, cloth_coordinates(cloth).z, place.frame);
    return ClothPoint(place.corner + at.position, at.normal);
}

// `cloth_vertex` without the normal: a third of the work for a vertex on the sheet.
fn cloth_position(cloth: vec3<f32>, place: ClothPlace, air: ClothAir, near: ClothNear) -> vec3<f32> {
    if cloth.z != 0.0 || near.weight >= 1.0 {
        return cloth_vertex(cloth, place, air, near).position;
    }
    let bent = cloth_bend(hung.cloth, cloth.xy, place.frame, air);
    if near.weight > 0.0 {
        return place.corner + mix(bent, cloth_swung(near, cloth.xy).here, near.weight);
    }
    return place.corner + bent;
}

// The normal of the side a vertex belongs to: a modelled cloth may have a back of its own.
fn cloth_side(modelled: vec3<f32>, sheet: vec3<f32>) -> vec3<f32> {
    return select(sheet, -sheet, dot(modelled, hung.normal.xyz) < 0.0);
}
