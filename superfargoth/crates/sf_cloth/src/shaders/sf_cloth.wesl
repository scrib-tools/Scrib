// The shape of cloth in the wind (cloth.md "The bend"): position = f(kind, uv, how it hangs, wind now, time, seed). Pure functions, no
// state, no bindings: each consumer binds `ClothParams` (uniform, one per kind and size) in its own group and calls
//
//     let at = cloth_surface(params, vec3(u, v, offset), frame, ClothAir(wind, strength, time, seed));
//     world_position = corner + at.position; world_normal = at.normal;
//
// All directions are world axes with +Y up; positions are metres from the cloth's corner (u, v) = (0, 0) where it hangs. The CPU twin is
// `src/bend.rs`: keep both in step, `tests/wgsl_twin.rs` runs this file on the GPU and compares.
//
// How it moves. Loose cloth is two families of threads: one lies along the held line, the other hangs from it, and each of those is the
// sum of unit steps from the hold outwards. So both keep their length whatever the wind does, and the held line cannot move.
// - Held at a side: each hanging thread is pulled by its weight and by an equal push along the wind, so it is a straight line in the
//   direction of their sum: tan(angle from hanging) = air force / weight.
// - Held at the top: the wind presses across the sheet, with the square of the speed across it (the law marine cables are computed with:
//   MoorDyn, BSD-3-Clause, source/Line.cpp:1535 at bfc8a99, "transverse drag"). Weight across the thread against that pressure:
//   sin(angle) / cos(angle)^2 = air force / weight, solved by `cloth_balance`. The air also drags it along the sheet, by a small share
//   of that grip: down the slope it only adds to the pull, sideways it slants the threads (tan = drag / pull), so a banner edge-on to a
//   strong wind streams along its bar.
// - Held all round: the same balance is how far it bulges, times a share that is 0 at whatever holds it.
// Waves run out from the hold. Their frequencies are fixed and only their share changes with the wind, so no phase ever jumps; whatever has
// a direction (the wind's, a wave's side) goes to 0 with the speed squared, before the direction is lost.

struct ClothParams {
    // Width and drop (m), which shape (0 from a side, 1 from the top, 2 tight), the held side's u.
    size: vec4<f32>,
    // Air force over weight per (m/s)^2, sine of the calm folds' angle, billow depth (m), shiver's share of the flutter.
    force: vec4<f32>,
    // Waves over the length in light, middling and strong wind; how far they turn the cloth (rad).
    waves: vec4<f32>,
    // Their frequencies (Hz, whole cycles an hour); calm folds over the length.
    hertz: vec4<f32>,
    // Wind speeds of the three waves (m/s); how far a calm fold turns (rad).
    bands: vec4<f32>,
    // How a wave's phase runs: per share of the way out from the hold and per share across it (tight cloth: per u and per v); the
    // length the waves are counted on (m); the air's grip along the sheet over its grip across it.
    crest: vec4<f32>,
    // Tight cloth, 1 or 0: held left, right, top, bottom.
    edges: vec4<f32>,
    // Tight cloth: held points, 1 over the most the hold leaves, square of the reach of a point's hold (m^2), unused.
    tight: vec4<f32>,
    // Held points in cloth space, two in each.
    points: array<vec4<f32>, 4>,
}

// How the cloth would hang as a flat sheet, unit world axes: along its width, along its drop, out of its front (down x across).
struct ClothFrame {
    across: vec3<f32>,
    down: vec3<f32>,
    normal: vec3<f32>,
}

struct ClothAir {
    // The wind where it hangs, now (m/s, world).
    wind: vec3<f32>,
    // 1 = as in life, 0 = still, hanging.
    strength: f32,
    // Seconds; may start again at 0 every 3600.
    time: f32,
    // 0..1: puts two cloths out of step.
    seed: f32,
}

struct ClothPoint {
    position: vec3<f32>,
    normal: vec3<f32>,
}

