// sf_water_bevy: Swash's `sea_at` on the GPU (S3b; water-look doc 2.5, 3, 5): the swell in WGSL, one function for the
// open sea around a shore square and for the rim blend of our `SHORE` vertex. Verbatim from Swash
// `src/ocean/seaSample.ts` (`SEA_WGSL`, `sea_at` `:82-168`) and `src/shaders/ocean.wgsl:222-233` (`ocean_attenuation`)
// at commit `339d120` (MIT, Copyright (c) 2026 Zicore).
//
// Each side hands sea_at() the components through the accessors `sea_wave(i)`, `sea_amp(i)`, `sea_heading()`, and the
// world numbers through `domain_size()`, `shelf_depth()`, `far_depth()`. Ours read them from `LocalSwell`
// (`WaterParams::local_swell`), so the same function runs for any square: the level's `DOMAIN_SIZE`, `SHELF_DEPTH`,
// `FAR_DEPTH` are uniforms. `scene_shelter` is 1 (no land in the swell's path, `shore-sim.md` "Local frame and
// placement"). `sf_water::local_swell` is the CPU twin; `sf_shore_bevy::shaders::shore_sea` is the solver's copy.

struct LocalSwell {
    // wave: kx, kz, omega, phase; amp: amplitude times gain, c / h, direction x and z (`longwaves.ts:184-191`).
    wave: array<vec4<f32>, 12>,
    amp: array<vec4<f32>, 12>,
    // heading.x, heading.y: travel direction of the swell; z, w: shelf depth m, far depth m.
    heading: vec4<f32>,
    // at.x, at.z: the square's centre in render space; z: side m (`DOMAIN_SIZE`); w: on 0/1.
    frame: vec4<f32>,
    // Local +X and +Z in render xz (`ShoreFrame::ex`, `ez`).
    axes: vec4<f32>,
    // ours: the previous frame's time step s (phases at t - dt, `local_swell_earlier`); y: the components' breaking
    // reach m (`swell_envelope`, 0 = Swash's shoaling gain); z: 1 = the two seas share the ramp by power (`local_swell_shares`);
    // w: how much foam the waves make that break on the way in (`outer_surf`).
    step: vec4<f32>,
}

fn sea_wave(ls: LocalSwell, i: i32) -> vec4<f32> { return ls.wave[i]; }
fn sea_amp(ls: LocalSwell, i: i32) -> vec4<f32> { return ls.amp[i]; }
fn sea_heading(ls: LocalSwell) -> vec2<f32> { return ls.heading.xy; }
fn domain_size(ls: LocalSwell) -> f32 { return ls.frame.z; }
fn shelf_depth(ls: LocalSwell) -> f32 { return ls.heading.z; }
fn far_depth(ls: LocalSwell) -> f32 { return ls.heading.w; }
fn swell_reach(ls: LocalSwell) -> f32 { return ls.step.y; }

fn scene_shelter(xz: vec2<f32>, heading: vec2<f32>) -> f32 {
    return 1.0;
}

// Distance from the simulated square, zero inside.
fn square_distance(ls: LocalSwell, xz: vec2<f32>) -> f32 {
    return length(max(abs(xz) - vec2<f32>(0.5 * domain_size(ls)), vec2<f32>(0.0)));
}

// Depth of the open sea r metres beyond the simulated square: the shelf, falling to FAR_DEPTH within
// 150 m. At the rim it meets the floor inside (shaders/island.wgsl), which reaches the shelf all round.
fn sea_depth_far(ls: LocalSwell, r: f32) -> f32 {
    return shelf_depth(ls) + (far_depth(ls) - shelf_depth(ls)) * smoothstep(0.0, 150.0, r);
}

// Wavenumber of a wave of angular frequency w in water d deep, from w^2 = g k tanh(k d): two steps of
// Newton's method from the estimate of Fenton and McKee (1990), which is within 1.6 %, leave less than
// 1e-8. wavenumber() in ocean/longwaves.ts solves the same on the CPU.
fn sea_wavenumber(w: f32, d: f32) -> f32 {
    let w2 = w * w;
    let deep = w2 / 9.81;
    var k = deep / pow(tanh(pow(deep * d, 0.75)), 0.6666667);
    for (var i = 0; i < 2; i++) {
        let t = tanh(k * d);
        k -= (9.81 * k * t - w2) / (9.81 * (t + k * d * (1.0 - t * t)));
    }
    return k;
}

