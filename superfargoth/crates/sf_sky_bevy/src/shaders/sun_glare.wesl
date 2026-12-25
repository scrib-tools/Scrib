// The sun's glare over what stands before it (sf_sky_bevy `sun_glare.rs`). Ported from the Renzora engine
// (https://github.com/renzora/engine, commit b16ad202f, crates/renzora_atmosphere/src/glare.wesl; MIT OR Apache-2.0). Changed here:
// - What is sky is read from the depth, for the disk and for the sky beside it; only the sky above the sun counts, so neither land
//   nor the sun's glitter on water is taken for it.
// - `night.wesl` has drawn a glow into the sky already: over the sky only the wide part is added, over everything else that glow too,
//   as far as the disk is seen. Their hot core is that glow, so it is gone.
// - Light is added by the blend; the picture is not copied. The picture has a ceiling here (`HDR_CEILING`), so nothing is repaired.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;

struct Glare {
    // Toward the sun, in the world; the drawn disk's angular radius.
    sun: vec4<f32>,
    // The glow `night.wesl` draws: nits in the middle, the angle at which it is down to 1/e.
    glow: vec4<f32>,
    // The wide part: hue times strength, how far it reaches in radians.
    wide: vec4<f32>,
    // Pixels of the depth picture that are drawn.
    frame: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> glare: Glare;
@group(0) @binding(2) var depth: texture_depth_2d;
// `measure`: the picture so far. `sun_glare`: x = how much of the disk is seen, y = how bright the sky beside it is, both settled.
@group(0) @binding(3) var source: texture_2d<f32>;

const PI: f32 = 3.14159265;
const RING: u32 = 9u; // tunables: const (layout: places read beside the sun)
// Unity's lens flare reads 32 places on its disk, OpenMW counts every pixel of the sun: fewer, and a twig makes the light step.
const DISK: u32 = 32u; // tunables: const (layout: places read on the disk)
const TURN: f32 = 2.39996323; // tunables: const (maths: the golden angle, spreads the places evenly)
// Disk over sky: below the first it is covered (a cloud's bright edge is a few times the sky), above the second it is the sun.
const COVERED: f32 = 4.0; // tunables: const (maths: tells a sun from a cloud, no look)
const SEEN: f32 = 40.0; // tunables: const (maths: tells a sun from a cloud, no look)

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Nothing was drawn there: reverse depth is 0 at the far end. `at` from 0 to 1.
fn is_sky(at: vec2<f32>) -> bool {
    let most = vec2<i32>(glare.frame.xy) - 1;
    return textureLoad(depth, clamp(vec2<i32>(at * glare.frame.xy), vec2(0), most), 0) <= 0.0;
}

@fragment
fn measure(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let clip = view.clip_from_world * vec4(glare.sun.xyz, 0.0);
    if clip.w <= 1e-5 {
        return vec4(0.0);
    }
    let size = vec2<f32>(textureDimensions(source));
    let sun = vec2(0.5 + 0.5 * clip.x / clip.w, 0.5 - 0.5 * clip.y / clip.w) * size;
    let disk = max(glare.sun.w * view.clip_from_view[1][1] * 0.5 * size.y, 1.0);
    let beside = max(disk * 4.0, disk + 6.0);

    var sky = 0.0;
    var count = 0.0;
    for (var i = 0u; i < RING; i += 1u) {
        let a = f32(i) * PI / f32(RING - 1u);
        let p = sun + vec2(cos(a), -sin(a)) * beside;
        if all(p >= vec2(0.0)) && all(p < size) && is_sky(p / size) {
            sky += luminance(textureLoad(source, vec2<i32>(p), 0).rgb);
            count += 1.0;
        }
    }
    sky = sky / max(count, 1.0);

    // A place outside the picture counts as covered, so the glare goes with the sun and does not pop.
    var seen = 0.0;
    for (var i = 0u; i < DISK; i += 1u) {
        // Each place stands for the same share of the disk. Not up to its rim, which is half a pixel of sky.
        let a = f32(i) * TURN;
        let p = sun + vec2(cos(a), sin(a)) * disk * 0.9 * sqrt((f32(i) + 0.5) / f32(DISK));
        if all(p >= vec2(0.0)) && all(p < size) && is_sky(p / size) {
            seen += smoothstep(COVERED, SEEN, luminance(textureLoad(source, vec2<i32>(p), 0).rgb) / max(sky, 1e-4));
        }
    }
    return vec4(seen / f32(DISK), sky, 0.0, 1.0);
}

@fragment
fn sun_glare(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let settled = textureLoad(source, vec2(0), 0);
    if settled.x <= 1e-3 {
        return vec4(0.0);
    }
    // The angle to the sun, so the glare is round whatever the lens.
    let near = view.world_from_clip * vec4(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, 1.0, 1.0);
    let angle = acos(clamp(dot(normalize(near.xyz / near.w - view.world_position), glare.sun.xyz), -1.0, 1.0));

    let reach = max(glare.wide.w, 1e-3);
    let near_part = pow(1.0 + pow(angle / (reach * 0.25), 2.0), -1.5) * 1.5;
    let far_part = exp(-angle / reach) * 0.3;
    var light = glare.wide.rgb * (near_part + far_part) * settled.y;
    if glare.glow.w > 0.0 && !is_sky(in.uv) {
        light += glare.glow.rgb * exp(-angle / glare.glow.w) * view.exposure;
    }
    return vec4(light * settled.x, 0.0);
}
