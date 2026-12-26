// sf_water_bevy: the water draw (water.md "Water pass" step 3; UE Single Layer Water structure).
// Vertex: the camera-centred clipmap displaced by the FFT cascades, attenuated toward the shore
// by the `water.shore` field (swell by openness and shore distance, chop down to a floor); with
// `WATER_MESH`, a host mesh body (lake polygon, river ribbon) placed flat by its transform; with
// `WATER_FLOW` (its mesh carries the flow attribute) the ripples ride the river's flow (two-phase
// flow-advected normals, Vlachos 2010) and fast water foams, and with its ribbon coordinates too
// (`WATER_RIBBON`) the ripples are the river's own (`sf_water::flow_normals`), not the sea's; without them (`WATER_CURRENT`: one mesh
// for lakes, rivers and deltas) the same ripples follow the current itself and calm down with it; the clipmap
// (`WATER_MAP_FLOW`, J5) reads that current, the rivers' ripples and speed foam from the water level map's channel
// B instead of a mesh attribute, so rest bodies drawn through the map keep RF-6's look; with `WATER_RIVERNESS` (its mesh carries
// the river-ness attribute) a river thins out over its join so the water it joins shows; with `WATER_FALL` (a falling sheet,
// `fall.rs`) the river's look at the lip turns into falling water as the sheet turns down.
// Fragment: wave normals from the mip-filtered slopes (the variance the mips lose widens the
// highlight), refraction from the scene snapshot (rejected where the refracted sample is in front
// of the water), Beer-Lambert absorption + single scattering over the view path with optics
// blended from the region map, Bevy PBR lighting (GGX sun/moon, clustered lights, shadows,
// environment map) with water's F0 0.02, local reflections from the SSPR image where it hits
// (W-SSPR, the environment map elsewhere), whitecap and breaker foam (SF-1: bore, swash and contact
// lace by age; `--off surffoam` = the WA-6 shore band and constant contact foam). No fog: the sky,
// aerial perspective, clouds and fog run after the water by its depth (W-ORDER, render-order.md).
// Optics shading follows bevy-aqua's structure (MIT OR Apache-2.0).

import super::water_common::{SurfInput, WATER_IOR, WaterParams, outer_surf, caustics_at, caustics_fade, caustics_view_fade, clipmap_xz, covered_by_finer, cascade_phase, cascade_uv, cascade_scale, local_swell_at, map_depth_smooth, map_owner, map_sample, medium_at_infinity, mirror_share, reacts_level, reacts_lift, ring_spacing, shore_at, shore_foam_weight, shore_normal_scales, shore_scales, shore_slope, shore_waves, surf_birth, snell, surf_foam, surface_at, sw_cells, swash_edge, sw_hash, sw_noise};
import sf_render_order_bevy::rain_rings::rain_ripples;
import bevy_pbr::render::mesh_view_bindings::{lights, view};
@if(LIGHT_TEXTURES) import bevy_pbr::render::mesh_view_bindings::{clustered_decals, clustered_decal_textures, clustered_decal_sampler};
import bevy_pbr::render::mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT;
import bevy_pbr::render::shadows::fetch_directional_shadow;
import bevy_pbr::render::mesh_view_bindings::globals;
import bevy_pbr::render::utils::interleaved_gradient_noise;
import package::shaders::water_foam::{carry_mix, foam_look, foam_past_window, re_foam_amount, re_foam_cover, re_foam_detail, re_foam_thickness, re_roll_slope, re_whitewater_cover, tier_weight};
import super::water_foam_swash::{FoamInput, FoamLight, foam_input_load, foam_shade, foam_surface};
import super::water_shore::sample_smooth;
import super::water_thin_film::{film_cover, film_shows, film_thin};
import super::water_local_swell::ocean_attenuation;
import super::water_crest_light::{crest_share, crest_toward};
@if(WATER_FALL) import package::shaders::water_fall::{Strands, fall_air, fall_strands, fall_torn};
import bevy_pbr::render::mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT;
import bevy_pbr::render::pbr_types::{PbrInput, pbr_input_new};
import bevy_pbr::render::pbr_functions::{apply_pbr_lighting, calculate_F0_dielectric};
import bevy_pbr::render::pbr_lighting::{F_AB, LAYER_BASE, LayerLightingInput, LightingInput, perceptualRoughnessToRoughness};
import bevy_pbr::render::clustered_forward::{view_fragment_cluster_index, unpack_clusterable_object_index_ranges};
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map;
@if(SURFACE_WEATHER) import sf_surface_bevy::view::surface_sky_visibility;
@if(WATER_MESH) import bevy_pbr::render::mesh_functions::get_world_from_local;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: WaterParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var displacement: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var wave_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var slopes: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var snapshot_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var snapshot_depth: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var reflection_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var shore_field: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var shore_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var region_map: texture_2d<u32>;
// Bed slope β (W-GERSTNER-DEPTH, `sf_water::ShoreField::encode_slope_r16f`), sampled with `shore_sampler`.
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var shore_bed: texture_2d<f32>;
// The caustics array (U5b1, `caustics.rs`: one ratio layer per depth plane, R16Float) and its
// repeat + linear sampler.
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var caustics_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var caustics_sampler: sampler;
// The rivers' own ripples (FL-2, `sf_water::flow_normals`: slopes RG, foam mask B), repeat + anisotropic.
@if(WATER_RIBBON || WATER_CURRENT || WATER_MAP_FLOW) @group(constants::MATERIAL_BIND_GROUP) @binding(116) var ripples: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(118) var foam_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(117) var ripples_sampler: sampler;
// The carried foam (`water_foam_field.wesl`): near and far layer of (all foam, its fresh part, level, depth).
@group(constants::MATERIAL_BIND_GROUP) @binding(119) var foam_carried: texture_2d_array<f32>;

// What the carried foam says about one place.
struct Carried {
    // (All foam, its fresh part), already times `share`.
    foam: vec2<f32>,
    // How far it stands for the amount made in place (0 past the tiers, on a water it does not know).
    share: f32,
    // Render-space Y of the ground under the water, and how far off that can be (m).
    bed: f32,
    grain: f32,
}

// The carried foam at `xz` on the water whose rest level is `level` (render space). The near tier fades into the far one, the far
// one into what is made in place.
fn carried_at(xz: vec2<f32>, level: f32) -> Carried {
    var out = Carried(vec2(0.0), 0.0, -1e6, 1.0);
    for (var k = 1; k >= 0; k--) {
        let place = select(water.foam_field, water.foam_field2, k == 1);
        let on = select(water.foam_field3.x, water.foam_field3.y, k == 1);
        let uv = (xz - place.xy) * place.z;
        let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
        if on < 0.5 || edge <= 0.0 {
            continue;
        }
        let t = textureSampleLevel(foam_carried, reflection_sampler, uv, k, 0.0);
        // The water's map has texels twice the field's: on a slope its level is off by as much.
        let grain = 2.0 / (f32(textureDimensions(foam_carried).x) * max(place.z, 1e-9));
        let off = abs(level - place.w - t.z);
        let w = tier_weight(edge, off, grain, t.w);
        let mixed = carry_mix(vec3(out.foam, out.share), t.xy, w);
        out.foam = mixed.xy;
        out.share = mixed.z;
        if w > 0.0 {
            out.bed = place.w + t.z - t.w;
            out.grain = grain;
        }
    }
    return out;
}

// What bodies change about the water at rest (`water_reactive.wesl`): (height, slope XZ, the resting level).
@group(constants::MATERIAL_BIND_GROUP) @binding(120) var reacting: texture_2d<f32>;
// The water level map (M4, `sf_water_bevy::level_map`): channel A (level, ground, weight, mesh share; Rgba32Float) and
// channel B (flow x, flow z, foam, sea share S; Rgba16Float), read with `textureLoad` (`water_common.wesl`).
@group(constants::MATERIAL_BIND_GROUP) @binding(121) var level_map_a: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(122) var level_map_b: texture_2d_array<f32>;
// The shore window's full-resolution simulation look inputs (F1, `foam_swash.rs`): foam, drift, slope and rollers,
// read with the linear clamp sampler (the drift with `textureLoad`); then Swash's baked foam look-up maps (F1) with
// the repeat, linear, mip-mapped sampler (the one the lace image carries).
@group(constants::MATERIAL_BIND_GROUP) @binding(123) var foam_look_foam: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(124) var foam_look_drift: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(125) var foam_look_slope: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(126) var foam_look_rollers: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(127) var foam_look_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(128) var foam_swash_lace: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(129) var foam_swash_raft: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(130) var foam_swash_dome: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(131) var foam_swash_response: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(132) var foam_swash_sampler: sampler;
// The sea's whitecaps: (foam, fold), read with the waves' sampler.
@group(constants::MATERIAL_BIND_GROUP) @binding(133) var whitecaps: texture_2d_array<f32>;

// (Height, slope XZ) of the disturbance at `xz` on the water whose rest level is `level` (render space): 0 past the window, and on
// a water that lies over or under the one it was made on.
fn reacts_at(xz: vec2<f32>, level: f32) -> vec3<f32> {
    let uv = (xz - water.reactive.xy) * water.reactive.z;
    let edge = min(min(uv.x, uv.y), min(water.reactive2.x - uv.x, water.reactive2.x - uv.y));
    if water.reactive2.y < 0.5 || edge <= 0.0 {
        return vec3(0.0);
    }
    let t = textureSampleLevel(reacting, shore_sampler, uv, 0.0);
    let off = abs(level - water.reactive.w - t.w);
    return t.xyz * smoothstep(0.0, 0.04, edge) * (1.0 - smoothstep(0.5, 1.5, off));
}

struct WaterVertex {
    @location(0) position: vec3<f32>,
}

// A host mesh body's vertex: its position and, on a river, its flow (`sf_water_bevy::mesh::
// ATTRIBUTE_WATER_FLOW`, local XZ m/s; location `material.rs` `FLOW_LOCATION`) and its river-ness
// (`ATTRIBUTE_WATER_RIVERNESS`, 1 = the river's own water, 0 = the water it joins; `RIVERNESS_LOCATION`).
@if(WATER_MESH)
struct WaterMeshVertex {
    @location(0) position: vec3<f32>,
    @if(WATER_FLOW) @location(10) flow: vec2<f32>,
    @if(WATER_RIVERNESS) @location(11) river_ness: f32,
    // Metres across from the river's centre line, metres along it (`RIBBON_LOCATION`).
    @if(WATER_RIBBON) @location(12) ribbon: vec2<f32>,
    @if(WATER_FALL) @location(1) normal: vec3<f32>,
    // (Metres along the lip, seconds since it, metres since it, metres left to the foot.) (`FALL_LOCATIONS`)
    @if(WATER_FALL) @location(13) fall: vec4<f32>,
    // (Flow per metre m2/s, speed m/s, metres from the nearer side, 1 = on rock.)
    @if(WATER_FALL) @location(14) sheet: vec4<f32>,
}

