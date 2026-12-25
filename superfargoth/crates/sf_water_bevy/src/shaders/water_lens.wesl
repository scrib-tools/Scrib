// sf_water_bevy: lens droplets after surfacing (water-underwater.md "W-LENS", slice W-LENS2). Drawn
// on a view whose lens is wet (`lens.rs` `LensUniform::of`), after TAA / DLSS and before bloom, on
// `post_process_write` at output resolution. Procedural hashed cells, `density` across the screen
// height and square on screen: static beads, plus running drops sliding down columns at
// `trail_speed` that leave a trail of beads above them which shrink away. A d lives while its
// hash is above `1 - wet`, so the drops clear one by one as the lens dries. A d is a hemisphere:
// its normal's xy offsets the read by `refract` and a 4-tap blur of `blur` softens it (screen heights).
// On a view the underwater post splits (`drops.motion.y` = 1) drops are kept only where the near-plane
// point is above the surface (`signed_height` > 0, the post's waterline grid or flat line).

// Rain on the screen (screen-rain.md, `drops.rain.x` > 0): drops of its own beside the dive's. Beads land, sit and dry in time
// slots; bigger ones hold, let go and run down a bent path, losing water, and leave a film that thins. The middle of the picture
// stays clear. Twins of `sf_water::lens_rain` `run`, `film`, `edge`.

// The soft waterline (U4e, `drops.line.x` = 1 on such a view) goes under the drops: ported from Sierra
// Water (https://git.patch.gg/rehan/sierra-water.git at f154e61, MIT, src/waterline.js `glassLine`), with
// the distance to the line in place of its coverage mask and no light of its own in the rim.

import super::water_common::Underwater;
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;
import bevy_render::globals::Globals;

