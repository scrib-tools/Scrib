// The foam field (water-river-flow.md RF-4, FO-2): one fixed tick of one tier. A texel holds (all foam, the fresh part of it, the
// water's level over `base`, its depth). Foam is carried by the water under it, born from a list of sources, dies at two rates.
// The texture stays in the world: a moved window reads itself back `shift` texels further (`sf_water::Window`).
// After Crest (MIT) through bevy-aqua 98d755f `bevy-aqua-foam/src/foam.wgsl:69-233` (MIT OR Apache-2.0: trace back, coarser tier
// where this one has nothing, none on dry ground), ocean-renderer-godot-csharp bea668b `foam_field.glsl:76-132` (MIT: all foam and
// its fresh part, the wash at the moving water's edge) and tekano/shoreline c567748 `simulation.js:121-159` (MIT: foam from the
// water's own turbulence, carried by its current).
import package::shaders::water_common::{WaterParams, local_swell_weight, outer_surf, behind_crest, bore_profile, cascade_uv, shore_at, shore_scales, shore_slope, shore_waves, surf_birth, swash_edge};

struct FoamTick {
    // Render-space XZ of the window's low corner (m), texel (m), seconds of this tick.
    place: vec4<f32>,
    // Where this window's texel (0, 0) lies in the texture as it is (texels); 1 = it holds anything; the tier.
    back: vec4<i32>,
    // Foam lost per second (all, fresh); births per second of a full crest, a full breaker.
    rates: vec4<f32>,
    // Births per second of full turbulence, from and to which it counts (m/s); depth of the wash (m).
    rates2: vec4<f32>,
    // The water map: render-space XZ of its low corner, 1 / its side (m); crests count (the sea's waves are this frame's).
    cover: vec4<f32>,
    // The coarser tier: render-space XZ of its low corner, 1 / its side (m), 1 = holds anything.
    coarse: vec4<f32>,
    // Render-space Y the levels count from; sources in the list; what the held levels count from, over that (m); the most foam
    // a thing in the water makes round itself.
    base: vec4<f32>,
    // What the coarser tier's levels count from, over that (m); births per second against a solid edge all across a texel; the share
    // of them in still water; 1 / the current that gives all (s/m).
    coarse_base: vec4<f32>,
}

// Foam made inside a disc (`a` = `b`) or along a segment.
struct FoamSource {
    // Render-space XZ of both ends.
    ends: vec4<f32>,
    // Radius (m), births per second, render-space Y of its water, how far from it counts (m).
    shape: vec4<f32>,
    // Share of it that is fresh; 0, 0, 0.
    age: vec4<f32>,
}

// Below this depth a texel holds no water at all (`sf_water::CoverMap`: -100; `foam_field.rs` `UNKNOWN`).
const NO_WATER = -50.0;
const UNKNOWN = -1000.0;

@group(0) @binding(0) var<uniform> tick: FoamTick;
@group(0) @binding(1) var<uniform> water: WaterParams;
@group(0) @binding(2) var held: texture_2d_array<f32>;
@group(0) @binding(3) var next: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(4) var cover_map: texture_2d_array<f32>;
@group(0) @binding(5) var edge_sampler: sampler;
@group(0) @binding(6) var whitecaps: texture_2d_array<f32>;
@group(0) @binding(7) var wave_sampler: sampler;
@group(0) @binding(8) var shore_field: texture_2d<f32>;
@group(0) @binding(9) var shore_bed: texture_2d<f32>;
@group(0) @binding(10) var<storage, read> sources: array<FoamSource>;

fn held_at(p: vec2<i32>) -> vec2<f32> {
    let n = vec2<i32>(textureDimensions(held));
    return textureLoad(held, clamp(p, vec2(0), n - 1), tick.back.w, 0).xy;
}

// The foam at `at` (texels of the texture as it is), read linearly: a patch's middle moves exactly with the current (a sharper
// read that may not overshoot lags 8 % behind). What it spreads foam by, `texel^2 f (1 - f) / (2 dt)`, is about 0.1 m^2/s at
// 1 m/s on 0.25 m texels; ocean-renderer-godot-csharp spreads its foam by 0.3 to 1.5 on purpose. (Four loads: a sampler's
// fractions are 1/256 of a texel, slow water would stand still.)
fn held_between(at: vec2<f32>) -> vec2<f32> {
    let p = at - 0.5;
    let i = vec2<i32>(floor(p));
    let f = p - floor(p);
    return mix(mix(held_at(i), held_at(i + vec2(1, 0)), f.x), mix(held_at(i + vec2(0, 1)), held_at(i + vec2(1, 1)), f.x), f.y);
}

