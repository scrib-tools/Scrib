// The drift functions of Swash `src/shaders/foam.wgsl` at `3ff9796` (MIT) that the surf passes call: the foam raft's
// follow share, the drift reach and relaxation, the drift reset and the turning foam pattern (`foam_TURN_SPEED`,
// `foam_TURN_PERIOD`, `foam_turn_share`, `FoamStrain`/`foam_strain`, `foam_TURN_SCALE`, `FoamTurn`/`foam_turn`,
// `foam_drift_restart`, `foam_drift_reset`, `foam_RAFT_FOLLOW`, `foam_drift_reach`, `foam_drift_relax`), with the
// material shader's bubble functions left to S3. The 1 cm^2 `r2 * r2` is Swash's own.

const foam_TURN_SPEED: f32 = 1.22;
const foam_TURN_PERIOD: f32 = 0.40;

fn foam_turn_share(intensity: f32) -> f32 { return smoothstep(0.025, 0.58, intensity); }

/** What the flow did to the material around a point. */
struct FoamStrain {
  big: f32,            // strongest compression, 1 = undistorted
  ratio: f32,          // longest over shortest axis
  back: mat2x2f,       // material offset -> world offset, shortest axis keeps its length
}

fn foam_strain(jac: mat2x2f) -> FoamStrain {
  var o: FoamStrain;
  let det = jac[0].x * jac[1].y - jac[1].x * jac[0].y;
  let sum = dot(jac[0], jac[0]) + dot(jac[1], jac[1]);
  let root = sqrt(max(sum * sum - 4.0 * det * det, 0.0));
  o.big = sqrt(max(0.5 * (sum + root), 1e-4));
  o.ratio = o.big / max(sqrt(max(0.5 * (sum - root), 0.0)), 0.05 * o.big);
  let k = select(-1.0, 1.0, det >= 0.0) / max(abs(det), 0.05 * o.big * o.big) * o.big;
  o.back = mat2x2f(vec2f(jac[1].y, -jac[0].y) * k, vec2f(-jac[1].x, jac[0].x) * k);
  return o;
}

// At the collision with the backwash the two currents can compress the drift
// many times over. Bubbles made in the overturn haven't lived through that
// strain. Give their smaller clusters a short history in the moving frame.
// As the bore collapses the long-lived drifting pattern shows through again.
const foam_TURN_SCALE = 2.4;
const foam_TURN_JAC = mat2x2f(vec2f(foam_TURN_SCALE, 0.0), vec2f(0.0, foam_TURN_SCALE));
struct FoamTurn { a: vec2f, b: vec2f, weights: vec2f }

// Trace to the centres of two overlapping time intervals. Each phase is
// replaced only at zero weight, keeping travel and coordinates bounded.
fn foam_turn(p: vec2f, velocity: vec2f, time: f32, scale: f32, period: f32) -> FoamTurn {
  let t = time / period;
  let a = fract(t) - 0.5;
  let b = fract(t + 0.5) - 0.5;
  let w = smoothstep(0.0, 0.5, abs(a));
  let travel = velocity * period;
  let u = (p - a * travel) * scale + 31.0 * fract(floor(t) * 0.618034);
  let v = (p - b * travel) * scale + 47.0 * fract(floor(t + 0.5) * 0.414214) + 71.0;
  return FoamTurn(u, v, normalize(vec2f(1.0 - w, w)));
}

fn foam_drift_restart(drift: vec4f, reset: u32) -> vec4f {
  return vec4f(select(drift.xy, vec2f(0.0), (reset & 1u) != 0u), select(drift.zw, vec2f(0.0), (reset & 2u) != 0u));
}

/** Same with the arguments of an earlier version; cycle and stranded no longer matter. */
fn foam_drift_reset(drift: vec4f, reset: u32, cycle: f32, stranded: bool) -> vec4f { return foam_drift_restart(drift, reset); }

/**
 * Foam is a raft, not ink: its pattern does not follow every eddy of the water. Two things keep it
 * from being drawn out into threads, both in the solver and in the lab:
 *  - the drift moves with the water smoothed over a few decimetres (`foam_RAFT_FOLLOW` of it), which
 *    brings the strain down to that of real swash foam, 0.3 to 0.6 per second;
 *  - where a phase is still stretched beyond about 2 : 1, it slips over the water (foam_drift_relax).
 * The density keeps following the water itself, so swirls stay swirls; only the lace inside them lags.
 */
const foam_RAFT_FOLLOW: f32 = 0.8;

/** Distance in metres between the drift samples that foam_drift_relax compares, for a step of dt seconds. */
fn foam_drift_reach(dt: f32) -> f32 { return 0.094 * sqrt(dt * 60.0); }

/**
 * Relaxes the drift of both phases where the flow has stretched their pattern: towards the mean around
 * it, harder the more a phase is drawn out, so its lace slips instead of tearing into threads.
 * c is the drift at the cell; e, w, s, n the drift `reach` metres away along +x, -x, +z and -z, where a
 * neighbour without water already stands in with c. The reach grows with the step (foam_drift_reach),
 * so the slip per second does not depend on the frame rate.
 */
fn foam_drift_relax(c: vec4f, e: vec4f, w: vec4f, s: vec4f, n: vec4f, reach: f32) -> vec4f {
  let gx = (e - w) / (2.0 * reach);
  let gz = (s - n) / (2.0 * reach);
  let a = foam_strain(mat2x2f(vec2f(1.0, 0.0) - gx.xy, vec2f(0.0, 1.0) - gz.xy)).ratio;
  let b = foam_strain(mat2x2f(vec2f(1.0, 0.0) - gx.zw, vec2f(0.0, 1.0) - gz.zw)).ratio;
  let k = 0.8 * smoothstep(vec2f(1.6), vec2f(3.0), vec2f(a, b));
  return c + vec4f(k.xx, k.yy) * (0.25 * (e + w + s + n) - c);
}
