// superfargoth patch (own, PA-14: night vision)
//! How the eye sees in the dark (the Purkinje shift): in little light the rods, which see no colour, answer too, and the
//! brain takes their answer for a blue-grey light. So the night looks bluer, and a red thing dark beside the rest.
//!
//! The model is Kirk and O'Brien 2011, "Perceptually Based Tone Mapping for Low-Light Conditions", in the form of Patry
//! 2021, "Real-Time Samurai Cinema" (SIGGRAPH, Advances in Real-Time Rendering), pp. 160-172: the rods' share is added to
//! the light before the tone curve. The two matrices are OpenGothic's `shader/lighting/purkinje_shift.glsl` @ 4e8de8717019
//! (MIT, THIRD_PARTY_NOTICES.md). Rust twin and its numbers: `sf_sky_bevy` `view_patch_tests.rs`.
//!
//! `how` is `ColorGradingGlobal::night_vision`: strength, the model's unit of light in cd/m2, the exposure values (EV100)
//! of full effect and of none.

/// The answers of the long, middle and short cones, and of the rods, to linear Rec. 709 light.
const CONE_L = vec3(0.31670331, 0.70299344, 0.08120592);
const CONE_M = vec3(0.10129085, 0.72118661, 0.12041039);
const CONE_S = vec3(0.01451538, 0.05643031, 0.53416779);
const ROD = vec3(0.01724063, 0.60147464, 0.40056206);

/// The colour the rods' answer is seen as, by how tired each kind of cone is.
const SHIFT_R = vec3(4.57829597, -4.48749114, 0.31554848);
const SHIFT_G = vec3(-0.63342362, 2.03236026, -0.36183302);
const SHIFT_B = vec3(-0.05749394, -0.09275939, 1.90172089);

/// The light the rods add to `light` (both in the model's unit).
fn rod_light(light: vec3<f32>) -> vec3<f32> {
    let cones = vec3(dot(CONE_L, light), dot(CONE_M, light), dot(CONE_S, light));
    let gain = inverseSqrt(1.0 + cones);
    return vec3(dot(SHIFT_R, gain), dot(SHIFT_G, gain), dot(SHIFT_B, gain)) * dot(ROD, light);
}

/// How much of it there is for an eye that is adapted to a picture exposed by `exposure` (all of the exposure: camera and grade).
fn night_share(exposure: f32, how: vec4<f32>) -> f32 {
    // EV100 = -log2(1.2 * exposure).
    let ev = -log2(exposure) - 0.26303441;
    return how.x * (1.0 - smoothstep(how.z, how.w, ev));
}

/// `color` as it stands in the picture before the tone curve (scene light times `view_exposure`), seen by that eye.
fn night_vision(color: vec3<f32>, view_exposure: f32, grade_stops: f32, how: vec4<f32>) -> vec3<f32> {
    let share = night_share(view_exposure * exp2(grade_stops), how);
    if (share <= 0.0) {
        return color;
    }
    let to_picture = how.y * view_exposure;
    return max(color + rod_light(max(color, vec3(0.0)) / to_picture) * to_picture * share, vec3(0.0));
}
