// Falling water (RF-6 Falls, `fall.rs`): how white it is, where it is torn. Read by `water_material.wesl` with `WATER_FALL`.
import package::shaders::water_common::WaterParams;
import package::shaders::water_foam::{foam_cut, foam_tiles, re_foam_cover, re_foam_detail};

// Mean share of air in a nappe `fallen` metres under its lip, `flow` m2/s: 0.0246 (L / h)^1.0218, h = the head of critical flow at
// the lip (Water 13(11) 1593, MDPI 2021, R2 0.91).
fn fall_air(fallen: f32, flow: f32) -> f32 {
    let head = 1.5 * pow(flow * flow / 9.81, 1.0 / 3.0);
    return 0.0246 * pow(max(fallen, 0.0) / max(head, 1e-3), 1.0218);
}

// Share of the way to where a nappe has broken up, 6 q^0.32 metres (Horeni 1956, in USBR PAP-1119).
fn fall_torn(fallen: f32, flow: f32) -> f32 {
    return max(fallen, 0.0) / (6.0 * pow(max(flow, 1e-4), 0.32));
}

struct Strands {
    // Share of the pixel with water.
    cover: f32,
    // Height gradient of the strands, per metre of pattern (across, along).
    slope: vec2<f32>,
}

// The sheet at pattern place `at` (metres across; metres since the lip by time; pixel derivatives `dx`, `dy`), `torn` of its way
// to broken up, `side` metres from its nearer side, `rock` 1 = it slides on rock, where it does not tear.
fn fall_strands(p: WaterParams, tex: texture_2d<f32>, s: sampler, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, torn: f32, side: f32, rock: f32) -> Strands {
    if p.fall.z <= 0.0 {
        return Strands(1.0, vec2(0.0));
    }
    let spread = p.fall.y * smoothstep(0.2, 1.5, torn) * (1.0 - rock);
    // A fall frays at its sides first: none at the lip, where the river goes on.
    let fray = 0.85 * (1.0 - smoothstep(0.0, 1.5 * p.fall2.w, side)) * smoothstep(0.0, 0.3, torn);
    let whole = 1.0 - max(spread, fray * step(1e-4, p.fall.y));
    // FO-3 RayEngine's foam (`foam_look5.y`): the sheet torn by its bubbles and lace as thinning foam is (the white pattern's place).
    if p.foam_look5.y > 0.5 && p.foam_look5.y < 1.5 {
        let d = re_foam_detail(fract((at - vec2(0.0, p.fall2.x)) / 1024.0) * 1024.0, p.foam_look5.z, max(length(dx), length(dy)));
        return Strands(select(re_foam_cover(whole, d), 1.0, whole >= 1.0), vec2(0.0));
    }
    let per_m = p.fall.z * p.foam_look.y;
    let t = foam_tiles(p, tex, s, fract(at * p.fall.z - vec2(0.0, p.fall2.y)), dx * per_m, dy * per_m);
    let spans = max(length(dx), length(dy)) * per_m;
    let detail = 1.0 - smoothstep(0.06, 0.25, spans);
    let cover = select(mix(whole, foam_cut(t.x, whole, p.foam_look2.x), detail), 1.0, whole >= 1.0);
    return Strands(cover, t.yz * p.fall2.z * detail * smoothstep(0.0, 0.3, torn));
}