struct WaterVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) lagrangian: vec2<f32>,
    @location(2) @interpolate(flat) ring: u32,
    @location(3) height: f32,
    // The flow velocity, render-space XZ m/s.
    @if(WATER_FLOW) @location(4) flow: vec2<f32>,
    // The river's own share of the surface, 0-1.
    @if(WATER_RIVERNESS) @location(5) river_ness: f32,
    @if(WATER_RIBBON) @location(6) ribbon: vec2<f32>,
    // Metres from the mesh's own origin (the floating origin never moves it), along the world's axes.
    @if(WATER_CURRENT) @location(7) place: vec2<f32>,
    @if(WATER_FALL) @location(8) normal: vec3<f32>,
    @if(WATER_FALL) @location(9) fall: vec4<f32>,
    @if(WATER_FALL) @location(10) sheet: vec4<f32>,
}

@if(!WATER_MESH)
@vertex
fn vertex(v: WaterVertex) -> WaterVarying {
    let camera = view.world_position.xz;
    let x0 = clipmap_xz(water, v.position.xz, v.position.y, camera);
    let ring = min(u32(v.position.y + 0.5), max(u32(water.clip.z), 1u) - 1u);
    // FFT cascades, plus the shore waves where the swell fades (W-GERSTNER), around the water level map (M4):
    // the window's sim surface inside, the sea's function outside; the waterline grid samples the same function (U4a).
    let p = surface_at(water, displacement, wave_sampler, shore_field, shore_sampler, shore_bed, level_map_a, level_map_b, x0, camera, ring_spacing(water, ring));
    var out: WaterVarying;
    out.world_position = vec4(p.xyz, 1.0);
    // Wakes raise it, but not close to the camera: the waterline on the lens is found without them.
    if water.reactive2.y > 0.5 {
        let m = map_sample(level_map_a, level_map_b, water, x0, ring_spacing(water, ring));
        let raised = reacts_at(x0, reacts_level(m, water.clip.w)).x * reacts_lift(m, water.reactive2.y - 1.0);
        out.world_position.y += raised * smoothstep(0.5, 1.0, distance(p.xyz, view.world_position) / water.reactive2.z);
    }
    out.position = view.clip_from_world * out.world_position;
    out.lagrangian = x0;
    out.ring = u32(v.position.y + 0.5);
    out.height = p.w;
    return out;
}

// A host mesh body (`sf_water_bevy::WaterMeshSurface`, water.md "Water bodies at any height": a
// lake's polygon at its level, a river's sloped ribbon): its own vertices through the entity's
// transform, the rest surface per vertex. Flat: no vertex displacement (a host mesh is far coarser
// than the clipmap, its chop would alias, and the banks would crack); the chop shows in the normal
// (the fragment's slopes, `waves.y`), as UE's water body meshes do. One ring, no finer one covers it.
@if(WATER_MESH)
@vertex
fn vertex(v: WaterMeshVertex, @builtin(instance_index) instance: u32) -> WaterVarying {
    let world_from_local = get_world_from_local(instance);
    let world = world_from_local * vec4(v.position, 1.0);
    var out: WaterVarying;
    // The flow is a vector in the mesh's local XZ: it turns (and scales) with the body.
    @if(WATER_FLOW) {
        out.flow = (world_from_local * vec4(v.flow.x, 0.0, v.flow.y, 0.0)).xz;
    }
    @if(WATER_RIVERNESS) {
        out.river_ness = v.river_ness;
    }
    @if(WATER_RIBBON) {
        out.ribbon = v.ribbon;
    }
    @if(WATER_CURRENT) {
        out.place = (world_from_local * vec4(v.position.x, 0.0, v.position.z, 0.0)).xz;
    }
    @if(WATER_FALL) {
        out.normal = (world_from_local * vec4(v.normal, 0.0)).xyz;
        out.fall = v.fall;
        out.sheet = v.sheet;
    }
    out.world_position = vec4(world.xyz / world.w, 1.0);
    out.position = view.clip_from_world * out.world_position;
    out.lagrangian = out.world_position.xz;
    out.ring = 0u;
    out.height = 0.0;
    return out;
}

// World position of the scene at pixel `px` with reverse-Z `depth`.
fn scene_point(px: vec2<f32>, depth: f32) -> vec3<f32> {
    let uv = (px - view.main_pass_viewport.xy) / view.main_pass_viewport.zw;
    let ndc = vec3(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth);
    let w = view.world_from_clip * vec4(ndc, 1.0);
    return w.xyz / w.w;
}

struct Look {
    absorption: vec3<f32>,
    scattering: vec3<f32>,
    whitecaps: f32,
    contact: f32,
    roughness: f32,
    shore_foam: f32,
    caustics: f32,
}

fn table_look(i: u32) -> Look {
    let j = min(i, 7u) * 3u;
    return look_of(water.looks[j], water.looks[j + 1u], water.looks[j + 2u]);
}

fn look_of(a: vec4<f32>, b: vec4<f32>, c: vec4<f32>) -> Look {
    return Look(a.xyz, b.xyz, a.w, b.w, c.x, c.y, c.z);
}

fn scaled(l: Look, w: f32) -> Look {
    return Look(l.absorption * w, l.scattering * w, l.whitecaps * w, l.contact * w, l.roughness * w, l.shore_foam * w, l.caustics * w);
}

fn added(a: Look, b: Look) -> Look {
    return Look(a.absorption + b.absorption, a.scattering + b.scattering, a.whitecaps + b.whitecaps, a.contact + b.contact, a.roughness + b.roughness, a.shore_foam + b.shore_foam, a.caustics + b.caustics);
}

// The optics at render-space `xz`: the body's own, or the region map's entries blended
// bilinearly between cell centres (water-adapter.md "Optics by region": the border blend).
fn look_at(xz: vec2<f32>) -> Look {
    if water.regions.w < 0.5 {
        return Look(water.absorption.rgb, water.scattering.rgb, water.foam.x, water.foam.y, water.foam.w, water.misc2.w, water.caustics.y);
    }
    let dims = vec2<i32>(textureDimensions(region_map));
    let g = (xz - water.regions.xy) * water.regions.z;
    let i0 = vec2<i32>(floor(g));
    let f = g - floor(g);
    var out = scaled(table_look(0u), 0.0);
    for (var k = 0u; k < 4u; k++) {
        let o = vec2<i32>(i32(k & 1u), i32(k >> 1u));
        let q = clamp(i0 + o, vec2(0), dims - 1);
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        out = added(out, scaled(table_look(textureLoad(region_map, q, 0).r), w));
    }
    return out;
}

// The look where the map holds `held` (0-1) of a river's or lake's water: that water's own, as its mesh draws it outside the
// shore square (BG-350), mixed with the sea's over the mouth.
fn look_with_held(sea: Look, held: f32) -> Look {
    if water.held_look[2].w < 0.5 || held <= 0.0 {
        return sea;
    }
    return added(scaled(sea, 1.0 - held), scaled(look_of(water.held_look[0], water.held_look[1], water.held_look[2]), held));
}

// The key light's directional light: the one toward `to_light` (`water.caustics2`, the CPU's
// `sf_water::caustics::key_light`), as `sf_atmos_bevy`'s `sun_vis_march.wesl` finds the sun; none
// (0xffffffff) when it is not among the view's lights.
fn key_light_index(to_light: vec3<f32>) -> u32 {
    var best = 0.999;
    var li = 0xffffffffu;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        let c = dot(lights.directional_lights[i].direction_to_light.xyz, to_light);
        if c > best {
            best = c;
            li = i;
        }
    }
    return li;
}

// The brightest directional light above the horizon, with or without caustics; none (0xffffffff) on a dark night.
fn brightest_light() -> u32 {
    var best = 0.0;
    var li = 0xffffffffu;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        let e = dot(lights.directional_lights[i].color.rgb, vec3(0.2126, 0.7152, 0.0722));
        if e > best && lights.directional_lights[i].direction_to_light.y > 0.0 {
            best = e;
            li = i;
        }
    }
    return li;
}

// The key light's visibility at receiver `r` (spec "Apply" `V_csm`): Bevy's cascaded shadow map
// there (the receiver's own view z picks the cascade; `up` stands in for the bed's normal, which
// only sets the bias), times the light's texture (the cloud shadow cookie, `pbr_lighting.wesl`'s
// `LIGHT_TEXTURES` rule) where Bevy binds one.
fn key_light_visibility(li: u32, r: vec3<f32>, frag: vec2<f32>) -> f32 {
    var v = 1.0;
    if (lights.directional_lights[li].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let view_z = (view.view_from_world * vec4(r, 1.0)).z;
        v = fetch_directional_shadow(li, vec4(r, 1.0), vec3(0.0, 1.0, 0.0), view_z, frag);
    }
    @if(LIGHT_TEXTURES) {
        let decal = lights.directional_lights[li].decal_index;
        if decal != 0xFFFFFFFFu {
            let local = (clustered_decals.decals[decal].local_from_world * vec4(r, 1.0)).xyz;
            let uv = local.xy * vec2(-0.5, 0.5) + 0.5;
            if clustered_decals.decals[decal].tag != 0u || all(clamp(uv, vec2(0.0), vec2(1.0)) == uv) {
                let image = clustered_decals.decals[decal].base_color_texture_index;
                v *= textureSampleLevel(clustered_decal_textures[image], clustered_decal_sampler, uv - floor(uv), 0.0).r;
            } else {
                v = 0.0;
            }
        }
    }
    return v;
}

// The caustics factor on the scene behind the water at receiver `r` (U5c, spec "Apply" / "From
// above"): `max(0, 1 + k (c − 1))`, `k` = strength × s_dir (CPU) × the look's caustics × the chop
// scale × V_csm × the depth and view fades, `d` = the surface's height above `r`. The swell term
// reads the pixel's own long-cascade slopes `s_long` (they vary over tens of metres; the receiver
// lies within `depth_max` of the surface point): no extra taps. 1 where nothing applies.
fn caustics_from_above(r: vec3<f32>, surface_y: f32, camera: vec3<f32>, look_caustics: f32, s_long: vec2<f32>, rpx: vec2<i32>) -> f32 {
    let planes = u32(water.caustics.z);
    let k0 = water.caustics.x * look_caustics * water.waves.y;
    if planes == 0u || k0 <= 0.0 {
        return 1.0;
    }
    let d = surface_y - r.y;
    let fade = caustics_fade(d, water.caustics4.xyz) * caustics_view_fade(distance(camera, r), water.caustics5.xy);
    if fade <= 0.0 {
        return 1.0;
    }
    let li = key_light_index(water.caustics2.xyz);
    if li == 0xffffffffu {
        return 1.0;
    }
    let k = k0 * fade * key_light_visibility(li, r, vec2<f32>(rpx));
    if k <= 0.0 {
        return 1.0;
    }
    let f = u32(water.misc.x) - 1u;
    let c = caustics_at(caustics_array, caustics_sampler, r.xz, d, cascade_phase(water, f), water.sizes[f], water.caustics3.xyz, s_long, water.caustics_depths[0], water.caustics_depths[1], planes, water.caustics5.zw);
    return max(0.0, 1.0 + k * c);
}

