// Water that reacts (water-river-flow.md RF-5, RF-6.3): what bodies change about the water at rest, in a window round the player.
// One texel holds (height of the disturbance, its flow XZ, how far bodies hold the water there). The step is shallow water made
// linear over the resting water: its level and depth carry the waves, its current carries the disturbance along.
//   du/dt = -g grad(height + pushed) - u / lasts,  dh/dt = -div(layer u),  both carried by the current.
// Flows live on the faces between texels (a texel keeps its east and its south one), so what leaves one texel enters the next and
// no push adds water. The water a body covers moves as the body does: standing in a current it refuses the current, so the water
// heaps up before it and goes slack behind it; wading through still water it shoves it along. Nothing is written for either case.
// After Crest (MIT) `UpdateDynWaves.compute:65-130` (speed held under the grid's, waves carried by the current, dry ground
// reflects) and Sierra Water f154e61 (MIT) `src/wake.js:92-158, 270` (finite depth, harmonic mean of the depth at a face, whole
// texel moves, the rim that absorbs); bodies by volume penalisation (Angot, Bruneau, Fabrie 1999).

struct ReactiveTick {
    // Render-space XZ of the window's low corner (m), texel (m), seconds of this tick.
    place: vec4<f32>,
    // Where this window's texel (0, 0) lies in the one held (texels); 1 = it holds anything; texels along a side.
    back: vec4<i32>,
    // The water map: render-space XZ of its low corner, 1 / its side (m); render-space Y its levels count from.
    cover: vec4<f32>,
    // g (m/s^2); 1 / seconds a ripple lasts; wave number of the ripples (1/m); deepest layer the grid can carry (m).
    water: vec4<f32>,
    // Width of the rim that absorbs (texels); ripples of the grid's own size taken off per tick, 0-1; bodies in the list; fastest flow (m/s).
    rim: vec4<f32>,
    // Scale of the drawn height; its most (m); 0, 0.
    shown: vec4<f32>,
}

struct Body {
    // Render-space XZ now; its long axis (unit, XZ).
    place: vec4<f32>,
    // Half length, half width (m); how deep it reaches into the water (m); pressure it puts on the water (m of head).
    shape: vec4<f32>,
    // World XZ m/s; render-space Y of its water; how far from it counts (m).
    speed: vec4<f32>,
}

const DRY = 1e-3;
const UNKNOWN = -1000.0;

@group(0) @binding(0) var<uniform> tick: ReactiveTick;
@group(0) @binding(1) var cover_map: texture_2d_array<f32>;
@group(0) @binding(2) var edge_sampler: sampler;
@group(0) @binding(3) var<storage, read> bodies: array<Body>;
// The state read; (layer m, pushed m, flow the bodies ask for XZ) read; the state and that written; what is drawn.
@group(0) @binding(4) var held: texture_2d<f32>;
@group(0) @binding(5) var ground: texture_2d<f32>;
@group(0) @binding(6) var next: texture_storage_2d<rgba32float, write>;
@group(0) @binding(7) var next_ground: texture_storage_2d<rgba32float, write>;
@group(0) @binding(8) var drawn: texture_storage_2d<rgba16float, write>;

struct Water {
    level: f32,
    depth: f32,
    current: vec2<f32>,
}

// The resting water under texel `p` (its level over the map's base).
fn water_at(p: vec2<i32>) -> Water {
    let xz = tick.place.xy + (vec2<f32>(p) + 0.5) * tick.place.z;
    let uv = (xz - tick.cover.xy) * tick.cover.z;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return Water(0.0, UNKNOWN, vec2(0.0));
    }
    let t = textureSampleLevel(cover_map, edge_sampler, uv, 0, 0.0);
    return Water(t.x, t.y, t.zw);
}

// Depth of the layer ripples move: all of shallow water, the top of deep water (finite-depth law, `tanh(k h) / k`), never more
// than the grid can carry. 0 = dry.
fn layer_of(depth: f32) -> f32 {
    if depth <= DRY {
        return 0.0;
    }
    return min(tanh(min(tick.water.z * depth, 20.0)) / tick.water.z, tick.water.w);
}

fn inside(p: vec2<i32>) -> bool {
    return all(p >= vec2(0)) && all(p < vec2(tick.back.w));
}

// Cubic weights through four texels (Lagrange): a ripple of eight texels keeps its height where a linear read eats it.
fn cubic(f: f32) -> vec4<f32> {
    return vec4(-f * (f - 1.0) * (f - 2.0) / 6.0, (f + 1.0) * (f - 1.0) * (f - 2.0) / 2.0, -(f + 1.0) * f * (f - 2.0) / 2.0, (f + 1.0) * f * (f - 1.0) / 6.0);
}

