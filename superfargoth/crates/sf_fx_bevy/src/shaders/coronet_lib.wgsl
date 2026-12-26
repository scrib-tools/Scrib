/// How wide the foot of a coronet is drawn, metres: `size`, but at least three pixels at `far`; it fades by as much (`fx_coronet_kept`).
fn fx_coronet_wide(size: f32, far: f32) -> f32 {
    return max(size, 3.0 * fx_pixel(far));
}

/// A pixel at `far`, metres.
fn fx_pixel(far: f32) -> f32 {
    return 2.0 * far / max(view.clip_from_view[1][1] * view.main_pass_viewport.w, 1.0);
}

/// How high it stands in its life `part` (0 to 1), as a share of its height: up fast, down slower.
fn fx_coronet_up(part: f32) -> f32 {
    let way = pow(clamp(part, 0.0, 1.0), 0.6);
    return 4.0 * way * (1.0 - way);
}

/// Water at the turn `round` (0 to 1) and the height `y` of the wall, all lengths in widths of the foot: x how much of the thin wall is
/// there, y how much of what is thick (its rim, a jet, a bead over it). `tops`: how high it stands now; `at`: how far from its axis
/// this is; `fine`: a pixel.
fn fx_coronet(round: f32, y: f32, tops: f32, at: f32, part: f32, teeth: f32, own: f32, fine: f32) -> vec2<f32> {
    let count = max(floor(teeth + 0.5), 1.0);
    let turn = round * count;
    let tooth = floor(turn);
    // Another height and place for each jet of each coronet.
    let dice = fract(sin(vec3(tooth + 1.0) * vec3(12.9898, 78.233, 37.719) + own * 61.0) * 43758.5453);
    let aside = turn - tooth - 0.5 - (dice.x - 0.5) * 0.34;
    let jet = max(1.0 - abs(aside) / 0.32, 0.0);
    // The wall tears down to its jets; one side of it stands higher.
    let wall = mix(0.55, 0.12, smoothstep(0.35, 1.0, part)) * (0.85 + 0.3 * cos(6.2831853 * (round - own)));
    let high = 0.62 + 0.38 * dice.y;
    let rim = tops * mix(wall, max(high, wall), jet * jet * (3.0 - 2.0 * jet));
    let under = rim - y;
    let inside = smoothstep(-fine, fine, under);
    let edge = inside * (1.0 - smoothstep(0.03, 0.09 + fine, under));
    let thread = inside * smoothstep(0.35, 0.8, jet) * smoothstep(0.7 * wall, wall, y / max(tops, 1e-4));
    // A bead has left each jet.
    let bead = vec2(aside * 6.2831853 * at / count, y - tops * high * (1.08 + 0.3 * part));
    let round_one = 0.035 + 0.03 * dice.z;
    let drop = smoothstep(round_one + fine, round_one - fine, length(bead)) * step(0.25, part);
    return vec2(inside, max(max(edge, thread), drop));
}