// The cnoidal profile, swellShape() in ocean/longwaves.ts: the weights of the six harmonics for a wave of
// crest-to-trough height `height` and wavenumber k in water `depth` deep, scaled so that crest minus
// trough stays `height`. The nome q follows from the Ursell number, capped at SWELL_PEAK.
struct SwellShape { a: vec3<f32>, b: vec3<f32> }
fn swell_shape(height: f32, k: f32, depth: f32) -> SwellShape {
    let L = 6.2831853 / k;
    let ursell = height * L * L / (depth * depth * depth);
    let q = min(mix(ursell / 210.0, exp(-19.7392088 / sqrt(3.0 * max(ursell, 1e-6))), smoothstep(10.0, 40.0, ursell)), 0.15);
    let q2 = q * q;
    let q3 = q2 * q;
    let q4 = q2 * q2;
    let q5 = q4 * q;
    let q6 = q3 * q3;
    // n q^(n-1) (1 - q^2) / (1 - q^2n), relative to the first harmonic.
    let s = 1.0 - q2;
    let a = vec3<f32>(1.0, 2.0 * q * s / (1.0 - q4), 3.0 * q2 * s / (1.0 - q6));
    let b = vec3<f32>(4.0 * q3 * s / (1.0 - q4 * q4), 5.0 * q4 * s / (1.0 - q5 * q5), 6.0 * q5 * s / (1.0 - q6 * q6));
    let odd = a.x + a.z + b.y;
    return SwellShape(a / odd, b / odd);
}

struct SeaSample {
    height: f32,     // elevation above the still sea level
    slope: vec2<f32>,    // of the elevation along x and z, as far as the footprint keeps it
    lost: f32,       // slope variance lost to the footprint
    velocity: vec2<f32>, // depth-mean velocity along x and z
}

// The sea at xz, seen with a footprint of `footprint` metres (0 for the solver). The swell components
// are summed into one wave with a local amplitude and phase, which gets the cnoidal profile: peaked
// crests, flat troughs. Every harmonic fades once the footprint can no longer hold it. The lower waves
// in the lee of the cay are also rounder. Beyond the square the water deepens and the swell is what it
// was before it came onto the shelf: longer, lower and rounder, until little of it shows at the horizon.
// Height and shape follow the depth all round. The crests also draw apart, but only out in front of the
// beach, where the depth changes along z alone and the phase can follow it smoothly (WKB, with the
// wavenumber ratio of the carrying wave for all components). The carrying wave is component 0, the
// groundswell at the peak period (ocean/longwaves.ts), with most of the energy. Inside the square all of
// this is the shelf swell of the solver's rim.
// ours (sea state into the square, `shore-sim.md` "Sea state at the rim"): the height gain beyond the rim, the CPU's
// `sf_water::local_swell::envelope`: min(shoal Hf, gamma h) / min(Hf, gamma h_rim) written with reach = Hf / gamma (the
// depth at which the unbroken rim swell breaks). 1 at the rim, `shoal` while nothing breaks; reach 0 = `shoal`.
fn swell_envelope(shelf: f32, reach: f32, depth: f32, shoal: f32) -> f32 {
    if (reach <= 0.0) { return shoal; }
    return min(shoal * reach, depth) / max(min(reach, shelf), 1e-6);
}