const CLOTH_TAU: f32 = 6.283185307179586;
const CLOTH_DOWN: vec3<f32> = vec3<f32>(0.0, -1.0, 0.0);
// Steps of the sum along a thread, two samples in each (Gauss-Legendre).
// tunables: const (precision of a sum)
const CLOTH_STEPS: u32 = 8u;
// tunables: const (maths: 1/2 - 1/sqrt(12))
const CLOTH_GAUSS: f32 = 0.21132486540518713;
// Step of the differences the normal is made of, in cloth space.
// tunables: const (precision of a difference)
const CLOTH_NORMAL_STEP: f32 = 0.01;

// Sine of the angle at which weight balances a load given in weights, for a load across the thread: sin/cos^2 = load. Runs smoothly
// from -1 to 1 through 0.
fn cloth_balance(load: f32) -> f32 {
    return 2.0 * load / (1.0 + sqrt(1.0 + 4.0 * load * load));
}

fn cloth_smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// The share of the weight an upward wind leaves, never 0; a wind from above adds to it. (1 - up would be the balance, and turn the cloth
// upside down; 1 / (1 + up) begins the same and stays above 0.)
fn cloth_weight_left(p: ClothParams, wind: vec3<f32>, speed: f32) -> f32 {
    let up = p.force.x * speed * wind.y;
    if up > 0.0 {
        return 1.0 / (1.0 + up);
    }
    return 1.0 - up;
}

// Each wave's share at this speed; they add up to 1.
fn cloth_shares(p: ClothParams, speed: f32) -> vec3<f32> {
    let middling = cloth_smooth(p.bands.x, p.bands.y, speed);
    let strong = cloth_smooth(p.bands.y, p.bands.z, speed);
    return vec3<f32>(1.0 - middling, middling * (1.0 - strong), strong);
}

// Where each wave is in its cycle, in turns, before its way over the cloth is added.
fn cloth_phases(p: ClothParams, air: ClothAir) -> vec3<f32> {
    return vec3<f32>(
        air.seed - fract(p.hertz.x * air.time),
        air.seed * 5.0 + 0.37 - fract(p.hertz.y * air.time),
        air.seed * 11.0 + 0.71 - fract(p.hertz.z * air.time),
    );
}

// The three waves' sines at a phase length along the cloth.
fn cloth_sines(p: ClothParams, phases: vec3<f32>, way: f32) -> vec3<f32> {
    return sin((p.waves.xyz * way + phases) * CLOTH_TAU);
}

// How far the waves turn a thread at share x of the way out and y across (rad): nothing at the hold, all of it at the free end.
fn cloth_wave_angle(p: ClothParams, shares: vec3<f32>, phases: vec3<f32>, x: f32, y: f32) -> f32 {
    let grown = x * (2.0 - x);
    return p.waves.w * grown * dot(shares, cloth_sines(p, phases, x * p.crest.x + y * p.crest.y));
}

// `side` (level) carried along when straight down leans over to `lean`: at right angles to it, and `side` itself when nothing leans.
fn cloth_carried(side: vec3<f32>, lean: vec3<f32>) -> vec3<f32> {
    return side - (CLOTH_DOWN + lean) * (dot(side, lean) / (1.0 + dot(CLOTH_DOWN, lean)));
}

fn cloth_level(v: vec3<f32>, instead: vec3<f32>) -> vec3<f32> {
    let level = vec3<f32>(v.x, 0.0, v.z);
    let size = length(level);
    if size < 1e-3 {
        return instead;
    }
    return level / size;
}