// The state at `at` (texels of the held window). Dry or outside texels give what the middle has; near one the read is linear, so
// nothing is taken from beyond it.
fn held_between(at: vec2<f32>) -> vec4<f32> {
    let p = at - 0.5;
    let i = vec2<i32>(floor(p));
    let f = p - floor(p);
    let n = vec2(tick.back.w);
    var taps: array<vec4<f32>, 16>;
    var whole = true;
    for (var k = 0; k < 16; k++) {
        let q = i + vec2(k % 4 - 1, k / 4 - 1);
        let t = textureLoad(held, clamp(q, vec2(0), n - 1), 0);
        taps[k] = t;
        whole = whole && all(q >= vec2(0)) && all(q < n) && t.w >= 0.0;
    }
    if whole {
        let wx = cubic(f.x);
        let wy = cubic(f.y);
        var sum = vec4(0.0);
        for (var k = 0; k < 16; k++) {
            sum += taps[k] * wx[k % 4] * wy[k / 4];
        }
        return sum;
    }
    let own = textureLoad(held, clamp(vec2<i32>(floor(at)), vec2(0), n - 1), 0);
    var sum = vec4(0.0);
    for (var k = 0; k < 4; k++) {
        let j = vec2(k % 2, k / 2);
        let t = taps[5 + j.x + 4 * j.y];
        let w = select(1.0 - f.x, f.x, j.x == 1) * select(1.0 - f.y, f.y, j.y == 1);
        sum += w * select(own, t, t.w >= 0.0);
    }
    return sum;
}

// First half of a tick: the held state comes along with the current (and the window's own move), and the bodies are laid out.
@compute @workgroup_size(8, 8)
fn carry(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    if !inside(p) {
        return;
    }
    let here = water_at(p);
    let layer = layer_of(here.depth);
    if layer <= 0.0 {
        // (Below 0: dry, for the reads above.)
        textureStore(next, p, vec4(0.0, 0.0, 0.0, -1.0));
        textureStore(next_ground, p, vec4(0.0));
        return;
    }
    let xz = tick.place.xy + (vec2<f32>(p) + 0.5) * tick.place.z;
    var hold = 0.0;
    var asked = vec2(0.0);
    var pushed = 0.0;
    for (var k = 0u; k < u32(tick.rim.z); k++) {
        let b = bodies[k];
        if abs(here.level + tick.cover.w - b.speed.z) > b.speed.w {
            continue;
        }
        let to = xz - b.place.xy;
        let along = vec2(dot(to, b.place.zw), dot(to, vec2(-b.place.w, b.place.z)));
        let half = max(b.shape.xy, vec2(1e-3));
        let away = length(along / half);
        // Metres outside its outline (an ellipse), soft over a texel; one smaller than a texel gives its share.
        let off = (away - 1.0) * min(half.x, half.y);
        let small = min(1.0, 3.14159265 * half.x * half.y / (tick.place.z * tick.place.z));
        let in_it = saturate(0.5 - off / tick.place.z) * small;
        // A body that reaches only part of the way down moves that part of the water.
        let share = saturate(b.shape.z / layer);
        let w = in_it * share;
        if w > hold {
            hold = w;
            asked = share * (b.speed.xy - here.current);
        }
        if away < 3.0 {
            pushed += b.shape.w * small * exp(-2.0 * away * away);
        }
    }
    var state = vec4(0.0);
    let was = vec2<f32>(p) + 0.5 + vec2<f32>(tick.back.xy);
    if tick.back.z > 0 {
        // (Under a body the water stays with the body.)
        let drift = here.current * (1.0 - hold) * tick.place.w / tick.place.z;
        if all(abs(drift) < vec2(1e-5)) {
            let q = vec2<i32>(floor(was));
            if inside(q) {
                state = textureLoad(held, q, 0);
            }
        } else if all(was - drift > vec2(0.0)) && all(was - drift < vec2(f32(tick.back.w))) {
            state = held_between(was - drift);
        }
    }
    // (Dry texels hold 0 already. The fourth value read between texels says nothing: the cubic read dips below 0 at a body's edge.)
    textureStore(next, p, vec4(state.xyz, hold));
    textureStore(next_ground, p, vec4(layer, pushed, asked));
}

struct Cell {
    // Height, flow at the east and the south face, how far bodies hold the water.
    state: vec4<f32>,
    // Layer, pushed, asked XZ.
    ground: vec4<f32>,
}

fn cell(p: vec2<i32>) -> Cell {
    if !inside(p) {
        return Cell(vec4(0.0, 0.0, 0.0, -1.0), vec4(0.0));
    }
    return Cell(textureLoad(held, p, 0), textureLoad(ground, p, 0));
}