// The environment-map specular `apply_pbr_lighting` added for `pbr` (pre-exposure), recomputed as
// Bevy's SSR pass does (`bevy_pbr` `ssr.wesl`), so the SSPR can take its place where it hits. With the
// same sky visibility (gi.md O1, the water's own layer) as the vendored `apply_pbr_lighting`: taking out
// more than it added darkened the reflections the SSPR found wherever the sky is blocked (BG-279).
fn environment_specular(pbr: PbrInput, R: vec3<f32>) -> vec3<f32> {
    var out = vec3(0.0);
    @if(ENVIRONMENT_MAP) {
        let NdotV = max(dot(pbr.N, pbr.V), 0.0001);
        var input: LightingInput;
        input.layers[LAYER_BASE].NdotV = NdotV;
        input.layers[LAYER_BASE].N = pbr.N;
        input.layers[LAYER_BASE].R = R;
        input.layers[LAYER_BASE].perceptual_roughness = pbr.material.perceptual_roughness;
        input.layers[LAYER_BASE].roughness = perceptualRoughnessToRoughness(pbr.material.perceptual_roughness);
        input.P = pbr.world_position.xyz;
        input.V = pbr.V;
        input.diffuse_color = vec3(0.0);
        input.metallic = 0.0;
        input.F0_dielectric = calculate_F0_dielectric(pbr.material.reflectance);
        input.F0_metallic = pbr.material.base_color.rgb;
        input.F_ab = F_AB(pbr.material.perceptual_roughness, NdotV);
        let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), pbr.world_position);
        var ranges = unpack_clusterable_object_index_ranges(view_fragment_cluster_index(pbr.frag_coord.xy, view_z, false));
        var sky = 1.0;
        @if(SURFACE_WEATHER)
        sky = surface_sky_visibility(pbr.frag_coord.xy, view.main_pass_viewport, view.clip_from_view[3][2] / pbr.frag_coord.z);
        out = environment_map::environment_map_light(&input, &ranges, true).specular * pbr.specular_occlusion * sky;
    }
    return out;
}

// The environment map's radiance along `dir` (pre-exposure; 0 without one): what the air shows
// through Snell's window from below (U2) where the snapshot holds nothing behind the surface.
fn environment_along(P: vec3<f32>, dir: vec3<f32>, perceptual_roughness: f32, frag_coord: vec4<f32>) -> vec3<f32> {
    var out = vec3(0.0);
    @if(ENVIRONMENT_MAP) {
        var layer: LayerLightingInput;
        layer.N = dir;
        layer.R = dir;
        layer.NdotV = 1.0;
        layer.perceptual_roughness = perceptual_roughness;
        layer.roughness = perceptualRoughnessToRoughness(perceptual_roughness);
        let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), vec4(P, 1.0));
        var ranges = unpack_clusterable_object_index_ranges(view_fragment_cluster_index(frag_coord.xy, view_z, false));
        out = environment_map::compute_radiances(layer, &ranges, P, true).radiance;
    }
    return out;
}

// Swash's foam look inside the shore window (F1, `foam_swash.rs`; shore-sim.md): Swash's `foam_surface` + `foam_shade`
// on the window's simulation textures (`foam`, `drift`, `slope`, `rollers`), lit by our key light, shadow, ambient and
// environment map. Premultiplied radiance (rgb) and coverage (a); zero outside the window's mask or without a window.
// The window's self-shadow of the water (`water_shade`) and its occlusion map are not here (Map corrections, F1).
// W1: the shore window's own surface slope at render-space `xz` (the solver's `faces` Sobel, `foam_look_slope.xy`, in
// the square's local axes, B-spline sampled as Swash `surface_at` does), turned to render xz, and the window's weight
// there (Swash `domain_mask` times the fade): (slope x, slope z, weight). Zero outside the window or before it steps.
fn window_slope(xz: vec2<f32>) -> vec3<f32> {
    let k = window_weight(xz);
    if k <= 0.0 {
        return vec3<f32>(0.0);
    }
    let frame = water.shore_frame;
    let ex = water.shore_axes.xy;
    let ez = water.shore_axes.zw;
    let d = xz - frame.xy;
    let local = vec2<f32>(dot(d, ex), dot(d, ez));
    let s = sample_smooth(foam_look_slope, foam_look_sampler, local / frame.z + 0.5).xy;
    return vec3<f32>(ex * s.x + ez * s.y, k);
}

// The shore window's weight at render-space `xz`: Swash's `domain_mask` times the fade, as the window's level map
// input writes it (`sf_shore_bevy` `shore_level_map.wesl`), computed from the window's frame. 0 outside the window
// or without one.
fn window_weight(xz: vec2<f32>) -> f32 {
    let frame = water.shore_frame;
    let fade = water.foam_look7.y;
    if frame.z <= 0.0 || fade <= 0.0 {
        return 0.0;
    }
    let d = xz - frame.xy;
    let local = vec2<f32>(dot(d, water.shore_axes.xy), dot(d, water.shore_axes.zw));
    return smoothstep(0.1, 3.0, 0.5 * frame.z - max(abs(local.x), abs(local.y))) * fade;
}

fn swash_foam_look(xz: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, depth: f32, normal: vec3<f32>, view_dir: vec3<f32>, frag: vec2<f32>, world: vec4<f32>) -> vec4<f32> {
    let frame = water.shore_frame;
    let fade = water.foam_look7.y;
    if frame.z <= 0.0 || frame.w <= 0.0 || fade <= 0.0 {
        return vec4<f32>(0.0);
    }
    let axes = water.shore_axes;
    let ex = vec2<f32>(axes.x, axes.y);
    let ez = vec2<f32>(axes.z, axes.w);
    let d = xz - frame.xy;
    let local = vec2<f32>(dot(d, ex), dot(d, ez));
    let k = window_weight(xz);
    if k <= 0.0 {
        return vec4<f32>(0.0);
    }
    let domain = frame.z;
    let cells = frame.w;
    let uv = local / domain + 0.5;
    // The drift and lace pattern live in the solver's local axes on a fixed world origin (render space): a grid move
    // carries the cells' drift, so the pattern stays put (`swash foam_input`).
    let lxz = vec2<f32>(dot(xz, ex), dot(xz, ez));
    var i: FoamInput = foam_input_load(foam_look_foam, foam_look_drift, foam_look_sampler, uv, cells / domain, lxz, water.foam_look7.x);
    i.density *= k;
    i.densitySlope *= k;
    // Roller velocity (m/s) and the local breaking intensity, as Swash `surface_at` + `water_carrier`.
    let roll = sample_smooth(foam_look_rollers, foam_look_sampler, uv);
    let carrier = roll.xy / max(roll.w, 0.01);
    let slope_tex = textureSampleLevel(foam_look_slope, foam_look_sampler, uv, 0.0);
    i.roller = vec3<f32>(carrier, slope_tex.z * k);
    i.depth = depth;
    i.dx = dx;
    i.dy = dy;
    // The key light: the brightest directional light (pre-exposure illuminance, as Bevy uses it), as the sand look (C4).
    var li = 0xffffffffu;
    var best = 0.0;
    for (var n = 0u; n < lights.n_directional_lights; n += 1u) {
        let c = lights.directional_lights[n].color.rgb;
        let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
        if lum > best {
            best = lum;
            li = n;
        }
    }
    var sun_dir = vec3<f32>(0.0, 1.0, 0.0);
    var sun_light = vec3<f32>(0.0);
    if li != 0xffffffffu {
        let light = lights.directional_lights[li];
        sun_dir = light.direction_to_light.xyz;
        var shadow = 1.0;
        if (light.flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), world);
            shadow = fetch_directional_shadow(li, world, normal, view_z, frag);
        }
        sun_light = light.color.rgb * shadow;
    }
    var sky_light = lights.ambient_color.rgb;
    @if(ENVIRONMENT_MAP) {
        var layer: LayerLightingInput;
        layer.N = normal;
        layer.R = normal;
        layer.NdotV = 1.0;
        layer.perceptual_roughness = 1.0;
        layer.roughness = 1.0;
        let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), world);
        var ranges = unpack_clusterable_object_index_ranges(view_fragment_cluster_index(frag, view_z, false));
        sky_light += environment_map::compute_radiances(layer, &ranges, world.xyz, false).irradiance;
    }
    let sun = select(sun_dir, vec3<f32>(0.0, 1.0, 0.0), length(sun_dir) < 1e-5);
    i.sun = sun;
    i.view = view_dir;
    i.time = water.misc2.x;
    let froth = foam_surface(foam_swash_lace, foam_swash_raft, foam_swash_dome, foam_swash_response, foam_swash_sampler, i);
    return foam_shade(froth, normal, view_dir, FoamLight(sun, sun_light, sky_light));
}

// SSPR at the wave-perturbed reflection (W-SSPR): the reflected ray R is looked up at the screen
// pixel of its mirror direction (sf_water::sspr::lookup_direction; a flat surface reads its own
// pixel), blurred vertically with roughness (glossy water stretches reflections along the view).
// Premultiplied colour, confidence in alpha; 0 where SSPR missed.
fn sspr_sample(N: vec3<f32>, V: vec3<f32>, roughness: f32) -> vec4<f32> {
    let n = normalize(mix(vec3(0.0, 1.0, 0.0), N, water.reflection.x));
    let R = reflect(-V, n);
    if R.y <= 0.0 {
        return vec4(0.0);
    }
    let clip = view.clip_from_world * vec4(R.x, -R.y, R.z, 0.0);
    if clip.w <= 1e-6 {
        return vec4(0.0);
    }
    let ndc = clip.xy / clip.w;
    let uv = vec2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return vec4(0.0);
    }
    let texels = vec2<f32>(textureDimensions(reflection)) * water.reflection.y;
    let at = (view.main_pass_viewport.xy + uv * view.main_pass_viewport.zw) / texels;
    let spread = roughness * roughness * 0.04;
    var sum = vec4(0.0);
    for (var k = 0; k < 4; k++) {
        let o = (f32(k) - 1.5) * spread;
        sum += textureSampleLevel(reflection, reflection_sampler, at + vec2(0.0, o), 0.0);
    }
    // Rough water (far, foamy) keeps the environment map.
    return sum * 0.25 * (1.0 - smoothstep(0.45, 0.65, roughness));
}

// Two-phase flow advection (Vlachos 2010; CPU twin `sf_water_bevy::flow_phases`): at cycle
// position `t`, the phases (x, y) in [0, 1) half a cycle apart and their triangle weights (z, w),
// 0 where a phase wraps, summing to 1.
fn flow_phases(t: f32) -> vec4<f32> {
    let a = fract(t);
    let b = fract(t + 0.5);
    return vec4(a, b, 1.0 - abs(1.0 - 2.0 * a), 1.0 - abs(1.0 - 2.0 * b));
}