// Held at a side.
fn cloth_from_side(p: ClothParams, uv: vec2<f32>, frame: ClothFrame, air: ClothAir) -> vec3<f32> {
    let wind = air.wind * air.strength;
    let speed = length(wind);
    let level_wind = vec3<f32>(wind.x, 0.0, wind.z);
    // The push along the wind in weights, then weight and push together as a direction.
    let push = level_wind * (p.force.x * speed / cloth_weight_left(p, wind, speed));
    let flat = 1.0 / sqrt(1.0 + dot(push, push));
    let lean = (CLOTH_DOWN + push) * flat;
    let lift = length(push) * flat;
    // Waves go to the wind's side, folds to the cloth's own two sides.
    let level_speed = max(length(level_wind), 1e-6);
    let wave_side = vec3<f32>(level_wind.z, 0.0, -level_wind.x) / level_speed;
    let outward = mix(1.0, -1.0, p.size.w);
    let front = cloth_level(frame.normal, vec3<f32>(1.0, 0.0, 0.0));
    let out = vec3<f32>(front.z, 0.0, -front.x) * outward;
    let fold_out = cloth_carried(out, lean);
    let fold_front = cloth_carried(front, lean);
    let fold = p.force.y * (1.0 - lift) * (1.0 - lift);
    let shares = cloth_shares(p, speed) * lift;
    let phases = cloth_phases(p, air);

    let x = mix(uv.x, 1.0 - uv.x, p.size.w);
    let step = x / f32(CLOTH_STEPS);
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < 2u * CLOTH_STEPS; i++) {
        let within = mix(CLOTH_GAUSS, 1.0 - CLOTH_GAUSS, f32(i % 2u));
        let at = (f32(i / 2u) + within) * step;
        let turn = p.bands.w * sin((p.hertz.w * at + air.seed * 3.0) * CLOTH_TAU);
        let wave = sin(cloth_wave_angle(p, shares, phases, at, uv.y));
        let aside = (fold_out * cos(turn) + fold_front * sin(turn)) * fold + wave_side * wave;
        sum += lean * sqrt(max(1.0 - dot(aside, aside), 0.0)) + aside;
    }
    let held = frame.across * (p.size.w * p.size.x) + frame.down * (uv.y * p.size.y);
    return held + sum * (0.5 * step * p.size.x);
}

// Held at the top.
fn cloth_from_top(p: ClothParams, uv: vec2<f32>, frame: ClothFrame, air: ClothAir) -> vec3<f32> {
    let wind = air.wind * air.strength;
    let speed = length(wind);
    let weight = cloth_weight_left(p, wind, speed);
    let front = cloth_level(cross(CLOTH_DOWN, frame.across), cloth_level(frame.normal, vec3<f32>(0.0, 0.0, 1.0)));
    let through = dot(wind, front);
    let swing = cloth_balance(p.force.x * through * abs(through) / weight);
    let hang = sqrt(max(1.0 - swing * swing, 0.0));
    let shares = cloth_shares(p, speed) * cloth_balance(p.force.x * speed * speed / weight);
    let phases = cloth_phases(p, air);
    let along = p.crest.w * p.force.x * speed / weight;
    let pull = vec2<f32>(max(hang + along * through * swing, 1e-6), along * dot(wind, frame.across));
    let slope = normalize(pull);

    let step = uv.y / f32(CLOTH_STEPS);
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < 2u * CLOTH_STEPS; i++) {
        let within = mix(CLOTH_GAUSS, 1.0 - CLOTH_GAUSS, f32(i % 2u));
        let at = (f32(i / 2u) + within) * step;
        let wave = cloth_wave_angle(p, shares, phases, at, uv.x);
        let down = CLOTH_DOWN * (hang * cos(wave) - swing * sin(wave)) + front * (swing * cos(wave) + hang * sin(wave));
        sum += down * slope.x + frame.across * slope.y;
    }
    return frame.across * (uv.x * p.size.x) + sum * (0.5 * step * p.size.y);
}

