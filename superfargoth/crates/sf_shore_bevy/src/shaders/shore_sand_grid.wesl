// The sand surface on the main grid, with the hand tools and feet of `shapes.wgsl` (Swash compiles them together:
// `SandNext.ts:112`). A port of Swash `src/sim/sand/shapes.wgsl` and `src/sim/sand/grid.wgsl` at `339d120` (MIT),
// verbatim, except `scene_height` / `scene_shore` sample `sceneTex` (binding 28, `rgba32float`) built from the level
// or the terrain (`shore-sim.md` "Where we differ", C2) and the tools (`O`) are bound with count 0 until S10. `SandTools` is
// `UniformStruct('SandTools', { item: array<vec4f, MAX_OPS * 3>, count: u32 })`, `Tools.ts:7,66` (`MAX_OPS` = 16).
//
// Work is done in tiles of 16 x 16 cells that sleep when nothing changes. A
// tile reads a border of four cells, runs four explicit steps in workgroup
// memory and writes its own cells: the result equals four passes over the whole
// grid. Both sides of a face evaluate the same flux, so sand is neither made
// nor lost. One deliberate exception: sand that a body
// presses straight down packs below it in part instead of going out (sandsim_packs).
//
// Bodies: sand pressed below a body pushes out towards the edges of its print.
// On the main grid the excess above its underside (plus the bearing) supplies
// that pressure. Near the visitor, what remains after the slides of a step stays in
// transit (`excess`), out of sight, and is put down around the body over the next
// steps, ahead of a body that moves and beside it, never into the furrow it leaves (sandsim_ahead,
// sandsim_onward). It leaves the body only as transit and lands on open sand no steeper than the angle
// of repose (sandsim_lands). The fine relief cuts the exact print, see detail.wgsl, and hands what it
// cuts back to this grid through the same transit. Fixed bodies print nothing: the
// sand they stand in is frozen, see sandsim_frozen in common.wgsl.

import package::shaders::shore_sand_common::{
  SandParams, sandsim_BEARING, sandsim_EXCESS, sandsim_RIGID, sandsim_STEEP, sandsim_HELD, sandsim_Strength,
  sandsim_loose, sandsim_pack, sandsim_firm, sandsim_bond, sandsim_cohesion, sandsim_culmann, sandsim_strength,
  sandsim_restingTable, sandsim_retained, sandsim_band, sandsim_bare, sandsim_perched, sandsim_packStrength,
  sandsim_unpackStrength, sandsim_bedload, sandsim_dither, sandsim_frozen, sandsim_onGround,
};
import package::shaders::shore_noise::{gnoise, hash22};

struct SandTools {
  item: array<vec4f, 48>,
  count: u32,
}

@group(0) @binding(0) var<uniform> P: SandParams;
@group(0) @binding(1) var<uniform> O: SandTools;
@group(0) @binding(2) var heightIn: texture_2d<f32>;
@group(0) @binding(3) var heightOut: texture_storage_2d<r32float, write>;
@group(0) @binding(4) var stateIn: texture_2d<f32>;
@group(0) @binding(5) var stateOut: texture_storage_2d<rgba16float, write>;
// Change in this step: r by tools, which the fine relief shows or cancels, g by sliding.
@group(0) @binding(6) var hiddenOut: texture_storage_2d<rg32float, write>;
@group(0) @binding(7) var waterTex: texture_2d<f32>;  // depth, velocity on the faces, bed
@group(0) @binding(8) var flowTex: texture_2d<f32>;   // velocity xz in the cell
@group(0) @binding(9) var solidTex: texture_2d<f32>;  // r = top, a = underside
@group(0) @binding(10) var groundTex: texture_2d<f32>; // see ground.wgsl
@group(0) @binding(11) var originTex: texture_2d<f32>; // undisturbed height, distance to the shore
@group(0) @binding(12) var smp: sampler;
@group(0) @binding(13) var<storage, read_write> tileFlags: array<atomic<u32>>;
@group(0) @binding(14) var<storage, read_write> tileNeeds: array<u32>;
@group(0) @binding(15) var<storage, read_write> tileArgs: array<atomic<u32>, 3>;
@group(0) @binding(16) var<storage, read_write> tileList: array<u32>;
@group(0) @binding(17) var<storage, read> tiles: array<u32>;
@group(0) @binding(18) var<storage, read_write> feelOut: array<vec4f>;
@group(0) @binding(19) var<storage, read> feel: array<vec4f>;
@group(0) @binding(20) var underTex: texture_2d<f32>;  // underside of bodies above the undisturbed beach: at rest, in motion
@group(0) @binding(22) var<storage, read> movers: array<vec4f>; // centre, reach
@group(0) @binding(23) var<storage, read> excessIn: array<i32>;
@group(0) @binding(24) var<storage, read_write> excessOut: array<atomic<i32>>;
@group(0) @binding(25) var<storage, read_write> tileHidden: array<u32>;
@group(0) @binding(26) var fixedTex: texture_2d<f32>;  // top of fixed bodies below the undisturbed beach, texel for texel like underTex
@group(0) @binding(27) var<storage, read> motions: array<vec4f>; // velocity xz of the movers in m/s, same order
@group(0) @binding(28) var sceneTex: texture_2d<f32>;

// Our scene is the level (shore-sim.md "Where we differ"): sceneTex holds the undisturbed bed height and the signed
// distance to the waterline per sand cell, rg32float.
fn scene_height(p: vec2f) -> f32 { return textureSampleLevel(sceneTex, smp, p / P.domain + 0.5, 0.0).x; }
fn scene_shore(p: vec2f) -> f32 { return textureSampleLevel(sceneTex, smp, p / P.domain + 0.5, 0.0).y; }

// ---------------------------------------------------------------------------
// Hand tools and feet as functions of position (Swash `src/sim/sand/shapes.wgsl`, verbatim).
// ---------------------------------------------------------------------------

// Hand tools and feet as functions of position. Requires the SandTools struct.
//
// Every tool moves sand from one place to another: the integral of its height
// change over the plane is zero, except for `pour` and `rill`. The constants come
// from the closed integrals of the profiles. Main grid and detail field evaluate
// the same functions, so both show the same hole.
//
// O.item[3k]     stroke: start xz, end xz. foot: position, cos and sin of the heading
// O.item[3k + 1] radius (foot: length), amount in metres, kind, reach
// O.item[3k + 2] 1 = first frame of a stroke, seed, mirror (-1 left foot, 1 right foot), unused
//
// dig:   [start xz, end xz] [radius, volume in m³ this step, 0, reach] [first, seed, unused]. The spade cuts
//        the ground down to a bowl (sandsim_bowl) around the stroke, so deep that `volume` comes out; `touch`
//        finds the level of its bottom (feel.w, sandsim_digLevel in grid.wgsl). Its walls stand as steep as
//        the sand they lay bare can stand (feel.z above the ground water, whose level is feel.y), so a hole
//        that gets deeper also gets wider, as a real one does. The spade takes only sand within its reach:
//        where the bowl would leave a wall standing at the edge of its reach, it takes less. What it takes is gone.
// pour:  [start xz, end xz] [radius, volume in m³ this step, 1, reach] [first, seed, unused]. The sand runs down
//        until it rests: the ground fills up to a heap (sandsim_pile) whose flanks stand at the angle of repose
//        and whose top is round over the width of the stream; `touch` finds the level of its top so that exactly
//        `volume` goes in (feel.w, sandsim_pourLevel in grid.wgsl). Poured onto a heap the sand spreads over its
//        flanks, poured into a hole it fills the hole first, as real sand does.
//
// mound: [x, z, heading x, heading z] [radius, height (negative: hollow), 6, reach] [1, seed, moisture or -1, stretch]
// rill:  [start xz, end xz] [radius, depth (negative: fan), 7, reach] [unused]. A piece of a rill takes out
//        depth * (16/15 radius * length); the rills (src/sim/sand/Rills.ts) lay the same down as a fan.
// lump:  [x, z, heading x, heading z] [radius, height, 8, reach] [1 + packing, rounding, moisture or -1, stretch].
//        A firm lump of damp sand set onto the beach, as a ball pressed into place: the cap of half an
//        ellipsoid of volume 2/3 pi radius^2 height (1 + stretch), drawn out by `stretch` along the heading,
//        with the packing of its sand (0..1, see state.w in common.wgsl). It fills the ground up to that
//        cap rather than adding it on top, as a ball pressed against others fills the gaps between them
//        and does not grow through them; `touch` lifts the cap until exactly its volume goes in (feel.w,
//        the level of its top). The cap is half an ellipsoid of the radius and `rounding` high (the
//        radius: the round top of a ball). A negative height cuts the shape out, a hole with upright walls
//        at its rim.

const sandsim_DIG = 0u;
const sandsim_POUR = 1u;
const sandsim_SMOOTH = 2u;
const sandsim_PRESS = 3u;
const sandsim_GROOVE = 4u;
const sandsim_FOOT = 5u;
const sandsim_MOUND = 6u;
const sandsim_RILL = 7u;
const sandsim_LUMP = 8u;

fn sandsim_kind(k: u32) -> u32 { return u32(O.item[3u * k + 1u].z); }

// Distance from p to the stroke, foot prints count as points.
fn sandsim_opDistance(k: u32, p: vec2f) -> f32 {
  let a = O.item[3u * k];
  let kind = sandsim_kind(k);
  if (kind == sandsim_FOOT || kind == sandsim_MOUND || kind == sandsim_LUMP) { return distance(p, a.xy); }
  return sandsim_segment(p, a.xy, a.zw);
}

fn sandsim_segment(p: vec2f, a: vec2f, b: vec2f) -> f32 {
  let ab = b - a;
  let t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-8), 0.0, 1.0);
  return distance(p, a + ab * t);
}

// The bowl a spade leaves, as height above its bottom at distance d from the stroke, for a spade of
// radius r: a floor of about 0.55 r, slightly dished, then walls with a rounded foot. The outline wobbles a
// little with the angle (`wobble`, about 1), so a hole is not a turned cone.
// The walls stand as steep as the sand that they lay bare can stand, sandsim_strength in common.wgsl, at most
// DIG_SLOPE (63 degrees): `slope` is that of the damp sand above the ground water, where capillary bridges
// hold it together. Below the ground water the sand is saturated, the water seeps out of the cut and it
// runs at half the angle of repose (DIG_SOAKED, 17 degrees): a spade digs no shaft into it, the walls flow
// in as fast as it digs. sunk: how far the bottom lies below the ground water, m.
// sandsim_bowlRise is written out where it is used in loops (sandsim_digLevel), see the note at sandsim_opDelta.
const sandsim_DIG_SLOPE = 2.0;
const sandsim_DIG_SOAKED = 0.3;
const sandsim_DIG_FLOOR = 0.55;
const sandsim_DIG_FOOT = 0.25;
fn sandsim_bowlRun(d: f32, r: f32, wobble: f32) -> f32 {
  let x = d * wobble - sandsim_DIG_FLOOR * r;
  let e = sandsim_DIG_FOOT * r;
  let base = 0.5 * (-sandsim_DIG_FLOOR * r + sqrt(sandsim_DIG_FLOOR * sandsim_DIG_FLOOR * r * r + e * e));
  return 0.5 * (x + sqrt(x * x + e * e)) - base;
}
// Height of the wall above the bottom after a run `run` beyond the floor: soaked up to the ground water, damp above it.
fn sandsim_bowlRise(run: f32, slope: f32, sunk: f32) -> f32 {
  let wet = min(sandsim_DIG_SOAKED, slope);
  return select(slope * run, max(wet * run, sunk + slope * (run - sunk / wet)), sunk > 0.0);
}
fn sandsim_bowl(d: f32, r: f32, wobble: f32, slope: f32, sunk: f32) -> f32 {
  let dish = min(d, r);
  return sandsim_bowlRise(sandsim_bowlRun(d, r, wobble), slope, sunk) + 0.12 * dish * dish / r;
}
fn sandsim_digWobble(q: vec2f, seed: f32) -> f32 {
  let turn = atan2(q.y, select(q.x, 1.0, dot(q, q) < 1e-12));
  return 1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed);
}

