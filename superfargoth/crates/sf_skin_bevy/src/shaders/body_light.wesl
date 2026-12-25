// What one light adds to skin, an eye or hair. Called by bevy_pbr's light loop (`pbr_lighting.wesl`, def BODY_LIGHT) in place of its own
// surface response; shadow, distance and colour of the light stay there. docs/specs/skin-eyes-hair.md.
//
// Skin's light from behind and both hair models are ported from Community Shaders (GPL-3.0), commit
// dd2677fc4020db1da91b39cebef3dbfbe8913983: features/Skin/Shaders/Skin/Skin.hlsli, features/Hair Specular/Shaders/Hair/Hair.hlsli.

/// `BodyUniform` (material.rs): what the four mean depends on the kind.
struct BodyUniform {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
    d: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> body: BodyUniform;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var body_table: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var body_sampler: sampler;

/// Set by `body.wesl` before the light loop. Skin: x the roundness (0..1). Eye: xyz the iris' normal, w its share. Hair: xyz the strand.
var<private> body_here: vec4<f32>;

const BODY_PI: f32 = 3.14159265;

fn body_ggx(roughness: f32, NdotH: f32, NdotV: f32, NdotL: f32) -> f32 {
    let a2 = max(roughness * roughness, 1e-6);
    let d = NdotH * NdotH * (a2 - 1.0) + 1.0;
    let v = NdotL * sqrt(NdotV * NdotV * (1.0 - a2) + a2) + NdotV * sqrt(NdotL * NdotL * (1.0 - a2) + a2);
    return a2 / (BODY_PI * d * d) * 0.5 / max(v, 1e-5);
}

fn body_fresnel(f0: f32, c: f32) -> f32 {
    return f0 + (1.0 - f0) * pow(saturate(1.0 - c), 5.0);
}

/// `L` for what goes in, `S` for the shine (a lamp's size bends it), `gain` its loss through that size. Times the cosine already.
fn body_direct(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, S: vec3<f32>, color: vec3<f32>, f0: f32, roughness: f32, gain: f32) -> vec3<f32> {
@if(BODY_HAIR)
    return body_hair(N, V, L, color);
@if(!BODY_HAIR) {
    let H = normalize(S + V);
    let NdotS = saturate(dot(N, S));
    let NdotV = max(dot(N, V), 1e-4);
    let NdotH = saturate(dot(N, H));
    let F = body_fresnel(f0, saturate(dot(S, H)));
    var shine = body_ggx(roughness, NdotH, NdotV, NdotS);
    var inside = vec3<f32>(0.0);
@if(BODY_SKIN) {
    // a: roundness of the cheap arm, the second shine's roughness and share, its share of the table. b: thickness (mm), how much
    // comes through, pores.
    inside = textureSampleLevel(body_table, body_sampler, vec2<f32>(dot(N, L) * 0.5 + 0.5, body_here.x), 0.0).rgb * (1.0 - F);
@if(BODY_FULL) {
    shine = mix(shine, body_ggx(body.a.y, NdotH, NdotV, NdotS), body.a.z);
    inside += body_through(body.b.x) * saturate(0.3 - dot(N, L)) * body.b.y;
}
}
@if(BODY_EYE) {
    // The white takes light in softly, the iris is a bowl under clear water.
    let soft = saturate((dot(N, L) + 0.25) / 1.5625);
    let bowl = saturate(dot(body_here.xyz, L));
    inside = vec3<f32>(mix(soft, bowl, body_here.w) * (1.0 - F));
}
    return color * inside / BODY_PI + vec3<f32>(shine * F * NdotS * gain);
}
}

/// Light that went through `mm` of skin (Jimenez and Gutierrez 2015).
@if(BODY_SKIN)
fn body_through(mm: f32) -> vec3<f32> {
    let dd = -mm * mm;
    return vec3<f32>(0.233, 0.455, 0.649) * exp(dd / 0.0064) + vec3<f32>(0.1, 0.336, 0.344) * exp(dd / 0.0484)
        + vec3<f32>(0.118, 0.198, 0.0) * exp(dd / 0.187) + vec3<f32>(0.113, 0.007, 0.007) * exp(dd / 0.567)
        + vec3<f32>(0.358, 0.004, 0.0) * exp(dd / 1.99) + vec3<f32>(0.078, 0.0, 0.0) * exp(dd / 7.41);
}

@if(BODY_HAIR && BODY_FULL)
fn hair_g(b: f32, theta: f32) -> f32 {
    return exp(-0.5 * theta * theta / (b * b)) / (2.5066283 * b);
}

/// Marschner 2003, in the form Community Shaders has it: off the strand, through it, bounced inside; and Kajiya's soft light.
@if(BODY_HAIR && BODY_FULL)
fn body_hair(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let T = body_here.xyz;
    let rough = body.b.y;
    let base = max(color, vec3<f32>(1e-4));
    let TdotL = dot(T, L);
    let TdotV = dot(T, V);
    let VdotL = dot(V, L);
    let cos_l = sqrt(max(0.0, 1.0 - TdotL * TdotL));
    let cos_v = sqrt(max(0.0, 1.0 - TdotV * TdotV));
    let cos_d = max(sqrt(max((1.0 + cos_l * cos_v + TdotV * TdotL) * 0.5, 0.0)), 1e-3);
    let Lp = L - TdotL * T;
    let Vp = V - TdotV * T;
    let cos_phi = dot(Lp, Vp) * inverseSqrt(dot(Lp, Lp) * dot(Vp, Vp) + 1e-4);
    let cos_half = sqrt(saturate(0.5 + 0.5 * cos_phi));
    let theta = TdotL + TdotV;
    let shift = 0.0499;
    let f0 = 0.0465;
    // Off the strand.
    let r = hair_g(rough, theta + 2.0 * shift) * 0.25 * cos_half * body_fresnel(f0, sqrt(saturate(0.5 + 0.5 * VdotL)))
        * mix(1.0, body.b.x, saturate(-VdotL));
    // Through it.
    let a = 1.0 / (1.19 / cos_d + 0.36 * cos_d);
    let h = cos_half * (1.0 + a * (0.6 - 0.8 * cos_phi));
    let f_tt = body_fresnel(f0, cos_d * sqrt(saturate(1.0 - h * h)));
    let tint_tt = pow(base, vec3<f32>(0.5 * sqrt(max(1.0 - h * a * h * a, 0.0)) / cos_d));
    let tt = hair_g(rough * 0.5, theta - shift) * exp(-3.65 * cos_phi - 3.98) * (1.0 - f_tt) * (1.0 - f_tt) * tint_tt * body.b.x;
    // Bounced inside.
    let f_trt = body_fresnel(f0, cos_d * 0.5);
    let trt = hair_g(rough * 2.0, theta - 4.0 * shift) * exp(17.0 * cos_phi - 16.78) * (1.0 - f_trt) * (1.0 - f_trt) * f_trt * pow(base, vec3<f32>(0.8 / cos_d));
    // Many strands behind each other.
    let across = normalize(V - T * TdotV + N * 1e-3);
    let soft = mix(saturate((dot(across, L) + 1.0) * 0.25), 1.0 - abs(TdotL), 0.33) / BODY_PI;
    return max(vec3<f32>(r) + tt + trt + sqrt(base) * soft, vec3<f32>(0.0));
}

@if(BODY_HAIR && !BODY_FULL)
fn hair_strand(T: vec3<f32>, H: vec3<f32>, n: f32) -> f32 {
    let TdotH = dot(T, H);
    return saturate(TdotH + 1.0) * (n + 2.0) / (2.0 * BODY_PI) * pow(saturate(1.0 - TdotH * TdotH), 0.5 * n);
}

/// Scheuermann 2004: two shines, moved along the strand, the second in the hair's colour.
@if(BODY_HAIR && !BODY_FULL)
fn body_hair(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let H = normalize(L + V);
    let NdotL = saturate(dot(N, L));
    let glow = sqrt(color);
    let soft = saturate((dot(N, L) + 0.5) / 1.5);
    let first = hair_strand(normalize(body_here.xyz + N * body.a.y), H, body.a.w);
    let second = hair_strand(normalize(body_here.xyz + N * body.a.z), H, body.a.w * 0.5);
    let shine = 0.25 * body_fresnel(0.0465, saturate(dot(H, L))) * (vec3<f32>(first) + second * glow) * NdotL;
    return color * saturate(glow + NdotL) * soft / BODY_PI + shine;
}
