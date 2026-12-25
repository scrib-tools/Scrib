// Terrain main pass: CDLOD vertex (common.wesl) and a PBR fragment that
// builds Bevy's PbrInput from height-blended splat layers (surface.wesl), so shadows,
// clustered lights, fog and atmosphere match every other object.

import super::common;
import super::common::{MIN_LOD, DEBUG_LOD, DEBUG_WIREFRAME, DEBUG_NO_SPECULAR, DEBUG_NO_INDIRECT, DEBUG_NO_ENV_SPECULAR, DEBUG_PROBE, DEBUG_PROBE_ALBEDO, world_xz, origin_y, debug_flags, base_reflectance, shade_levels, shade_normal, height_at, pf, P_GROUND_SAND};
import super::surface::terrain_surface;
import super::far_shadow::far_shadow_term;
// C4: the Swash sand look on sand layers (`terrain_sand.wesl` verbatim, `terrain_sand_fit.wesl` its glue).
@if(SAND_LOOK)
import super::common::{sand_grain_color, sand_grain_shape, sand_detail_color, sand_detail_shape, sand_noise, sand_ripple, sand_sampler};
@if(SAND_LOOK)
import super::terrain_sand::{sand_shade, sand_shadeFilm};
@if(SAND_LOOK)
import super::terrain_sand;
@if(SAND_LOOK)
import super::terrain_sand_fit;
// Surface weather (surface-weather.md "Shader integration"): the shared layer on the view's
// bindings (vendored bevy_pbr patch "SW"; the def comes with the view, main pass only).
@if(SURFACE_WEATHER)
import sf_surface_bevy::layer::{
    SurfaceInput, CLASS_TERRAIN, surface_porosity, surface_puddle_flat, surface_up_of_gradient,
};
@if(SURFACE_WEATHER)
import sf_surface_bevy::view::{apply_surface_weather, surface_puddles_on, surface_sky_visibility};
// The far forest (big-world-rendering.md "T2 in the terrain"; the def comes with a filled `CanopyLayer`).
@if(CANOPY)
import sf_bigworld_bevy::shaders::canopy::{canopy_lift, canopy_surface};
import bevy_pbr::render::{
    pbr_types::{PbrInput, pbr_input_new, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing, calculate_view},
    mesh_bindings::mesh,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
    clustered_forward::{view_fragment_cluster_index, unpack_clusterable_object_index_ranges},
    view_transformations::position_world_to_clip,
    pbr_lighting::{LAYER_BASE, LayerLightingInput, perceptualRoughnessToRoughness},
};
@if(ENVIRONMENT_MAP)
import bevy_pbr::light_probe::environment_map;
@if(SCREEN_SPACE_AMBIENT_OCCLUSION)
import bevy_pbr::render::mesh_view_bindings::screen_space_ambient_occlusion_texture;
@if(SCREEN_SPACE_AMBIENT_OCCLUSION)
import bevy_pbr::ssao::utils::ssao_multibounce;

/// Specular occlusion from an ambient visibility term, as StandardMaterial
/// does it (bevy_pbr pbr_fragment.wesl): Lagarde and de Rousiers 2014,
/// "Moving Frostbite to Physically Based Rendering".
fn specular_occlusion(n_dot_v: f32, visibility: f32, perceptual_roughness: f32) -> f32 {
    let roughness = perceptualRoughnessToRoughness(perceptual_roughness);
    return saturate(pow(n_dot_v + visibility, exp2(-16.0 * roughness - 1.0)) - 1.0 + visibility);
}

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
}

struct TerrainVertexOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) grid: vec2<f32>,
    @location(2) lod: f32,
    @location(3) @interpolate(flat) instance_index: u32,
    /// Raised cover without prints, unweighted, and its distance weight (W6b; 0 without surface
    /// weather): x's slope times y tilts the normal.
    @location(4) raise: vec2<f32>,
    /// Ground window (C3): the layer 3 height change (m, unweighted) and its weight (0 without the def, off the
    /// window or at its faded edge): x's slope times y tilts the normal.
    @location(5) ground: vec2<f32>,
}

