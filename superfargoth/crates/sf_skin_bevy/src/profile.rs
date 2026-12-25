//! Light scattered under skin, as a table (Penner's pre-integrated skin): how bright a point is by the angle of the light and by how round the
//! surface is there. Each Gaussian of the profile is spread round a ring of that roundness by itself, so none gains or loses light.

use bevy_color::ColorToPacked;

/// Of each Gaussian: its variance (mm²), and its share of red, green and blue. Jimenez and Gutierrez 2015, as in Community Shaders
/// `features/Skin/Shaders/Skin/Skin.hlsli` at dd2677fc4 (`SSSSTransmittance`).
// tunables: const (measured skin; a look scales its widths)
const PROFILE: [(f32, [f32; 3]); 6] = [
    (0.0064, [0.233, 0.455, 0.649]),
    (0.0484, [0.1, 0.336, 0.344]),
    (0.187, [0.118, 0.198, 0.0]),
    (0.567, [0.113, 0.007, 0.007]),
    (1.99, [0.358, 0.004, 0.0]),
    (7.41, [0.078, 0.0, 0.0]),
];

/// Angles across, roundness down. // tunables: const (layout of the table)
pub const SIZE: (u16, u16) = (64, 32);

/// The table's last row: this round (1/mm), a fingertip. // tunables: const (layout of the table)
pub const ROUNDEST: f32 = 0.2;

/// Steps over one Gaussian, four deviations to each side. // tunables: const (accuracy)
const STEPS: i16 = 24;

/// Brightness in red, green and blue where the light's cosine is `cos`, on a ring of `round` (1/mm).
#[must_use]
pub fn scattered(cos: f32, round: f32, scatter: f32) -> [f32; 3] {
    let angle = cos.clamp(-1.0, 1.0).acos();
    let mut out = [0.0; 3];
    for (variance, shares) in PROFILE {
        let deviation = variance.sqrt() * scatter * round;
        let (mut light, mut all) = (0.0, 0.0);
        for i in -STEPS..=STEPS {
            let step = 4.0 * f32::from(i) / f32::from(STEPS);
            let turn = (step * deviation).clamp(-std::f32::consts::PI, std::f32::consts::PI);
            let weight = (-0.5 * step * step).exp();
            light += weight * (angle + turn).cos().max(0.0);
            all += weight;
        }
        for (o, share) in out.iter_mut().zip(shares) {
            *o += share * light / all;
        }
    }
    out
}

/// The table as sRGB pixels: the eye's steps are finest where the light ends.
#[must_use]
pub fn table(scatter: f32) -> Vec<u8> {
    let at = |i: u16, n: u16| (f32::from(i) + 0.5) / f32::from(n);
    let mut out = Vec::with_capacity(usize::from(SIZE.0) * usize::from(SIZE.1) * 4);
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let [r, g, b] = scattered(at(x, SIZE.0) * 2.0 - 1.0, at(y, SIZE.1) * ROUNDEST, scatter);
            out.extend(bevy_color::Srgba::from(bevy_color::LinearRgba::rgb(r, g, b)).to_u8_array());
        }
    }
    out
}