// The heap poured sand builds, as depth below its top at distance d from the stream, for a tool of radius r:
// flanks at `slope` (sandsim_pourSlope), the top round over the width of the stream, a hyperboloid that has no
// point. Like the bowl, its outline wobbles a little with the angle (sandsim_digWobble). The top is the level
// that `touch` finds. A heap laid down in one go and then left to slide (as a peaked profile at a fixed rate)
// keeps a spike wherever the sand lands faster than it can slide or is damp enough to stand: this one rests
// where every grain would.
const sandsim_POUR_ROUND = 0.6;
fn sandsim_pourSlope(moisture: f32) -> f32 {
  // As pourSlope in src/sim/sand/law.ts: dry 31 degrees, just below the slide's repose of loose sand, damp 42.
  return mix(0.6, 0.9, sandsim_bond(moisture)) * (1.0 - 0.5 * smoothstep(0.84, 0.985, moisture));
}
fn sandsim_pile(d: f32, r: f32, slope: f32) -> f32 {
  let e = sandsim_POUR_ROUND * r;
  return slope * (sqrt(d * d + e * e) - e);
}

// Rounded dent of depth 1 with shoulders. The sand of a stroke goes to its two
// sides, that of a single dent all around; the gains make both come out even.
const sandsim_BESIDE = 21.3333;
const sandsim_AROUND = 4.0580;
fn sandsim_dent(x: f32, gain: f32) -> f32 {
  if (x < 1.0) { let c = 1.0 - x * x; return -c * c; }
  let t = min((x - 1.0) / 1.5, 1.0);
  let s = 1.0 - t;
  return gain * t * t * s * s * s;
}

fn sandsim_ellipse(p: vec2f, c: vec2f, r: vec2f, turn: f32) -> f32 {
  let k = cos(turn);
  let s = sin(turn);
  let d = p - c;
  let q = vec2f(k * d.x + s * d.y, -s * d.x + k * d.y) / r;
  let a = length(q);
  return a * (a - 1.0) / (length(q / r) + 1e-5);
}
fn sandsim_blend(a: f32, b: f32, k: f32) -> f32 {
  let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
  return mix(b, a, h) - k * h * (1.0 - h);
}

// Bare foot of length 1 and depth 1: x points to the toes, y to the inner side.
// toes: 0..1, how clearly they show.
fn sandsim_foot(p: vec2f, toes: f32) -> f32 {
  let heel = sandsim_ellipse(p, vec2f(-0.36, 0.004), vec2f(0.135, 0.108), 0.0);
  let ball = sandsim_ellipse(p, vec2f(0.145, 0.012), vec2f(0.108, 0.178), -0.26);
  let arch = sandsim_ellipse(p, vec2f(-0.08, -0.070), vec2f(0.26, 0.058), -0.05);
  let sole = sandsim_blend(sandsim_blend(heel, arch, 0.06), ball, 0.07);
  let h = p - vec2f(-0.36, 0.0);
  let b = p - vec2f(0.16, 0.02);
  let load = max(exp(-dot(h, h) / 0.035), 0.9 * exp(-(b.x * b.x / 0.02 + b.y * b.y / 0.06)));
  var deep = smoothstep(0.0, 0.055, -sole) * (0.46 + 0.54 * load);
  var edge = sole;
  let t1 = sandsim_ellipse(p, vec2f(0.395, 0.100), vec2f(0.066, 0.049), -0.10);
  let t2 = sandsim_ellipse(p, vec2f(0.420, 0.026), vec2f(0.042, 0.031), -0.05);
  let t3 = sandsim_ellipse(p, vec2f(0.398, -0.036), vec2f(0.038, 0.029), 0.05);
  let t4 = sandsim_ellipse(p, vec2f(0.356, -0.089), vec2f(0.035, 0.028), 0.15);
  let t5 = sandsim_ellipse(p, vec2f(0.300, -0.136), vec2f(0.032, 0.027), 0.28);
  let press = vec4f(0.92, 0.74, 0.68, 0.62) * smoothstep(vec4f(0.0), vec4f(0.024), -vec4f(t1, t2, t3, t4));
  let tips = max(max(max(press.x, press.y), max(press.z, press.w)), 0.58 * smoothstep(0.0, 0.024, -t5));
  deep = max(deep, tips * toes);
  edge = min(edge, min(min(min(t1, t2), min(t3, t4)), t5));
  let t = clamp(edge / 0.15, 0.0, 1.0);
  let s = 1.0 - t;
  return -deep + mix(9.442, 10.687, toes) * t * t * s * s * s;
}

// Heap of a sand ball that came apart, or the hollow a handful was taken from:
// height 1 in the middle, flat on top, a wobbly outline of radius 1, stretched
// by `stretch` along the heading. Its volume is
// (1 + stretch) * pi/3 * (1 + K/4) * (1 + (0.12^2 + 0.07^2) / 2), see Tools.ts.
const sandsim_MOUND_K = 1.5;
fn sandsim_mound(d: vec2f, heading: vec2f, seed: f32, stretch: f32) -> f32 {
  let along = select(vec2f(1.0, 0.0), heading, dot(heading, heading) > 0.25);
  let q = vec2f(dot(d, along) / (1.0 + stretch), dot(d, vec2f(-along.y, along.x)));
  let turn = atan2(q.y, select(q.x, 1.0, dot(q, q) < 1e-12));
  let u = length(q) / (1.0 + 0.12 * sin(3.0 * turn + seed) + 0.07 * sin(5.0 * turn + 2.1 * seed));
  let v = min(u * u, 1.0);
  return (1.0 - v) * (1.0 - v) * (1.0 + sandsim_MOUND_K * v);
}

// Height change by operation k at p in metres. feel: what the tool meets at its
// centre, see `feel` in grid.wgsl: moisture, looseness, gain, toes (a lump: the level of its top; a spade:
// moisture, ground water level, slope of the walls, level of the bottom).
// h: the height of the ground at p before the tools of this step.
// Call it through sandsim_opCell. Called straight from a loop over the operations,
// Chrome's D3D12 shader path (December 2026) returned 0 for every kind, so the fine
// relief took away what the main grid had got and nothing a tool did was drawn.
// lab/sandsim/steps/relief.mjs checks the drawn result and whether the fault is still there.
fn sandsim_opDelta(k: u32, p: vec2f, feel: vec4f, h: f32) -> f32 {
  let a = O.item[3u * k];
  let b = O.item[3u * k + 1u];
  let c = O.item[3u * k + 2u];
  let kind = u32(b.z);
  var change = 0.0;
  if (kind == sandsim_FOOT) {
    let d = p - a.xy;
    let q = vec2f(dot(d, a.zw), dot(d, vec2f(a.w, -a.z)) * c.z) / b.x;
    change = sandsim_foot(q, feel.w);
  } else if (kind == sandsim_MOUND) {
    change = sandsim_mound((p - a.xy) / b.x, a.zw, c.y, c.w);
  } else if (kind == sandsim_LUMP) {
    // A ball that landed fast is flattened and drawn out along its way.
    let along = select(vec2f(1.0, 0.0), a.zw, dot(a.zw, a.zw) > 0.25);
    let e = (p - a.xy) / b.x;
    let d = vec2f(dot(e, along) / (1.0 + c.w), dot(e, vec2f(-along.y, along.x)));
    let cap = 1.0 - dot(d, d);
    if (b.y > 0.0) { return select(0.0, max(feel.w + c.y * (sqrt(max(cap, 0.0)) - 1.0) - h, 0.0), cap > 0.0); }
    change = sqrt(max(cap, 0.0));
  } else if (kind == sandsim_PRESS || kind == sandsim_GROOVE) {
    // Only the ground that the tool newly covers in this frame is pressed, so
    // the depth of a stroke does not depend on the frame rate.
    let r0 = distance(p, a.xy) / b.x;
    let r1 = sandsim_segment(p, a.xy, a.zw) / b.x;
    change = sandsim_dent(r1, sandsim_BESIDE) - sandsim_dent(r0, sandsim_BESIDE) + c.x * sandsim_dent(r0, sandsim_AROUND);
  } else if (kind == sandsim_DIG) {
    // Down to the bowl whose bottom touch found (feel.w), within reach; nothing where the ground lies lower.
    // feel.z: the slope of its damp walls, feel.y: the ground water level.
    let d = sandsim_segment(p, a.xy, a.zw);
    if (d > b.w) { return 0.0; }
    let bowl = sandsim_bowl(d, b.x, sandsim_digWobble(p - 0.5 * (a.xy + a.zw), c.y), feel.z, feel.y - feel.w);
    return -max(h - (feel.w + bowl), 0.0);
  } else if (kind == sandsim_POUR) {
    // Up to the heap whose top touch found (feel.w), within reach; nothing where the ground lies higher.
    let d = sandsim_segment(p, a.xy, a.zw);
    if (d > b.w) { return 0.0; }
    let pile = sandsim_pile(d * sandsim_digWobble(p - 0.5 * (a.xy + a.zw), c.y), b.x, sandsim_pourSlope(feel.x));
    return max(feel.w - pile - h, 0.0);
  } else if (kind == sandsim_RILL) {
    // A piece of a rill: (1 - r^2)^2 across, cut off square at its two ends, so that the next piece of
    // the same rill goes on from there without overlap. A fan (negative depth) has round ends.
    let way = a.zw - a.xy;
    let t = dot(p - a.xy, way) / max(dot(way, way), 1e-10);
    let fan = b.y < 0.0;
    let r = select(distance(p, a.xy + way * t), sandsim_segment(p, a.xy, a.zw), fan) / b.x;
    let w = max(1.0 - r * r, 0.0);
    change = -w * w * select(0.0, 1.0, fan || (t >= 0.0 && t < 1.0));
  }
  return b.y * feel.z * change;
}

// Mean of opDelta over a square, for grids coarser than the tool.
fn sandsim_opCell(k: u32, p: vec2f, side: f32, feel: vec4f, h: f32) -> f32 {
  let b = O.item[3u * k + 1u];
  // Feet, heaps and lumps have more detail than their size says.
  let finest = select(select(b.x, b.x * 0.3, b.z == 6.0 || b.z == 8.0), b.x * 0.06, b.z == 5.0);
  let n = clamp(i32(ceil(2.5 * side / finest)), 1, 5);
  var sum = 0.0;
  for (var i = 0; i < n * n; i++) {
    sum += sandsim_opDelta(k, p + ((vec2f(f32(i % n), f32(i / n)) + 0.5) / f32(n) - 0.5) * side, feel, h);
  }
  return sum / f32(n * n);
}

// Share of levelling by the smoothing tool in this frame at p, 0..1.
fn sandsim_levelling(p: vec2f) -> f32 {
  var e = 0.0;
  for (var k = 0u; k < O.count; k++) {
    if (sandsim_kind(k) != sandsim_SMOOTH) { continue; }
    let b = O.item[3u * k + 1u];
    let x = sandsim_opDistance(k, p) / b.x;
    if (x < 1.0) { let c = 1.0 - x * x; e = max(e, b.y * c * c); }
  }
  return e;
}
// Reasons why a tile has work to do.
const sandsim_CHANGED = 1u; // something changed here in the last step
const sandsim_TOUCHED = 2u; // a tool is at work
const sandsim_WATER = 4u;
const sandsim_SOLID = 8u;
const sandsim_BODY = 16u;   // the sand settles around a body
const sandsim_HIDDEN = 32u; // not a reason but a result: `hiddenOut` is not empty

const sandsim_T = 16;   // cells per tile
const sandsim_A = 4;    // border
const sandsim_R = 24;   // region: tile and border
const sandsim_RR = 576u;
const sandsim_OPEN = 1000.0; // no solid above, plus 100 times the nearness of one
const sandsim_FROZEN = 5000.0; // the roof of sand hidden in a fixed body, see sandsim_paint

