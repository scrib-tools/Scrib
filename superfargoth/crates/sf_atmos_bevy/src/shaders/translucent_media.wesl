// The translucent media volume (render-order.md rule 1, BG-16): what an opaque pixel at each
// slice's far boundary gets from Bevy's `render_sky` (the aerial perspective) and the fog
// composite (froxels, then the analytic layers), so a blended surface drawn after both fogs itself
// with one fetch (`sf_render_order_bevy::translucent_fog` `froxel_fog_lookup`). Hillaire 2020
// (EGSR, section 5.4): the aerial perspective volume applied to translucents, in-scatter in RGB,
// the mean transmittance in A. CPU twin: `sf_atmos::translucent::media_texel` (change both
// together).
//
// The slices continue the froxels' exponential slicing past their far end to `reach`: texel `s`
// holds the medium to `near (reach / near)^((s + 1) / slices)`; past `reach` the last slice holds.
//
// One invocation fills a tile's whole column. It runs after the cloud resolve and the sun
// visibility, and takes every term the opaque pixel takes (BG-16 round 3, BG-293): the ground-fog
// bank ratio marched slice by slice to the texel's own distance (the traced one belongs to the
// depth behind the translucent), the resolved clouds nearer than the texel, and the sun
// visibility on the fog and the haze, and the far weather (rain curtains, fog by location) up to the
// texel's own distance. A cloud counts whole from its mean distance on (BG-301).

import bevy_pbr::atmosphere::bindings::{view, settings, atmosphere_lut_sampler};
import bevy_pbr::atmosphere::bruneton_functions::sample_transmittance_lut_segment;
import bevy_pbr::atmosphere::functions::{sample_aerial_view_lut, get_view_position, uv_to_ray_direction};
import bevy_render::view::apply_hdr_ceiling;
import super::fog::{fog_phase, layer_depth};
import super::fog_bank::fog_bank_mask;
import super::froxel_common::{Froxels, froxel_fog, cloud_in_fog};
import super::far_weather::medium_to;
import super::sun_vis_common::{SunVisUse, SunVisColumn, sun_vis_column, sun_vis_at};

// Field order is the layout: it matches `MediaUniform` (render.rs).
struct Media {
    // The first slice boundary (the froxels' `near`), m.
    near: f32,
    // The last slice boundary, m.
    reach: f32,
    // Slices (the froxels' plus the far ones), as a float.
    slices: f32,
    // `sky.translucent_fog.far_media`: 1 the whole medium; 0 the froxels alone (the A/B arm).
    far_media: u32,
    // 1: the resolved cloud textures were written this frame.
    clouds: u32,
    // The clouds' reach (`Clouds.far`): an open texel's cut depth, m.
    clouds_far: f32,
    // `Clouds.cloud_fog`: the clouds sit inside the fog column.
    cloud_fog: u32,
    // The far weather's reach (m); 0: it has no volume this frame.
    far_reach: f32,
    // The rendered size of the scene depth, px (`sky.translucent_fog.depth_cut`); 0: every slice is written.
    depth_width: f32,
    depth_height: f32,
};

@group(1) @binding(0) var<uniform> fx: Froxels;
// The froxels' integrated volume (rgb in-scatter, pre-exposed; a transmittance).
@group(1) @binding(1) var froxel_volume: texture_3d<f32>;
@group(1) @binding(2) var froxel_sampler: sampler;
// `fog_light.wesl`: sky fill (texel 0), key light seen (1), its direction (2).
@group(1) @binding(3) var fog_light: texture_2d<f32>;
@group(1) @binding(4) var<uniform> slicing: Media;
// The shared `TranslucentFog` volume: rgb in-scatter (pre-exposed), a transmittance.
@group(1) @binding(5) var media_out: texture_storage_3d<rgba16float, write>;
// The resolved clouds (`cloud_resolve.wesl`): colour, and (distance, bank, cut depth, bank).
@group(1) @binding(6) var cloud_color: texture_2d<f32>;
@group(1) @binding(7) var cloud_dist: texture_2d<f32>;
// The bank noise (the froxel inject's bindings).
@group(1) @binding(8) var weather_texture: texture_2d<f32>;
@group(1) @binding(9) var noise_sampler: sampler;
// The sun visibility and the key light's aerial LUT, as the composite binds them.
@group(1) @binding(10) var<uniform> sun_vis: SunVisUse;
@group(1) @binding(11) var sun_vis_texture: texture_2d<f32>;
@group(1) @binding(12) var aerial_key_lut: texture_3d<f32>;
// The far weather's volume (`far_weather_march.wesl`).
@group(1) @binding(13) var far_volume: texture_3d<f32>;
// The valley fog's optical depth, as the composite reads it.
@group(1) @binding(14) var valley_volume: texture_3d<f32>;
// The scene depth the blended surfaces are tested against (reverse Z).
@group(1) @binding(15) var scene_depth: texture_depth_2d;

