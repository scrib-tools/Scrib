// The far weather's medium and light at a point (CW-1 storm shape, fog by location), and the aerial
// perspective in front of it: shared by the far weather's volume (`far_weather_march.wesl`) and the
// cloud trace's old path (`sky.far_weather.volume` off).

import bevy_pbr::atmosphere::{
    bindings::settings,
    functions::{sample_transmittance_lut, sample_sky_view_lut, sample_aerial_view_lut, direction_world_to_atmosphere},
    bruneton_functions::sample_transmittance_lut_segment,
};
import super::cloud_common::{PI, ramp, weather_at, evolve_field};
import super::cloud_density::{clouds, weather_texture, noise_sampler, map_a, map_layer};
import super::fog::local_weight;
import super::key_light::planet_lit_at;

// Horizontal drift of the rain per meter of fall (slanted curtains).
const FAR_SHEAR: f32 = 0.35; // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)

// The ground's Lambertian bounce of the light, seen from below.
fn ground_bounce(up: vec3<f32>, l: vec3<f32>, light_color: vec3<f32>) -> vec3<f32> {
    let mu = dot(up, l);
    let ground_light = light_color * sample_transmittance_lut(clouds.inner_radius + 1.0, mu) * max(mu, 0.0);
    return clouds.ground_albedo * ground_light / PI * clouds.ground_bounce;
}

// The storm shape (CW-1, weather/distant-weather.md "CW-1 Storm shape"; CPU twin
// `sf_atmos::storm`): the medium of `far_weather`, but the rain hangs under the clouds'
// thick cores (not the whole region column), its region edge is re-blended over
// `storm_edge_m` with world-anchored noise (not the band at in-storm extinction), and the
// march is analytic: fixed quadratic samples, density linear between them, closed form per
// segment (Hillaire 2015). The result is a continuous function of the ray, so an edge pixel
// no longer flips in and out per frame.
const STORM_SEGMENTS: u32 = 16u; // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)
const CORE_FIELD: f32 = 0.4; // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)
const CORE_RAMP: f32 = 0.25; // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)
const STORM_T0: f32 = 32.0; // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)
// Distances (m) where the edge sharpens from the map's band to the narrow edge (S2: the near FX hand-off).
const STORM_NEAR_SHARP: vec2<f32> = vec2(128.0, 256.0); // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)
// Edge-noise periods per map window (an integer: seamless across the toroidal wrap).
const EDGE_NOISE_TILES: f32 = 24.0; // tunables: const (twin of sf_atmos::storm, moved from cloud_trace.wesl)

fn inverse_smoothstep(y: f32) -> f32 {
    return 0.5 - sin(asin(1.0 - 2.0 * saturate(y)) / 3.0);
}

// Signed distance (m, + on the wetter side) to the border from the fraction `s` of the map's
// band blend (`sf_weather::border_weight`, a smoothstep over ±half the band).
fn border_distance(s: f32, band_m: f32) -> f32 {
    let half = 0.5 * max(band_m, 1.0);
    let x = 2.0 * saturate(s) - 1.0;
    return half * sign(x) * inverse_smoothstep(abs(x));
}

// `sf_atmos::storm::edge_profile`: `border_weight`'s shape at half-width `h` (h = half the
// band, no noise: the map's own blend).
fn edge_profile(d: f32, h: f32) -> f32 {
    let t = min(abs(d) / max(h, 1e-3), 1.0);
    return 0.5 + 0.5 * sign(d) * t * t * (3.0 - 2.0 * t);
}

// `sf_atmos::storm::edge_half_width` (S2): the edge widened to the march's sample spacing at
// `t` × `along` (|horizontal ray · border normal|), back to half the band near the camera
// (the near FX's ramp), capped at half the band.
fn edge_half_width(t: f32, span: f32, along: f32) -> f32 {
    let half = 0.5 * max(clouds.storm_band_m, 1.0);
    let edge = 0.5 * max(clouds.storm_edge_m, 1e-3);
    let near = half * (1.0 - ramp(STORM_NEAR_SHARP.x, STORM_NEAR_SHARP.y, t));
    let spacing = 2.0 * sqrt(max(span, 0.0) * max(t - STORM_T0, 0.0)) / f32(STORM_SEGMENTS) * saturate(along);
    return min(max(max(edge, spacing), near), max(half, edge));
}