@compute @workgroup_size(8, 8)
fn foam_tick(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(held).x;
    if any(id.xy >= vec2(size)) {
        return;
    }
    let xz = tick.place.xy + (vec2<f32>(id.xy) + 0.5) * tick.place.z;
    let dt = tick.place.w;
    let uv = (xz - tick.cover.xy) * tick.cover.z;
    let over = textureSampleLevel(cover_map, edge_sampler, uv, 0, 0.0);
    let state = textureSampleLevel(cover_map, edge_sampler, uv, 1, 0.0);
    let mapped = all(uv >= vec2(0.0)) && all(uv <= vec2(1.0));

    // -- Births, per second.
    var birth = 0.0;
    var depth = over.y;
    let sea = state.y > 0.5 && tick.cover.w > 0.5;
    // How hard the water works against what stands in it: current, swell.
    var moves = saturate(length(over.zw) * tick.coarse_base.w);
    if sea {
        let sh = shore_at(water, shore_field, edge_sampler, xz);
        let scales = shore_scales(water, sh.xy, xz);
        moves = max(moves, saturate(sh.y * water.waves.x));
        // Crests that fold over (`water_whitecaps.wesl`). A coarse texel takes the mean of four places.
        var crest = 0.0;
        let taps = select(1u, 4u, tick.place.z > 1.0);
        for (var k = 0u; k < taps; k++) {
            let aside = select(vec2(0.0), (vec2(f32(k & 1u), f32(k >> 1u)) - 0.5) * 0.5 * tick.place.z, taps > 1u);
            crest += textureSampleLevel(whitecaps, wave_sampler, cascade_uv(water, 0u, xz + aside), 0, 0.0).x * scales.x / f32(taps);
        }
        birth += tick.rates.z * saturate(crest * water.foam.x);
        // Waves that break on the way to the shore square (in the square the solver makes the foam).
        if water.local_swell.step.w > 0.0 && local_swell_weight(water.local_swell, xz) < 1.0 {
            birth += tick.rates.w * outer_surf(water, xz) * saturate(water.misc2.w);
        }
        // Breakers and the wash: the bore behind the breaking crest, and the thin sheet at the edge that runs up and down the beach.
        if water.swash2.x > 0.0 || water.swash2.y > 0.0 {
            let gw = shore_waves(water, sh, shore_slope(water, shore_bed, edge_sampler, xz), xz, water.misc2.x, 3.14159265 / tick.place.z);
            depth += gw.offset.y;
            let strength = saturate(water.misc2.w);
            let breaking = surf_birth(water, gw.breaking) * strength;
            let bore = breaking * bore_profile(water, behind_crest(water, atan2(gw.crest, gw.crest_cos)));
            let wash = max(breaking, swash_edge(water, gw.swash) * strength) * (1.0 - smoothstep(0.0, max(tick.rates2.w, 1e-3), depth));
            birth += tick.rates.w * max(bore, wash);
        }
    }
    // The water's own turbulence: falls, steps, narrows, rock bows.
    birth += tick.rates2.x * smoothstep(tick.rates2.y, max(tick.rates2.z, tick.rates2.y + 1e-3), state.x);
    // Posts, walls, steep rocks at the waterline.
    let against = tick.coarse_base.y * state.z * mix(tick.coarse_base.z, 1.0, moves);
    var births = vec2(birth);
    for (var k = 0u; k < u32(tick.base.y); k++) {
        let s = sources[k];
        let along = s.ends.zw - s.ends.xy;
        let t = saturate(dot(xz - s.ends.xy, along) / max(dot(along, along), 1e-6));
        let away = distance(xz, s.ends.xy + along * t);
        // (Soft over a texel, so a disc smaller than one still gives its share.)
        let inside = saturate((s.shape.x - away) / tick.place.z + 0.5) * min(1.0, 3.14159265 * s.shape.x * s.shape.x / (tick.place.z * tick.place.z) + dot(along, along));
        births += vec2(1.0, s.age.x) * inside * s.shape.y * step(abs(over.x + tick.base.x - s.shape.z), s.shape.w);
    }

    // -- The foam that came here, from upstream.
    let upstream = vec2<f32>(id.xy) + 0.5 + vec2<f32>(tick.back.xy) - over.zw * dt / tick.place.z;
    var foam = vec2(0.0);
    var known = tick.back.z > 0 && all(upstream >= vec2(0.0)) && all(upstream <= vec2(f32(size)));
    if known {
        // What lay there was no water, or another one (a simulated river arrives): nothing of it to carry.
        let was = textureLoad(held, clamp(vec2<i32>(upstream), vec2(0), vec2(i32(size) - 1)), tick.back.w, 0);
        known = was.w > NO_WATER && abs(was.z + tick.base.z - over.x) < 1.0 + tick.place.z;
    }
    if known {
        foam = held_between(upstream);
    } else {
        // Nothing held here: the coarser tier's foam, else what these births would have come to (births against losses).
        let there = (xz - tick.coarse.xy) * tick.coarse.z;
        foam = max(births / max(births + tick.rates.xy, vec2(1e-6)), tick.base.w * against / (against + tick.rates.xy));
        if tick.coarse.w > 0.5 && all(there > vec2(0.0)) && all(there < vec2(1.0)) {
            let far = textureSampleLevel(held, edge_sampler, there, 1, 0.0);
            if far.w > NO_WATER && abs(far.z + tick.coarse_base.x - over.x) < 3.0 {
                foam = far.xy;
            }
        }
    }
    foam *= exp(-tick.rates.xy * dt);
    foam += (1.0 - foam) * (1.0 - exp(-births * dt));
    // Against things only up to a share, so that the texture stays torn there, however fast the water.
    foam += max(vec2(tick.base.w) - foam, vec2(0.0)) * (1.0 - exp(-against * dt));
    // Dry ground keeps none.
    foam = saturate(foam) * step(0.0, depth) * f32(mapped);
    textureStore(next, id.xy, tick.back.w, vec4(foam.x, min(foam.y, foam.x), over.x, select(UNKNOWN, over.y, mapped)));
}