// Cloud taps across a tile, per side (the tile is ~5-8 resolved texels wide).
const TAPS: i32 = 4; // tunables: const (layout: the tap array)
var<private> tap_color: array<vec4<f32>, 16>;
// (cloud distance, cut depth).
var<private> tap_dist: array<vec2<f32>, 16>;

// `cloud_composite.wesl` `sample_aerial_key` on this pass's binding.
fn sample_aerial_key(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let t_max = settings.aerial_view_lut_max_distance;
    let num_slices = f32(settings.aerial_view_lut_size.z);
    let uvw = vec3(uv, saturate(t / t_max - 0.5 / num_slices));
    let sample = textureSampleLevel(aerial_key_lut, atmosphere_lut_sampler, uvw, 0.0);
    return exp(sample.rgb) * saturate(t / (t_max / num_slices));
}

struct CloudFront {
    color: vec4<f32>,
    dist: f32,
    opacity: f32,
};

// The clouds nearer than `d`: the composite's occlusion test per tap. A tap whose ray geometry cut
// short of `d` knows nothing of the clouds past the cut, so it counts only when every tap was
// cut. CPU twin: `sf_atmos::translucent::clouds_before`.
fn clouds_before(d: f32) -> CloudFront {
    var acc = vec4(0.0);
    var total = 0.0;
    var dist = 0.0;
    var seen = 0.0;
    for (var i = 0; i < TAPS * TAPS; i += 1) {
        let t = tap_dist[i];
        let w = select(1e-4, 1.0, t.y * 1.1 + 5.0 >= min(d, slicing.clouds_far));
        let c = select(tap_color[i], vec4(0.0, 0.0, 0.0, 1.0), t.x > d * 1.02 + 10.0);
        acc += c * w;
        total += w;
        dist += t.x * w * (1.0 - c.a);
        seen += w * (1.0 - c.a);
    }
    var out: CloudFront;
    out.color = acc / total;
    out.opacity = seen / total;
    out.dist = select(d, min(dist / max(seen, 1e-12), d), out.opacity > 1e-4);
    return out;
}

// What every slice of a column shares of `clouds_before`: the nearest and farthest cloud, the shortest
// cut, and the sums with every tap in. CPU twin: `sf_atmos::translucent::CloudColumn`.
struct CloudColumn {
    nearest: f32,
    farthest: f32,
    cut: f32,
    color: vec4<f32>,
    dist: f32,
    opacity: f32,
};

fn cloud_column() -> CloudColumn {
    var out = CloudColumn(1e30, 0.0, 1e30, vec4(0.0), 0.0, 0.0);
    for (var i = 0; i < TAPS * TAPS; i += 1) {
        let c = tap_color[i];
        let t = tap_dist[i];
        // A clear tap adds the same whatever its distance.
        if any(c != vec4(0.0, 0.0, 0.0, 1.0)) {
            out.nearest = min(out.nearest, t.x);
            out.farthest = max(out.farthest, t.x);
        }
        out.cut = min(out.cut, t.y);
        out.color += c;
        out.dist += t.x * (1.0 - c.a);
        out.opacity += 1.0 - c.a;
    }
    let n = f32(TAPS * TAPS);
    out.color /= n;
    out.dist /= max(out.opacity, 1e-12);
    out.opacity /= n;
    return out;
}

// `clouds_before` without its loop where the taps agree: `d` in front of every cloud, or behind every
// one with no tap cut short of it.
fn clouds_at(column: CloudColumn, d: f32) -> CloudFront {
    let edge = d * 1.02 + 10.0;
    if column.nearest > edge {
        return CloudFront(vec4(0.0, 0.0, 0.0, 1.0), d, 0.0);
    }
    if column.farthest <= edge && column.cut * 1.1 + 5.0 >= min(d, slicing.clouds_far) {
        return CloudFront(column.color, select(d, min(column.dist, d), column.opacity > 1e-4), column.opacity);
    }
    return clouds_before(d);
}