// `sf_atmos::storm::sharpen_border_width`.
fn sharpen_border(p: f32, lo: f32, hi: f32, noise: f32, h: f32) -> f32 {
    let range = hi - lo;
    if range <= 1e-6 * max(abs(hi), 1e-6) {
        return p;
    }
    let amp = min(clouds.storm_edge_noise_m, max(0.5 * max(clouds.storm_band_m, 1.0) - h, 0.0));
    let d = border_distance((p - lo) / range, clouds.storm_band_m) + amp * (2.0 * noise - 1.0);
    return lo + range * edge_profile(d, h);
}

fn rain_core(field: f32, cells: f32, coverage: f32, storm: f32) -> f32 {
    let threshold = 1.25 - 1.5 * saturate(coverage);
    let lo = max(threshold - 0.05, CORE_FIELD);
    return max(ramp(lo, lo + CORE_RAMP, field), saturate(storm) * ramp(0.55, 0.85, cells));
}

// `sf_atmos::storm::visible_base`: halfway up the bottom ramp of `height_gradient` (cloud_common).
fn visible_base(base: f32, thickness: f32, kind: f32) -> f32 {
    return base + 0.5 * mix(0.07, 0.22, saturate(kind)) * max(thickness, 0.0);
}

// Full up to the base, fading out inside the cloud to its visible base (S2), thinning to `ground` at sea level.
fn curtain_profile(alt: f32, base: f32, thickness: f32, kind: f32, ground: f32) -> f32 {
    let top_m = max(visible_base(base, thickness, kind), base + 1.0);
    if alt >= top_m {
        return 0.0;
    }
    let top = 1.0 - ramp(base, top_m, alt);
    return top * (ground + (1.0 - ground) * ramp(0.0, 0.7 * max(base, 1.0), alt));
}

// World-anchored noise in [0, 1] for the edge: the map's world texel modulo its size (the
// origin phase, `map_offset` + `map_wrap`), so floating-origin shifts and recenters move nothing.
fn edge_noise(p: vec3<f32>) -> f32 {
    let w = (p.xz * clouds.map_inv_texel + clouds.map_offset + clouds.map_wrap) / clouds.map_size;
    return textureSampleLevel(weather_texture, noise_sampler, w * EDGE_NOISE_TILES, 0.0).g;
}

// The map's precipitation extinction `here` at `p` (distance `t` along `rd` of a march over
// `span`), re-blended over the edge: the local min/max from four taps at ±band (past the
// band's half width at any border angle). The taps' gradient gives the border normal, so the
// edge widens only as fast as the ray crosses it (S2 pre-filter; a grazing ray keeps the
// narrow silhouette); an unclear normal (|gradient| small against the range) widens fully.
fn storm_precip(p: vec3<f32>, here: f32, rd: vec3<f32>, t: f32, span: f32) -> f32 {
    let r = clouds.storm_band_m;
    let e = map_layer(p + vec3(r, 0.0, 0.0), 3).x;
    let w = map_layer(p - vec3(r, 0.0, 0.0), 3).x;
    let n = map_layer(p + vec3(0.0, 0.0, r), 3).x;
    let s = map_layer(p - vec3(0.0, 0.0, r), 3).x;
    let lo = min(min(min(e, w), min(n, s)), here);
    let hi = max(max(max(e, w), max(n, s)), here);
    let g = vec2(e - w, n - s);
    let gl = length(g);
    let clear = ramp(0.25, 0.5, gl / max(hi - lo, 1e-9));
    let along = mix(1.0, abs(dot(rd.xz, g / max(gl, 1e-9))), clear);
    return sharpen_border(here, lo, hi, edge_noise(p), edge_half_width(t, span, along));
}