@vertex
fn vertex(v: Vertex) -> TerrainVertexOutput {
    let t = common::terrain_vertex(v.position.xz, v.instance_index, true);
    var out: TerrainVertexOutput;
    var p = t.position;
    out.raise = vec2<f32>(0.0);
    out.ground = vec2<f32>(0.0);
    // Raised cover (W6b): the same displacement as the prepass (`common::terrain_raise`).
@if(SURFACE_WEATHER) {
    let r = common::terrain_raise(t);
    p.y += r.x;
    out.raise = vec2<f32>(r.w, t.raise_w);
}
    // Ground window (C3, `common::ground_window_at`): layer 3's displacement, added as the raised cover is.
@if(GROUND_WINDOW) {
    let g = common::ground_window_at(t.position.xz, false);
    p.y += g.x * g.y;
    out.ground = g;
}
@if(CANOPY)
    p.y += canopy_lift(t.position, t.lod);
    out.world_position = vec4<f32>(p, 1.0);
    out.position = position_world_to_clip(p);
    out.grid = t.grid;
    out.lod = t.lod;
    out.instance_index = v.instance_index;
    return out;
}

fn lod_color(lod: f32) -> vec3<f32> {
    var palette = array<vec3<f32>, 15>(
        vec3<f32>(0.6, 1.0, 1.0), vec3<f32>(0.8, 1.0, 0.6), vec3<f32>(1.0, 0.85, 0.6),
        vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(1.0, 0.4, 0.8), vec3<f32>(1.0, 0.2, 0.2), vec3<f32>(1.0, 0.6, 0.1),
        vec3<f32>(1.0, 1.0, 0.2), vec3<f32>(0.4, 1.0, 0.2), vec3<f32>(0.1, 0.9, 0.7), vec3<f32>(0.2, 0.6, 1.0),
        vec3<f32>(0.4, 0.3, 1.0), vec3<f32>(0.7, 0.3, 0.9), vec3<f32>(0.5, 0.5, 0.5), vec3<f32>(0.2, 0.2, 0.2),
    );
    let i = clamp(i32(floor(lod)) - MIN_LOD, 0, 13);
    return mix(palette[i], palette[i + 1], fract(lod));
}

/// The ground at render XZ `xz` for surface weather's puddles (surface-weather.md
/// W4; CPU twin `sf_surface::layer::ground`), from the height clipmap (R32F, the
/// finest resident level; not the detail displacement), heights 2 m out along
/// ±X and ±Z: xy the slope (central differences over 4 m, rise per meter; the
/// puddle gate), z the concavity (their mean minus the height here, meters,
/// >= 0: a hollow; ridges and even slopes give 0).
fn terrain_ground(xz: vec2<f32>) -> vec3<f32> {
    let r = 2.0;
    let px = height_at(xz + vec2<f32>(r, 0.0), 0u);
    let nx = height_at(xz - vec2<f32>(r, 0.0), 0u);
    let pz = height_at(xz + vec2<f32>(0.0, r), 0u);
    let nz = height_at(xz - vec2<f32>(0.0, r), 0u);
    let basin = max(0.25 * (px + nx + pz + nz) - height_at(xz, 0u), 0.0);
    return vec3<f32>(vec2<f32>(px - nx, pz - nz) / (2.0 * r), basin);
}

/// Surface weather W6b: the ground normal `n` tilted by the slope of the raised cover (`raise.x`,
/// unweighted, interpolated per vertex, without prints: their slope joins per pixel in the layer,
/// W6a), from its screen derivatives against those of world XZ, scaled by the distance weight
/// `raise.y`: the tilt fades with the displacement, but the fade's own ramp never shades (as a
/// normal map's strength fades with a displacement fade). Per-vertex central differences would
/// cost four more exposure lookups (18 gathers each) per vertex in both passes.
fn raised_normal(n: vec3<f32>, xz: vec2<f32>, raise: vec2<f32>) -> vec3<f32> {
    let ax = dpdx(xz);
    let ay = dpdy(xz);
    let r = vec2<f32>(dpdx(raise.x), dpdy(raise.x)) * raise.y;
    let det = ax.x * ay.y - ax.y * ay.x;
    if abs(det) < 1e-12 || all(r == vec2<f32>(0.0)) {
        return n;
    }
    let g = vec2<f32>(ay.y * r.x - ax.y * r.y, ax.x * r.y - ay.x * r.x) / det;
    return normalize(n / max(n.y, 0.05) - vec3<f32>(g.x, 0.0, g.y));
}

