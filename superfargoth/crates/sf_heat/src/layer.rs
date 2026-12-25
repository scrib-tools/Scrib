//! How much hot air a look goes through, in closed form. `haze.wesl` does the same sums per pixel.
//!
//! Over a hot surface the heat falls with the height `h` as `e^(-h/d)`. Along a straight look `h` changes evenly from `a` to `b`
//! over `L` metres, so the heat passed through, in metres of full heat, is the integral `L d (e^(-a/d) - e^(-b/d)) / (b - a)`.

use glam::Vec3;

/// A layer ends at so many times its depth: a thousandth of the heat is left there.
pub const TOP: f32 = 7.0; // tunables: const (maths: where e^-x is nothing)

/// Metres of full heat along `length` metres of look that begin `a` and end `b` metres over a surface with a layer of `depth`.
#[must_use]
pub fn heat(a: f32, b: f32, length: f32, depth: f32) -> f32 {
    let x = (b - a).abs() / depth;
    // `(1 - e^-x) / x`, by its series where both are near 0.
    let mean = if x < 0.01 { 1.0 - x * (0.5 - x / 6.0) } else { (1.0 - (-x).exp()) / x };
    length * (-a.min(b) / depth).exp() * mean
}

/// The same for a look from `eye` along `look` (unit length) until something solid stands at `solid` metres. In the layer's own
/// axes: the surface is `y = 0` from `-half` to `half`, the heat above it.
#[must_use]
pub fn heat_along(eye: Vec3, look: Vec3, solid: f32, half: glam::Vec2, depth: f32) -> f32 {
    let safe = |v: f32| if v.abs() < 1e-9 { 1e-9 } else { v };
    let turned = Vec3::new(safe(look.x), safe(look.y), safe(look.z)).recip();
    let one = (Vec3::new(-half.x, 0.0, -half.y) - eye) * turned;
    let other = (Vec3::new(half.x, TOP * depth, half.y) - eye) * turned;
    let near = one.min(other).max_element().max(0.0);
    let far = one.max(other).min_element().min(solid);
    if far <= near {
        return 0.0;
    }
    heat(eye.y + look.y * near, eye.y + look.y * far, far - near, depth)
}

/// How much of the most a look can be bent `heat` metres of full heat do, 0 to 1.
#[must_use]
pub fn share(heat: f32, path_m: f32) -> f32 {
    1.0 - (-heat / path_m).exp()
}