// One sample of the shaped medium at distance `t`: (in-scattered radiance × extinction, extinction).
fn storm_point(ro: vec3<f32>, rd: vec3<f32>, t: f32, span: f32, cam_c: vec4<f32>, cam_d: vec4<f32>, fog_on: bool, shear: vec2<f32>, sun_phase: f32, light_color: vec3<f32>, l: vec3<f32>, fill0: vec3<f32>) -> vec4<f32> {
    let p = ro + rd * t;
    let pc = p - clouds.planet_center;
    let r = length(pc);
    let alt = r - clouds.inner_radius;
    let b = map_layer(p, 1);
    let d = map_layer(p, 3);
    let f = clouds.fog;
    var sigma_p = 0.0;
    var sigma_f = 0.0;
    var shadow = 1.0;
    var dim = 1.0;
    var grey = 0.0;
    // Up to the highest visible base (kind 1); the curtain profile cuts at this cloud's own.
    if alt < visible_base(b.x, b.y, 1.0) && d.x > 0.0 {
        // The camera's own precipitation is drawn near it by the near effects and the height fog's
        // precipitation share; with that share local (WE-23, `local_weight`), the camera's rain shows here as
        // curtains under its cells past the share's reach (RDR2's rain fog under the rain clouds).
        let cam_mu = dot(rd, normalize(ro - clouds.planet_center));
        let s = t * sqrt(max(1.0 - cam_mu * cam_mu, 0.0));
        let dp = max(storm_precip(p, d.x, rd, t, span) - cam_d.x * local_weight(f, s), 0.0) * 1e-3;
        if dp > 0.0 {
            // The rain at `p` left the base upwind (slanted curtains), under the cell above it.
            let q = p + vec3(shear.x, 0.0, shear.y) * max(b.x - alt, 0.0);
            let a = map_a(q);
            var noise = textureSampleLevel(weather_texture, noise_sampler, q.xz / clouds.weather_tile + clouds.weather_off, 0.0);
            let second = textureSampleLevel(weather_texture, noise_sampler, (q.xz / clouds.weather_tile).yx + clouds.weather2_off, 0.0).r;
            noise.r = evolve_field(noise.r, second);
            let w = weather_at(noise, a.x, a.y, a.z, a.w);
            sigma_p = dp * rain_core(noise.r, noise.b, a.x, a.w) * curtain_profile(alt, b.x, b.y, w.kind, clouds.storm_ground) * ramp(32.0, 128.0, t);
            shadow = exp(-w.coverage * b.z * b.y * clouds.extinction * 0.3);
            dim = 1.0 - 0.6 * w.wetness;
            grey = w.coverage;
        }
    }
    if fog_on {
        let c = map_layer(p, 2);
        sigma_f = max(c.z - cam_c.z, 0.0) * exp(min(-(alt - f.height_base) / f.height_falloff, 2.0));
    }
    let sigma = sigma_p + sigma_f;
    if sigma <= 1e-9 {
        return vec4(0.0);
    }
    let mu_l = dot(pc / r, l);
    let sun = light_color * sample_transmittance_lut(r, mu_l) * planet_lit_at(clouds.inner_radius, r, mu_l) * sun_phase;
    let tint = d.yzw / max(d.x, 1e-6);
    let fill = mix(fill0, vec3(dot(fill0, vec3(0.2126, 0.7152, 0.0722))), grey);
    var scattered = sigma_p * tint * (sun * shadow + fill * dim);
    if sigma_f > 0.0 {
        scattered += sigma_f * f.albedo * (sun + (fill0 + f.view_ambient) * f.ambient);
    }
    return vec4(scattered, sigma);
}

struct Aerial {
    transmittance: vec3<f32>,
    inscatter: vec3<f32>,
};

// Aerial perspective between the camera and a cloud at `dist`: the
// aerial-view LUT up to its range, beyond it the sky's in-scattering in
// proportion to the extinction reached (uniform in-scatter per unit extinction).
fn aerial(uv: vec2<f32>, r_cam: f32, mu_v: f32, rd: vec3<f32>, dist: f32) -> Aerial {
    var a: Aerial;
    a.transmittance = sample_transmittance_lut_segment(r_cam, mu_v, dist);
    let lut_max = settings.aerial_view_lut_max_distance;
    a.inscatter = sample_aerial_view_lut(uv, min(dist, lut_max));
    if dist > lut_max {
        let sky = sample_sky_view_lut(r_cam, direction_world_to_atmosphere(rd));
        let t_inf = sample_transmittance_lut(r_cam, mu_v);
        let f = saturate((vec3(1.0) - a.transmittance) / max(vec3(1.0) - t_inf, vec3(1e-4)));
        a.inscatter = max(a.inscatter, sky * f);
    }
    return a;
}
