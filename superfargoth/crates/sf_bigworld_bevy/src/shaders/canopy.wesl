// The far forest on the ground's surface (big-world-rendering.md "T2 in the terrain"): the two calls the terrain makes
// under `CANOPY`. The bindings and the parameter slots are the terrain's (`CanopyLayer`); what is in them is ours
// (`sf_bigworld_bevy`'s `CanopyPlugin`, `slots`).
//
// Cover: two array layers a clipmap level, (cover, cover * height m, cover * rho, valid) and (cover * albedo, -). A cell
// not measured yet is all zeros, so linear filtering stays weighted by `valid`.
// Crowns: (height, uniform over 0..1; normal x and z as 0.5 + 0.5 n; tint), periodic.

import super::canopy_math::{
    canopy_crown_weight, canopy_edge_weight, canopy_footprint_weight, canopy_keep, canopy_light, canopy_mask, canopy_raise,
    canopy_tau, canopy_view_cover,
};
import sf_terrain_bevy::shaders::common::{
    MIN_LOD, P_CANOPY, P_MORPH, camera_position, canopy_cover, canopy_crowns, layer_sampler, pf,
};
import sf_terrain_bevy::shaders::surface::TerrainSurface;
import bevy_pbr::render::mesh_view_bindings::{lights, view};

// Slots, from P_CANOPY (`sf_bigworld_bevy` `slots`).
const S_LEVELS: u32 = 0u; // x levels, y 1 / cells a side, z edge fade (cells), w lift scale
const S_CROWN: u32 = 1u;  // x keep start (m), y keep end (m), z mean crown (m), w 1 / crown texture's edge (1/m)
const S_LOOK: u32 = 2u;   // xy crown texture's offset, z roughness, w tint
const S_SHADE: u32 = 3u;  // x strength, y floor, z hotspot (rad), w finest cell (m)
const S_LEVEL: u32 = 4u;  // a level: x 1 / its width (1/m), yz its offset, w its reach (m)

fn slot(i: u32) -> vec4<f32> {
    return pf(P_CANOPY + i);
}

struct Canopy {
    /// Cover, cover * height, cover * rho, valid.
    stand: vec4<f32>,
    /// Cover * albedo.
    albedo: vec3<f32>,
}

/// The forest at render XZ `xz` for a sample `spacing` metres wide: the finest level that has it, the next coarser one
/// where it ends, is not measured yet or is finer than the sample.
fn canopy_at(xz: vec2<f32>, spacing: f32, with_albedo: bool) -> Canopy {
    let head = slot(S_LEVELS);
    let levels = u32(head.x);
    let finest = slot(S_SHADE).w;
    let off = abs(xz - camera_position().xz);
    let away = max(off.x, off.y);
    var out: Canopy;
    out.stand = vec4<f32>(0.0);
    out.albedo = vec3<f32>(0.0);
    var rest = 1.0;
    for (var l = 0u; l < levels; l += 1u) {
        let level = slot(S_LEVEL + l);
        let band = head.z * head.y / level.x;
        let w = rest * canopy_footprint_weight(l, levels, spacing, finest) * canopy_edge_weight(away, level.w, band);
        if w <= 0.0 {
            continue;
        }
        let uv = xz * level.x + level.yz;
        let stand = textureSampleLevel(canopy_cover, layer_sampler, uv, 2 * i32(l), 0.0);
        out.stand += w * stand;
        if with_albedo && stand.x > 0.0 {
            out.albedo += w * textureSampleLevel(canopy_cover, layer_sampler, uv, 2 * i32(l) + 1, 0.0).rgb;
        }
        rest -= w * stand.w;
        if rest < 0.004 {
            break;
        }
    }
    return out;
}

/// Metres the forest raises the ground's vertex at render position `p` (not raised yet), of the morphed level `lod`.
/// A function of the place, the level and the camera only: every pass gets the same.
fn canopy_lift(p: vec3<f32>, lod: f32) -> f32 {
    let crown = slot(S_CROWN);
    let keep = canopy_keep(distance(p, camera_position()), crown.x, crown.y);
    if keep >= 1.0 {
        return 0.0;
    }
    let spacing = pf(P_MORPH + u32(-MIN_LOD)).z * exp2(lod);
    return canopy_raise(canopy_at(p.xz, spacing, false).stand.y, keep, slot(S_LEVELS).w);
}

/// The ground's surface `s` at render position `p` under the forest; `n_ground` its geometric normal, `dpx` and `dpy`
/// the position's screen derivatives.
fn canopy_surface(s: TerrainSurface, p: vec3<f32>, n_ground: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> TerrainSurface {
    let crown = slot(S_CROWN);
    let keep = canopy_keep(distance(p, camera_position()), crown.x, crown.y);
    if keep >= 1.0 {
        return s;
    }
    let sx = length(dpx.xz);
    let sy = length(dpy.xz);
    let c = canopy_at(p.xz, max(sx, sy), true);
    if c.stand.x <= 1e-4 {
        return s;
    }
    let look = slot(S_LOOK);
    let shade = slot(S_SHADE);
    let eye = normalize(select(view.world_position - p, view.world_from_view[2].xyz, view.clip_from_view[3].w == 1.0));
    let tau = canopy_tau(c.stand.x);
    let cover = canopy_view_cover(tau, c.stand.z / c.stand.x, dot(n_ground, eye), keep);

    // A crown's size on screen: the pixel's mean width on the ground (a slanted pixel is long but not wide).
    let crown_px = crown.z / max(sqrt(sx * sy), 1e-6);
    let near = canopy_crown_weight(crown_px);
    var mask = cover;
    var tilt = vec2<f32>(0.0);
    var tint = 0.5;
    if near > 0.0 {
        let k = textureSampleGrad(canopy_crowns, layer_sampler, p.xz * crown.w + look.xy, dpx.xz * crown.w, dpy.xz * crown.w);
        mask = canopy_mask(k.r, cover, crown_px);
        tilt = (k.gb * 2.0 - 1.0) * near;
        tint = mix(0.5, k.a, near);
    }

    // The key light: the brightest directional one.
    var sun = vec3<f32>(0.0, 1.0, 0.0);
    var best = 0.0;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        let lum = dot(lights.directional_lights[i].color.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        if lum > best {
            best = lum;
            sun = lights.directional_lights[i].direction_to_light.xyz;
        }
    }
    let light = canopy_light(tau, sun.y, dot(sun, eye), shade.x, shade.y, shade.z);
    let albedo = c.albedo / c.stand.x * light * (1.0 + look.w * (2.0 * tint - 1.0));

    var out = s;
    out.albedo = mix(s.albedo, albedo, mask);
    out.roughness = mix(s.roughness, look.z, mask);
    out.ao = mix(s.ao, 1.0, mask);
    out.n = normalize(mix(s.n, normalize(n_ground + vec3<f32>(tilt.x, 0.0, tilt.y)), mask));
    // Crowns are neither sand nor the bottom of a puddle.
    out.sand = s.sand * (1.0 - mask);
    out.height = mix(s.height, 1.0, mask);
    out.relief = mix(s.relief, 1.0, mask);
    return out;
}