fn sandsim_cellWorld(c: vec2i) -> vec2f { return ((vec2f(c) + 0.5) / P.size - 0.5) * P.domain; }
// Where the beach dries sooner or later, 0..1, and the uneven edge of the damp band, m.
fn sandsim_patches(p: vec2f) -> f32 { return clamp(0.5 + 0.42 * gnoise(p * 1.3 + 7.0) + 0.30 * gnoise(p * 5.2) + 0.16 * gnoise(p * 19.0), 0.0, 1.0); }
fn sandsim_uneven(p: vec2f) -> f32 { return 0.05 * (sandsim_patches(p) - 0.5); }
// Moisture of the sand a cut lays bare at cell uv, h: its height now, see sandsim_bare.
fn sandsim_bareAt(uv: vec2f, h: f32) -> f32 {
  let origin = textureSampleLevel(originTex, smp, uv, 0.0).x;
  let table = textureSampleLevel(groundTex, smp, uv, 0.0).x;
  return sandsim_bare(h - table, origin - table, origin - h);
}
// Height change by all tools in this step, averaged over the cell around p; h: its height before them.
fn sandsim_toolAt(p: vec2f, h: f32) -> f32 {
  var tool = 0.0;
  for (var o = 0u; o < O.count; o++) {
    if (sandsim_opDistance(o, p) < O.item[3u * o + 1u].w + P.dx) { tool += sandsim_opCell(o, p, P.dx, feel[o], h); }
  }
  return tool;
}

// Underside of the bodies above cell c plus the bearing, 1000 where there is none, and the top of a
// fixed body among them, -1000 where there is none.
fn sandsim_bodyAt(c: vec2i, uv: vec2f) -> vec2f {
  if (P.bodies == 0u) { return vec2f(1000.0, -1000.0); }
  let at = c * vec2i(textureDimensions(underTex)) / vec2i(i32(P.size));
  let under = textureLoad(underTex, at, 0).xy;
  let low = min(under.x, under.y);
  if (low >= 500.0) { return vec2f(1000.0, -1000.0); }
  let beach = textureSampleLevel(originTex, smp, uv, 0.0).x;
  return vec2f(low + beach + sandsim_BEARING, beach - textureLoad(fixedTex, at, 0).x);
}

// Is this the area where bodies cut exact prints? Sand below a body is kept in
// transit only here. It is picked up again in a wider area, so that none is lost
// when the area moves on by up to a few metres in one step.
fn sandsim_onMap(p: vec2f) -> bool { return P.bodies != 0u && all(abs(p - vec2f(P.mapX, P.mapZ)) < vec2f(P.mapHalf)); }
fn sandsim_inTransit(p: vec2f) -> bool { return all(abs(p - vec2f(P.mapX, P.mapZ)) < vec2f(0.49 * f32(P.excessWide) * P.dx)); }
fn sandsim_excessSlot(c: vec2i) -> i32 { let m = P.excessWide - 1; return (c.y & m) * P.excessWide + (c.x & m); }

// Velocity over the ground (m/s) of the moving body nearest to p that reaches it, zero where none does.
fn sandsim_motionAt(p: vec2f) -> vec2f {
  var best = 1.0e9;
  var v = vec2f(0.0);
  for (var k = 0u; k < P.moverCount; k++) {
    let m = movers[k];
    let d = distance(p, m.xz);
    if (d < m.w + P.dx && d < best) { best = d; v = motions[k].xy; }
  }
  return v;
}

// Reach (m) of the moving body nearest to p that reaches it, zero where none does: a body that has just been put
// down or is still sinking counts as moving for a moment (AFTERMATH in BodyMaps.ts).
fn sandsim_reachAt(p: vec2f) -> f32 {
  var best = 1.0e9;
  var r = 0.0;
  for (var k = 0u; k < P.moverCount; k++) {
    let m = movers[k];
    let d = distance(p, m.xz);
    if (d < m.w + P.dx && d < best) { best = d; r = m.w; }
  }
  return r;
}

// The one deliberate exception to "neither made nor lost". Sand that a body presses down packs in part below it
// instead of being pushed out. Vesic (1973) sorts the failure of sand under a footing by its density: dense sand
// fails in general shear and heaves up beside it; loose sand fails by punching, where the footing sinks by packing
// the sand below it and the ground beside it hardly rises; in between (local shear) part of it heaves. This function
// gives the share that packs, by the packing w of the cell: all of it in loose sand (w 0.4 and up, poured or dug),
// three quarters in the grown beach, a quarter where a hand patted it, none where it was stamped (w -0.8). Sand
// packs by about a tenth of its volume from loose to dense, over a depth of about twice the width of the footing, so
// a unit of w takes sandsim_PACKING times the reach of the body in metres of sinking. The sand of the cell packs by
// that much in evolve, which closes the loop: a body that keeps sinking packs the sand below it until it is dense,
// and only then pushes it out.
fn sandsim_packs(w: f32) -> f32 { return smoothstep(-0.8, 0.4, w); }
const sandsim_PACKING = 0.12;

// A body that is dragged through the sand pushes it ahead and aside, as a plough does (Sumner et al.,
// "Animating sand, mud, and snow", 1999, move what a body displaces to the edge of its print; here only to the
// edges it moves towards). Sand in transit that would land in the furrow behind a moving body goes on with it:
// the direction it goes on in, zero where it lands here.
fn sandsim_onward(p: vec2f) -> vec2f {
  for (var k = 0u; k < P.moverCount; k++) {
    let v = motions[k].xy;
    let speed = length(v);
    if (speed < 0.03) { continue; }
    let m = movers[k];
    let dir = v / speed;
    let d = p - m.xz;
    let along = dot(d, dir);
    if (along < 0.0 && along > -1.5 * m.w - 2.0 * P.dx && abs(d.x * dir.y - d.y * dir.x) < 0.8 * m.w) { return dir; }
  }
  return vec2f(0.0);
}

// Does the transit `given` at p go on instead of landing here? Behind a moving body, where it would fill the
// furrow, and below a moving one, where it is owed (negative): there it would dig the sand out from under the
// body, the fine relief would keep to the body again and owe more.
fn sandsim_travels(p: vec2f, roof: f32, given: i32) -> bool {
  if (given == 0 || roof >= sandsim_FROZEN) { return false; }
  if (roof > 900.0) { return any(sandsim_onward(p) != vec2f(0.0)); }
  return given < 0 && length(sandsim_motionAt(p)) > 0.03;
}

// Books `amount` (in units of sandsim_EXCESS) as transit at cell c, the share `go` (0..1 per axis, signed by
// direction) one cell further along each axis.
fn sandsim_carry(c: vec2i, amount: i32, go: vec2f) {
  let ax = i32(f32(amount) * min(abs(go.x), 1.0));
  let az = i32(f32(amount) * min(abs(go.y), 1.0 - min(abs(go.x), 1.0)));
  if (ax != 0) { atomicAdd(&excessOut[sandsim_excessSlot(c + vec2i(select(-1, 1, go.x > 0.0), 0))], ax); }
  if (az != 0) { atomicAdd(&excessOut[sandsim_excessSlot(c + vec2i(0, select(-1, 1, go.y > 0.0)))], az); }
  if (amount - ax - az != 0) { atomicAdd(&excessOut[sandsim_excessSlot(c)], amount - ax - az); }
}

// Slope of repose (tan) of the sand a body pushes out: loose, sheared through, 31 degrees.
const sandsim_SPILL = 0.6;

// The neighbours of an open cell as last step left them. low: height of the lowest one whose sand no body lies on
// (as `roof` in evolve: a body that hangs higher above it, under an overhang or between two rocks, leaves it open),
// 1e9 where there is none; step: the way to it, or back under the stone in a blind pocket.
// top: the lowest surface of a loose body that lies on a neighbour,
// 1e9 where none does. For the angle of repose that surface is the neighbour's height (sandsim_lands,
// sandsim_offFlank): sand beside a body stands on it as on sand. Fixed bodies may be buried, see sandsim_paint.
struct sandsim_Around { low: f32, step: vec2f, top: f32 }
fn sandsim_around(c: vec2i) -> sandsim_Around {
  let last = vec2i(i32(P.size) - 1);
  let solids = vec2f(textureDimensions(solidTex));
  var a = sandsim_Around(1.0e9, vec2f(0.0), 1.0e9);
  var contact = 1.0e9;
  for (var k = 0; k < 4; k++) {
    let o = select(select(vec2i(0, -1), vec2i(0, 1), k == 2), select(vec2i(-1, 0), vec2i(1, 0), k == 0), k < 2);
    let n = c + o;
    if (any(n < vec2i(0)) || any(n > last)) { continue; }
    let y = textureLoad(heightIn, n, 0).x;
    let uv = (vec2f(n) + 0.5) / P.size;
    let body = sandsim_bodyAt(n, uv);
    if (!(body.x < y + 0.06) || (body.y > -500.0 && y >= body.y - sandsim_HELD)) {
      if (y < a.low) { a.low = y; a.step = vec2f(o); }
    } else if (body.y < -500.0) {
      // The only way out of a gap surrounded by the print is through the sand under the stone.
      // There the squeeze spreads the load again, including towards other openings.
      if (y < contact) {
        contact = y;
        if (a.low > 1.0e8) { a.step = vec2f(o); }
      }
      // r of the solid map is the top of what stands there; below the underside it missed the body.
      let top = textureLoad(solidTex, vec2i(uv * solids), 0).x;
      if (top > body.x) { a.top = min(a.top, top); }
    }
  }
  // Even if the coarser solid map missed the whole edge, the sand in contact with it is known.
  if (a.top > 1.0e8) { a.top = contact; }
  return a;
}

// Height supported at an outlet of the print. Displaced sand settles at the angle of repose over the
// lowest neighbour, including the flank of a body (Sumner et al., "Animating sand, mud, and snow", 1999).
fn sandsim_spillHeight(a: sandsim_Around) -> f32 {
  return min(a.low, a.top) + sandsim_SPILL * P.dx;
}

// How much of the transit lands on open sand. What cannot stand on the flank runs on to the lowest
// open neighbour unless that lies higher still. In a blind pocket none lands, and a.step sends the load
// back under the stone (end of evolve). Taken (negative) transit lands.
fn sandsim_landsWith(a: sandsim_Around, h: f32, given: i32) -> i32 {
  if (given <= 0) { return given; }
  if (a.low > 1.0e8) { return 0; }
  let room = max(sandsim_spillHeight(a), a.low) - h;
  return min(i32(floor(clamp(room, 0.0, f32(given) / sandsim_EXCESS) * sandsim_EXCESS)), given);
}
fn sandsim_lands(c: vec2i, h: f32, given: i32) -> i32 { return sandsim_landsWith(sandsim_around(c), h, given); }

// What of the open cell k (in the workgroup's region) of height h slides off towards the body beside it in this step,
// by the same law as sand slides on sand (sandsim_slide): the surface of the body counts as the neighbour's height,
// and sand stands on it no steeper than its strength allows, so damp sand stands as a wall and dry sand at its angle
// of repose. The sand cannot stay on the body and runs on to the lowest open neighbour, as far as that lies lower.
fn sandsim_offFlank(k: u32, a: sandsim_Around, h: f32) -> f32 {
  if (a.top > 1.0e8 || a.low > 1.0e8) { return 0.0; }
  let force = sandsim_unpackStrength(wForce[k]);
  let crit = sandsim_firm(force.crit) * P.dx;
  let dn = h - a.top;
  if (dn <= crit + 2.0e-5) { return 0.0; }
  return min((dn - crit) * force.rate * P.pace, max(0.5 * (h - a.low), 0.0));
}