/// Distance to the nearest triangle edge in pixels (quads split along the
/// canonical (i, j)-(i+1, j+1) diagonal).
fn edge_pixels(grid: vec2<f32>) -> f32 {
    let f = fract(grid);
    let w = max(fwidth(grid), vec2<f32>(1e-5));
    let e = min(min(f.x, 1.0 - f.x) / w.x, min(f.y, 1.0 - f.y) / w.y);
    let diag = abs(fract(grid.x - grid.y + 0.5) - 0.5) / (w.x + w.y);
    return min(e, diag);
}

/// The sky irradiance on the sand normal (Bevy's environment map; `sand_shade`'s `skyLight` scale, C4), 0 without one.
@if(SAND_LOOK && ENVIRONMENT_MAP)
fn sand_sky_irradiance(P: vec3<f32>, n: vec3<f32>, frag: vec2<f32>) -> vec3<f32> {
    var layer: LayerLightingInput;
    layer.N = n;
    layer.R = n;
    layer.NdotV = 1.0;
    layer.perceptual_roughness = 1.0;
    layer.roughness = 1.0;
    let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), vec4<f32>(P, 1.0));
    var ranges = unpack_clusterable_object_index_ranges(view_fragment_cluster_index(frag, view_z, false));
    return environment_map::compute_radiances(layer, &ranges, P, false).irradiance;
}

/// The environment map's radiance along `dir` at `roughness` (C4): `sand_shade`'s blurred sky mirror and the film's
/// sharp reflection, no sky visibility yet.
@if(SAND_LOOK && ENVIRONMENT_MAP)
fn sand_sky_radiance(P: vec3<f32>, dir: vec3<f32>, roughness: f32, frag: vec2<f32>) -> vec3<f32> {
    var layer: LayerLightingInput;
    layer.N = dir;
    layer.R = dir;
    layer.NdotV = 1.0;
    layer.perceptual_roughness = roughness;
    layer.roughness = perceptualRoughnessToRoughness(roughness);
    let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), vec4<f32>(P, 1.0));
    var ranges = unpack_clusterable_object_index_ranges(view_fragment_cluster_index(frag, view_z, false));
    return environment_map::compute_radiances(layer, &ranges, P, true).radiance;
}

