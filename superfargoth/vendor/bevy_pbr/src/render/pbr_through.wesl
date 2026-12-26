// superfargoth patch (own, BG-634: light seen through)
//! What one sees of a light that stands behind a thin sheet: cloth, paper, a leaf.
//!
//! Light goes through in three ways (Zhu and others 2023, "A Realistic Surface-based Cloth Rendering Model", has the split): straight through
//! the gaps between the threads, bent a little by the threads, and spread evenly. The last is Bevy's diffuse transmission. Here are the other two.
//!
//! - The glow: a lobe about the way straight on (von Mises-Fisher; over all directions it comes to 1), for every light. Filament's
//!   `surface_shading_model_subsurface.fs` has the same shape without the measure.
//! - The sun: a gap turns no light, so what is seen in it is the light's own disc, as `sample_sun_radiance` draws it on the sky, by the share
//!   of the gaps. Only for a directional light with a `SunDisk` that shines: a moon has none, and a lamp has no size here.
//!
//! What is seen from a slant lets less through: the exponent is that of fabrics in EnergyPlus (`WindowEquivalentLayer.cc` `FM_BEAM`).
//!
//! `V` here points away from the eye and `NdotL` is that of the far side, as the light through a surface is worked out.

import package::render::mesh_view_bindings as view_bindings;
import bevy_render::maths::PI;

/// `LightingInput::through`: all zero is none.
struct LightThrough {
    /// The glow's colour, times its measure.
    glow: vec3<f32>,
    /// How narrow the glow is; 0: no light of this kind.
    sharpness: f32,
    /// The share that goes straight on.
    gaps: f32,
    glow_slant: f32,
    gaps_slant: f32,
}

fn slant_exponent(share: f32) -> f32 {
    return max(-0.5 * log(max(share, 0.01)), 0.35);
}

/// Of a sheet that lets `transmission` of the light through, `gaps` of the light straight on, and `glow` of the rest in the glow.
fn light_through(color: vec3<f32>, transmission: f32, gaps: f32, glow: f32, sharpness: f32) -> LightThrough {
    let straight = min(gaps, transmission);
    let spread = transmission - straight;
    var through: LightThrough;
    through.glow = color * (spread * glow * sharpness / (2.0 * PI * (1.0 - exp(-2.0 * sharpness))));
    through.sharpness = sharpness;
    through.gaps = straight;
    through.glow_slant = slant_exponent(spread);
    through.gaps_slant = slant_exponent(straight);
    return through;
}

/// The share of the light through it that is left to spread evenly.
fn evenly_through(transmission: f32, gaps: f32, glow: f32) -> f32 {
    return (1.0 - min(gaps, transmission) / max(transmission, 1e-4)) * (1.0 - glow);
}

/// The glow, for light of 1 on a plane that faces the light.
fn through_glow(through: LightThrough, V: vec3<f32>, L: vec3<f32>, NdotL: f32) -> vec3<f32> {
    return through.glow * (pow(NdotL, through.glow_slant) * exp(through.sharpness * (dot(V, L) - 1.0)));
}

/// The sun itself, likewise: `angular_size` across, in radians.
fn through_sun(through: LightThrough, V: vec3<f32>, L: vec3<f32>, NdotL: f32, angular_size: f32) -> f32 {
    let radius = 0.5 * angular_size;
    // Half a pixel as an angle, for a smooth rim. From parallel eyes a pixel has none.
    let view = view_bindings::view.clip_from_view;
    let soft = select(1.0 / (view[1][1] * view_bindings::view.main_pass_viewport.w), 1e-5, view[3][3] == 1.0);
    // The way between the two ends is the angle, and keeps its digits where a cosine has lost them.
    let seen = 1.0 - smoothstep(radius - soft, radius + soft, distance(V, L));
    return through.gaps * pow(NdotL, through.gaps_slant) * seen / (PI * radius * radius);
}
