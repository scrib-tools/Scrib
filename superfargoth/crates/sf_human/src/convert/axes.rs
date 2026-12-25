//! Which way a source stands, measured from its joints, and the quarter turns into the framework's space: metres, Y up, facing +Z, the
//! person's left at +X, feet on the ground.

use glam::{Mat3, Vec3};

use super::ConvertError;

/// How much of a direction must lie along one axis for it to be that axis (1: all of it).
const CLEAR: f32 = 0.85; // tunables: const (a check of the source; the arms and legs of any upright body pass)
/// Heights of a person in metres, and the units a source may use.
const HEIGHTS: std::ops::Range<f32> = 1.2..2.4; // tunables: const (a check of the source)
const UNITS: [(&str, f32); 3] = [("metres", 1.0), ("centimetres", 0.01), ("millimetres", 0.001)]; // tunables: const (units)

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Turn {
    /// For each new axis the old one and its sign.
    from: [(usize, f32); 3],
    scale: f32,
    /// Added to the height, so that the lowest point is at 0. Metres.
    pub lift: f32,
    pub unit: &'static str,
}

impl Turn {
    /// `joint` finds a joint's place by its name in the source.
    pub fn measure(joint: impl Fn(&str) -> Result<Vec3, ConvertError>, positions: &[[f32; 3]]) -> Result<Self, ConvertError> {
        let up = joint("head")? - joint("hips")?;
        let left = joint("left_leg")? - joint("right_leg")?;
        let feet = joint("left_toe_base")? - joint("left_foot")? + joint("right_toe_base")? - joint("right_foot")?;
        let up = along("up (hips to head)", up)?;
        let mut forward = feet;
        // Toes lie lower than ankles.
        forward[up.0] = 0.0;
        let (left, forward) = (along("left (right leg to left leg)", left)?, along("forward (feet to toes)", forward)?);
        let axis = |(i, sign): (usize, f32)| Vec3::AXES[i] * sign;
        let hand = axis(left).cross(axis(up)).dot(axis(forward));
        if hand < 0.5 {
            let why = if hand < -0.5 { "they are a mirror image: left and right are swapped" } else { "two of them are the same axis" };
            return Err(ConvertError::Axes(format!("left is {}, up {}, forward {}: {why}", named(left), named(up), named(forward))));
        }
        let heights = positions.iter().map(|p| p[up.0] * up.1);
        let (low, high) = heights.fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), y| (l.min(y), h.max(y)));
        let tall = high - low;
        let Some((unit, scale)) = UNITS.into_iter().find(|(_, s)| HEIGHTS.contains(&(tall * s))) else {
            return Err(ConvertError::Axes(format!("the body is {tall} units tall: a person in neither metres, centimetres nor millimetres")));
        };
        Ok(Self { from: [left, up, forward], scale, lift: -low * scale, unit })
    }

    fn turned(&self, v: [f32; 3]) -> [f32; 3] {
        self.from.map(|(i, sign)| v[i] * sign)
    }

    pub fn offset(&self, v: [f32; 3]) -> [f32; 3] {
        self.turned(v).map(|c| c * self.scale)
    }

    pub fn point(&self, v: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = self.offset(v);
        [x, y + self.lift, z]
    }

    /// A matrix whose columns are directions in the source.
    pub fn matrix(&self, m: Mat3) -> Mat3 {
        Mat3::from_cols_array_2d(&m.to_cols_array_2d().map(|c| self.turned(c)))
    }

    pub fn told(&self) -> String {
        let [left, up, forward] = self.from.map(named);
        format!("the source has left at {left}, up {up}, forward {forward}, in {}; made left +X, up +Y, forward +Z, metres", self.unit)
    }
}

fn named((axis, sign): (usize, f32)) -> String {
    format!("{}{}", if sign < 0.0 { '-' } else { '+' }, ["X", "Y", "Z"][axis])
}

fn along(what: &str, v: Vec3) -> Result<(usize, f32), ConvertError> {
    let axis = v.abs().max_position();
    if v[axis].abs() > CLEAR * v.length() { Ok((axis, v[axis].signum())) } else { Err(ConvertError::Axes(format!("{what} runs along {v}, which is no axis"))) }
}
