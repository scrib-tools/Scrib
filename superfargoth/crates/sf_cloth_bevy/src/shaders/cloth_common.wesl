// sf_cloth_bevy: what the cloth vertex stages share (cloth.md "Drawing"; `ClothWind`, `material.rs`): the uniform of one kind of
// cloth in one size and look, how the mesh's transform hangs it, its wind, and its shape (`sf_cloth::shape`).
// Not bindless: the uniform is material binding 100, the wind buffer 101 (`SF_WIND_BINDING`).
//
// The mesh's own vertex positions are not used: a vertex is its cloth coordinates (u, v, metres off the sheet).

import sf_cloth::shape::{ClothAir, ClothFrame, ClothParams, ClothPoint, cloth_bend, cloth_surface};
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

// `sf_cloth_bevy::tag`: bits 0-15 the seed, 16-23 a simulation slot (0 = none; not read yet).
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

// World position and the sheet's normal.
fn cloth_vertex(cloth: vec3<f32>, place: ClothPlace, air: ClothAir) -> ClothPoint {
    let at = cloth_surface(hung.cloth, cloth_coordinates(cloth), place.frame, air);
    return ClothPoint(place.corner + at.position, at.normal);
}

// `cloth_vertex` without the normal: a third of the work for a vertex on the sheet.
fn cloth_position(cloth: vec3<f32>, place: ClothPlace, air: ClothAir) -> vec3<f32> {
    if cloth.z == 0.0 {
        return place.corner + cloth_bend(hung.cloth, cloth.xy, place.frame, air);
    }
    return cloth_vertex(cloth, place, air).position;
}

// The normal of the side a vertex belongs to: a modelled cloth may have a back of its own.
fn cloth_side(modelled: vec3<f32>, sheet: vec3<f32>) -> vec3<f32> {
    return select(sheet, -sheet, dot(modelled, hung.normal.xyz) < 0.0);
}