// The bank march, one slice further ([a, b] along the ray): (plain, noisy, optical depth so far),
// the trace's `bank_modulation` sums. CPU twin: `sf_atmos::translucent::bank_step`.
fn bank_step(bank: vec3<f32>, rd: vec3<f32>, h_cam: f32, mu: f32, a: f32, b: f32) -> vec3<f32> {
    let f = fx.fog;
    let tau = layer_depth(f.bank_density, f.bank_falloff, f.bank_base, h_cam + mu * a, mu, b - a);
    if tau <= 1e-7 {
        return bank;
    }
    let mask = fog_bank_mask(f, weather_texture, noise_sampler, view.world_position + rd * 0.5 * (a + b));
    let w = tau * exp(-bank.z);
    return bank + vec3(w, w * mask, tau * mask);
}

// The furthest scene depth (reverse Z: the smallest) of the group's tiles and the ring around them.
const RING: u32 = 10u; // tunables: const (layout: the 8x8 group and one tile on each side)
var<workgroup> tile_depth: array<f32, 100>;

fn furthest_depth(tile: vec2<i32>, size: vec2<u32>) -> f32 {
    let px = vec2(slicing.depth_width, slicing.depth_height) / vec2<f32>(size);
    let last = vec2<i32>(vec2(slicing.depth_width, slicing.depth_height)) - 1;
    let t = vec2<f32>(clamp(tile, vec2(0), vec2<i32>(size) - 1));
    let lo = vec2<i32>(floor(t * px));
    let hi = min(vec2<i32>(ceil((t + 1.0) * px)) - 1, last);
    var z = 1.0;
    for (var y = lo.y; y <= hi.y && z > 0.0; y += 1) {
        for (var x = lo.x; x <= hi.x; x += 1) {
            z = min(z, textureLoad(scene_depth, vec2(x, y), 0));
        }
    }
    return z;
}

// How far along this tile's rays a blended surface can still show: the furthest solid pixel a bilinear
// lookup in this texel can lie on (the tile and the ones around it), as a distance along the most slanted
// ray there. Sky: no end. Texels past it are never read (blended surfaces are depth tested) and keep what
// an earlier frame wrote. CPU twin of the slice rule: `sf_atmos::translucent::TranslucentGrid::slices_to`.
fn column_end(local: vec2<u32>, uv: vec2<f32>, size: vec2<u32>) -> f32 {
    if slicing.depth_width == 0.0 {
        return 1e30;
    }
    var z = 1.0;
    for (var y = 0u; y < 3u; y += 1u) {
        for (var x = 0u; x < 3u; x += 1u) {
            z = min(z, tile_depth[(local.y + y) * RING + local.x + x]);
        }
    }
    if z <= 0.0 {
        return 1e30;
    }
    let ndc = abs(uv * 2.0 - 1.0) + 3.0 / vec2<f32>(size);
    let slant = ndc * vec2(view.view_from_clip[0][0], view.view_from_clip[1][1]);
    return view.clip_from_view[3][2] / z * sqrt(1.0 + dot(slant, slant));
}

