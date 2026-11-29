// Fog for translucent materials (render-order.md rule 1; weather.md "Fog", F3
// step 4). Every translucent shader imports this module
// (`sf_render_order_bevy::translucent_fog`) and binds `TranslucentFog`: the fog
// owner's integrated froxel volume (`sf_atmos_bevy::FroxelVolume`: rgb
// in-scattered light, pre-exposed; a transmittance) with a filtering sampler
// and its params (near, far, slices, enabled; enabled 0 = no fog). CPU twin of
// the slice mapping: `sf_atmos::froxel`.

// The integrated fog between the camera and distance `d` through screen `uv`
// (0,0 top left). Past the froxels' far end the ray's medium carries on as it
// was over the froxel range (fogfix 2026-10-19): transmittance `T_far^(d/far)`,
// in-scatter growing with `1 − T` in the colour the froxels saw along this ray.
// The far-range stand-in for the composite's analytic layers (UE's translucency
// takes the volumetric fog near and the analytic height fog past it); exact for a
// level ray through height fog, an over-estimate looking up, under looking down.
fn froxel_fog_lookup(volume: texture_3d<f32>, samp: sampler, params: vec4<f32>, uv: vec2<f32>, d: f32) -> vec4<f32> {
    if params.w == 0.0 || d <= 0.0 {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    let near = params.x;
    let far = params.y;
    let n = params.z;
    var c = 0.0;
    if d > near {
        c = clamp(log(d / near) / log(far / near), 0.0, 1.0) * n;
    }
    let v = textureSampleLevel(volume, samp, vec3(uv, max(c - 0.5, 0.5) / n), 0.0);
    if d <= far {
        // Inside the first slice: from nothing at the camera.
        return mix(vec4(0.0, 0.0, 0.0, 1.0), v, saturate(c));
    }
    let k = d / far;
    let t = pow(max(v.a, 1e-6), k);
    let lost = 1.0 - v.a;
    let grow = select(k, (1.0 - t) / max(lost, 1e-6), lost > 1e-4);
    return vec4(v.rgb * grow, t);
}

// Blend modes of `froxel_fog_apply`.
const FOG_BLEND: u32 = 0u;
const FOG_PREMULTIPLIED: u32 = 1u;
const FOG_ADD: u32 = 2u;
const FOG_MULTIPLY: u32 = 3u;

// The medium the view is in (water-translucents.md "Rule"; Rust side `medium.rs`: `TranslucentMedium`,
// a 3x1 Rgba32Float texture bound with `filterable = false`, read with textureLoad). Texel 0 =
// (sigma_t rgb per metre, mode), 1 = (in-scatter at full depth L_inf rgb, linear, not exposed), 2 =
// (the surface plane's level, render-space y). Modes (the Rust consts):
const MEDIUM_NONE: u32 = 0u;
const MEDIUM_WHOLE: u32 = 1u;
const MEDIUM_PLANE: u32 = 2u;
// A ray climbing slower than this never reaches the plane (twin of sf_water::underwater::EXIT_MIN_RISE).
const MEDIUM_EXIT_MIN_RISE: f32 = 1e-6;
// An infinite distance (WGSL has no infinity literal).
const MEDIUM_FAR: f32 = 1e30; // tunables: const (maths: stands for infinity)

// Per-channel fog of a translucent: in-scatter in front of it (pre-exposed) and transmittance.
struct ViewFog {
    inscatter: vec3<f32>,
    transmittance: vec3<f32>,
}

// How far the ray from `eye` to the fragment at `pos` runs in the view's medium (0: none). WHOLE:
// the whole distance. PLANE: the underwater post's split path (`water_underwater.wesl` `fog`): from
// the ray's near-plane point `p0` at viewport `uv` (0,0 top left; reverse Z, NDC z = 1, through
// `world_from_clip`), nothing when `p0` is at or above the plane (above the waterline on screen),
// else `t0` (eye to p0) plus the rest up to where a climbing ray leaves through the plane.
fn view_medium_length(medium: texture_2d<f32>, world_from_clip: mat4x4<f32>, uv: vec2<f32>, eye: vec3<f32>, pos: vec3<f32>) -> f32 {
    let mode = u32(textureLoad(medium, vec2<i32>(0, 0), 0).w + 0.5);
    let d = distance(pos, eye);
    if mode == MEDIUM_WHOLE {
        return d;
    }
    if mode != MEDIUM_PLANE || d <= 0.0 {
        return 0.0;
    }
    let level = textureLoad(medium, vec2<i32>(2, 0), 0).x;
    let w = world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let p0 = w.xyz / w.w;
    let s = p0.y - level;
    if s >= 0.0 {
        return 0.0;
    }
    let t0 = distance(p0, eye);
    let dir_y = (pos.y - eye.y) / d;
    var exit = MEDIUM_FAR;
    if dir_y > MEDIUM_EXIT_MIN_RISE {
        exit = max(-s / dir_y, 0.0);
    }
    return t0 + min(d - t0, exit);
}

// The medium's fog over `w` metres: T = exp(-sigma_t w), in-scatter L_inf (1 - T) x exposure (the
// post's analytic in-scatter, `sf_water::underwater_colour`).
fn view_medium_fog(medium: texture_2d<f32>, w: f32, exposure: f32) -> ViewFog {
    let sigma_t = textureLoad(medium, vec2<i32>(0, 0), 0).rgb;
    let light = textureLoad(medium, vec2<i32>(1, 0), 0).rgb;
    let t = exp(-sigma_t * max(w, 0.0));
    return ViewFog(light * (vec3(1.0) - t) * exposure, t);
}

// The one call a translucent makes: the view medium's fog where its ray runs in the medium (the air's
// froxel fog is skipped there: the post's water paths carry none either), else the froxel fog as
// before (`froxel_fog_lookup`, its transmittance on every channel).
fn view_fog(volume: texture_3d<f32>, samp: sampler, params: vec4<f32>, medium: texture_2d<f32>, world_from_clip: mat4x4<f32>, uv: vec2<f32>, eye: vec3<f32>, pos: vec3<f32>, exposure: f32) -> ViewFog {
    let w = view_medium_length(medium, world_from_clip, uv, eye, pos);
    if w > 0.0 {
        return view_medium_fog(medium, w, exposure);
    }
    let f = froxel_fog_lookup(volume, samp, params, uv, distance(pos, eye));
    return ViewFog(f.rgb, vec3(f.a));
}

// `froxel_fog_apply` per channel: `color` (lit, pre-exposed, alpha in .a) through `fog`.
fn view_fog_apply(color: vec4<f32>, fog: ViewFog, mode: u32) -> vec4<f32> {
    switch mode {
        case 1u: {
            return vec4(color.rgb * fog.transmittance + fog.inscatter * color.a, color.a);
        }
        case 2u: {
            return vec4(color.rgb * fog.transmittance, color.a);
        }
        case 3u: {
            return vec4(mix(vec3(1.0), color.rgb, fog.transmittance), color.a);
        }
        default: {
            return vec4(color.rgb * fog.transmittance + fog.inscatter, color.a);
        }
    }
}

// `color` (lit, pre-exposed, alpha in .a) seen through `fog`: dimmed by the
// transmittance, plus the in-scatter in front of it as the blend mode lets it
// count once (additive and multiplicative surfaces only dim, or the fog
// light would be added again over what is behind them).
fn froxel_fog_apply(color: vec4<f32>, fog: vec4<f32>, mode: u32) -> vec4<f32> {
    switch mode {
        case 1u: {
            return vec4(color.rgb * fog.a + fog.rgb * color.a, color.a);
        }
        case 2u: {
            return vec4(color.rgb * fog.a, color.a);
        }
        case 3u: {
            return vec4(mix(vec3(1.0), color.rgb, fog.a), color.a);
        }
        default: {
            return vec4(color.rgb * fog.a + fog.rgb, color.a);
        }
    }
}