@compute @workgroup_size(8, 8)
fn init(@builtin(global_invocation_id) id: vec3u) {
  let p = ((vec2f(id.xy) + 0.5) / vec2f(textureDimensions(heightOut)) - 0.5) * P.domain;
  let y = scene_height(p);
  textureStore(heightOut, id.xy, vec4f(y, 0.0, 0.0, 0.0));
  // The last high waves left a damp band with an uneven edge.
  // Ours: the patterns at the spot's world place (`sandsim_onGround`).
  let at = sandsim_onGround(P, p);
  let edge = y - P.seaLevel + 0.05 * gnoise(at * 0.9 + 4.0) + 0.02 * gnoise(at * 3.1);
  let below = smoothstep(0.02, -0.02, y - P.seaLevel);
  let ripples = max(smoothstep(0.05, 0.3, edge), 0.85 * smoothstep(0.35, 1.0, P.seaLevel - y));
  // Above it the damp band that the ground water holds, as evolve keeps it.
  let table = min(sandsim_restingTable(P.seaLevel, scene_shore(p)), max(y, P.seaLevel));
  let band = sandsim_band(y - table - sandsim_uneven(at));
  textureStore(stateOut, id.xy, vec4f(max(max(0.74 * smoothstep(0.42, 0.20, edge), below), band), below, ripples, 0.0));
}

// ---------------------------------------------------------------------------
// What each tool meets where it is applied: moisture of the sand it brings up,
// looseness, gain, toes

@compute @workgroup_size(16)
fn touch(@builtin(global_invocation_id) id: vec3u) {
  let k = id.x;
  if (k >= O.count) { return; }
  let a = O.item[3u * k];
  let kind = sandsim_kind(k);
  let p = select(a.zw, a.xy, kind == sandsim_FOOT || kind == sandsim_MOUND || kind == sandsim_LUMP);
  let uv = p / P.domain + 0.5;
  let s = textureSampleLevel(stateIn, smp, uv, 0.0);
  let h = textureSampleLevel(heightIn, smp, uv, 0.0).x;
  let dug = textureSampleLevel(originTex, smp, uv, 0.0).x - h;
  // What a spade brings up: the sand from 5 cm below the cut, damp unless the ground water is far down.
  let below = sandsim_bareAt(uv, h - 0.05);
  let soaked = smoothstep(0.84, 0.985, s.x);
  let dry = smoothstep(0.20, 0.06, s.x);
  let loose = sandsim_loose(s.w);
  // Packed damp sand gives way less.
  let firm = 1.0 - 0.5 * sandsim_pack(s.w) * sandsim_bond(s.x);
  var gain = 1.0;
  var toes = 1.0;
  var second = s.w;
  // The spade takes its volume, down to the bowl found here; poured sand fills up to the heap found here.
  if (kind == sandsim_DIG) {
    // Its walls stand as steep as the sand they lay bare: above the ground water the damp sand below the dry
    // skin, as grown sand that the spade only scrapes (sandsim_mark), its wall as high as the hole is deep
    // (Culmann, sandsim_strength); below it saturated sand (sandsim_bowl). Water standing in the hole does
    // not soak the walls above it.
    let table = textureSampleLevel(groundTex, smp, uv, 0.0).x;
    let damp = max(min(s.x, 0.8), sandsim_bareAt(uv, max(h - 0.05, table + 0.05)));
    let scraped = select(max(s.w, 0.15), s.w, s.w < 0.0);
    gain = min(sandsim_DIG_SLOPE, sandsim_strength(damp, scraped, max(dug, 0.0), 0.0, sandsim_perched(h - table)).crit);
    second = table;
    toes = sandsim_digLevel(k, gain, table);
  }
  if (kind == sandsim_PRESS || kind == sandsim_GROOVE) { gain = (1.0 - 0.3 * soaked + 0.25 * max(dry, loose)) * firm; }
  if (kind == sandsim_FOOT) {
    // Dry sand gives way and buries the toes, saturated sand only dents.
    gain = (1.0 + 0.45 * dry + 0.25 * loose * (1.0 - dry) - 0.42 * soaked) * firm;
    toes = 1.0 - 0.55 * dry - 0.25 * soaked;
  }
  var moisture = max(s.x, below);
  // A heap or a lump is as damp as the ball it came from, and what water lays down is soaked.
  let own = O.item[3u * k + 2u].z;
  if ((kind == sandsim_MOUND || kind == sandsim_LUMP) && own >= 0.0) { moisture = own; }
  if (kind == sandsim_RILL) { moisture = 1.0; }
  if (kind == sandsim_LUMP && O.item[3u * k + 1u].y > 0.0) { toes = sandsim_lumpLevel(k); }
  if (kind == sandsim_POUR) { toes = sandsim_pourLevel(k, sandsim_pourSlope(moisture)); }
  feelOut[k] = vec4f(moisture, second, gain, toes);
}

// Level of the top of lump k: the cap (see shapes.wgsl) filled up to it holds exactly the lump's volume
// over the ground as it is, so a ball set against or onto others fills the gaps and rises above them.
// Found by bisection over 16 x 16 samples of its footprint; written out, without calls in the loops.
fn sandsim_lumpLevel(k: u32) -> f32 {
  let a = O.item[3u * k];
  let b = O.item[3u * k + 1u];
  let c = O.item[3u * k + 2u];
  let along = select(vec2f(1.0, 0.0), a.zw, dot(a.zw, a.zw) > 0.25);
  let across = vec2f(-along.y, along.x);
  let reach = vec2f(b.x * (1.0 + c.w), b.x);
  let cell = 4.0 * reach.x * reach.y / 256.0;
  let volume = 2.0 / 3.0 * 3.14159265 * b.x * b.x * (1.0 + c.w) * b.y;
  var ground: array<f32, 256>;
  var cap: array<f32, 256>;
  var low = 1e9;
  var high = -1e9;
  for (var i = 0; i < 256; i++) {
    let q = (vec2f(f32(i % 16), f32(i / 16)) + 0.5) / 8.0 - 1.0;
    let w = 1.0 - dot(q, q);
    let p = a.xy + along * q.x * reach.x + across * q.y * reach.y;
    let g = textureSampleLevel(heightIn, smp, p / P.domain + 0.5, 0.0).x;
    ground[i] = g;
    cap[i] = select(-1e3, c.y * (sqrt(max(w, 0.0)) - 1.0), w > 0.0);
    if (w > 0.0) { low = min(low, g); high = max(high, g); }
  }
  if (low > high) { return 0.0; }
  // Below `low` nothing goes in; at `high + height + rounding` at least the whole volume does.
  var lo = low;
  var hi = high + b.y + c.y;
  for (var n = 0; n < 22; n++) {
    let level = 0.5 * (lo + hi);
    var filled = 0.0;
    for (var i = 0; i < 256; i++) {
      if (cap[i] > -1e2) { filled += max(level + cap[i] - ground[i], 0.0); }
    }
    if (filled * cell < volume) { lo = level; } else { hi = level; }
  }
  return 0.5 * (lo + hi);
}

// Level of the bottom of the bowl that dig k cuts down to (sandsim_bowl in shapes.wgsl): the ground above
// it holds the volume of this step. Bisection over 32 x 32 cells of the main grid around the stroke, taken
// at their centres as evolve cuts them (interpolated samples see sand in the corner between the floor and
// the steep wall of a hole that the cells do not have, and took ever less the deeper it got). Three times:
// first every few cells over all the reach, then every cell, or every second, over the hole as it is.
// slope: of the damp walls, table: the ground water level (the bowl is flatter below it).
//
// The spade only takes what lies within its reach. A bowl whose bottom lay so deep that its walls had not
// come up to the ground by the edge of the reach would cut a wall there as high as the difference, upright,
// deeper with every step and faster than any sand slides: a shaft. Real walls cave in as fast as one digs
// below what they can hold, so the spade comes up with the sand that slid in rather than with more of the
// floor. The bottom therefore lies no deeper than where the bowl meets the ground along the edge of its reach,
// on the mean over the ring there. To go deeper the hole has to get wider, as at a real beach, and below
// the ground water hardly at all (DIG_SOAKED).
// Written out, without calls in the loops.
fn sandsim_digLevel(k: u32, slope: f32, table: f32) -> f32 {
  let a = O.item[3u * k];
  let b = O.item[3u * k + 1u];
  let seed = O.item[3u * k + 2u].y;
  let r = b.x;
  let volume = b.y;
  let mid = 0.5 * (a.xy + a.zw);
  let way = a.zw - a.xy;
  let long = max(dot(way, way), 1e-8);
  let e = sandsim_DIG_FOOT * r;
  let base = 0.5 * (-sandsim_DIG_FLOOR * r + sqrt(sandsim_DIG_FLOOR * sandsim_DIG_FLOOR * r * r + e * e));
  let wet = min(sandsim_DIG_SOAKED, slope);
  let size = i32(P.size);
  let centre = vec2i(floor((mid / P.domain + 0.5) * P.size));
  var level = textureLoad(heightIn, clamp(centre, vec2i(0), vec2i(size - 1)), 0).x;
  if (!(volume > 0.0)) { return level + 1.0; }
  // Half the side of the square in cells, and the least the hole needs.
  var half = i32(ceil((b.w + 0.5 * sqrt(long)) / P.dx));
  let least = i32(ceil((1.2 * r + 0.5 * sqrt(long)) / P.dx));
  // Ground less the dish of the floor, -1e3 beyond reach, and the run of the wall beyond the floor.
  var top: array<f32, 1024>;
  var run: array<f32, 1024>;
  var deepest = -1e9;
  for (var sweep = 0; sweep < 3; sweep++) {
    let stride = max(1, (half + 14) / 15);
    let cell = f32(stride * stride) * P.dx * P.dx;
    var high = -1e9;
    // The ring along the edge of the reach, in the first sweep, which covers all of it.
    let rim = b.w - 1.5 * f32(stride) * P.dx;
    var ringHigh = -1e9;
    var ring = 0;
    for (var i = 0; i < 1024; i++) {
      let c = centre + (vec2i(i % 32, i / 32) - 16) * stride;
      let p = ((vec2f(c) + 0.5) / P.size - 0.5) * P.domain;
      let t = clamp(dot(p - a.xy, way) / long, 0.0, 1.0);
      let d = distance(p, a.xy + way * t);
      let q = p - mid;
      let turn = atan2(q.y, select(q.x, 1.0, dot(q, q) < 1e-12));
      let x = d * (1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed)) - sandsim_DIG_FLOOR * r;
      let dish = min(d, r);
      let g = textureLoad(heightIn, clamp(c, vec2i(0), vec2i(size - 1)), 0).x;
      // Beyond reach nothing is cut.
      top[i] = select(-1e3, g - 0.12 * dish * dish / r, d <= b.w);
      run[i] = select(-1.0, 0.5 * (x + sqrt(x * x + e * e)) - base, d > rim && d <= b.w);
      high = max(high, top[i]);
      if (sweep == 0 && run[i] >= 0.0) { ringHigh = max(ringHigh, top[i]); ring++; }
    }
    if (high < -1e2) { return level + 1.0; }
    if (sweep == 0 && ring > 0) {
      // Where the bowl meets the ground along the edge of its reach, on the mean: the bottom may lie no deeper.
      var lo = ringHigh - 10.0;
      var hi = ringHigh;
      for (var n = 0; n < 24; n++) {
        let l = 0.5 * (lo + hi);
        let sunk = table - l;
        var over = 0.0;
        for (var i = 0; i < 1024; i++) {
          if (run[i] < 0.0) { continue; }
          let u = run[i];
          let rise = select(slope * u, max(wet * u, sunk + slope * (u - sunk / wet)), sunk > 0.0);
          over += top[i] - l - rise;
        }
        if (over > 0.0) { lo = l; } else { hi = l; }
      }
      deepest = 0.5 * (lo + hi);
    }
    for (var i = 0; i < 1024; i++) {
      let c = centre + (vec2i(i % 32, i / 32) - 16) * stride;
      let p = ((vec2f(c) + 0.5) / P.size - 0.5) * P.domain;
      let t = clamp(dot(p - a.xy, way) / long, 0.0, 1.0);
      let d = distance(p, a.xy + way * t);
      let q = p - mid;
      let turn = atan2(q.y, select(q.x, 1.0, dot(q, q) < 1e-12));
      let x = d * (1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed)) - sandsim_DIG_FLOOR * r;
      run[i] = 0.5 * (x + sqrt(x * x + e * e)) - base;
    }
    var lo = high - 3.0;
    var hi = high;
    for (var n = 0; n < 24; n++) {
      let l = 0.5 * (lo + hi);
      let sunk = table - l;
      var cut = 0.0;
      for (var i = 0; i < 1024; i++) {
        let u = run[i];
        let rise = select(slope * u, max(wet * u, sunk + slope * (u - sunk / wet)), sunk > 0.0);
        cut += max(top[i] - l - rise, 0.0);
      }
      if (cut * cell > volume) { lo = l; } else { hi = l; }
    }
    level = max(0.5 * (lo + hi), deepest);
    // The square for the next pass: the cut as found, with two strides to spare, never smaller than the spade.
    let sunk = table - level;
    var reach = 0;
    for (var i = 0; i < 1024; i++) {
      let u = run[i];
      let rise = select(slope * u, max(wet * u, sunk + slope * (u - sunk / wet)), sunk > 0.0);
      if (top[i] - rise > level) {
        let o = abs(vec2i(i % 32, i / 32) - 16) * stride;
        reach = max(reach, max(o.x, o.y));
      }
    }
    half = min(half, max(reach + 2 * stride, least));
  }
  return level;
}