// How far a tight cloth's hold leaves it free at a point: 0 at what holds it. Not yet scaled to 1 at most.
fn cloth_held_back(p: ClothParams, uv: vec2<f32>) -> f32 {
    // Per axis: free, held on one side (0 there, level at the other), held on both (a parabola).
    let left = mix(1.0, uv.x * mix(2.0 - uv.x, 1.0, p.edges.y), p.edges.x);
    let right = mix(1.0, (1.0 - uv.x) * mix(1.0 + uv.x, 1.0, p.edges.x), p.edges.y);
    let top = mix(1.0, uv.y * mix(2.0 - uv.y, 1.0, p.edges.w), p.edges.z);
    let bottom = mix(1.0, (1.0 - uv.y) * mix(1.0 + uv.y, 1.0, p.edges.z), p.edges.w);
    var free = left * right * top * bottom;
    for (var i = 0u; i < u32(p.tight.x); i++) {
        let pair = p.points[i / 2u];
        let held = mix(pair.xy, pair.zw, f32(i % 2u));
        let away = (uv - held) * p.size.xy;
        let d2 = dot(away, away);
        free *= d2 / (d2 + p.tight.z);
    }
    return free;
}

// Held on several sides or corners.
fn cloth_tight(p: ClothParams, uv: vec2<f32>, frame: ClothFrame, air: ClothAir) -> vec3<f32> {
    let wind = air.wind * air.strength;
    let speed = length(wind);
    let through = dot(wind, frame.normal);
    // A level cloth sags under its own weight; the wind presses it further down or up.
    let load = p.force.x * through * abs(through) + dot(CLOTH_DOWN, frame.normal);
    let sines = cloth_sines(p, cloth_phases(p, air), uv.x * p.crest.x + uv.y * p.crest.y);
    // A wave as high as its length allows at that angle.
    let heights = p.waves.w * p.force.w * p.crest.z / (p.waves.xyz * CLOTH_TAU);
    let shiver = cloth_balance(p.force.x * speed * speed) * dot(cloth_shares(p, speed) * heights, sines);
    let out = (p.force.z * cloth_balance(load) + shiver) * cloth_held_back(p, uv) * p.tight.y;
    return frame.across * (uv.x * p.size.x) + frame.down * (uv.y * p.size.y) + frame.normal * out;
}

// Where the sheet is at `uv`, metres from where its corner (0, 0) hangs, world axes.
fn cloth_bend(p: ClothParams, uv: vec2<f32>, frame: ClothFrame, air: ClothAir) -> vec3<f32> {
    if p.size.z < 0.5 {
        return cloth_from_side(p, uv, frame, air);
    }
    if p.size.z < 1.5 {
        return cloth_from_top(p, uv, frame, air);
    }
    return cloth_tight(p, uv, frame, air);
}

// A place of the sheet, and how it goes on from there along u and v (over `CLOTH_NORMAL_STEP`).
struct ClothPatch {
    here: vec3<f32>,
    across: vec3<f32>,
    down: vec3<f32>,
}

fn cloth_patch(p: ClothParams, uv: vec2<f32>, frame: ClothFrame, air: ClothAir) -> ClothPatch {
    let here = cloth_bend(p, uv, frame, air);
    let across = cloth_bend(p, uv + vec2<f32>(CLOTH_NORMAL_STEP, 0.0), frame, air) - here;
    let down = cloth_bend(p, uv + vec2<f32>(0.0, CLOTH_NORMAL_STEP), frame, air) - here;
    return ClothPatch(here, across, down);
}

// `off` metres off the sheet towards its front, and the sheet's normal there.
fn cloth_off_sheet(sheet: ClothPatch, off: f32, frame: ClothFrame) -> ClothPoint {
    let up = cross(sheet.down, sheet.across);
    let size = length(up);
    // Two threads on one line have no normal: the flat sheet's.
    var normal = frame.normal;
    if size > 1e-12 {
        normal = up / size;
    }
    return ClothPoint(sheet.here + normal * off, normal);
}

// The bend at a vertex' cloth coordinates (u, v, metres off the sheet towards its front), and the sheet's normal there.
fn cloth_surface(p: ClothParams, at: vec3<f32>, frame: ClothFrame, air: ClothAir) -> ClothPoint {
    return cloth_off_sheet(cloth_patch(p, at.xy, frame, air), at.z, frame);
}