fn sea_at(ls: LocalSwell, xz: vec2<f32>, footprint: f32) -> SeaSample {
    let w0 = sea_wave(ls, 0);
    var gain = scene_shelter(xz, sea_heading(ls));
    var depth = shelf_depth(ls);
    var ratio = 1.0;
    var rho = 1.0;
    var stretch = 0.0;
    let r = square_distance(ls, xz);
    if (r > 0.0) {
        // In deeper water the carrying wave's wavenumber falls from k0 to kd, and its height with the
        // group velocity: the energy flux stays, so H goes as cg^-1/2.
        let k0 = sea_wavenumber(w0.z, shelf_depth(ls));
        depth = sea_depth_far(ls, r);
        let kd = sea_wavenumber(w0.z, depth);
        let n0 = 0.5 + k0 * shelf_depth(ls) / sinh(2.0 * k0 * shelf_depth(ls));
        let nd = 0.5 + kd * depth / sinh(2.0 * kd * depth);
        gain *= swell_envelope(shelf_depth(ls), swell_reach(ls), depth, sqrt(kd * n0 / (k0 * nd)));
        ratio = kd / k0;
        // In front of the beach z is stretched into a phase coordinate that runs rho times as fast.
        let out = max(-0.5 * domain_size(ls) - xz.y, 0.0);
        if (out > 0.0) {
            let span = min(out, 150.0);
            for (var j = 0; j < 8; j++) {
                stretch += 1.0 - sea_wavenumber(w0.z, sea_depth_far(ls, (f32(j) + 0.5) * span / 8.0)) / k0;
            }
            rho = sea_wavenumber(w0.z, sea_depth_far(ls, out)) / k0;
            stretch = stretch * span / 8.0 + (out - span) * (1.0 - rho);
        }
    }
    let p = vec2<f32>(xz.x, xz.y + stretch);

    let f2 = footprint * footprint;
    var z = vec2<f32>(0.0);    // sum of a e^(i phase)
    var zx = vec2<f32>(0.0);   // and its derivatives along x and z
    var zz = vec2<f32>(0.0);
    var lin = vec3<f32>(0.0);  // the plain sum as far as the footprint keeps it: elevation, slope x, slope z
    var lost = 0.0;
    var vel = vec2<f32>(0.0);  // and its velocity
    for (var i = 0; i < 12; i++) {
        let w = sea_wave(ls, i);
        let a = sea_amp(ls, i);
        let kv = vec2<f32>(w.x, rho * w.y);
        let k2 = dot(kv, kv);
        let keep = exp(-0.5 * k2 * f2);
        let phase = dot(w.xy, p) + w.w;
        let e = a.x * vec2<f32>(cos(phase), sin(phase));
        z += e;
        zx += kv.x * vec2<f32>(-e.y, e.x);
        zz += kv.y * vec2<f32>(-e.y, e.x);
        lin += vec3<f32>(e.x, -e.y * kv) * keep;
        lost += 0.5 * a.x * a.x * k2 * (1.0 - keep * keep);
        vel += (e.x * keep * a.y) * a.zw;
    }
    let A = length(z);
    if (A < 1e-6) { return SeaSample(lin.x * gain, lin.yz * gain, lost * gain * gain, vel * gain); }
    // The shape takes the wavenumber of the solver at the rim, scaled with the depth.
    let shape = swell_shape(2.0 * A * gain, length(w0.xy) * ratio, depth);
    let c = z / A;
    let dA = vec2<f32>(dot(c, zx), dot(c, zz));
    let dPhase = vec2<f32>(c.x * zx.y - c.y * zx.x, c.x * zz.y - c.y * zz.x) / A;
    var weight = array<f32, 5>(shape.a.y, shape.a.z, shape.b.x, shape.b.y, shape.b.z);
    var s = vec4<f32>(lin, lost * shape.a.x) * vec4<f32>(shape.a.x, shape.a.x, shape.a.x, shape.a.x);
    // Harmonic n keeps exp(-n^2 kc^2 f^2 / 2) of itself, kc the drawn wavenumber of the carrying wave.
    let kc = length(vec2<f32>(w0.x, rho * w0.y));
    let e1 = exp(-0.5 * kc * kc * f2);
    let e2 = e1 * e1;
    var keep = e2 * e2;
    var rise = keep * e1;
    var h = vec2<f32>(c.x * c.x - c.y * c.y, 2.0 * c.x * c.y);
    for (var j = 0; j < 5; j++) {
        let n = f32(j + 2);
        let wn = weight[j];
        s += vec4<f32>(A * h.x, dA * h.x - n * A * h.y * dPhase, 0.0) * (wn * keep);
        s.w += 0.5 * (A * wn) * (A * wn) * n * n * kc * kc * (1.0 - keep * keep);
        h = vec2<f32>(h.x * c.x - h.y * c.y, h.y * c.x + h.x * c.y);
        keep *= rise;
        rise *= e2;
    }
    // Bound harmonics travel with the local wave, so their water moves with it: along the gradient of the
    // local phase. Where the components all but cancel, that gradient has no clear direction; there they
    // take the heading of the swell.
    let a0 = sea_amp(ls, 0);
    let kd = length(dPhase);
    let along = select(sea_heading(ls), dPhase / max(kd, 1e-6), kd > 0.5 * kc && kd < 2.0 * kc);
    let v = shape.a.x * vel + (s.x - shape.a.x * lin.x) * a0.y * along;
    return SeaSample(s.x * gain, s.yz * gain, s.w * gain * gain, v * gain);
}