// Level of the top of the heap that pour k fills up to (sandsim_pile in shapes.wgsl): the ground below it holds
// exactly the volume of this step. The mirror of sandsim_digLevel, over the same 32 x 32 cells of the main grid
// at their centres, in three passes with a shrinking window. Written out, without calls in the loops.
fn sandsim_pourLevel(k: u32, slope: f32) -> f32 {
  let a = O.item[3u * k];
  let b = O.item[3u * k + 1u];
  let seed = O.item[3u * k + 2u].y;
  let r = b.x;
  let volume = b.y;
  let mid = 0.5 * (a.xy + a.zw);
  let way = a.zw - a.xy;
  let long = max(dot(way, way), 1e-8);
  let e = sandsim_POUR_ROUND * r;
  let size = i32(P.size);
  let centre = vec2i(floor((mid / P.domain + 0.5) * P.size));
  // Nothing to pour: a level below any ground, so that nothing goes in.
  if (!(volume > 0.0)) { return -1e3; }
  var half = i32(ceil((b.w + 0.5 * sqrt(long)) / P.dx));
  let least = i32(ceil((1.2 * r + 0.5 * sqrt(long)) / P.dx));
  var level = -1e3;
  var floor_: array<f32, 1024>;
  for (var sweep = 0; sweep < 3; sweep++) {
    let stride = max(1, (half + 14) / 15);
    let cell = f32(stride * stride) * P.dx * P.dx;
    var low = 1e9;
    for (var i = 0; i < 1024; i++) {
      let c = centre + (vec2i(i % 32, i / 32) - 16) * stride;
      let p = ((vec2f(c) + 0.5) / P.size - 0.5) * P.domain;
      let t = clamp(dot(p - a.xy, way) / long, 0.0, 1.0);
      let d0 = distance(p, a.xy + way * t);
      let q = p - mid;
      let turn = atan2(q.y, select(q.x, 1.0, dot(q, q) < 1e-12));
      let d = d0 * (1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed));
      let g = textureLoad(heightIn, clamp(c, vec2i(0), vec2i(size - 1)), 0).x;
      // The level the top must pass before sand lands here; beyond reach none does.
      floor_[i] = select(1e3, g + slope * (sqrt(d * d + e * e) - e), d0 <= b.w);
      low = min(low, floor_[i]);
    }
    if (low > 1e2) { return -1e3; }
    // With all of it in the lowest cell the level would stand at low + volume / cell: higher it never is.
    var lo = low;
    var hi = low + volume / cell;
    for (var n = 0; n < 24; n++) {
      let l = 0.5 * (lo + hi);
      var filled = 0.0;
      for (var i = 0; i < 1024; i++) { filled += max(l - floor_[i], 0.0); }
      if (filled * cell < volume) { lo = l; } else { hi = l; }
    }
    level = 0.5 * (lo + hi);
    // The square for the next pass: the heap as found, with two strides to spare, never smaller than the stream.
    var reach = 0;
    for (var i = 0; i < 1024; i++) {
      if (floor_[i] < level) {
        let o = abs(vec2i(i % 32, i / 32) - 16) * stride;
        reach = max(reach, max(o.x, o.y));
      }
    }
    half = min(half, max(reach + 2 * stride, least));
  }
  return level;
}

// ---------------------------------------------------------------------------
// Which tiles are awake

@compute @workgroup_size(8, 8)
fn scan(@builtin(global_invocation_id) id: vec3u) {
  let count = u32(P.size) / u32(sandsim_T);
  if (any(id.xy >= vec2u(count))) { return; }
  let tile = id.y * count + id.x;
  var f = atomicExchange(&tileFlags[tile], 0u);
  let lo = vec2f(id.xy) / f32(count);
  let span = 1.0 / f32(count);

  // Every texel of the water map that touches the tile is looked at; a thin
  // tongue that only one of two neighbours knows about would cost sand.
  let wn = vec2f(textureDimensions(waterTex));
  let a = vec2i(floor(lo * wn)) - 1;
  let b = vec2i(ceil((lo + span) * wn)) + 1;
  var least = 1000.0;
  var most = 0.0;
  for (var j = a.y; j < b.y; j += 2) {
    for (var i = a.x; i < b.x; i += 2) {
      let d = textureGather(0, waterTex, smp, (vec2f(f32(i), f32(j)) + 1.0) / wn);
      least = min(least, min(min(d.x, d.y), min(d.z, d.w)));
      most = max(most, max(max(d.x, d.y), max(d.z, d.w)));
    }
  }
  // Below wave base the bed is still.
  if (most > 0.0002 && least < 1.2) { f |= sandsim_WATER; }

  let sn = vec2f(textureDimensions(solidTex));
  let c = vec2i(floor(lo * sn)) - 1;
  let d = vec2i(ceil((lo + span) * sn)) + 1;
  for (var j = c.y; j < d.y; j += 2) {
    for (var i = c.x; i < d.x; i += 2) {
      let at = (vec2f(f32(i), f32(j)) + 1.0) / sn;
      let under = textureGather(3, solidTex, smp, at);
      let low = min(min(under.x, under.y), min(under.z, under.w));
      if (low < 500.0 && low < textureSampleLevel(heightIn, smp, at, 0.0).x + 0.06) { f |= sandsim_SOLID; }
    }
  }
  let centre = (lo + 0.5 * span - 0.5) * P.domain;
  let level = textureSampleLevel(heightIn, smp, lo + 0.5 * span, 0.0).x;
  for (var k = 0u; k < P.moverCount; k++) {
    let m = movers[k];
    if (distance(m.xz, centre) < m.w + 0.7072 * span * P.domain + 4.0 * P.dx && m.y - m.w < level + 0.5) { f |= sandsim_BODY | sandsim_CHANGED; }
  }
  for (var k = 0u; k < O.count; k++) {
    if (sandsim_opDistance(k, centre) < O.item[3u * k + 1u].w + 0.7072 * span * P.domain) { f |= sandsim_TOUCHED; }
  }
  // Solids that lie still on dry sand let the tile sleep: their flag alone does not wake it.
  tileNeeds[tile] = f;
}

// A tile is awake when it or a neighbour has a reason to be. Sand that crosses
// the border of a tile is therefore always booked on both sides.
@compute @workgroup_size(8, 8)
fn list(@builtin(global_invocation_id) id: vec3u) {
  let count = i32(P.size) / sandsim_T;
  if (any(vec2i(id.xy) >= vec2i(count))) { return; }
  var f = 0u;
  for (var k = 0; k < 25; k++) {
    let o = vec2i(k % 5, k / 5) - 2;
    let t = vec2i(id.xy) + o;
    if (any(t < vec2i(0)) || any(t >= vec2i(count))) { continue; }
    let their = tileNeeds[t.y * count + t.x];
    // The wake of a stone reaches further than its neighbours.
    f |= select(their & sandsim_SOLID, their, all(abs(o) <= vec2i(1)));
  }
  if (P.wakeAll != 0u) { f |= sandsim_CHANGED; }
  if ((f & (sandsim_CHANGED | sandsim_TOUCHED | sandsim_WATER)) == 0u) { return; }
  let slot = atomicAdd(&tileArgs[0], 1u);
  tileList[slot] = id.x | (id.y << 10u) | (f << 20u);
}

// ---------------------------------------------------------------------------
// One awake tile

var<workgroup> wHeight: array<array<f32, 576>, 2>;
var<workgroup> wDamp: array<array<f32, 576>, 2>;
var<workgroup> wForce: array<u32, 576>;  // strength, packed
var<workgroup> wRoof: array<f32, 576>;   // sand above this height is pushed out by a solid
var<workgroup> wLoad: array<u32, 576>;   // bed load, packed
var<workgroup> wBusy: atomic<u32>;
var<workgroup> wNote: atomic<u32>;
var<workgroup> wSqueeze: atomic<u32>;

// Is there a grounded solid above this point?
fn sandsim_blocked(uv: vec2f, y: f32) -> f32 {
  let t = textureLoad(solidTex, vec2i(uv * vec2f(textureDimensions(solidTex))), 0);
  return select(0.0, 1.0, t.w < y + 0.05 && t.x > y);
}

const sandsim_RING = array<vec2f, 8>(vec2f(1.0, 0.0), vec2f(0.7071, 0.7071), vec2f(0.0, 1.0), vec2f(-0.7071, 0.7071),
  vec2f(-1.0, 0.0), vec2f(-0.7071, -0.7071), vec2f(0.0, -1.0), vec2f(0.7071, -0.7071));

// The bed load of a cell (xy) and how close a solid is (z). In front of a stone
// the water dives, rolls up and is led around it like a horseshoe, behind it the
// flow is slack and drops its sand. A depth averaged flow knows neither, so both
// are rebuilt from the position of the stone and the flow that approaches it.
fn sandsim_cellLoad(uv: vec2f, y: f32, depth: f32, nearSolid: bool) -> vec3f {
  var u = textureSampleLevel(flowTex, smp, uv, 0.0).xy;
  var lee = 0.0;
  var close = 0.0;
  if (nearSolid) {
    var toward = vec2f(0.0);
    var near = 0.0;
    let ring = P.reach / P.domain;
    for (var k = 0; k < 8; k++) {
      let d = sandsim_RING[k] * ring;
      let w = 0.5 * sandsim_blocked(uv + d * 0.2, y) + 0.32 * sandsim_blocked(uv + d * 0.5, y) + 0.18 * sandsim_blocked(uv + d, y);
      toward += sandsim_RING[k] * w;
      near += w;
    }
    let speed = length(u);
    if (speed > 0.05) {
      // Looking upstream: the share of the way that is blocked grows with the stone.
      let back = -u / speed * P.wake / P.domain;
      lee = 0.50 * sandsim_blocked(uv + back * 0.12, y) + 0.45 * sandsim_blocked(uv + back * 0.28, y) + 0.38 * sandsim_blocked(uv + back * 0.5, y)
          + 0.30 * sandsim_blocked(uv + back * 0.75, y) + 0.22 * sandsim_blocked(uv + back, y);
      lee = min(lee, 1.0);
    }
    if (near > 0.01) {
      let n = -toward / max(length(toward), 1e-4);
      let out = uv + n * (1.1 * ring);
      let far = textureSampleLevel(flowTex, smp, out, 0.0).xy;
      let into = max(-dot(far, n), 0.0);
      close = smoothstep(0.0, 1.6, near);
      // The moat stops growing at a depth of a few run-up depths. Scour holes at piles reach about 1.3
      // diameters only under long-lasting currents and waves with Keulegan-Carpenter numbers far above
      // 6 (Sumer and Fredsoe); a swash of 5 to 30 cm that runs a few seconds each way and fills the
      // hole again on the way back leaves 10 to 20 cm around a boulder. Measured from the open sand
      // beyond the moat, which the beach around may have lowered or raised; from the undisturbed beach
      // where another stone stands there.
      let open = select(textureSampleLevel(heightIn, smp, out, 0.0).x, textureSampleLevel(originTex, smp, uv, 0.0).x, sandsim_blocked(out, y) > 0.5);
      let deep = 1.0 - smoothstep(0.08, 0.2, open - y);
      u += close * deep * (1.0 - lee) * P.scour * ((far - n * dot(far, n)) * 0.75 + n * into * 0.32);
    }
  }
  return vec3f(P.transport * (1.0 - 0.85 * lee) * sandsim_bedload(u, depth), close);
}