@fragment
fn fragment(in: TerrainVertexOutput) -> @location(0) vec4<f32> {
    let xz = in.world_position.xz;
    let wxz = world_xz(xz);
    let wpos = vec3<f32>(wxz.x, in.world_position.y + origin_y(), wxz.y);
    // Derivatives in uniform control flow, for every texture fetch below.
    let dpx = dpdx(wpos);
    let dpy = dpdy(wpos);
    let edges = edge_pixels(in.grid);
    let debug = debug_flags();

    // The undisplaced ground normal: surface weather accumulates on it (SW-5b); the raise only
    // tilts the lighting normal, so the amounts never follow the camera-faded displacement.
    // WG-LOD: from the finest resident height level for the camera, not the mesh LOD (`shade_levels`).
    let shade = shade_levels(xz, in.lod);
    let n_ground = shade_normal(xz, shade);
    var n_geo = n_ground;
@if(SURFACE_WEATHER)
    n_geo = raised_normal(n_geo, xz, in.raise);
@if(GROUND_WINDOW)
    n_geo = raised_normal(n_geo, xz, in.ground);
    let dist = distance(view.world_position, in.world_position.xyz);
    // Standing water (W4): only while puddles are on, where the ground is level.
    var puddles = false;
@if(SURFACE_WEATHER)
    puddles = surface_puddles_on() && surface_puddle_flat(n_ground.y) > 0.0;
    var s = terrain_surface(xz, wpos, dpx, dpy, n_geo, n_geo, dist, in.lod, shade, puddles);
@if(CANOPY)
    s = canopy_surface(s, in.world_position.xyz, n_ground, dpx, dpy);
    var ao = s.ao;
    var albedo = s.albedo;
    // Numbers, not a look (terrain.md "Verification"): the surface albedo, unlit, and the dominant layer's mip.
    if (debug & DEBUG_PROBE_ALBEDO) != 0u {
        return vec4<f32>(albedo, s.probe.w);
    }

    if (debug & DEBUG_LOD) != 0u {
        albedo = lod_color(in.lod) * 0.6;
    }

    // C4: the sand look (`terrain.sand_look.style`, `P_GROUND_SAND.z`: 0 off, 1 swash, 2 texture) on sand layers,
    // weighted by their share of the drawn surface. `swash` everywhere: the window's sand state inside, Swash's dry
    // far state outside, blended over the window's last 3 m (`sand_state_at`), so no edge shows. `texture` only
    // inside the window, times its weight (`domain_mask` x fade): nothing at the square's edge and outside it.
    var roughness = s.roughness;
    var reflectance_scale = 1.0;
    var sand_mode = 0.0;
    var sand_w = 0.0;
    var sand_state = vec4<f32>(0.0);
    var sand_under = 0.0;
    var film_cover = 0.0;
    var film_slope = vec2<f32>(0.0);
@if(SAND_LOOK) {
    let sand_env = pf(P_GROUND_SAND);
    sand_mode = sand_env.z;
    if sand_mode > 0.5 && s.sand > 0.0 {
        sand_w = s.sand * select(1.0, common::ground_window_uv(xz).x, sand_mode > 1.5);
    }
    if sand_w > 0.0 {
        sand_state = terrain_sand_fit::sand_state_at(xz, wxz, wpos.y, sand_env.x);
        sand_under = terrain_sand_fit::sand_submerged_at(xz, wpos.y, sand_env.x);
    }
    // `texture`: the waves' wetting of the layer's own texture before the lights (`sand_wetting`), the film after.
    if sand_mode > 1.5 && sand_w > 0.0 {
        let wet = terrain_sand_fit::sand_wetting(albedo, roughness, wxz, dpx.xz, dpy.xz, sand_state, sand_under, sand_env.y, sand_noise, sand_sampler);
        albedo = mix(albedo, wet.albedo, sand_w);
        roughness = mix(roughness, wet.roughness, sand_w);
        reflectance_scale = mix(1.0, wet.specular, sand_w);
        film_cover = wet.film.coverage;
        film_slope = wet.film.slope;
    }
}

    var pbr: PbrInput = pbr_input_new();
    pbr.material.base_color = vec4<f32>(albedo, 1.0);
    pbr.material.perceptual_roughness = clamp(roughness, 0.045, 1.0);
    pbr.material.metallic = 0.0;
    // The ground's reflectance (TerrainSettings::reflectance), before surface weather mixes
    // wet film and puddles toward water's, so rain sheen builds on it.
    pbr.material.reflectance = vec3<f32>(base_reflectance() * reflectance_scale);
    pbr.material.flags = STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = n_geo;
    pbr.N = s.n;
    pbr.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr.V = calculate_view(in.world_position, pbr.is_orthographic);
    pbr.flags = mesh[in.instance_index].flags;
@if(SURFACE_WEATHER) {
    var si: SurfaceInput;
    si.world_pos = in.world_position.xyz;
    si.height = s.height;
    si.relief = s.relief;
    // Puddles (W4) only on level ground: the steeper of the clipmap normal here and the
    // height field over 4 m (the filtered 8-bit normal of a coarse LOD reads gentle slopes as
    // level). The concavity raises the pool score in hollows. Only while puddles are on.
    si.ground_n = n_ground;
    si.level_up = n_ground.y;
    si.basin = 0.0;
    if puddles {
        let ground = terrain_ground(xz);
        si.level_up = min(n_ground.y, surface_up_of_gradient(ground.xy));
        si.basin = ground.z;
    }
    si.porosity = surface_porosity(0.0, pbr.material.perceptual_roughness);
    si.surface_class = CLASS_TERRAIN;
    si.instance_wet = 0.0;
    si.grows = true;
    si.footprint = max(length(dpx), length(dpy));
    si.dpdx = dpx;
    si.dpdy = dpy;
    // Water fills the cracks: the layer's occlusion does not darken its surface.
    ao = mix(ao, 1.0, apply_surface_weather(&pbr, si));
}
    // Ambient occlusion as StandardMaterial applies it: the layer AO, SSAO
    // (multibounce) when the view has it, and specular occlusion from the
    // combined visibility so the env map's grazing Fresnel is occluded too.
    // After the surface layer, so wetness roughness feeds the specular term.
    let n_dot_v = max(dot(pbr.N, pbr.V), 1e-4);
    var visibility = ao;
    var diffuse_occlusion = vec3<f32>(ao);
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) {
    let ssao = textureLoad(screen_space_ambient_occlusion_texture, vec2<i32>(in.position.xy - view.main_pass_viewport.xy), 0i).r;
    diffuse_occlusion = min(diffuse_occlusion, ssao_multibounce(ssao, pbr.material.base_color.rgb));
    visibility = min(visibility, ssao);
}
    pbr.diffuse_occlusion = diffuse_occlusion;
    pbr.specular_occlusion = specular_occlusion(n_dot_v, visibility, pbr.material.perceptual_roughness);
    // RO-16 veil diagnosis (scaffold: remove with the veil fix): the terrain without specular
    // (every lobe: sun, lamps, env map, flat ambient) or without indirect light (env map, flat
    // ambient, GI), live from the console (`flip terrain_specular`, `flip terrain_indirect`).
    if (debug & DEBUG_NO_SPECULAR) != 0u {
        pbr.material.reflectance = vec3<f32>(0.0);
    }
    // Env-map specular alone (Bevy multiplies only that lobe by `specular_occlusion`; the flat
    // ambient's specular rides on `diffuse_occlusion`): `flip terrain_env_specular`.
    if (debug & DEBUG_NO_ENV_SPECULAR) != 0u {
        pbr.specular_occlusion = 0.0;
    }
    if (debug & DEBUG_NO_INDIRECT) != 0u {
        pbr.diffuse_occlusion = vec3<f32>(0.0);
        pbr.specular_occlusion = 0.0;
    }
    // Terrain shadows past the cascades (Bevy multiplies its CSM term by the
    // factor) and the dithered cascade end (the lighting position).
    let far = far_shadow_term(in.world_position, pbr.N, in.position.xy);
    pbr.directional_shadow_factor = far.factor;
    pbr.world_position = far.position;
    var color = apply_pbr_lighting(pbr);
    // `DEBUG_PROBE`: the sand look's applied weight (w of the probe).
    var probe_sand_look = 0.0;
    // C4, after the lights: `swash` replaces the lit ground by Swash's sand (`sand_shade` + `sand_shadeFilm` on our
    // sun, sky, shadow and ambient), `texture` lays Swash's film (`sand_shadeFilm`) over the lit layer texture; both
    // blended by `sand_w` (see above). Off, or on other layers, the terrain's own shading and layer textures stay.