// ours: crest-to-trough height over depth at which a single wave breaks (McCowan 1894), as `sf_water::local_swell`'s.
const BREAKS_AT: f32 = 0.78;

// ours: where the waves of `sea_at` break on the way in: (breaking ratio 0..1, phase of the local wave, 0 at its crest and falling
// with time). CPU twin `sf_water::local_swell::sea_breaking`.
fn sea_breaking(ls: LocalSwell, xz: vec2<f32>) -> vec2<f32> {
    let om = sea_wave(ls, 0).z;
    let shelf = shelf_depth(ls);
    let reach = swell_reach(ls);
    let depth = sea_depth_far(ls, square_distance(ls, xz));
    let k0 = sea_wavenumber(om, shelf);
    let kd = sea_wavenumber(om, depth);
    let n0 = 0.5 + k0 * shelf / sinh(2.0 * k0 * shelf);
    let nd = 0.5 + kd * depth / sinh(2.0 * kd * depth);
    // The height gain from the rim as if nothing broke: the rim's own cap undone, no cap here.
    let gain = sqrt(kd * n0 / (k0 * nd)) * select(1.0, reach / max(min(reach, shelf), 1e-6), reach > 0.0);
    var most = 0.0;
    for (var i = 0; i < 12; i++) { most += sea_amp(ls, i).x; }
    if (2.0 * most * gain < 0.5 * BREAKS_AT * depth) { return vec2<f32>(0.0); }
    var stretch = 0.0;
    let out = max(-0.5 * domain_size(ls) - xz.y, 0.0);
    if (out > 0.0) {
        let span = min(out, 150.0);
        for (var j = 0; j < 8; j++) {
            stretch += 1.0 - sea_wavenumber(om, sea_depth_far(ls, (f32(j) + 0.5) * span / 8.0)) / k0;
        }
        stretch = stretch * span / 8.0 + (out - span) * (1.0 - sea_wavenumber(om, sea_depth_far(ls, out)) / k0);
    }
    var z = vec2<f32>(0.0);
    for (var i = 0; i < 12; i++) {
        let w = sea_wave(ls, i);
        let phase = dot(w.xy, vec2<f32>(xz.x, xz.y + stretch)) + w.w;
        z += sea_amp(ls, i).x * vec2<f32>(cos(phase), sin(phase));
    }
    let x = 2.0 * length(z) * gain / (BREAKS_AT * depth);
    return vec2<f32>(x / pow(x * x * x * x + 1.0, 0.25), select(0.0, atan2(z.y, z.x), dot(z, z) > 1e-12));
}

// ours: the same swell a step `dt` earlier (`LongWaves.pack`: phase = phase0 - omega * t, so at t - dt it is
// phase + omega * dt); for the clipmap's motion vectors.
fn local_swell_earlier(ls: LocalSwell, dt: f32) -> LocalSwell {
    var out = ls;
    for (var i = 0; i < 12; i++) {
        out.wave[i].w += out.wave[i].z * dt;
    }
    return out;
}

// Swash `src/shaders/ocean.wgsl:222-233`; `k` is Swash's `ocean_tiles[c].w` (ours: `water.chop_k`, the typical
// wavenumber of our cascade bands, `sf_water_bevy` `chop_k`).
fn ocean_attenuation(depth: f32, foam: f32, shelter: f32, k: vec4<f32>) -> vec4<f32> {
    let kd = min(k * max(depth, 0.0), vec4<f32>(20.0));
    let w = sqrt(kd * tanh(kd));
    let energy = select(1.0 - 0.5 * (2.0 - w) * (2.0 - w), 0.5 * w * w, w < vec4<f32>(1.0));
    let grown = select(sqrt(energy), vec4<f32>(1.0), w >= vec4<f32>(2.0));
    let blanket = exp(-clamp(foam, 0.0, 1.0) * sqrt(k / 27.0));
    let lee = min(0.75 * pow(k, vec4<f32>(-0.39)), vec4<f32>(1.0));
    // Swash sheets are gone again before the wind can ruffle them: glassy below a hand's depth.
    let settled = 1.0 - exp(-max(depth, 0.0) / 0.08);
    return settled * grown * blanket * mix(lee, vec4<f32>(1.0), clamp(shelter, 0.0, 1.0));
}