// How much more a sheet of water carries over dry sand high above the ground water, where only
// poured water runs. No wave has ever packed that sand: its grains go at once, as in sheet flow
// (Wilson's 12 against the 8 of Meyer-Peter and Mueller, the rest for the loose packing), and on
// the steep faces of dunes and holes they also roll downhill (Bagnold's factor for the slope along
// the way the sand goes, the angle of repose about 32 degrees). As far up as the waves still run,
// the ground water stands less than about 30 cm under the surface, and there the load stays as it
// is. c: cell, y: its height, q: bed load.
fn sandsim_dryGain(c: vec2i, uv: vec2f, y: f32, q: vec2f) -> f32 {
  let l = length(q);
  if (l <= 0.0) { return 1.0; }
  let dry = smoothstep(0.3, 0.45, y - textureSampleLevel(groundTex, smp, uv, 0.0).x);
  if (dry <= 0.0) { return 1.0; }
  let last = vec2i(i32(P.size) - 1);
  let gx = textureLoad(heightIn, min(c + vec2i(1, 0), last), 0).x - textureLoad(heightIn, max(c - vec2i(1, 0), vec2i(0)), 0).x;
  let gz = textureLoad(heightIn, min(c + vec2i(0, 1), last), 0).x - textureLoad(heightIn, max(c - vec2i(0, 1), vec2i(0)), 0).x;
  let down = clamp(-dot(vec2f(gx, gz), q / l) / (2.0 * P.dx), -0.4, 0.4);
  return mix(1.0, 2.0 * 0.63 / (0.63 - down), dry);
}

// Sand that slides or is pushed from cell i to its neighbour j in one step, in
// metres. t is the index step along the face. Always called with i < j.
fn sandsim_slide(b: u32, i: u32, j: u32, t: u32) -> f32 {
  if (max(wRoof[i], wRoof[j]) >= sandsim_FROZEN) { return 0.0; }
  let hi = wHeight[b][i];
  let hj = wHeight[b][j];
  let pi = max(hi - wRoof[i], 0.0);
  let pj = max(hj - wRoof[j], 0.0);
  if (pi + pj > 0.0) {
    // Not back into the furrow: a cell below a moving body gives nothing to the side it comes from.
    let giver = select(j, i, pi > pj);
    let receiver = select(i, j, pi > pj);
    var pressure = abs(pi - pj);
    if (wRoof[receiver] > 900.0) {
      // Where transit runs, what is pushed out onto open sand goes as transit (end of evolve).
      let at = pCorner + vec2i(i32(giver) % sandsim_R, i32(giver) / sandsim_R);
      if (sandsim_onMap(sandsim_cellWorld(at))) { return 0.0; }
      // Outside the transit map the squeeze itself has to find an outlet. A blind gap between
      // lobes has nowhere to slide to. Elsewhere, sand heaped above the angle of repose presses
      // back until it has slid away. The remaining pressure spreads towards other exits.
      let to = pCorner + vec2i(i32(receiver) % sandsim_R, i32(receiver) / sandsim_R);
      let a = sandsim_around(to);
      if (a.low > 1.0e8) { return 0.0; }
      let back = max(wHeight[b][receiver] - sandsim_spillHeight(a), 0.0);
      pressure = max(pressure - back, 0.0);
    }
    let dir = select(-1.0, 1.0, pi > pj);
    let way = dir * select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), t == 24u);
    return dir * 0.235 * pressure * sandsim_ahead(giver, way);
  }
  let dn = hi - hj;
  let dt = 0.25 * (wHeight[b][i + t] + wHeight[b][j + t] - wHeight[b][i - t] - wHeight[b][j - t]);
  let g = sqrt(dn * dn + dt * dt);
  let down = dn > 0.0;
  let donor = sandsim_unpackStrength(wForce[select(j, i, down)]);
  let taker = sandsim_unpackStrength(wForce[select(i, j, down)]);
  // Standing water at the foot of a bank takes its cohesion away.
  let crit = mix(donor.crit, min(donor.crit, 0.55), taker.soft) * P.dx;
  let rate = mix(donor.rate, min(donor.rate, 0.012), taker.soft);
  if (g <= crit + 2.0e-5) { return 0.0; }
  if (select(hi - wRoof[i], hj - wRoof[j], down) > -1.0e-4) { return 0.0; }
  return dn * (1.0 - crit / g) * rate * P.pace;
}

// The way out of the print of a body that does not move over the ground, for the sand it displaces below cell k
// (an index into the workgroup's region): towards the neighbour below which the underside of the body lies highest,
// zero where none lies higher. The underside of a rounded body rises towards its outline from wherever it is
// pressed in, so this leads the shortest way out, as Sumner et al. ("Animating sand, mud, and snow", 1999) move
// what a body displaces straight to the edge of its print. Without it the sand a body pressed in left only by the
// squeeze between the cells below it, which spreads it like heat: below a boulder two metres wide that took 5 to
// 15 s, and the heap beside the body grew all that time while the body lay still.
fn sandsim_outward(k: u32) -> vec2f {
  var best = wRoof[k];
  var way = vec2f(0.0);
  let x0 = wRoof[k - 1u];
  let x1 = wRoof[k + 1u];
  let z0 = wRoof[k - 24u];
  let z1 = wRoof[k + 24u];
  if (x0 > best && x0 < sandsim_FROZEN) { best = x0; way = vec2f(-1.0, 0.0); }
  if (x1 > best && x1 < sandsim_FROZEN) { best = x1; way = vec2f(1.0, 0.0); }
  if (z0 > best && z0 < sandsim_FROZEN) { best = z0; way = vec2f(0.0, -1.0); }
  if (z1 > best && z1 < sandsim_FROZEN) { best = z1; way = vec2f(0.0, 1.0); }
  return way;
}

// Share of what a squeezed cell k may give towards `way` (a unit step on the grid): all of it, unless the cell
// lies below a body that moves away from that side. Its velocity is kept in wLoad, see evolve.
fn sandsim_ahead(k: u32, way: vec2f) -> f32 {
  if (wRoof[k] >= 900.0) { return 1.0; }
  let v = unpack2x16float(wLoad[k]);
  let speed = length(v);
  if (speed < 0.02) { return 1.0; }
  return 1.0 - smoothstep(0.02, 0.08, speed) * (1.0 - smoothstep(-0.75, -0.25, dot(way, v / speed)));
}

var<private> pCorner: vec2i; // first cell of the region

// Sand carried by water through the face between i and its neighbour j, in metres.
fn sandsim_wash(i: u32, j: u32, axis: u32) -> f32 {
  let ri = wRoof[i];
  let rj = wRoof[j];
  if (max(ri, rj) >= sandsim_FROZEN) { return 0.0; }
  // Below a body wLoad holds its velocity, not a load.
  let a = select(unpack2x16float(wLoad[i]) * (1.0 / 1024.0), vec2f(0.0), ri < 900.0);
  let b = select(unpack2x16float(wLoad[j]) * (1.0 / 1024.0), vec2f(0.0), rj < 900.0);
  let stir = P.levelling * 0.5 * (length(a) + length(b)) * P.dt / (P.dx * P.dx);
  let hi = wHeight[0][i];
  let hj = wHeight[0][j];
  if (min(ri, rj) < 900.0) {
    // The current fills a gap below the edge of a solid. Sand that a body presses
    // down stays where it is.
    let flux = min(5.0 * stir, 0.2) * (hi - hj);
    return select(flux, 0.0, select(hi - ri, hj - rj, flux > 0.0) > -1.0e-4);
  }
  // Moving grains roll downhill. This also keeps the bed free of grid noise, which
  // needs more help along the stepped outline of a solid.
  let close = 0.01 * (max(ri, rj) - sandsim_OPEN);
  return 0.5 * (a[axis] + b[axis]) * P.dt / P.dx + min((1.0 + 4.0 * close) * stir, 0.2) * (hi - hj);
}

// The sand of a frozen cell lies hidden in a fixed body, but the B-spline that draws the cells beside
// it reaches two cells in, and the colour of the sand is filtered between cells. It follows the open
// sand nearest to it, in height and in its state, so that the drawn surface runs on into the stone as
// it lies outside and the stone cuts it along its own outline. It stays above the underside of the
// body and below its top, unless the sand beside it has risen over the top: then it covers the stone
// there again and is open. Hidden, it is not booked: the moat beside the stone keeps its sand.
// k: place in the region, b: layer with the heights after this step, c: cell, body: see sandsim_bodyAt,
// h, s: height and state now. nearest: offset of the open cell nearest to it, (9, 9) where there is none.
struct sandsim_Painted { h: f32, s: vec4f, nearest: vec2i }
fn sandsim_paint(k: u32, b: u32, c: vec2i, body: vec2f, h: f32, s: vec4f) -> sandsim_Painted {
  let last = vec2i(i32(P.size) - 1);
  var sum = 0.0;
  var look = vec4f(0.0);
  var weight = 0.0;
  var best = 0.0;
  var nearest = vec2i(9);
  for (var j = -2; j <= 2; j++) {
    for (var i = -2; i <= 2; i++) {
      let n = u32(i32(k) + j * sandsim_R + i);
      let r = wRoof[n];
      if (r > 900.0 && r < sandsim_FROZEN) {
        let w = 1.0 / f32(i * i + j * j);
        sum += w * wHeight[b][n];
        look += w * textureLoad(stateIn, clamp(c + vec2i(i, j), vec2i(0), last), 0);
        weight += w;
        if (w > best) { best = w; nearest = vec2i(i, j); }
      }
    }
  }
  if (weight <= 0.0) { return sandsim_Painted(clamp(h, body.x + 0.001, body.y - sandsim_HELD - 0.001), s, nearest); }
  let y = sum / weight;
  // Rounded as stored, without noise: a tile around a stone falls asleep as soon as its open sand does.
  let m = look / weight;
  let tone = vec4f(sandsim_dither(m.x, 0.5), sandsim_dither(m.y, 0.5), sandsim_dither(m.z, 0.5), sandsim_dither(m.w, 0.5));
  // 2 mm between burying and laying bare, so that a cell on the edge does not flicker.
  if (y > body.y - sandsim_HELD + 0.002) { return sandsim_Painted(y, tone, nearest); }
  return sandsim_Painted(clamp(y, body.x + 0.001, body.y - sandsim_HELD - 0.001), tone, nearest);
}