// `lens.rs` `LensUniform`.
struct Lens {
    // (wet 0-1, d cells across the screen height, refraction screen heights, blur screen heights).
    look: vec4<f32>,
    // (running drops' speed screen heights per s, 1 = masked above the waterline, 0, 0).
    motion: vec4<f32>,
    // The soft waterline (1 = on, band screen heights, dark stripe 0-1, rim 0-1).
    line: vec4<f32>,
    // The rain on the lens (wet 0-1, how much of the middle stays clear 0-1, a drop's speed screen heights per s, film's thinning s).
    rain: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> globals: Globals;
@group(0) @binding(2) var<uniform> drops: Lens;
// The underwater post's medium and waterline grid (U4a) on a split view; stand-ins otherwise.
@group(0) @binding(3) var<uniform> medium: Underwater;
@group(0) @binding(4) var waterline_grid: texture_2d<f32>;
@group(0) @binding(5) var linear_sampler: sampler;
// The frame so far (`post_process_write` source).
@group(0) @binding(6) var frame_colour: texture_2d<f32>;

// `medium.rs` LINE_GRID / LINE_FLAT (`line.x`), as `water_underwater.wesl`.
const LINE_GRID: f32 = 1.0; // tunables: const (format: shader mode code)
const LINE_FLAT: f32 = 2.0; // tunables: const (format: shader mode code)

// The d pattern's shape, in cell units (a cell is 1 / density screen heights; the drops' size
// follows `water.lens.density`, spec W-LENS "Pass").
const BEAD_MIN_R: f32 = 0.1; // tunables: const (format: procedural pattern shape, size set by water.lens.density)
const BEAD_MAX_R: f32 = 0.3; // tunables: const (format: procedural pattern shape, size set by water.lens.density)
// A bead's centre moves at most this far from its cell's, so bead + radius stays in the cell.
const BEAD_JITTER: f32 = 0.4; // tunables: const (format: procedural pattern shape, 0.5 - BEAD_MAX_R each side)
// Running drops use cells this many times larger (fewer, bigger drops).
const RUN_SCALE: f32 = 0.5; // tunables: const (format: procedural pattern shape)
const RUN_R: f32 = 0.22; // tunables: const (format: procedural pattern shape)
// A running d is longer than wide (its head stretches down the lens).
const RUN_STRETCH: f32 = 1.4; // tunables: const (format: procedural pattern shape)
// Trail beads: one every TRAIL_STEP cells down the column, visible for TRAIL_LEN cells behind the head.
const TRAIL_STEP: f32 = 0.35; // tunables: const (format: procedural pattern shape)
const TRAIL_LEN: f32 = 3.0; // tunables: const (format: procedural pattern shape)
const TRAIL_R: f32 = 0.12; // tunables: const (format: procedural pattern shape)
// Per-column speed spread (x the running speed).
const SPEED_MIN: f32 = 0.6; // tunables: const (format: procedural pattern shape)
const SPEED_MAX: f32 = 1.4; // tunables: const (format: procedural pattern shape)
// The rim's soft edge, as a share of the squared radius (anti-aliasing, not a look).
const EDGE: f32 = 0.8; // tunables: const (maths: rim anti-aliasing ramp)

// Dave Hoskins, "Hash without Sine" (MIT, shadertoy.com/view/4djSRW): 2 -> 1 and 2 -> 2.
fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(p.xyx * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    var p3 = fract(p.xyx * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

// A hemisphere d at `d` = (offset from its centre) / radius: (normal.xy, coverage), 0 outside.
fn cap(d: vec2<f32>) -> vec3<f32> {
    let l2 = dot(d, d);
    if l2 >= 1.0 {
        return vec3(0.0);
    }
    return vec3(d, 1.0 - smoothstep(EDGE, 1.0, l2));
}

// The stronger of two drops (the one covering more of the pixel).
fn strongest(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(a, b, b.z > a.z);
}

// Static beads at `p` (cell units), those whose hash is above 1 - wet.
fn beads(p: vec2<f32>, wet: f32) -> vec3<f32> {
    let cell = floor(p);
    if hash12(cell) <= 1.0 - wet {
        return vec3(0.0);
    }
    let centre = (hash22(cell) - 0.5) * BEAD_JITTER;
    let radius = mix(BEAD_MIN_R, BEAD_MAX_R, hash12(cell + 17.0));
    return cap((fract(p) - 0.5 - centre) / radius);
}

// Running drops at `p` (cell units, y down), `height` the screen height in cells, `t` seconds: one
// d per kept column falls the screen height every 1 / speed seconds, its trail beads fixed on
// the lens and shrinking the farther the head has moved past them.
fn running(p: vec2<f32>, height: f32, t: f32, wet: f32, speed: f32) -> vec3<f32> {
    let q = p * RUN_SCALE;
    let rows = height * RUN_SCALE;
    let column = floor(q.x);
    let h = hash12(vec2(column, 7.0));
    if h <= 1.0 - wet {
        return vec3(0.0);
    }
    let x = fract(q.x) - 0.5 - (hash12(vec2(column, 3.0)) - 0.5) * (1.0 - 2.0 * RUN_R);
    let v = speed * mix(SPEED_MIN, SPEED_MAX, hash12(vec2(column, 11.0)));
    // The head, from just above the top to just below the bottom, then again.
    let span = rows + TRAIL_LEN + 2.0 * RUN_R;
    let head = fract(h * 13.0 + t * v) * span - TRAIL_LEN - RUN_R;
    var d = cap(vec2(x, (q.y - head) / RUN_STRETCH) / RUN_R);
    let k = floor(q.y / TRAIL_STEP);
    let centre = (k + 0.5) * TRAIL_STEP;
    let age = head - centre;
    if age > RUN_R && age < TRAIL_LEN && hash12(vec2(column, k)) > 1.0 - wet {
        let r = TRAIL_R * (1.0 - age / TRAIL_LEN);
        d = strongest(d, cap(vec2(x, q.y - centre) / r));
    }
    return d;
}

// Twins of `sf_water::lens_rain`'s constants.
const PERIOD_S: f32 = 10.0; // tunables: const (format: procedural pattern, one event per column and slot)
const HOLD_MIN_S: f32 = 0.6; // tunables: const (format: procedural pattern shape)
const HOLD_MAX_S: f32 = 3.0; // tunables: const (format: procedural pattern shape)
const START_S: f32 = 0.8; // tunables: const (format: procedural pattern shape)
const START_ROWS: f32 = 0.6; // tunables: const (format: procedural pattern shape)
const DROP_MIN_R: f32 = 0.1; // tunables: const (format: procedural pattern shape, size set by water.lens.density)
const DROP_MAX_R: f32 = 0.2; // tunables: const (format: procedural pattern shape, size set by water.lens.density)
const LOSS: f32 = 0.6; // tunables: const (format: procedural pattern shape)
const RAIN_SPEED_MIN: f32 = 0.6; // tunables: const (format: procedural pattern shape)
const RAIN_SPEED_MAX: f32 = 1.4; // tunables: const (format: procedural pattern shape)
const APPEAR: f32 = 0.15; // tunables: const (format: hash band over which a drop grows in as the lens gets wetter)
const EDGE_IN: f32 = 0.3; // tunables: const (format: width of the fade towards the clear middle)
const EDGE_OUT: f32 = 0.1; // tunables: const (format: width of the fade towards the rim)
// The path's sideways bend, columns, and how fast it winds down the rows.
const BEND: f32 = 0.08; // tunables: const (format: procedural pattern shape)
const BEND_WIND: f32 = 1.7; // tunables: const (format: procedural pattern shape)
// The film's width against its drop's and how much of the frame it covers when fresh.
const FILM_WIDTH: f32 = 0.6; // tunables: const (format: procedural pattern shape)
const FILM_COVER: f32 = 0.6; // tunables: const (format: procedural pattern shape)

// The share of drops at `m` = how far out a place lies, 0 the middle, 1 the rim.
fn rain_edge(m: f32) -> f32 {
    let clear = drops.rain.y;
    return select(smoothstep(clear - EDGE_IN, clear + EDGE_OUT, m), 1.0, clear <= 0.0);
}

// How much of a drop is there: its hash against how wet the lens is, growing in over a band.
fn rain_there(hash: f32, wet: f32) -> f32 {
    return saturate((hash - (1.0 - wet)) / APPEAR);
}

// Drops that stay where they land, at `p` (cell units); each cell has a new one every slot. `size` the picture in cells.
fn rain_beads(p: vec2<f32>, size: vec2<f32>, t: f32) -> vec3<f32> {
    let cell = floor(p);
    let out = abs((cell + 0.5) / size * 2.0 - 1.0);
    let wet = drops.rain.x * rain_edge(max(out.x, out.y));
    let u = t / PERIOD_S + hash12(cell + 5.0);
    let slot = floor(u);
    let age = (u - slot) * PERIOD_S;
    let event = cell + vec2(slot * 131.0, slot * 57.0);
    let life = smoothstep(0.0, 0.15, age) * (1.0 - smoothstep(0.5 * PERIOD_S, PERIOD_S, age));
    let radius = mix(BEAD_MIN_R, BEAD_MAX_R, hash12(event + 17.0)) * rain_there(hash12(event), wet) * life;
    if radius <= 0.01 {
        return vec3(0.0);
    }
    return cap((fract(p) - 0.5 - (hash22(event) - 0.5) * BEAD_JITTER) / radius);
}

// Drops that run, at `p` (cell units); one column in `RUN_SCALE` of a cell has at most one at a time.
fn rain_runs(p: vec2<f32>, size: vec2<f32>, t: f32) -> vec3<f32> {
    let q = p * RUN_SCALE;
    let rows = size.y * RUN_SCALE;
    let column = floor(q.x);
    let wet = drops.rain.x * rain_edge(abs((column + 0.5) / (size.x * RUN_SCALE) * 2.0 - 1.0));
    let u = t / PERIOD_S + hash12(vec2(column, 19.0));
    let slot = floor(u);
    let age = (u - slot) * PERIOD_S;
    let there = rain_there(hash12(vec2(column, slot + 31.0)), wet);
    if there <= 0.0 {
        return vec3(0.0);
    }
    let big = hash12(vec2(column, slot + 1031.0));
    let start = hash12(vec2(column, slot + 2063.0)) * START_ROWS * rows;
    let hold = mix(HOLD_MAX_S, HOLD_MIN_S, big);
    let speed = drops.rain.z * rows * mix(RAIN_SPEED_MIN, RAIN_SPEED_MAX, big);
    let running = max(age - hold, 0.0);
    let way = speed * running * running / (running + START_S);
    let life = smoothstep(0.0, 0.15, age) * (1.0 - smoothstep(PERIOD_S - 1.0, PERIOD_S, age));
    let full = mix(DROP_MIN_R, DROP_MAX_R, big) * there * life;
    let radius = full * max(1.0 - LOSS * way / rows, 0.0);
    // Sideways room for the drop and its bend inside the column.
    let room = 1.0 - 2.0 * (DROP_MAX_R + BEND);
    let x = fract(q.x) - 0.5 - (hash12(vec2(column, slot + 3079.0)) - 0.5) * room - BEND * sin(q.y * BEND_WIND + big * 40.0);
    let head = start + way;
    var d = vec3(0.0);
    if radius > 0.01 {
        d = cap(vec2(x, (q.y - head) / RUN_STRETCH) / radius);
    }
    let down = q.y - start;
    if down >= 0.0 && q.y <= head && speed > 0.0 {
        // When the drop passed here, and how wide it was then.
        let passed = (down + sqrt(down * down + 4.0 * speed * START_S * down)) / (2.0 * speed);
        let thin = exp(-max(running - passed, 0.0) / max(drops.rain.w, 0.001));
        let across = x / max(FILM_WIDTH * full * max(1.0 - LOSS * down / rows, 0.0), 0.001);
        if abs(across) < 1.0 {
            d = strongest(d, vec3(across * thin, 0.0, FILM_COVER * thin * (1.0 - across * across)));
        }
    }
    return d;
}

// The near-plane point at viewport `uv` (reverse Z: the near plane is NDC z = 1).
fn near_point(uv: vec2<f32>) -> vec3<f32> {
    let w = view.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    return w.xyz / w.w;
}

// The near-plane point's signed height over the surface (> 0 above): the twin of
// `water_underwater.wesl` `signed_height` (the grid, a flat body's level); +1 with no line.
fn signed_height(uv: vec2<f32>) -> f32 {
    if medium.line.x == LINE_GRID {
        let tc = (uv * (medium.grid.xy - 1.0) + 0.5) / medium.grid.xy;
        return textureSampleLevel(waterline_grid, linear_sampler, tc, 0.0).r;
    }
    if medium.line.x == LINE_FLAT {
        return near_point(uv).y - medium.line.y;
    }
    return 1.0;
}

fn colour_at(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(frame_colour, linear_sampler, uv, 0.0);
}

// Twins of `sf_water::waterline` `SOFT_MIN_PX`, `SOFT_REACH`, `soft_wet`, `soft_mix`, `soft_shade`.
const SOFT_MIN_PX: f32 = 4.5; // tunables: const (maths: filter footprint floor)
const SOFT_REACH: f32 = 0.707; // tunables: const (format: the ported filter's footprint)
// The least screen gradient of the signed height, metres per pixel (no line in view).
const MIN_GRADIENT: f32 = 1e-9; // tunables: const (maths: division guard)

fn soft_wet(d_px: f32, band_px: f32) -> f32 {
    return saturate(0.5 - d_px / (2.0 * SOFT_REACH * band_px));
}

fn soft_mix(wet: f32) -> f32 {
    return smoothstep(0.014, 0.47, 1.0 - abs(2.0 * wet - 1.0));
}

fn soft_shade(wet: f32) -> vec2<f32> {
    return vec2(smoothstep(0.2, 0.64, wet) * (1.0 - smoothstep(0.64, 0.98, wet)), smoothstep(0.025, 0.245, wet) * (1.0 - smoothstep(0.245, 0.535, wet)));
}

// A short tent blur along the line.
fn line_tap(uv: vec2<f32>, tangent: vec2<f32>) -> vec3<f32> {
    return (0.38 * colour_at(uv) + 0.23 * (colour_at(uv + tangent) + colour_at(uv - tangent)) + 0.08 * (colour_at(uv + 2.0 * tangent) + colour_at(uv - 2.0 * tangent))).rgb;
}

// The frame across the line at `uv`, `normal` (screen, y down) pointing out of the water, `band_px` wide.
fn soft_line(base: vec3<f32>, uv: vec2<f32>, size: vec2<f32>, normal: vec2<f32>, band_px: f32, wet: f32) -> vec3<f32> {
    let bend = normal * band_px / size;
    let tangent = vec2(normal.y, -normal.x) * max(1.48, 0.22 * band_px) / size;
    let near = line_tap(uv + 0.2 * bend, tangent) + line_tap(uv - 0.2 * bend, tangent);
    let far = line_tap(uv + 0.51 * bend, tangent) + line_tap(uv - 0.51 * bend, tangent);
    let bent = colour_at(uv + (0.6 - 1.46 * wet) * bend).rgb;
    var film = 0.26 * line_tap(uv, tangent) + 0.175 * near + 0.092 * far + 0.206 * bent;
    let above = colour_at(uv + 1.22 * bend).rgb;
    let shade = soft_shade(wet);
    film = film * (1.0 - drops.line.z * shade.x) + above * drops.line.w * shade.y;
    return mix(base, film, soft_mix(wet));
}

@fragment
fn lens(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var base = textureLoad(frame_colour, vec2<i32>(in.position.xy), 0);
    let size = vec2<f32>(textureDimensions(frame_colour));
    // Derivatives before any branch.
    let s = signed_height(in.uv);
    let grad = vec2(dpdx(s), dpdy(s));
    if drops.line.x > 0.5 {
        let grad_len = max(length(grad), MIN_GRADIENT);
        let band_px = max(size.y * drops.line.y, SOFT_MIN_PX);
        let under = soft_wet(s / grad_len, band_px);
        if soft_mix(under) > 0.0 {
            base = vec4(soft_line(base.rgb, in.uv, size, grad / grad_len, band_px, under), base.a);
        }
    }
    let aspect = size.x / max(size.y, 1.0);
    let wet = drops.look.x;
    let rain = drops.rain.x;
    if wet <= 0.0 && rain <= 0.0 {
        return base;
    }
    let density = drops.look.y;
    // Cell units, square on screen.
    let p = vec2(in.uv.x * aspect, in.uv.y) * density;
    var d = vec3(0.0);
    if wet > 0.0 {
        d = strongest(beads(p, wet), running(p, density, globals.time, wet, drops.motion.x));
    }
    if rain > 0.0 {
        let cells = vec2(aspect, 1.0) * density;
        d = strongest(d, strongest(rain_beads(p, cells, globals.time), rain_runs(p, cells, globals.time)));
    }
    if drops.motion.y > 0.5 && s <= 0.0 {
        d = vec3(0.0);
    }
    if d.z <= 0.0 {
        return base;
    }
    // Screen heights to uv.
    let to_uv = vec2(1.0 / aspect, 1.0);
    let at = in.uv + d.xy * drops.look.z * to_uv;
    let bx = vec2(drops.look.w, 0.0) * to_uv;
    let by = vec2(0.0, drops.look.w);
    let blurred = 0.25 * (colour_at(at + bx) + colour_at(at - bx) + colour_at(at + by) + colour_at(at - by));
    return mix(base, blurred, d.z);
}
