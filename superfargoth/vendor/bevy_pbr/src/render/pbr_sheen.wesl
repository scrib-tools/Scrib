// superfargoth patch (own, PA-13: sheen)
//! The soft bright edge of cloth: the light its fuzz of short fibres sends on, strongest where the cloth is seen from the side.
//!
//! Zeltner, Burley and Chiang 2022, "Practical Multiple-Scattering Sheen Using Linearly Transformed Cosines": the lobe is a
//! cosine bent by one small matrix, and `sheen_albedo` is the share of the light it takes. The rational fits of the paper's
//! table are MaterialX's `libraries/pbrlib/genglsl/lib/mx_microfacet_sheen.glsl` @ 9c46eb27d3ec, adapted from
//! github.com/tizian/ltc-sheen (both Apache-2.0, THIRD_PARTY_NOTICES.md), so there is no texture.
//!
//! `LightingInput::sheen` is the fuzz's colour times that share, and its roughness; zero is no sheen.

fn sheen_y(roughness: f32) -> f32 {
    return clamp(roughness, 0.01, 1.0);
}

/// The share of white light the fuzz sends on, seen at `NdotV`.
fn sheen_albedo(NdotV: f32, roughness: f32) -> f32 {
    let x = saturate(NdotV);
    let y = sheen_y(roughness);
    let s = y * (0.0206607 + 1.58491 * y) / (0.0379424 + y * (1.32227 + y));
    let m = y * (-0.193854 + y * (-1.14885 + y * (1.7932 - 0.95943 * y * y))) / (0.046391 + y);
    let o = y * (0.000654023 + (-0.0207818 + 0.119681 * y) * y) / (1.26264 + y * (-1.92021 + y));
    let t = (x - m) / s;
    // 0.39894228: 1 / sqrt(2 pi). The fit goes a hair under 0.
    return saturate(exp(-0.5 * t * t) * 0.39894228 / s + o);
}

/// How much of what is under the fuzz it covers.
fn sheen_cover(sheen: vec3<f32>) -> f32 {
    return max(sheen.r, max(sheen.g, sheen.b));
}

/// The lobe toward the light `L`, its cosine in it: over all directions it comes to 1.
fn sheen_lobe(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, NdotV: f32, roughness: f32) -> f32 {
    let x = saturate(NdotV);
    let y = sheen_y(roughness);
    let a = (2.58126 * x + 0.813703 * y) * y / (1.0 + 0.310327 * x * x + 2.60994 * x * y);
    let b = sqrt(1.0 - x) * (y - 1.0) * y * y * y / (0.0000254053 + 1.71228 * x - 1.71506 * x * y + 1.34174 * y * y);
    // The light in the frame of N and of V laid on the surface; seen head on any will do.
    let flat_v = V - N * dot(N, V);
    let long = dot(flat_v, flat_v);
    let any_x = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), abs(N.x) > 0.9);
    let X = normalize(select(flat_v, any_x - N * dot(N, any_x), long < 1e-8));
    let Y = cross(N, X);
    let w = vec3(dot(L, X), dot(L, Y), dot(L, N));
    let o = vec3(a * w.x + b * w.z, a * w.y, w.z);
    let square = max(dot(o, o), 1e-8);
    let bend = a / square;
    return max(o.z, 0.0) * 0.31830989 * bend * bend;
}

/// `under`, the light the surface sends on already times its cosine, with the fuzz over it.
fn with_sheen(under: vec3<f32>, N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, NdotV: f32, sheen: vec4<f32>) -> vec3<f32> {
    return under * (1.0 - sheen_cover(sheen.rgb)) + sheen.rgb * sheen_lobe(N, V, L, NdotV, sheen.a);
}