@compute @workgroup_size(16, 16)
fn evolve(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) index: u32) {
  let entry = tiles[group.x];
  let corner = vec2i(i32(entry & 1023u), i32((entry >> 10u) & 1023u)) * sandsim_T - sandsim_A;
  let flags = entry >> 20u;
  let wet = (flags & sandsim_WATER) != 0u;
  let nearSolid = (flags & sandsim_SOLID) != 0u;
  let touched = (flags & sandsim_TOUCHED) != 0u;
  let last = vec2i(i32(P.size) - 1);
  pCorner = corner;

  for (var k = index; k < sandsim_RR; k += 256u) {
    let local = vec2i(i32(k) % sandsim_R, i32(k) / sandsim_R);
    let c = clamp(corner + local, vec2i(0), last);
    let uv = (vec2f(c) + 0.5) / P.size;
    var h = textureLoad(heightIn, c, 0).x;
    let s = textureLoad(stateIn, c, 0);
    var depth = 0.0;
    if (wet) { depth = textureSampleLevel(waterTex, smp, uv, 0.0).x; }
    var even = 0.0;
    let p = sandsim_cellWorld(c);
    // Sand hidden in a fixed body is out of reach of tools too.
    let body = sandsim_bodyAt(c, uv);
    let frozen = sandsim_frozen(h, body.x, body.y);
    // What the tools of this step make of the sand counts at once: a lump that lands holds in its first step.
    var felt = s;
    if (touched && !frozen) {
      let before = h;
      h += sandsim_toolAt(p, before);
      even = sandsim_levelling(p);
      felt = sandsim_mark(s, p, sandsim_bareAt(uv, h), before);
    }
    let ground = textureSampleLevel(groundTex, smp, uv, 0.0);
    var force = sandsim_strength(felt.x, felt.w, h - ground.y, depth, sandsim_perched(h - ground.x));
    if (force.crit > 0.8) {
      // Damp walls stand, and so do pillars and fins of grown or packed sand (Pakpour et al. 2012: columns
      // 2 cm thick stand 27 cm high); loose ones crumble.
      let x = max(textureLoad(heightIn, max(c - vec2i(1, 0), vec2i(0)), 0).x, textureLoad(heightIn, min(c + vec2i(1, 0), last), 0).x);
      let z = max(textureLoad(heightIn, max(c - vec2i(0, 1), vec2i(0)), 0).x, textureLoad(heightIn, min(c + vec2i(0, 1), last), 0).x);
      let fin = smoothstep(0.12, 0.45, (h - min(x, z)) / P.dx) * smoothstep(0.0, 0.6, felt.w);
      if (fin > 0.0) { force.crit = mix(sandsim_firm(force.crit), min(force.crit, 0.6), fin); }
    }
    if (even > 0.0) {
      let loosened = min(even * 40.0, 1.0);
      force.crit = sandsim_firm(force.crit) * (1.0 - loosened);
      force.rate = mix(force.rate, min(even * 4.0, 0.2), loosened);
    }
    var roof = sandsim_OPEN;
    if (frozen) {
      roof = sandsim_FROZEN;
    } else if (body.x < h + 0.06 && !(body.y > -500.0 && h >= body.y - sandsim_HELD)) {
      // Below a body, but not over a fixed one.
      roof = body.x;
    }
    // Bodies that were placed, not dropped, take the place of the sand without a rim.
    if (P.settle != 0u) { h = min(h, roof); }
    // Transit that would fall into the furrow behind a moving body goes on with it, and so does what the fine
    // relief took back below a moving body (negative, see refine in detail.wgsl), see the end of evolve.
    if (sandsim_inTransit(p) && !sandsim_travels(p, roof, excessIn[sandsim_excessSlot(c)])) {
      var land = excessIn[sandsim_excessSlot(c)];
      if (roof > 900.0 && roof < sandsim_FROZEN) { land = sandsim_lands(c, h, land); }
      h += f32(land) / sandsim_EXCESS;
    }
    if (h > roof) { atomicOr(&wSqueeze, 1u); }
    var q = vec2f(0.0);
    if (wet && roof > 900.0 && !frozen) {
      let load = sandsim_cellLoad(uv, h, depth, nearSolid);
      q = load.xy * sandsim_dryGain(c, uv, h, load.xy);
      roof += 100.0 * load.z;
      // Around a stone the swash keeps the sand loose and soaked: no damp wall there stands steeper than
      // the angle of repose, about 32 degrees, and the walls of its moat slide as fast as it is dug.
      let worked = load.z * smoothstep(0.0005, 0.004, depth);
      if (worked > 0.0) { force.crit = mix(sandsim_firm(force.crit), min(force.crit, 0.62), worked); }
      force.rate = mix(force.rate, max(force.rate, 0.06), worked);
    }
    wHeight[0][k] = h;
    wDamp[0][k] = s.x;
    wForce[k] = sandsim_packStrength(force);
    wRoof[k] = roof;
    // No cell may change by more than a few millimetres per step.
    let most = 0.0035 * P.dx / max(P.dt, 1e-4) * 0.5;
    wLoad[k] = pack2x16float(clamp(q, vec2f(-most), vec2f(most)) * 1024.0);
    // Below a body there is no bed load: the slot keeps the velocity of the body for sandsim_ahead.
    if (roof < 900.0) { wLoad[k] = pack2x16float(sandsim_motionAt(p)); }
  }
  workgroupBarrier();

  // Step 1: transport by water.
  for (var k = index; k < sandsim_RR; k += 256u) {
    let x = k % u32(sandsim_R);
    let z = k / u32(sandsim_R);
    if (x < 1u || z < 1u || x > 22u || z > 22u) { continue; }
    var h = wHeight[0][k];
    if (wet) {
      h += sandsim_wash(k - 1u, k, 0u) - sandsim_wash(k, k + 1u, 0u) + sandsim_wash(k - 24u, k, 1u) - sandsim_wash(k, k + 24u, 1u);
    }
    wHeight[1][k] = h;
    wDamp[1][k] = wDamp[0][k];
  }
  workgroupBarrier();

  // Anything steep or squeezed?
  for (var k = index; k < sandsim_RR; k += 256u) {
    let x = k % u32(sandsim_R);
    let z = k / u32(sandsim_R);
    if (x < 2u || z < 2u || x > 21u || z > 21u) { continue; }
    if (abs(sandsim_slide(1u, k - 1u, k, 24u)) + abs(sandsim_slide(1u, k, k + 1u, 24u))
      + abs(sandsim_slide(1u, k - 24u, k, 1u)) + abs(sandsim_slide(1u, k, k + 24u, 1u)) > 0.0) { atomicOr(&wBusy, 1u); }
  }
  workgroupBarrier();

  // Steps 2 to 4: sliding.
  let busy = atomicLoad(&wBusy) != 0u;
  for (var step = 0u; step < 3u; step++) {
    let b = 1u - (step & 1u);
    if (busy) {
      let lo = 2u + step;
      let hi = 21u - step;
      for (var k = index; k < sandsim_RR; k += 256u) {
        let x = k % u32(sandsim_R);
        let z = k / u32(sandsim_R);
        if (x < lo || z < lo || x > hi || z > hi) { continue; }
        let w = sandsim_slide(b, k - 1u, k, 24u);
        let e = -sandsim_slide(b, k, k + 1u, 24u);
        let n = sandsim_slide(b, k - 24u, k, 1u);
        let s = -sandsim_slide(b, k, k + 24u, 1u);
        wHeight[1u - b][k] = wHeight[b][k] + w + e + n + s;
        // What arrives brings its moisture along and mixes with the top layer.
        let gain = max(vec4f(w, e, n, s), vec4f(0.0));
        let their = vec4f(wDamp[b][k - 1u], wDamp[b][k + 1u], wDamp[b][k - 24u], wDamp[b][k + 24u]);
        wDamp[1u - b][k] = (wDamp[b][k] * 0.03 + dot(gain, their)) / (0.03 + dot(gain, vec4f(1.0)));
      }
    }
    workgroupBarrier();
  }
  let done = select(1u, 0u, busy);

  // The cell that belongs to this invocation.
  let local = vec2i(i32(index % 16u), i32(index / 16u));
  let c = corner + sandsim_A + local;
  let k = u32((local.y + sandsim_A) * sandsim_R + local.x + sandsim_A);
  let uv = (vec2f(c) + 0.5) / P.size;
  let p = sandsim_cellWorld(c);
  let oldHeight = textureLoad(heightIn, c, 0).x;
  let old = textureLoad(stateIn, c, 0);
  let g = textureSampleLevel(groundTex, smp, uv, 0.0);
  let origin = textureSampleLevel(originTex, smp, uv, 0.0).x;
  var h = wHeight[done][k];
  let slid = abs(h - wHeight[1][k]) * f32(busy);
  let frozen = wRoof[k] >= sandsim_FROZEN;
  var painted = sandsim_Painted(h, old, vec2i(9));
  if (frozen) {
    painted = sandsim_paint(k, done, c, sandsim_bodyAt(c, uv), h, old);
    h = painted.h;
    // What the fine relief hands to this cell from around the stone goes on to the open sand nearest to it.
    if (sandsim_inTransit(p) && painted.nearest.x < 9) {
      let given = excessIn[sandsim_excessSlot(c)];
      if (given != 0) {
        atomicAdd(&excessOut[sandsim_excessSlot(c + painted.nearest)], given);
        atomicOr(&wNote, sandsim_CHANGED);
      }
    }
  }
  var tool = 0.0;
  if (touched && !frozen) { tool = sandsim_toolAt(p, oldHeight); }
  textureStore(hiddenOut, c, vec4f(tool, slid, 0.0, 0.0));
  if (tool != 0.0) { atomicOr(&wNote, sandsim_HIDDEN | sandsim_CHANGED); }
  let along = clamp(2.0 * P.dt / P.dx * unpack2x16float(wLoad[k]) * select(0.0, 1.0, wRoof[k] < 900.0), vec2f(-0.45), vec2f(0.45));
  // Taken back below a moving body and not added above: it settles with what is still to go out.
  var owed = 0;
  if (sandsim_inTransit(p) && wRoof[k] < 900.0 && sandsim_travels(p, wRoof[k], excessIn[sandsim_excessSlot(c)])) { owed = excessIn[sandsim_excessSlot(c)]; }
  // Change of packing below a sinking body in this step, see sandsim_packs.
  var packing = 0.0;
  if (h > wRoof[k] && sandsim_onMap(p)) {
    // Still below a body: the sand stays in transit and out of sight. Below a moving one it travels along,
    // twice as fast, so that it comes out in front of the body and beside it. Below one that only sinks or rests
    // it goes the shortest way out, a cell a step (sandsim_outward).
    var over = i32(round((h - wRoof[k]) * sandsim_EXCESS));
    let v = unpack2x16float(wLoad[k]);
    // What the body pressed down here in this step: the cell's own sand of the last step above the roof of this
    // one, not what passes below the body as transit. It packs as far as the body moves down rather than over the
    // ground (the square of the cosine of its way from the vertical: what a dragged body meets it pushes ahead).
    let reach = sandsim_reachAt(p);
    let own = clamp(oldHeight - wRoof[k], 0.0, f32(over) / sandsim_EXCESS);
    if (reach > 0.0 && own > 0.0) {
      let down = own / max(P.dt, 1e-4);
      let packed = own * sandsim_packs(old.w) * down * down / (down * down + dot(v, v));
      packing = packed / (sandsim_PACKING * reach);
      over -= i32(round(packed * sandsim_EXCESS));
      h -= packed;
    }
    // At the edge of the body it goes out onto the lowest open sand beside it, but not into the furrow behind
    // a moving body; inside it travels along.
    let out = sandsim_around(c);
    if (out.low < 1.0e8 && dot(out.step, v) >= -0.25 * max(length(v), 0.03)) {
      sandsim_carry(c, over, out.step);
      sandsim_carry(c, owed, along);
    } else if (length(v) < 0.03) {
      sandsim_carry(c, over, sandsim_outward(k));
      sandsim_carry(c, owed, along);
    } else {
      sandsim_carry(c, over + owed, along);
    }
    h -= f32(over) / sandsim_EXCESS;
    atomicOr(&wNote, sandsim_CHANGED);
  } else if (owed != 0) {
    sandsim_carry(c, owed, along);
    atomicOr(&wNote, sandsim_CHANGED);
  }
  let open = wRoof[k] > 900.0 && wRoof[k] < sandsim_FROZEN;
  let mapped = sandsim_onMap(p);
  if (open && (mapped || sandsim_inTransit(p))) {
    let a = sandsim_around(c);
    if (sandsim_inTransit(p)) {
      // Transit that would have landed in the furrow (not added at the start of evolve) goes on a cell.
      let given = excessIn[sandsim_excessSlot(c)];
      if (given != 0) {
        let on = sandsim_onward(p);
        if (any(on != vec2f(0.0))) {
          sandsim_carry(c, given, on / (abs(on.x) + abs(on.y)));
          atomicOr(&wNote, sandsim_CHANGED);
        } else if (given > 0) {
          // What did not land at the start (sandsim_lands, with the same height) runs on downhill.
          let rest = given - sandsim_landsWith(a, oldHeight + tool, given);
          if (rest > 0) {
            sandsim_carry(c, rest, a.step);
            atomicOr(&wNote, sandsim_CHANGED);
          }
        }
      }
    }
    // Sand beside a body that stands steeper over its surface than it can, heaped there by a tool (the sand a crater
    // throws out comes down as heaps) or slid in from the sand around, slides off it (sandsim_offFlank).
    let off = select(0, i32(floor(min(sandsim_offFlank(k, a, h), 1.0) * sandsim_EXCESS)), mapped);
    if (off > 0) {
      sandsim_carry(c, off, a.step);
      h -= f32(off) / sandsim_EXCESS;
      atomicOr(&wNote, sandsim_CHANGED);
    }
  }

  var depth = 0.0;
  var speed = 0.0;
  if (wet) {
    depth = textureSampleLevel(waterTex, smp, uv, 0.0).x;
    speed = length(textureSampleLevel(flowTex, smp, uv, 0.0).xy) * smoothstep(0.0006, 0.004, depth);
    // Where water works the bed the beach keeps its shape: broad losses are made
    // good within minutes, single marks only very slowly.
    if (wRoof[k] > 900.0 && !frozen) {
      let working = smoothstep(0.1, 0.7, speed) * smoothstep(1.2, 0.5, depth);
      h += working * P.dt * (g.w / 60.0 + (origin - h) / P.recovery);
    }
  }

  var s = vec4f(wDamp[done][k], old.yzw);
  let fresh = smoothstep(0.0002, 0.003, slid);
  s.z *= 1.0 - fresh;
  // Sand that slid down or was squeezed out lies loose, the bank it came from keeps
  // its hold. The bottom of a print is firm.
  // Packed sand stays packed below what lands on it, but no longer as firmly.
  let arrived = max(wHeight[done][k] - wHeight[1][k], 0.0) * f32(busy);
  if (s.w >= 0.0) { s.w = max(s.w, max(smoothstep(0.0, 0.0006, arrived), select(0.0, fresh, atomicLoad(&wSqueeze) != 0u))); }
  else { s.w = min(s.w + arrived / 0.01, 0.0); }
  // Below a body the sand loosens no more, and what the body pressed down packs it (sandsim_packs).
  if (wRoof[k] < 900.0) { s.w = max(min(s.w, old.w) - packing, -1.0); }
  if (touched && !frozen) { s = sandsim_mark(s, p, sandsim_bareAt(uv, h), oldHeight); }

  let wetness = smoothstep(0.0003, 0.0015, depth);
  let above = h - g.x; // height over the water table
  let random = hash22(vec2f(c) + 0.618 * f32(P.frame % 1024u));
  if (wetness > 0.0) {
    s.x = mix(s.x, 1.0, wetness * (1.0 - exp(-P.dt * 9.0)));
    s.y = mix(s.y, 1.0, wetness * (1.0 - exp(-P.dt * 14.0)));
    // Water loosens what is packed only where it runs.
    s.w *= exp(-P.dt * wetness * (select(0.0, 0.25, s.w > 0.0) + 1.6 * speed));
    // Swash wipes wind ripples. Under waves the bed forms its own, until the
    // current gets so strong that the sand moves as a sheet.
    let swept = wetness * smoothstep(0.12, 0.7, speed) * smoothstep(0.5, 0.2, depth) * 1.8 + smoothstep(0.75, 1.2, speed) * 0.5;
    s.z *= exp(-P.dt * swept);
    s.z += (0.85 - s.z) * (1.0 - exp(-P.dt / 45.0)) * smoothstep(0.25, 0.7, depth) * smoothstep(0.06, 0.2, speed) * smoothstep(0.9, 0.6, speed);
  }
  if (wetness < 1.0) {
    // Ours: the patterns at the cell's world place (`sandsim_onGround`), not its place in the moving grid.
    let spot = sandsim_onGround(P, p);
    let patches = sandsim_patches(spot);
    // The damp band that capillary rise holds, and the damp layers below the dry crust that a hole lays
    // open. High above the ground water the beach is dry all the way down.
    let band = sandsim_band(above - sandsim_uneven(spot));
    let buried = sandsim_bare(above, origin - g.x, origin - h);
    let rest = sandsim_dither(max(band, buried), 0.5);
    // Free water leaves the pores the faster the more there is: an exponential
    // return over about three seconds, slower where the ground water is close.
    let drains = select(0.0, (s.x - 0.70) / 3.0 * smoothstep(-0.02, 0.08, above), s.x > 0.74);
    // In time lapse: real sand takes hours. Sand wetted high above the ground water, by a bucket, dries
    // slower, as it keeps drawing on the water that soaked in below; packed sand slower still, and it
    // keeps some water in its fine pores.
    let pack = sandsim_pack(s.w);
    let dries = 0.0042 * (0.35 + 1.3 * patches) * (1.0 + 1.5 * sandsim_loose(s.w)) * mix(1.0, 0.3, smoothstep(0.3, 0.45, above))
      * select(1.0, 0.33, pack > 0.2);
    let floor_ = max(rest, select(0.0, min(s.x, 0.20), pack > 0.2));
    let quiet = 1.0 - wetness;
    if (s.x > rest) { s.x = max(s.x - (drains + dries) * P.dt * quiet, floor_); }
    else {
      // Capillary rise wets the surface of the beach within a second, but takes long to climb into sand
      // heaped onto it: a dry heap on damp ground stays dry.
      let heaped = smoothstep(0.01, 0.06, h - origin);
      s.x += (rest - s.x) * (1.0 - exp(-P.dt * mix(1.4, 0.015, heaped))) * quiet;
    }
    // The film lasts where ground water keeps welling out.
    let seeps = smoothstep(0.035, 0.0, above);
    let life = mix(mix(1.8, 2.6, smoothstep(0.035, 0.2, above)), 0.10, seeps) * (0.65 + 0.7 * patches);
    s.y = max(s.y - P.dt / P.filmTime * life * quiet, 0.0);
    // Wind restores ripples on dry loose sand, over a quarter of an hour.
    s.z = min(s.z + P.dt / 900.0 * smoothstep(0.12, 0.04, s.x) * smoothstep(0.25, 0.45, above) * quiet, max(1.0, s.z));
    if (s.w > 0.0) { s.w = max(s.w - P.dt / 1500.0, 0.0); }
  }
  if (frozen) { s = painted.s; }
  s = vec4f(sandsim_dither(s.x, random.x), select(s.y, 0.0, s.y < 2.0e-4), sandsim_dither(s.z, random.y), sandsim_dither(s.w, fract(random.x + random.y)));

  textureStore(heightOut, c, vec4f(h, 0.0, 0.0, 0.0));
  textureStore(stateOut, c, s);
  // Compare what is stored, not what was computed.
  let xy = unpack2x16float(pack2x16float(s.xy));
  let zw = unpack2x16float(pack2x16float(s.zw));
  if (h != oldHeight || any(xy != old.xy) || any(zw != old.zw)) { atomicOr(&wNote, sandsim_CHANGED); }
  workgroupBarrier();
  if (index == 0u) {
    let count = i32(P.size) / sandsim_T;
    let tile = (corner + sandsim_A) / sandsim_T;
    let note = atomicLoad(&wNote);
    atomicOr(&tileFlags[tile.y * count + tile.x], note & sandsim_CHANGED);
    tileHidden[tile.y * count + tile.x] = note & sandsim_HIDDEN;
  }
}