@compute @workgroup_size(8, 8, 1)
fn media(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>, @builtin(local_invocation_index) index: u32) {
    if slicing.depth_width > 0.0 {
        let origin = vec2<i32>(id.xy - local.xy) - 1;
        let grid = textureDimensions(media_out).xy;
        for (var i = index; i < RING * RING; i += 64u) {
            tile_depth[i] = furthest_depth(origin + vec2<i32>(vec2(i % RING, i / RING)), grid);
        }
    }
    workgroupBarrier();
    let size = textureDimensions(media_out);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size.xy);
    let rd = uv_to_ray_direction(uv);
    let far_media = slicing.far_media != 0u;
    let with_fog = fx.fog.enabled != 0u;

    let ro_c = view.world_position - fx.planet_center;
    let r_cam = length(ro_c);
    let h_cam = r_cam - fx.inner_radius;
    let mu_fog = dot(ro_c / r_cam, rd);
    var key = vec3(0.0);
    var ambient = vec3(0.0);
    var key_is_sun = false;
    if with_fog {
        let key_dir = textureLoad(fog_light, vec2(2, 0), 0).xyz;
        key = textureLoad(fog_light, vec2(1, 0), 0).rgb * fog_phase(fx.fog.phase_g, dot(rd, key_dir));
        ambient = textureLoad(fog_light, vec2(0, 0), 0).rgb * fx.fog.ambient;
        key_is_sun = sun_vis.enabled != 0u && dot(key_dir, sun_vis.light_dir) > 0.99;
    }
    let with_clouds = far_media && slicing.clouds != 0u;
    if with_clouds {
        let half = vec2<f32>(textureDimensions(cloud_dist));
        for (var i = 0; i < TAPS * TAPS; i += 1) {
            let o = (vec2<f32>(vec2(i % TAPS, i / TAPS)) + 0.5) / f32(TAPS);
            let q = min(vec2<i32>((vec2<f32>(id.xy) + o) / vec2<f32>(size.xy) * half), vec2<i32>(half) - 1);
            tap_color[i] = textureLoad(cloud_color, q, 0);
            tap_dist[i] = textureLoad(cloud_dist, q, 0).xz;
        }
    }

    let end = column_end(local.xy, uv, size.xy);
    var clouds: CloudColumn;
    if with_clouds {
        clouds = cloud_column();
    }
    var sun_column: SunVisColumn;
    if far_media && sun_vis.enabled != 0u {
        sun_column = sun_vis_column(sun_vis_texture, uv);
    }

    let world_pos = get_view_position();
    let r_air = length(world_pos);
    let mu_air = dot(rd, normalize(world_pos));
    var bank = vec3(0.0);
    var prev = 0.0;
    for (var s = 0u; s < size.z; s += 1u) {
        // The slice before this one reaches past everything a surface can show at.
        if prev >= end {
            break;
        }
        let d = slicing.near * pow(slicing.reach / slicing.near, (f32(s) + 1.0) / slicing.slices);
        if !far_media {
            var near = vec4(0.0, 0.0, 0.0, 1.0);
            if fx.enabled != 0u {
                near = froxel_fog(fx, froxel_volume, froxel_sampler, uv, min(d, fx.far));
            }
            textureStore(media_out, vec3<i32>(vec3(id.xy, s)), near);
            prev = d;
            continue;
        }
        // The sun's visibility along this ray, from the texels nearest this depth.
        var seen = vec2(1.0);
        if sun_vis.enabled != 0u {
            seen = saturate(sun_vis_at(sun_column, d));
        }
        var cloud = CloudFront(vec4(0.0, 0.0, 0.0, 1.0), d, 0.0);
        if with_clouds {
            cloud = clouds_at(clouds, d);
            if sun_vis.enabled != 0u && sun_vis.sky != 0u && cloud.opacity > 1e-4 {
                let t = min(cloud.dist, settings.aerial_view_lut_max_distance);
                let haze = min(sample_aerial_key(uv, t), sample_aerial_view_lut(uv, t));
                cloud.color = vec4(max(cloud.color.rgb - cloud.opacity * (1.0 - seen.x) * haze * view.exposure, vec3(0.0)), cloud.color.a);
            }
        }
        var ratio = 1.0;
        var src = vec3(0.0);
        if with_fog {
            bank = bank_step(bank, rd, h_cam, mu_fog, min(prev, fx.fog.far), min(d, fx.fog.far));
            ratio = select(1.0, bank.y / max(bank.x, 1e-30), bank.x > 1e-7);
            src = fx.fog.albedo * (key * select(1.0, seen.y, key_is_sun) + ambient) * view.exposure;
        }
        let split = slicing.cloud_fog != 0u;
        let v_atmo = select(1.0, seen.x, sun_vis.sky != 0u);
        let full = medium_to(fx, froxel_volume, froxel_sampler, far_volume, valley_volume, uv, fx.fog, h_cam, mu_fog, ratio, src, slicing.far_reach, v_atmo, split, d);
        var front = full;
        if split && cloud.dist < d {
            front = medium_to(fx, froxel_volume, froxel_sampler, far_volume, valley_volume, uv, fx.fog, h_cam, mu_fog, ratio, src, slicing.far_reach, v_atmo, split, cloud.dist);
        }
        prev = d;
        let medium = cloud_in_fog(full, front, cloud.color);
        // Behind them, the aerial perspective as `render_sky` draws a geometry pixel at `d`.
        var haze = sample_aerial_view_lut(uv, d);
        if sun_vis.enabled != 0u {
            haze -= (1.0 - seen.x) * min(sample_aerial_key(uv, d), haze);
        }
        let aerial = apply_hdr_ceiling(haze * view.exposure);
        let t = sample_transmittance_lut_segment(r_air, mu_air, d);
        textureStore(media_out, vec3<i32>(vec3(id.xy, s)), vec4(medium.rgb + medium.a * aerial, medium.a * (t.r + t.g + t.b) / 3.0));
    }
}