@if(SAND_LOOK) {
    if sand_w > 0.0 {
        let sand_env = pf(P_GROUND_SAND);
        let sea = sand_env.x;
        let macro_slope = -n_ground.xz / max(n_ground.y, 0.05);
        // The key light: the brightest directional light (pre-exposure illuminance, as Bevy uses it).
        var li = 0xffffffffu;
        var best = 0.0;
        for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
            let c = lights.directional_lights[i].color.rgb;
            let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
            if lum > best {
                best = lum;
                li = i;
            }
        }
        var sun_dir = vec3<f32>(0.0, 1.0, 0.0);
        var sun_light = vec3<f32>(0.0);
        if li != 0xffffffffu {
            let light = lights.directional_lights[li];
            sun_dir = light.direction_to_light.xyz;
            var shadow = 1.0;
            if (light.flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
                let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), pbr.world_position);
                shadow = fetch_directional_shadow(li, pbr.world_position, pbr.world_normal, view_z, in.position.xy);
                shadow *= mix(1.0, pbr.directional_shadow_factor, light.shadow_fade);
            }
            sun_light = light.color.rgb * shadow;
        }
        let eye = pbr.V;
        var sky_vis = 1.0;
        @if(SURFACE_WEATHER) {
            sky_vis = surface_sky_visibility(in.position.xy, view.main_pass_viewport, view.clip_from_view[3][2] / in.position.z);
        }
        if sand_mode > 1.5 {
            // `texture`: Swash's film and its sky mirror over the lit layer texture (`sand_wetting` set the film).
            if film_cover > 0.0 {
                var film: terrain_sand::sand_Film;
                film.coverage = film_cover;
                film.slope = film_slope;
                let skin = normalize(vec3<f32>(-(macro_slope.x + film_slope.x), 1.0, -(macro_slope.y + film_slope.y)));
                var film_mirror = vec3<f32>(0.0);
                @if(ENVIRONMENT_MAP) {
                    film_mirror = sand_sky_radiance(in.world_position.xyz, reflect(-eye, skin), 0.0, in.position.xy) * sky_vis;
                }
                let base = color.rgb / max(view.exposure, 1e-6);
                let lit = sand_shadeFilm(film, base, skin, eye, sun_dir, sun_light, film_mirror);
                color = vec4<f32>(mix(color.rgb, view.exposure * lit, sand_w), color.a);
            }
        } else {
            let wind = terrain_sand_fit::sand_wind_dir();
            let look = terrain_sand_fit::sand_look(
                wxz, wpos.y, dpx.xz, dpy.xz, macro_slope, sand_state, sea, sand_under, wind, sand_env.y, sun_dir, eye,
                sand_grain_color, sand_grain_shape, sand_detail_color, sand_detail_shape, sand_noise, sand_ripple, sand_sampler,
            );
            var sky_light = lights.ambient_color.rgb;
            var sky_mirror = vec3<f32>(0.0);
            var film_mirror = vec3<f32>(0.0);
            @if(ENVIRONMENT_MAP) {
                sky_light += sand_sky_irradiance(in.world_position.xyz, look.normal, in.position.xy) * sky_vis;
                sky_mirror = sand_sky_radiance(in.world_position.xyz, reflect(-eye, look.normal), look.surface.roughness, in.position.xy) * sky_vis;
                film_mirror = sand_sky_radiance(in.world_position.xyz, reflect(-eye, look.skin), 0.0, in.position.xy) * sky_vis;
            }
            let base = sand_shade(look.surface, look.normal, eye, sun_dir, sun_light, sky_light, sky_mirror, s.ao);
            let lit = sand_shadeFilm(look.film, base, look.skin, eye, sun_dir, sun_light, film_mirror);
            color = vec4<f32>(mix(color.rgb, view.exposure * lit, sand_w), color.a);
        }
        probe_sand_look = sand_w;
    }
}
    pbr.world_position = in.world_position;
    if (debug & DEBUG_WIREFRAME) != 0u {
        let line = 1.0 - smoothstep(0.5, 1.5, edges);
        color = vec4<f32>(mix(color.rgb, vec3<f32>(0.0), line * 0.85), color.a);
    }
    // Numbers, not a look (terrain.md "Verification"): near share, splat weight sum, sand layer share, sand look weight.
    if (debug & DEBUG_PROBE) != 0u {
        return vec4<f32>(s.probe.xyz, probe_sand_look);
    }
    return main_pass_post_lighting_processing(pbr, color);
}