// The river's own ripples (FL-2, RF-3; CPU twins in `sf_water::flow_normals`).
@if(WATER_RIBBON || WATER_CURRENT || WATER_MAP_FLOW)
struct Ripples {
    // The slope across and along the river, in texture units.
    slope: vec2<f32>,
    // Foam break-up mask, 0-1.
    mask: f32,
    // Mip level read: what the pixel averages away.
    lod: f32,
}

// How alike two patches `separation` tiles apart are (`flow_normals::correlation`, `FLOW_CORRELATION`).
@if(WATER_RIBBON || WATER_CURRENT || WATER_MAP_FLOW)
fn ripple_correlation(separation: f32) -> f32 {
    return exp(-abs(separation) / 0.05);
}

// One layer at ribbon point `at` (m; its pixel derivatives `dx`, `dy`), `scale` tiles per metre, the drift's way
// so far `drifted` (tiles along): two copies half a cycle apart, each carried at `speed` within its cycle
// (`flow_normals::offset`), blended by `weights` at an even contrast (`gain`).
@if(WATER_RIBBON || WATER_CURRENT || WATER_MAP_FLOW)
fn ripple_layer(at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, scale: vec2<f32>, drifted: f32, t: f32, speed: f32) -> Ripples {
    let a = fract(t);
    let x = 1.0 - abs(1.0 - 2.0 * a);
    let wa = x * x * (3.0 - 2.0 * x);
    let wb = 1.0 - wa;
    // Tiles the water gains on the drift in one cycle.
    let travel = (speed - water.flow5.z) * water.flow.y * scale.y;
    let uv = at * scale - vec2(0.0, drifted);
    let gx = dx * scale;
    let gy = dy * scale;
    let ta = textureSampleGrad(ripples, ripples_sampler, uv - vec2(0.0, travel * (a - 0.5)), gx, gy).xyz;
    let tb = textureSampleGrad(ripples, ripples_sampler, uv - vec2(0.0, travel * (fract(a + 0.5) - 0.5)), gx, gy).xyz;
    let rho = ripple_correlation(0.5 * travel);
    let gain = inverseSqrt(max(wa * wa + wb * wb + 2.0 * wa * wb * rho, 0.25));
    let texels = vec2(length(gx), length(gy)) * f32(textureDimensions(ripples).x);
    return Ripples(gain * (wa * ta.xy + wb * tb.xy), wa * ta.z + wb * tb.z, log2(max(min(texels.x, texels.y), 1.0)));
}

// Both layers at `place` (m; its pixel derivatives `dx`, `dy`) laid along direction `k` of `water.flow6.x` (twin
// `flow_normals::heading`): the ribbon's ripples on a straight river running that way.
@if(WATER_CURRENT || WATER_MAP_FLOW)
struct HeadingRipples {
    // Render-space slopes of both layers, and of the broad one alone.
    both: vec2<f32>,
    long: vec2<f32>,
    lost: f32,
}

@if(WATER_CURRENT || WATER_MAP_FLOW)
fn heading_ripples(k: f32, place: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, t: f32, moving: f32) -> HeadingRipples {
    let turn = 6.2831853 * k / water.flow6.x;
    let along = vec2(cos(turn), sin(turn));
    let across = vec2(-along.y, along.x);
    // Each direction starts elsewhere in the pattern: neighbours are independent, so their mix keeps its contrast.
    let start = fract(k * vec2(0.7548777, 0.5698403)) / water.flow4.x;
    let at = vec2(dot(place, across), dot(place, along)) + start;
    let gx = vec2(dot(dx, across), dot(dx, along));
    let gy = vec2(dot(dy, across), dot(dy, along));
    let broad = ripple_layer(at, gx, gy, water.flow4.xy, water.flow5.x, t, moving);
    let fine = ripple_layer(at, gx, gy, water.flow4.zw, water.flow5.y, t + 0.25, moving);
    let long = water.flow3.w * broad.slope * vec2(1.0, water.flow5.w);
    let both = long + water.flow3.w * fine.slope * vec2(water.flow5.w, 1.0);
    return HeadingRipples(across * both.x + along * both.y, across * long.x + along * long.y, smoothstep(0.0, 4.0, broad.lod) + smoothstep(0.0, 4.0, fine.lod));
}

// The phase noise's seed (`sw_noise`; the surf lace uses 7, 11 and 13).
const FLOW_NOISE_SEED = 17u;


// `water.show` (`WATER_TERMS`, a diagnosis view; the shipped pipeline links none of it): one part of the water's light alone
// at its true brightness, or which part is the largest. The parts add up to the drawn colour.
@if(WATER_TERMS)
struct Terms {
    // The sky image mirrored upwards, the sky in the second bounce included.
    sky: vec3<f32>,
    // What a ripple that mirrors downwards shows: the sky image's ground, or the water of the second bounce.
    down: vec3<f32>,
    // Land and objects mirrored from the screen.
    local: vec3<f32>,
    // Sun, moon and lamps glittering on the surface.
    glint: vec3<f32>,
    // The water's own colour, lit.
    body: vec3<f32>,
    // The bed seen through the water.
    bed: vec3<f32>,
    foam: vec3<f32>,
}

@if(WATER_TERMS)
fn show_terms(t: Terms, which: u32) -> vec3<f32> {
    let parts = array<vec3<f32>, 7>(t.sky, t.down, t.local, t.glint, t.body, t.bed, t.foam);
    if which <= 7u {
        return max(parts[which - 1u], vec3(0.0));
    }
    // Blue, magenta, green, yellow, cyan, orange, white.
    let colours = array<vec3<f32>, 7>(vec3(0.0, 0.1, 1.0), vec3(1.0, 0.0, 0.8), vec3(0.0, 0.8, 0.0), vec3(1.0, 0.9, 0.0), vec3(0.0, 0.8, 0.8), vec3(1.0, 0.35, 0.0), vec3(1.0));
    var best = 0u;
    var most = -1.0;
    for (var i = 0u; i < 7u; i++) {
        let l = dot(parts[i], vec3(0.2126, 0.7152, 0.0722));
        if l > most {
            most = l;
            best = i;
        }
    }
    return colours[best];
}

// A slope (the height's gradient, XZ) as a normal map's colours: flat is light blue, red leans east, green south. `soft` > 0 turns
// weak slopes up: a slope of `soft` shows half of the full tilt.
@if(WATER_TERMS)
fn slope_colour(slope: vec2<f32>, soft: f32) -> vec3<f32> {
    let steep = length(slope);
    let tilt = select(-slope / sqrt(1.0 + steep * steep), -slope / (steep + soft), soft > 0.0);
    return vec3(tilt.x, tilt.y, sqrt(max(1.0 - dot(tilt, tilt), 0.0))) * 0.5 + 0.5;
}