// Cut packed sand stays packed, with a little less hold; cut grown sand loosens as `by` says.
fn sandsim_loosen(w: f32, by: f32, worked: f32) -> f32 { return select(max(w, by), min(w + 0.2 * worked, 0.0), w < 0.0); }
// Pressing pulls the packing toward `firm` (negative), by `share`; loose sand firms up first.
fn sandsim_press(w: f32, firm: f32, share: f32) -> f32 {
  let v = select(w, w * (1.0 - 0.8 * share), w > 0.0);
  return select(v, mix(v, firm, 0.35 * share), v > firm);
}

// What tools do to moisture, ripples and packing. bare: moisture of the sand a cut lays bare here;
// before: the height of the ground here before the tools.
fn sandsim_mark(s0: vec4f, p: vec2f, bare: f32, before: f32) -> vec4f {
  var s = s0;
  for (var k = 0u; k < O.count; k++) {
    let b = O.item[3u * k + 1u];
    let far = sandsim_opDistance(k, p);
    if (far > b.w + P.dx) { continue; }
    let kind = u32(b.z);
    let x = far / b.x;
    if (kind == sandsim_SMOOTH) {
      s.z *= 1.0 - smoothstep(1.0, 0.6, x) * min(b.y * 12.0, 1.0);
      continue;
    }
    let moved = sandsim_opCell(k, p, P.dx, feel[k], before);
    let worked = smoothstep(0.00005, 0.0010, abs(moved));
    s.z *= 1.0 - worked;
    // A cut lays damp sand bare at once, wherever the ground holds it.
    if (moved < 0.0 && kind != sandsim_RILL) { s.x = max(s.x, bare * worked); }
    if (kind == sandsim_DIG || kind == sandsim_POUR || kind == sandsim_MOUND || kind == sandsim_RILL || kind == sandsim_LUMP) {
      let added = max(moved, 0.0);
      s.x = (s.x * 0.02 + feel[k].x * added) / (0.02 + added);
      // Dug and heaped sand comes in clods, poured sand runs even in a thin layer.
      let piled = select(worked, smoothstep(0.0, 0.0002, moved), kind == sandsim_POUR);
      if (kind == sandsim_RILL) {
        // The bed of a rill and the sand the water laid down are packed by the water, as running water
        // packs the sand everywhere (`wetness` in evolve).
        s.w *= 1.0 - worked;
      } else if (kind == sandsim_LUMP) {
        // A lump has the packing of the ball it was pressed from.
        if (moved > 0.0) { s.w = mix(s.w, -clamp(O.item[3u * k + 2u].x - 1.0, 0.0, 1.0), smoothstep(0.0, 0.0004, moved)); }
        else { s.w = sandsim_loosen(s.w, 0.15 * worked, worked); }
      } else if (kind == sandsim_MOUND && moved > 0.0) {
        // The heap of a ball of damp sand is packed and keeps a steep edge; a dry one runs.
        s.w = mix(s.w, 1.0 - 0.65 * smoothstep(0.08, 0.3, feel[k].x), worked);
      } else if (moved > 0.0) {
        s.w = select(max(s.w, piled), mix(s.w, 1.0, piled), s.w < 0.0);
      } else {
        // The walls of a cut are the grown sand, only scratched by the spade.
        s.w = sandsim_loosen(s.w, 0.15 * worked, worked);
      }
    } else if (moved < 0.0 || (kind == sandsim_PRESS && O.item[3u * k + 2u].x > 0.5 && distance(p, O.item[3u * k].xy) < b.x)) {
      // Pressed sand is firm: a hand that pats it toward -0.4, a third of the way at each pat, feet
      // toward -0.15. A pat (the first frame of a press) packs the whole palm, also where it hardly
      // sinks in, and leaves it smooth.
      var share = select(0.0, worked, moved < 0.0);
      var firm = -0.15;
      if (kind == sandsim_PRESS) {
        firm = -0.4;
        if (O.item[3u * k + 2u].x > 0.5) {
          let pat = smoothstep(1.0, 0.7, distance(p, O.item[3u * k].xy) / b.x);
          share = max(share, pat);
          s.z *= 1.0 - pat;
        }
      }
      s.w = sandsim_press(s.w, firm, share);
    } else {
      // What is pushed aside is loose, unless it was packed.
      s.w = sandsim_loosen(s.w, 0.6 * worked, worked);
    }
  }
  return s;
}