// Share of the disturbance the rim leaves: 1 inside, less and less to the edge.
fn rim_at(p: vec2<i32>) -> f32 {
    let n = f32(tick.back.w);
    let at = vec2<f32>(p) + 0.5;
    let edge = min(min(at.x, at.y), min(n - at.x, n - at.y));
    let t = saturate(1.0 - edge / max(tick.rim.x, 1.0));
    return 1.0 - 0.25 * t * t;
}

// (New flow through the face between `a` and `b` along axis `k`, layer there): 0 against dry ground and the window's edge.
fn face(a: Cell, b: Cell, k: i32, beside: f32) -> vec2<f32> {
    let la = a.ground.x;
    let lb = b.ground.x;
    if la <= 0.0 || lb <= 0.0 {
        return vec2(0.0);
    }
    let layer = 2.0 * la * lb / (la + lb);
    let dt = tick.place.w;
    var u = a.state[1 + k];
    // Ripples as small as the grid itself do not travel on it: they are smoothed off.
    u += tick.rim.y * (beside - 4.0 * u);
    u -= tick.water.x * dt / tick.place.z * (b.state.x + b.ground.y - a.state.x - a.ground.y);
    u *= exp(-dt * tick.water.y);
    let hold = 0.5 * (max(a.state.w, 0.0) + max(b.state.w, 0.0));
    if hold > 0.0 {
        let asked = (a.state.w * a.ground[2 + k] + b.state.w * b.ground[2 + k]) / (a.state.w + b.state.w);
        u = mix(u, asked, hold);
    }
    return vec2(clamp(u, -tick.rim.w, tick.rim.w), layer);
}

// Second half: the flow at all four faces from the heights, then the height from the flow (forward-backward: a wave neither grows
// nor fades by the step itself).
@compute @workgroup_size(8, 8)
fn settle(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    if !inside(p) {
        return;
    }
    let c = cell(p);
    if c.ground.x <= 0.0 {
        textureStore(next, p, vec4(0.0, 0.0, 0.0, -1.0));
        return;
    }
    let e = cell(p + vec2(1, 0));
    let w = cell(p - vec2(1, 0));
    let s = cell(p + vec2(0, 1));
    let n = cell(p - vec2(0, 1));
    let ws = cell(p + vec2(-1, 1)).state.y;
    let wn = cell(p + vec2(-1, -1)).state.y;
    let ww = cell(p - vec2(2, 0)).state.y;
    let ne = cell(p + vec2(1, -1)).state.z;
    let nw = cell(p - vec2(1, 1)).state.z;
    let nn = cell(p - vec2(0, 2)).state.z;
    let east = face(c, e, 0, w.state.y + e.state.y + n.state.y + s.state.y);
    let west = face(w, c, 0, ww + c.state.y + wn + ws);
    let south = face(c, s, 1, n.state.z + s.state.z + w.state.z + e.state.z);
    let north = face(n, c, 1, nn + c.state.z + nw + ne);
    let gone = east.x * east.y - west.x * west.y + south.x * south.y - north.x * north.y;
    let keep = rim_at(p);
    let height = keep * (c.state.x - gone * tick.place.w / tick.place.z);
    textureStore(next, p, vec4(height, keep * east.x, keep * south.x, c.state.w));
}

// What the water's surfaces read: (height, slope XZ, the resting level over the map's base).
@compute @workgroup_size(8, 8)
fn show(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    if any(p >= vec2<i32>(textureDimensions(drawn))) {
        return;
    }
    let here = water_at(p);
    if !inside(p) || here.depth < -50.0 {
        textureStore(drawn, p, vec4(0.0, 0.0, 0.0, UNKNOWN));
        return;
    }
    let c = textureLoad(held, p, 0);
    // A neighbour without water stands as high as this one.
    var h: array<f32, 4>;
    for (var k = 0; k < 4; k++) {
        let q = p + vec2(select(0, 1 - 2 * (k % 2), k < 2), select(0, 1 - 2 * (k % 2), k >= 2));
        let t = textureLoad(held, clamp(q, vec2(0), vec2(tick.back.w - 1)), 0);
        h[k] = select(t.x, c.x, t.w < 0.0);
    }
    let most = max(tick.shown.y, 1e-3);
    let height = most * tanh(c.x * tick.shown.x / most);
    let slope = clamp(vec2(h[0] - h[1], h[2] - h[3]) * 0.5 / tick.place.z * tick.shown.x, vec2(-1.5), vec2(1.5));
    textureStore(drawn, p, vec4(height, slope, here.level));
}