@fragment
fn fragment(in: WaterVarying, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let camera = view.world_position;
    // (Before any branch: derivatives need the whole pixel quad.)
    @if(WATER_RIBBON) let ribbon_dx = dpdx(in.ribbon);
    @if(WATER_RIBBON) let ribbon_dy = dpdy(in.ribbon);
    @if(WATER_CURRENT) let place_dx = dpdx(in.place);
    @if(WATER_CURRENT) let place_dy = dpdy(in.place);
    // A falling sheet's patterns lie by the time since the lip, in metres at the streak's reference speed.
    @if(WATER_FALL) let fall_at = vec2(in.fall.x, in.fall.y * water.fall.w);
    @if(WATER_FALL) let fall_dx = dpdx(fall_at);
    @if(WATER_FALL) let fall_dy = dpdy(fall_at);
    let foam_dx = dpdx(in.lagrangian);
    let foam_dy = dpdy(in.lagrangian);
    if covered_by_finer(water, in.ring, in.lagrangian, camera.xz) {
        discard;
    }
    if water.waves.z > 0.5 && (any(in.lagrangian < water.bounds.xy) || any(in.lagrangian > water.bounds.zw)) {
        discard;
    }
    // J5 (owner 2026-12-20, amended): one owner per pixel between the clipmap and the meshes of rivers and lakes. Both
    // read the map's mesh share at the visible surface point (`map_owner`, footprint-free) against the same dither: a
    // mesh whose body is in the map keeps the pixel where the share is above it (`join.x`), the clipmap where it is
    // not (`join.y`). The shore window writes share 0 over its weighted area, its held rim at the river's level,
    // so the two meet at one height; a dilated texel is 0 too, so the clipmap draws the body's level past its mesh.
    @if(TEMPORAL_JITTER)
    let owner_dither = interleaved_gradient_noise(in.position.xy, globals.frame_count);
    @else
    let owner_dither = interleaved_gradient_noise(in.position.xy, 0u);
    if water.join.x > 0.5 && map_owner(level_map_a, water, in.world_position.xz) <= owner_dither {
        discard;
    }
    // (Before the pixel's own work: what is discarded here is never shaded.)
    if water.join.y > 0.5 && map_owner(level_map_a, water, in.world_position.xz) > owner_dither {
        discard;
    }
    // A river's join (`WATER_RIVERNESS`, `sf_water::joins`): over its mixing zone the ribbon thins out and
    // the water it joins (lake, sea, main river), which lies under it there, shows. Coverage by dither,
    // not alpha: the draw is opaque and writes depth (UE `DitherTemporalAA`; Bevy's transmission and
    // SSAO noise: interleaved gradient noise, a new pattern each frame only while TAA or DLSS
    // resolves it). The flow already fades by the same value (scaled per point on the CPU).
    // `water.join.fade` (`flow3.y`) 0 keeps the ribbon whole: the hard end, the A/B arm.
    @if(WATER_RIVERNESS) {
        let cover = 1.0 - water.flow3.y * (1.0 - in.river_ness);
        if cover < 1.0 {
            @if(TEMPORAL_JITTER)
            let dither = interleaved_gradient_noise(in.position.xy, globals.frame_count);
            @else
            let dither = interleaved_gradient_noise(in.position.xy, 0u);
            if cover <= dither {
                discard;
            }
        }
    }
    // Falling water: the river's at the lip (`falls` 0), the fall's own once the sheet has turned down (1). Torn open by its
    // strands, and fading where rock comes nearer than half its thickness: both as dither, like a river's join.
    @if(WATER_FALL) let fall_out = normalize(in.normal);
    @if(WATER_FALL) let falls = smoothstep(0.02, 0.5, 1.0 - fall_out.y);
    @if(WATER_FALL) let fall_thick = in.sheet.x / max(in.sheet.y, 0.1);
    @if(WATER_FALL) var fall_gap = 1e6;
    @if(WATER_FALL) var strands: Strands;
    @if(WATER_FALL) {
        let behind_px = vec2<i32>(in.position.xy);
        if water.misc.w > 0.5 && all(behind_px < vec2<i32>(textureDimensions(snapshot_depth))) {
            let z = textureLoad(snapshot_depth, behind_px, 0).r;
            if z > 0.0 {
                fall_gap = abs(dot(scene_point(in.position.xy, z) - in.world_position.xyz, fall_out));
            }
        }
        strands = fall_strands(water, foam_texture, ripples_sampler, fall_at, fall_dx, fall_dy, fall_torn(in.fall.z, in.sheet.x), in.sheet.z, in.sheet.w);
        let whole = strands.cover * mix(1.0, smoothstep(0.0, 0.5 * fall_thick, fall_gap), falls);
        if whole < 1.0 {
            @if(TEMPORAL_JITTER)
            let dither = interleaved_gradient_noise(in.position.xy, globals.frame_count);
            @else
            let dither = interleaved_gradient_noise(in.position.xy, 0u);
            if whole <= dither {
                discard;
            }
        }
    }
    let sh = shore_at(water, shore_field, shore_sampler, in.lagrangian);
    let scales = shore_scales(water, sh.xy, in.lagrangian);
    // The normal keeps wind wavelets up to the shoreline where the displacement settles (W-SHORE).
    let nscales = shore_normal_scales(water, sh.xy, in.lagrangian);
    let to_camera = camera - in.world_position.xyz;
    let d = length(to_camera);
    let V = to_camera / max(d, 1e-4);

    // Wave normal from the cascades' slopes at the Lagrangian point, mip-filtered by the pixel's
    // major-axis footprint on the surface (grazing rays span `1 / |V.y|` more wave crests along the
    // view axis, WA-1); the slope variance the mips average away widens the highlight instead of
    // aliasing (Bruneton 2010, simplified).
    let pixel = 2.0 / (view.clip_from_view[1][1] * view.main_pass_viewport.w);
    let footprint = d * pixel / max(abs(V.y), 0.06);
    // The water level map at the pixel's footprint (M4): its weight, sea share `S`, flow and foam where the sim window
    // owns the water. `S` scales the analytic sea's own look (waves, shore foam); F1 brings the window's full-resolution
    // look inputs here.
    let ms = map_sample(level_map_a, level_map_b, water, in.lagrangian, footprint);
    // The sea under land is not shaded (it is behind the terrain anyway), but water the level map holds there (a lake,
    // a river or the shore window above the sea's level) is (M1). (The swash lifts the water up to its land margin onto
    // the beach, W-GERSTNER.)
    if sh.x < -max(2.0, water.swash3.x) && ms.weight <= 0.0 {
        discard;
    }
    // W2, Swash's thin film (`water.wgsl:167,171`): where the map holds the water, it covers its ground by its depth;
    // dry ground with no foam on it draws no water at all, and a film shows the ground through it (blended over the
    // scene snapshot below, as Swash blends over its scene colour).
    // Near the edge the depth is read through a B-spline of the map, as Swash reads its own per pixel (`water.wgsl:9`).
    var film = 1.0;
    if ms.weight > 0.0 {
        var film_depth = ms.level - ms.ground;
        if film_thin(film_depth) {
            film_depth = map_depth_smooth(level_map_a, water, in.lagrangian, film_depth);
        }
        film = film_cover(film_depth);
        if !film_shows(film, saturate(ms.foam * ms.weight)) {
            discard;
        }
    }
    let sea_look = mix(1.0, ms.sea_share, ms.weight);
    let look = look_with_held(look_at(in.world_position.xz), 1.0 - sea_look);
    let look_scales = scales * sea_look;
    // The wind's wavelets in the normal are not the sea's own: held water keeps them as a river's own mesh does
    // (`WATER_MESH`, map weight 0), so a river reads the same on both sides of the shore square's cut (J5-look); the
    // sea's share S scales its whitecaps, shore waves, local swell and (in `surface_at`) its chop.
    let look_nscales = nscales;
    // River flow (`WATER_FLOW`): the slopes are read twice, upstream of the point by the distance the
    // water carried each phase's ripples, and cross-faded (Vlachos 2010); the phase is shifted per
    // point by a smooth noise fixed to the water's points so the cross-fade never pulses in step.
    // Still water (no attribute, or zero flow) reads once at the point, as before.
    var taps = 1u;
    var offsets = array<vec2<f32>, 2>(vec2(0.0), vec2(0.0));
    var weights = vec2(1.0, 0.0);
    var speed = 0.0;
    @if(WATER_FLOW) {
        speed = length(in.flow);
        if speed > 0.0 {
            let noise = sw_noise(fract((water.shore3.zw + in.lagrangian) / 1024.0), u32(max(water.flow2.x, 1.0)), FLOW_NOISE_SEED);
            let ph = flow_phases(water.flow.x / max(water.flow.y, 1e-3) + water.flow.w * noise);
            // Metres the ripples travel in one cycle.
            let travel = in.flow * water.flow.y * water.flow.z;
            offsets = array<vec2<f32>, 2>(-travel * ph.x, -travel * ph.y);
            weights = ph.zw;
            taps = 2u;
        }
    }
    // The map's current on the clipmap (`WATER_MAP_FLOW`, J5): rest bodies and the shore window write the flow in
    // channel B (world XZ m/s); where the map owns the water (weight) the heading ripples and speed foam below
    // are RF-6's look, read from the map instead of a mesh attribute. Zero outside the map.
    @if(WATER_MAP_FLOW) let map_flow = ms.flow * ms.weight;
    @if(WATER_MAP_FLOW) speed = length(map_flow);
    var s = vec4(0.0);
    // The longer cascades' slopes (all but the finest, which the caustics are drawn from): the
    // swell term of the caustics lookup (U5c).
    var s_long = vec2(0.0);
    var whitecap = 0.0;
    var lost = 0.0;
    var n_cascades = u32(water.misc.x);
    // A river with its own ripples reads none of the sea's waves (`water.flow.ripples`).
    var mask = 1.0;
    @if(WATER_RIBBON) {
        if water.flow3.z > 0.5 {
            n_cascades = 0u;
            let moving = speed * water.flow.z;
            let noise = sw_noise(fract((water.shore3.zw + in.lagrangian) / 1024.0), u32(max(water.flow2.x, 1.0)), FLOW_NOISE_SEED);
            let t = water.flow.x / max(water.flow.y, 1e-3) + water.flow.w * noise;
            // The fine layer a quarter cycle off: one of the two is always a single undiluted copy.
            let broad = ripple_layer(in.ribbon, ribbon_dx, ribbon_dy, water.flow4.xy, water.flow5.x, t, moving);
            let fine = ripple_layer(in.ribbon, ribbon_dx, ribbon_dy, water.flow4.zw, water.flow5.y, t + 0.25, moving);
            // Drawn out by the streak, a layer is gentler along that axis.
            let long = water.flow3.w * broad.slope * vec2(1.0, water.flow5.w);
            let both = long + water.flow3.w * fine.slope * vec2(water.flow5.w, 1.0);
            // From the river's frame (across = its tangent turned a quarter) to the world's.
            let along = in.flow / max(speed, 1e-4);
            let across = vec2(-along.y, along.x);
            s = vec4(across * both.x + along * both.y, 0.0, 0.0);
            s_long = across * long.x + along * long.y;
            lost = smoothstep(0.0, 4.0, broad.lod) + smoothstep(0.0, 4.0, fine.lod);
            mask = broad.mask;
        }
    }
    // Without ribbon coordinates (one mesh for a whole network, or the clipmap's map water) the same ripples are laid
    // along the two of a fixed set of directions nearest to the current (twins `flow_normals::headings`,
    // `current_share`), and the wind's small waves take over as the current calms down. Both mixes keep the
    // contrast: the shares' squares sum to 1.
    @if(WATER_CURRENT || WATER_MAP_FLOW) var own = vec2(0.0);
    @if(WATER_CURRENT || WATER_MAP_FLOW) var own_long = vec2(0.0);
    @if(WATER_CURRENT || WATER_MAP_FLOW) var own_lost = 0.0;
    @if(WATER_CURRENT || WATER_MAP_FLOW) var share = 0.0;
    @if(WATER_CURRENT || WATER_MAP_FLOW) {
        // The current and the place its ripple pattern is anchored to: the mesh's flow attribute and its own
        // origin-relative place (`WATER_CURRENT`), or the map's flow and the Lagrangian point (`WATER_MAP_FLOW`).
        var current = vec2<f32>(0.0);
        var place = in.lagrangian;
        var pdx = foam_dx;
        var pdy = foam_dy;
        @if(WATER_CURRENT) {
            current = in.flow;
            place = in.place;
            pdx = place_dx;
            pdy = place_dy;
        }
        @if(WATER_MAP_FLOW) {
            current = map_flow;
        }
        let current_speed = length(current);
        share = smoothstep(0.0, water.flow6.y, current_speed) * step(0.5, water.flow3.z);
        if share > 0.0 {
            let noise = sw_noise(fract((water.shore3.zw + place) / 1024.0), u32(max(water.flow2.x, 1.0)), FLOW_NOISE_SEED);
            let t = water.flow.x / max(water.flow.y, 1e-3) + water.flow.w * noise;
            let turn = fract(atan2(current.y, current.x) / 6.2831853) * water.flow6.x;
            let b = smoothstep(0.0, 1.0, fract(turn));
            let mixed = vec2(1.0 - b, b) / length(vec2(1.0 - b, b));
            let k = floor(turn) % water.flow6.x;
            let one = heading_ripples(k, place, pdx, pdy, t, current_speed * water.flow.z);
            let two = heading_ripples((k + 1.0) % water.flow6.x, place, pdx, pdy, t, current_speed * water.flow.z);
            own = mixed.x * one.both + mixed.y * two.both;
            own_long = mixed.x * one.long + mixed.y * two.long;
            own_lost = max(one.lost, two.lost);
            weights *= sqrt(max(1.0 - share * share, 0.0));
            n_cascades = select(n_cascades, 0u, share >= 1.0);
        }
    }
    let res = f32(textureDimensions(slopes).x);
    let top = f32(textureNumLevels(slopes) - 1);
    // W1: the wind's chop over mapped water calms with its depth and under foam, per cascade (Swash `keepWaves =
    // ocean_attenuation(depth, foam, 1)`, `water.wgsl:182-183`), as the vertex's chop does (`surface_at`'s `k`).
    let chop_keep = mix(vec4<f32>(1.0), ocean_attenuation(max(ms.level - ms.ground, 0.0), saturate(ms.foam), 1.0, water.chop_k), ms.weight);
    for (var c = 0u; c < n_cascades; c++) {
        let texel = water.sizes[c] / res;
        let lod = clamp(log2(max(footprint / texel, 1e-3)), 0.0, top);
        lost += smoothstep(0.0, 4.0, lod) * cascade_scale(c, look_nscales);
        for (var k = 0u; k < taps; k++) {
            let uv = cascade_uv(water, c, in.lagrangian + offsets[k]);
            let tap = weights[k] * cascade_scale(c, look_nscales) * chop_keep[c] * textureSampleLevel(slopes, wave_sampler, uv, i32(c), lod);
            s += tap;
            s_long += select(vec2(0.0), tap.xy, c + 1u < n_cascades);
        }
    }
    // The sea's whitecaps (`water_whitecaps.wesl`): one map over the longest tile, its mean cover far off.
    if n_cascades > 0u && look.whitecaps * look_scales.x > 0.0 {
        let texel = water.sizes.x / f32(textureDimensions(whitecaps).x);
        let lod = clamp(log2(max(footprint / texel, 1e-3)), 0.0, f32(textureNumLevels(whitecaps) - 1));
        for (var k = 0u; k < taps; k++) {
            whitecap += weights[k] * textureSampleLevel(whitecaps, wave_sampler, cascade_uv(water, 0u, in.lagrangian + offsets[k]), 0, lod).x * look_scales.x;
        }
    }
    // The current's heading ripples replace the wind's (their weights fell by `sqrt(1 - share^2)` above): on a
    // body's mesh (`WATER_CURRENT`) and on the clipmap's map water (`WATER_MAP_FLOW`) alike.
    @if(WATER_CURRENT || WATER_MAP_FLOW) {
        s += vec4(share * own, 0.0, 0.0);
        s_long += share * own_long;
        lost = mix(lost, own_lost, share * share);
    }
    // Fast water is rougher: the ripples' slopes strengthen with speed up to the full foam speed.
    @if(WATER_FLOW || WATER_MAP_FLOW) {
        s = vec4(s.xy * (1.0 + water.flow2.y * saturate(speed / max(water.flow2.w, 1e-3))), s.zw);
    }
    // Shore waves (W-GERSTNER): their analytic slopes, trains filtered out once a pixel's footprint
    // can't carry them (λ < 4 footprints).
    let gw = shore_waves(water, sh, shore_slope(water, shore_bed, shore_sampler, in.lagrangian), in.lagrangian, water.misc2.x, 3.14159265 / max(footprint, 1e-4));
    s += gw.slope * sea_look;
    // The local swell around a shore square (S3b, `sea_at`): its slope at the pixel's footprint, where it owns the sea.
    // W1: inside the shore window the light follows the solver's surface, Swash `slope = mix(far, s.slope, k)`
    // (`water.wgsl:21,188`): the window's own slope by its weight, the local swell only where the window fades out.
    let lsw = local_swell_at(water.local_swell, in.lagrangian, footprint);
    let sim = window_slope(in.lagrangian);
    s += vec4<f32>(lsw.yz * sea_look * (1.0 - sim.z) + sim.xy * sim.z, 0.0, 0.0);
    // Wakes and ripples of who is in the water, until a pixel spans several of their texels.
    var own_level = reacts_level(ms, water.clip.w);
    @if(WATER_MESH) own_level = in.world_position.y;
    let reacts = reacts_at(in.lagrangian, own_level);
    s = vec4(s.xy + reacts.yz * (1.0 - smoothstep(3.0, 10.0, footprint / max(water.reactive2.w, 1e-3))), s.zw);
    // Rain rings (R1): the puddles' procedural drop rings (`sf_render_order_bevy::rain_rings`) at
    // the surface point's render XZ (rain falls on space, the swell does not carry the rings),
    // × the host's rain (`rain.x`: 0 dry, indoors or `--off water_rain`) and the strength, faded
    // as a pixel spans a ring's breadth (no shimmer far off). Front face only: rain falls from
    // above. `rain_ripples` tilts the normal by `+slope`; `s.xy` is the height's gradient.
    if is_front && water.rain.x > 0.0 {
        let rings = water.rain.z * (1.0 - smoothstep(water.rain2.x, water.rain2.y, footprint));
        if rings > 0.0 {
            let tilt = rain_ripples(in.world_position.xz, water.rain.y, water.rain.x) * rings;
            s = vec4(s.xy - tilt, s.zw);
        }
    }
    let far = smoothstep(water.misc.z * 2.0, water.misc.z * 16.0, d);
    var N = normalize(vec3(-s.x / max(1.0 + s.z, 0.2), 1.0, -s.y / max(1.0 + s.w, 0.2)));
    N = normalize(mix(N, vec3(0.0, 1.0, 0.0), far));
    if !is_front {
        N = -N;
    }
    var roughness = clamp(look.roughness + 0.06 * lost + 0.22 * far, 0.02, 0.65);
    // The sheet's own normal toward the eye, bent by its strands (the pattern is longer, so gentler, along the fall).
    @if(WATER_FALL) let fall_down = normalize(vec3(0.0, -1.0, 0.0) + fall_out * fall_out.y + vec3(1e-4, 0.0, 0.0));
    @if(WATER_FALL) let fall_across = cross(fall_down, fall_out);
    @if(WATER_FALL) let fall_run = water.fall.w / max(in.sheet.y, 0.5);
    @if(WATER_FALL) let fall_side = select(-1.0, 1.0, dot(fall_out, V) >= 0.0);
    @if(WATER_FALL) {
        let bent = normalize(fall_out - fall_across * strands.slope.x - fall_down * strands.slope.y * fall_run);
        N = normalize(mix(N, fall_side * bent, falls));
        roughness = mix(roughness, max(roughness, 0.2), falls);
    }

    // The scene behind the water (snapshot of the opaque scene, before the sky, clouds and fog).
    let px = vec2<i32>(in.position.xy);
    let vp_min = vec2<i32>(view.main_pass_viewport.xy);
    let dims = min(vec2<i32>(textureDimensions(snapshot_depth)), vp_min + vec2<i32>(view.main_pass_viewport.zw));
    let valid = water.misc.w > 0.5 && all(px >= vp_min) && all(px < dims);
    var behind = vec3(0.0);
    var path = 1e6;
    if valid {
        let depth0 = textureLoad(snapshot_depth, px, 0).r;
        var path0 = 1e6;
        if depth0 > 0.0 {
            path0 = distance(scene_point(in.position.xy, depth0), in.world_position.xyz);
        }
        // Refraction: offset by the normal, projected; none at contact (no smear on shores).
        let scale = water.foam.z * view.clip_from_view[1][1] * 0.5 * view.main_pass_viewport.w / max(d, 1.0);
        var bend = N.xz;
        // Through a standing sheet: what bends is the normal's lean off the sheet, across the view.
        @if(WATER_FALL) bend = mix(bend, (view.view_from_world * vec4(N - fall_side * fall_out, 0.0)).xy * vec2(1.0, -1.0), falls);
        let offset = bend * scale * saturate(path0 / 2.0);
        var rpx = clamp(vec2<i32>(in.position.xy + offset), vp_min, dims - 1);
        var depth = textureLoad(snapshot_depth, rpx, 0).r;
        // Reject: the refracted sample lies in front of the water (reverse Z: larger is nearer).
        if depth > in.position.z {
            rpx = px;
            depth = depth0;
        }
        behind = textureLoad(snapshot_color, rpx, 0).rgb;
        path = path0;
        if depth > 0.0 {
            let r = scene_point(vec2<f32>(rpx) + 0.5, depth);
            path = distance(r, in.world_position.xyz);
            // Caustics on the bed seen from above (U5c): the camera looks down through the front face.
            @if(WATER_FALL) let unfocused = behind;
            if is_front {
                behind *= caustics_from_above(r, in.world_position.y, camera, look.caustics, s_long, rpx);
            }
            @if(WATER_FALL) behind = mix(behind, unfocused, falls);
        } else {
            path = 1e6;
            // (The snapshot is taken before the sky: a thin sheet against it lets the sky's image through.)
            @if(WATER_FALL) behind = environment_along(in.world_position.xyz, -V, roughness, in.position) * view.exposure;
        }
    }

    // Beer-Lambert over the view path, single-scattering body colour (water.md "Depth colour").
    let sigma_t = max(look.absorption + look.scattering, vec3(1e-4));
    var transmittance = exp(-sigma_t * path);
    @if(WATER_FALL) transmittance = mix(transmittance, exp(-sigma_t * fall_thick / max(abs(dot(fall_out, V)), 0.15)), falls);
    let albedo = look.scattering / sigma_t;
    var body = albedo * (1.0 - transmittance);
    // Without `water.crest_light`: a little more scattering at the wave tops, wherever the sun stands.
    let lit_crests = water.crest_light.w > 0.0;
    if !lit_crests {
        body *= 1.0 + 0.4 * saturate(in.height);
    }

    // Foam: whitecaps (persistent Jacobian foam), a shore band whose bands run shoreward with the
    // swell (aqua's shoreline foam), and contact foam where the bed or an object is close.
    // SF-1 breaker foam (`shore3.y` on) replaces the band where the shore waves run, and the contact
    // foam everywhere; `--off surffoam` (`shore3.y` 0) keeps the WA-6 band and the constant contact
    // foam below unchanged (the A/B arm).
    let surf_on = water.shore3.y > 0.5;
    let trains = water.swash2.x > 0.0;
    // The sim window's own foam (M4, map channel B) shows where the map owns the water.
    let map_foam = saturate(ms.foam * ms.weight);
    var foam = max(saturate(whitecap * look.whitecaps), map_foam);
    var foam_rgb = vec3(0.8);
    // The outer surf: waves of the local swell that break before the square (inside it the solver makes the foam).
    foam = max(foam, outer_surf(water, in.lagrangian) * saturate(look.shore_foam * sea_look) * (1.0 - sim.z));
    // FO-1 (`water.foam_look`): the sources below give a smooth amount, one function draws it.
    let textured = water.foam_look.x > 0.5;
    var foam_fresh = foam;
    var foam_rough = 0.9;
    var air = 0.0;
    // White water on a fast river (`WATER_FLOW`): foam cover rising with the flow speed. On the clipmap
    // (`WATER_MAP_FLOW`, J5) the speed is the map's current.
    @if(WATER_FLOW) {
        foam = max(foam, select(mask, 1.0, textured) * water.flow3.x * smoothstep(water.flow2.z, water.flow2.w, speed));
    }
    @if(WATER_MAP_FLOW) {
        foam = max(foam, water.flow3.x * smoothstep(water.flow2.z, water.flow2.w, speed));
    }
    let band = water.misc2.y;
    if !(surf_on && trains) && sh.x < band && look.shore_foam > 0.0 {
        let fade = 1.0 - smoothstep(0.0, band, max(sh.x, 0.0));
        let phase = sh.x * 0.8 + water.misc2.x * 1.3;
        // With the shore waves on, the bands ride their main train's breaking crests (W-GERSTNER).
        let wave = select(0.5 + 0.5 * sin(phase), 0.5 + 0.5 * gw.crest, water.swash2.x > 0.0);
        // The band follows the local wave energy (WA-6): the shore waves' breaking ratio, or without
        // them the open-water swell this openness would carry (no foam on calm or enclosed water).
        let breaking = select(sh.y * water.waves.x, gw.breaking, water.swash2.x > 0.0);
        foam = max(foam, look.shore_foam * sea_look * fade * (0.35 + 0.65 * wave * wave) * shore_foam_weight(breaking, water.shore3.x));
    }
    if !surf_on && valid && path < 1e5 {
        let vertical = path * abs(V.y);
        foam = max(foam, 0.7 * (1.0 - smoothstep(0.0, look.contact, vertical)) * step(1e-3, look.contact));
    }
    if surf_on {
        // Bore foam trailing the main crest, swash and contact lace (`sf_water::surf_foam`), on a
        // cellular lace fixed to the water's Lagrangian points (it rides with the water) whose
        // width varies per wave; resolved lace fades to its mean once a pixel spans its cells.
        let vertical = select(1e6, path * abs(V.y), valid && path < 1e5);
        let birth = select(0.0, surf_birth(water, gw.breaking) * saturate(look.shore_foam * sea_look), trains);
        let reach = look.contact * (1.0 + water.surf5.z);
        if textured {
            // The same breakers and water's edge without their lace (`detail` 0).
            let theta = atan2(gw.crest, gw.crest_cos);
            let t = surf_foam(water, SurfInput(gw.breaking, theta, gw.swash, vertical, look.contact, 0.0, 0.5, saturate(look.shore_foam * sea_look) * select(0.0, 1.0, trains), 0.0));
            foam_fresh = (foam * foam + t.coverage * t.fresh) / max(foam + t.coverage, 1e-4);
            // The line on calm water is thin foam, torn by the texture; a breaker's edge keeps all of it.
            let edge = t.waterline * mix(water.foam_field4.y, 1.0, max(birth, swash_edge(water, gw.swash)));
            foam = 1.0 - (1.0 - foam) * (1.0 - t.bore) * (1.0 - edge);
            body *= 1.0 + t.glow;
        } else if birth > 0.0 || (look.contact > 1e-3 && vertical < reach) {
            let cells = max(water.surf2.x, 1.0);
            let cell_m = 1024.0 / cells;
            let uv = fract((water.shore3.zw + in.lagrangian) / 1024.0);
            let lace = sw_cells(uv, u32(cells), 7u);
            // The wave's count, wrapped at the whole cycles per clock period (no pop at the wrap).
            let cycles = max(round(water.swash.x * 256.0 / 6.2831853), 1.0);
            let n = floor((0.5 * 3.14159265 + max(water.surf.w, 1e-3) - gw.phase) / 6.2831853);
            let wave = u32(n - cycles * floor(n / cycles));
            let shift = vec2(sw_hash(wave, 0u, 11u), sw_hash(wave, 1u, 11u));
            let variation = sw_noise(fract(uv + shift), max(u32(cells) / 4u, 1u), 13u);
            let theta = atan2(gw.crest, gw.crest_cos);
            let detail = 1.0 - smoothstep(0.25, 1.0, footprint / cell_m);
            let t = surf_foam(water, SurfInput(gw.breaking, theta, gw.swash, vertical, look.contact, lace.x, variation, saturate(look.shore_foam * sea_look) * select(0.0, 1.0, trains), detail));
            // Look by age: fresh foam dense and bright, aged foam thinner, translucent and tinted by
            // the body's hue (bubbles on water, not paint); the whitecaps keep their own colour.
            let age = 1.0 - t.fresh;
            let hue = body / max(max(body.r, max(body.g, body.b)), 1e-4);
            let surf_rgb = mix(water.surf3.z, water.surf3.y, t.fresh) * mix(vec3(1.0), hue, water.surf3.w * age);
            let cover = t.coverage * mix(1.0, water.surf4.x, age);
            foam_rgb = (foam * vec3(0.8) + cover * surf_rgb) / max(foam + cover, 1e-4);
            foam = 1.0 - (1.0 - foam) * (1.0 - cover);
            // The under-roller glow: air injected by breaking lights the body.
            body *= 1.0 + t.glow;
            // Foam relief (height `surf4.z` m × foam) catches the light: its slope from the lace gradient.
            let slope = clamp(water.surf4.z * t.d_lace / cell_m, -1.0, 1.0) * lace.yz;
            N = normalize(N + select(-1.0, 1.0, is_front) * vec3(-slope.x, 0.0, -slope.y));
        }
    }

    // FO-2: where the carried foam knows this water it is the amount; what is made in place above stays past its border.
    if textured && water.foam_field3.x + water.foam_field3.y > 0.5 {
        var level = water.clip.w;
        @if(WATER_MESH) level = in.world_position.y;
        let c = carried_at(in.lagrangian, level);
        let fresh = foam * foam_fresh * (1.0 - c.share) + c.foam.y;
        foam = foam * (1.0 - c.share) + c.foam.x;
        foam_fresh = saturate(fresh / max(foam, 1e-4));
        // Against a thing that stands in the water (what is seen lies clearly over the known bed: not the shore), as far as the
        // water moves against it: still water has its share, and fast water no
        // more than thin foam, which the texture tears: never a solid line.
        if valid && c.share > 0.0 && look.contact > 1e-3 {
            let z = textureLoad(snapshot_depth, px, 0).r;
            if z > 0.0 {
                let seen = scene_point(in.position.xy, z).y;
                let standing = smoothstep(0.5 * c.grain, 1.5 * c.grain, seen - c.bed);
                var moves = saturate(sh.y * water.waves.x);
                moves = max(moves, saturate(length(ms.flow) * water.foam_field3.w) * ms.weight);
                @if(WATER_FLOW) moves = max(moves, saturate(speed * water.foam_field3.w));
                moves = mix(water.foam_field4.x, 1.0, moves);
                let line = 1.0 - smoothstep(0.0, look.contact, abs(in.world_position.y - seen));
                let against = min(water.foam_field3.z * moves, water.foam_field4.y) * standing * line * c.share;
                foam_fresh = mix(foam_fresh, 1.0, max(against - foam, 0.0) / max(against, 1e-4));
                foam = max(foam, against);
            }
        }
        // The whitecaps lie over what the water carries: they live on the waves, at every distance the same.
        let white = saturate(whitecap * look.whitecaps);
        foam_fresh = mix(foam_fresh, 1.0, max(white - foam, 0.0) / max(white, 1e-4));
        foam = max(foam, white);
    }

    // (The river's own foam stays at the lip; the fall has its own below.)
    @if(WATER_FALL) foam *= 1.0 - falls;
    // FO-3 RayEngine's foam (`water.foam.style`, `foam_look5.y`): the amount as RayEngine's (1 = covered, past it whitewater), the
    // roll's thickness and its slope from the pixel's neighbours (here, where the derivatives are taken in uniform control flow).
    let rayengine = textured && water.foam_look5.y > 0.5 && water.foam_look5.y < 1.5;
    let swash_style = textured && water.foam_look5.y > 1.5;
    let re_amount = re_foam_amount(foam * water.foam_look4.z);
    let re_thick = select(0.0, re_foam_thickness(re_amount, water.foam_look5.w), rayengine);
    let re_roll = re_roll_slope(dpdx(re_thick), dpdy(re_thick), foam_dx, foam_dy);
    var swash_foam = vec4<f32>(0.0);
    if textured {
        var amount = saturate(foam * water.foam_look4.z);
        foam = 0.0;
        // Swash's look is the window's simulation: past the window's border the cut look draws the foam (`foam_past_window`).
        if swash_style {
            swash_foam = swash_foam_look(in.lagrangian, foam_dx, foam_dy, max(ms.level - ms.ground, 0.0), N, V, in.position.xy, in.world_position);
            amount = foam_past_window(amount, window_weight(in.lagrangian));
        }
        // A river's foam rides the current itself, two copies overlaid as the ripples are; anything else its own points.
        var carried = array<vec2<f32>, 2>(vec2(0.0), vec2(0.0));
        var shares = vec2(1.0, 0.0);
        var copies = 1u;
        @if(WATER_FLOW) {
            if speed > 0.0 && (amount > 1e-3 || rayengine) {
                let noise = sw_noise(fract((water.shore3.zw + in.lagrangian) / 1024.0), u32(max(water.flow2.x, 1.0)), FLOW_NOISE_SEED);
                let ph = flow_phases(water.flow.x / max(water.flow.y, 1e-3) + water.flow.w * noise);
                let way = in.flow * water.flow.y;
                carried = array<vec2<f32>, 2>(-way * ph.x, -way * ph.y);
                shares = ph.zw;
                copies = 2u;
            }
        }
        if rayengine {
            if re_amount > 1e-3 {
                // The cover the amount makes of the bubbles and lace (each copy carried by the current), the roll over it solid by its
                // thickness and whiter; an opaque rough layer of the foam's colour (RayEngine `MakeCoverSurface`): no water under it.
                var cover = 0.0;
                for (var k = 0u; k < copies; k++) {
                    let at = fract((water.shore3.zw + in.lagrangian + carried[k]) / 1024.0) * 1024.0;
                    cover += shares[k] * re_foam_cover(re_amount, re_foam_detail(at, water.foam_look5.z, footprint));
                }
                let solid = re_whitewater_cover(re_thick);
                foam = max(cover, solid);
                foam_rgb = mix(water.foam_look6.xyz, min(water.foam_look6.xyz * 1.15, vec3(0.95)), solid);
                foam_rough = water.foam_look6.w;
                N = normalize(N + select(-1.0, 1.0, is_front) * vec3(-re_roll.x, 0.0, -re_roll.y));
            }
        } else if amount > 1e-3 {
            let f = foam_look(water, foam_texture, ripples_sampler, in.lagrangian, foam_dx, foam_dy, carried, shares, copies, amount, foam_fresh, V);
            foam = f.cover;
            let age = 1.0 - saturate(foam_fresh);
            let hue = body / max(max(body.r, max(body.g, body.b)), 1e-4);
            foam_rgb = mix(water.foam_look3.x, water.foam_look3.y, age) * mix(vec3(1.0), hue, water.foam_look3.z * age);
            foam_rough = water.foam_look3.w;
            // Air under the surface: the water's own hue, brighter, and less of the bed through it.
            air = f.bubbles;
            body = mix(body, foam_rgb * hue, air);
            N = normalize(N + select(-1.0, 1.0, is_front) * vec3(-f.slope.x, 0.0, -f.slope.y));
        }
    }

    // White falling water: by the air it has taken in, against the rock behind it, and as it lands.
    @if(WATER_FALL) {
        let rock = 0.5 * (1.0 - smoothstep(0.0, max(look.contact, 1e-3), fall_gap - fall_thick));
        let landing = 0.6 * (1.0 - smoothstep(0.0, 1.0, in.fall.w));
        let white = falls * (1.0 - (1.0 - saturate(water.fall.x * fall_air(in.fall.z, in.sheet.x))) * (1.0 - rock) * (1.0 - landing)) * step(1e-4, water.fall.x);
        var cover = white;
        var fresh_rgb = vec3(0.8);
        if textured && white > 1e-3 && water.foam_look5.y > 0.5 {
            // RayEngine's foam on the sheet: its cover and roll by the fall's whiteness, the same opaque layer.
            let a = re_foam_amount(white);
            let at = fract((fall_at - vec2(0.0, water.fall2.x)) / 1024.0) * 1024.0;
            let solid = re_whitewater_cover(re_foam_thickness(a, water.foam_look5.w));
            cover = max(re_foam_cover(a, re_foam_detail(at, water.foam_look5.z, max(length(fall_dx), length(fall_dy)))), solid);
            fresh_rgb = mix(water.foam_look6.xyz, min(water.foam_look6.xyz * 1.15, vec3(0.95)), solid);
            foam_rough = water.foam_look6.w;
        } else if textured && white > 1e-3 {
            let w = foam_look(water, foam_texture, ripples_sampler, fall_at - vec2(0.0, water.fall2.x) - water.shore3.zw, fall_dx, fall_dy, array<vec2<f32>, 2>(vec2(0.0), vec2(0.0)), vec2(1.0, 0.0), 1u, white, 1.0, vec3(0.0, 1.0, 0.0));
            cover = w.cover;
            fresh_rgb = vec3(water.foam_look3.x);
            foam_rough = water.foam_look3.w;
            let bubbles = falls * w.bubbles;
            air = max(air, bubbles);
            body = mix(body, fresh_rgb * body / max(max(body.r, max(body.g, body.b)), 1e-4), bubbles);
            N = normalize(N - fall_side * (fall_across * w.slope.x + fall_down * w.slope.y * fall_run));
        }
        foam_rgb = (foam * foam_rgb + cover * fresh_rgb) / max(foam + cover, 1e-4);
        foam = 1.0 - (1.0 - foam) * (1.0 - cover);
    }

    var pbr = pbr_input_new();
    pbr.material.base_color = vec4(mix(body, foam_rgb, foam), 1.0);
    // White water is lit from behind too: a fall against the sun glows.
    @if(WATER_FALL) pbr.material.diffuse_transmission = 0.4 * falls * max(foam, air);
    pbr.material.perceptual_roughness = mix(roughness, foam_rough, foam);
    pbr.material.metallic = 0.0;
    // F0 = 0.16 r^2 = 0.02 (water).
    pbr.material.reflectance = vec3(0.354);
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = N;
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = MESH_FLAGS_SHADOW_RECEIVER_BIT;
    // The surface seen from below (U2, `water.below`): a back face over an eye under it. `N` points
    // into the water (toward the eye), the view ray climbs to the surface. Inside Snell's window the
    // air's radiance along the refracted ray: the snapshot refracted as above where something
    // lies behind the surface (docks, hulls), else the environment map along it; `R` of the medium's
    // radiance at infinity; outside the window (TIR) the medium alone. Foam stays (lit as above);
    // no SSPR, no sun glitter. Radiance at the surface: the post fogs it (U3, U4b). A back face seen
    // from above (a grazing wave) keeps the front shading, as does the switch off (the A/B arm).
    // (A falling sheet has air on both sides.)
    @if(!WATER_FALL)
    if !is_front && water.below.w > 0.5 && camera.y < in.world_position.y {
        let sn = snell(dot(N, V));
        var air = vec3(0.0);
        if sn.x < 1.0 {
            if valid && path < 1e5 {
                air = behind;
            } else {
                air = environment_along(in.world_position.xyz, refract(-V, N, WATER_IOR), pbr.material.perceptual_roughness, in.position) * view.exposure;
            }
        }
        let medium = medium_at_infinity(look.absorption, look.scattering, water.below.rgb) * view.exposure;
        var below = sn.x * medium + (1.0 - sn.x) * air;
        if swash_foam.w > 0.0 {
            below = below * (1.0 - swash_foam.w) + view.exposure * swash_foam.rgb;
        }
        if foam > 0.0 {
            pbr.material.base_color = vec4(foam_rgb, 1.0);
            below = mix(below, apply_pbr_lighting(pbr).rgb, foam);
        }
        return vec4(below, 1.0);
    }
    var color = apply_pbr_lighting(pbr).rgb;
    // The sun through a thin crest, in the water's own scattering colour (`water_crest_light.wesl`), under the foam. The shadow is
    // read only where there is a crest to light.
    var crest_glow = vec3(0.0);
    if lit_crests && is_front {
        let crest = crest_share(water.crest_light, (1.0 + s.z) * (1.0 + s.w), in.height) * sea_look * (1.0 - foam);
        if crest > 0.0 {
            let li = brightest_light();
            if li != 0xffffffffu {
                let glow = crest * crest_toward(water.crest_light, V, lights.directional_lights[li].direction_to_light.xyz);
                if glow > 1e-4 {
                    crest_glow = glow * key_light_visibility(li, in.world_position.xyz, in.position.xy) * albedo * lights.directional_lights[li].color.rgb * view.exposure;
                }
            }
        }
        color += crest_glow;
    }
    let R = reflect(-V, N);
    // The sky's mirror image, read only where something replaces it: below the horizon, under a local reflection.
    var sky = vec3(0.0);
    var sky_read = false;
    @if(WATER_TERMS) var terms: Terms;
    @if(WATER_TERMS) {
        // A black surface keeps only what it mirrors; the rest is the base colour's, shared between body and foam.
        var black = pbr;
        black.material.base_color = vec4(0.0, 0.0, 0.0, 1.0);
        let mirrored = apply_pbr_lighting(black).rgb;
        let foam_part = foam * foam_rgb / max(mix(body, foam_rgb, foam), vec3(1e-5));
        terms.glint = mirrored - view.exposure * environment_specular(pbr, R);
        terms.foam = (color - crest_glow - mirrored) * foam_part;
        terms.body = (color - crest_glow - mirrored) * (1.0 - foam_part) + crest_glow;
    }
    if is_front {
        @if(WATER_TERMS) {
            sky = environment_specular(pbr, R);
            sky_read = true;
            terms.sky = select(vec3(0.0), sky, R.y >= 0.0);
            terms.down = sky - terms.sky;
        }
        // The second bounce (`water.reflection.second_bounce`): a ripple tilted so far that its reflection runs under the
        // horizon sees water there, not the sky image's ground. That water (taken as flat) mirrors the sky along the ray
        // turned up by its own Fresnel; the rest is what this water shows here: its bed through its own depth (BG-314: not a
        // bottomless sea's one colour), and its body over that depth. At the horizon both are the same ray: no edge.
        if water.reflection.w > 0.5 && R.y < 0.0 {
            sky = environment_specular(pbr, R);
            sky_read = true;
            let mirror = 0.02 + 0.98 * pow(1.0 - saturate(-R.y), 5.0);
            let F_ab = F_AB(pbr.material.perceptual_roughness, max(dot(N, V), 0.0001));
            let F0 = calculate_F0_dielectric(pbr.material.reflectance);
            let lit = (1.0 - transmittance) * medium_at_infinity(look.absorption, look.scattering, water.below.rgb);
            // (The snapshot is pre-exposed, the sky's light is not.)
            let water_there = (F0 * F_ab.x + F_ab.y) * (lit + transmittance * behind / view.exposure);
            var again = mirror * environment_specular(pbr, vec3(R.x, -R.y, R.z)) + (1.0 - mirror) * water_there;
            // (What a standing sheet mirrors downwards is the ground, not water.)
            @if(WATER_FALL) again = mix(again, sky, falls);
            color += view.exposure * (again - sky);
            sky = again;
            @if(WATER_TERMS) {
                terms.down = (1.0 - mirror) * water_there;
                terms.sky = again - terms.down;
            }
        }
    }
    // Local reflections (W-SSPR): where SSPR hits, its colour replaces the environment map's
    // specular with the same split-sum Fresnel (Bevy SSR's composition: env × (1 − hit)). The
    // snapshot is pre-exposed, the environment term is not.
    if water.reflection.y > 0.0 && is_front && valid {
        var hit = sspr_sample(N, V, pbr.material.perceptual_roughness) * (1.0 - foam);
        // Level water off the mirrored plane keeps the image as far as it slips unseen (BG-623); held map water has its own share below.
        var held = 0.0;
        @if(WATER_MAP_FLOW) held = (1.0 - ms.sea_share) * smoothstep(0.0, 1.0, ms.weight);
        hit *= mix(mirror_share(water.clip.w - water.reflection.z, distance(in.world_position.xyz, view.world_position), water.mirror.y), 1.0, held);
        @if(WATER_MESH) hit *= mirror_share(in.world_position.y - water.reflection.z, distance(in.world_position.xyz, view.world_position), water.mirror.x);
        // Held map water (a river or lake's rest body, sea share 0) mirrors in the plane `mirror_plane` chose for it
        // (J5) and keeps the environment map far from it; the sea and the shore window keep all of the SSPR.
        @if(WATER_MAP_FLOW) hit *= mix(1.0, mirror_share(ms.level - water.reflection.z, distance(in.world_position.xyz, view.world_position), water.mirror.x), (1.0 - ms.sea_share) * smoothstep(0.0, 1.0, ms.weight));
        @if(WATER_FALL) hit *= 1.0 - falls;
        if hit.a > 0.0 {
            if !sky_read { sky = environment_specular(pbr, R); }
            let NdotV = max(dot(N, V), 0.0001);
            let F0 = calculate_F0_dielectric(pbr.material.reflectance);
            let F_ab = F_AB(pbr.material.perceptual_roughness, NdotV);
            let FssEss = (F0 * F_ab.x + F_ab.y) * saturate(dot(F0, vec3(50.0 * 0.33)));
            color += FssEss * hit.rgb - hit.a * view.exposure * sky;
            @if(WATER_TERMS) {
                terms.local = FssEss * hit.rgb;
                terms.sky *= 1.0 - hit.a;
                terms.down *= 1.0 - hit.a;
            }
        }
    }
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(dot(N, V)), 5.0);
    color += (1.0 - fresnel) * (1.0 - foam) * (1.0 - air) * behind * transmittance;
    // W2: a thin film over its ground (Swash `col = mix(base, col, cover)`, `water.wgsl:323`): the scene snapshot is the
    // ground under it. Without a snapshot the film covers by dither (the draw is opaque, as a river's join above).
    if film < 1.0 {
        if valid {
            color = mix(textureLoad(snapshot_color, px, 0).rgb, color, film);
        } else {
            @if(TEMPORAL_JITTER)
            let dither = interleaved_gradient_noise(in.position.xy, globals.frame_count);
            @else
            let dither = interleaved_gradient_noise(in.position.xy, 0u);
            if film <= dither && !film_shows(0.0, saturate(ms.foam * ms.weight)) {
                discard;
            }
        }
    }
    // F1: Swash's foam look (premultiplied radiance and coverage) over the finished water inside the shore window.
    if swash_foam.w > 0.0 {
        color = color * (1.0 - swash_foam.w) + view.exposure * swash_foam.rgb;
    }
    @if(WATER_TERMS) {
        terms.bed = (1.0 - fresnel) * (1.0 - foam) * (1.0 - air) * behind * transmittance;
        terms.sky *= view.exposure;
        terms.down *= view.exposure;
        let part = u32(water.surf5.w);
        if part == 9u {
            color = slope_colour(-N.xz / max(N.y, 1e-3), 0.0);
        } else if part == 10u {
            // Only what bodies do to the water; dark where nothing is simulated (past the window, or asleep).
            let reach = (in.lagrangian - water.reactive.xy) * water.reactive.z;
            let simulated = water.reactive2.y > 0.5 && all(reach > vec2(0.0)) && all(reach < water.reactive2.xx);
            color = slope_colour(reacts.yz, 0.1) * select(0.15, 1.0, simulated);
        } else {
            color = show_terms(terms, part);
        }
    }

    return vec4(color, 1.0);
}
