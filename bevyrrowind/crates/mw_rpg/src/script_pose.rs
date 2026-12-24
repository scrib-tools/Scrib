//! Where a script has turned or slid an object to (interaction.md "Furniture promotion", DQ-7): the pose `Rotate`, `Move`
//! and their kind change and `GetAngle` and `GetPos` read, in Morrowind's units and per-axis degrees.
//!
//! Kept as the script sees it, not as a rotation: a rotation has no 270 beside its -90, and scripts compare the number.
//! `f64`: far out, a slow `Move`'s step is smaller than an `f32` unit's.
//!
//! After `OpenMW` `mwscript/transformationextensions.cpp` @ 4e718b50. **Different on purpose:**
//! - `RotateWorld` turns the angles too (`OpenMW` turns the drawn object only; `GetAngle` and a save never learn of it).
//! - `Rotate` keeps the order the angles apply in, and `SetAtStart` is exactly the record's pose. `OpenMW` draws both X first
//!   (the default of `World::rotateObject`), so an object tilted on two axes jumps at the first call.

use glam::{DQuat, DVec3, EulerRot};
use mw_script::{MoveCall, PlaceRead};
use mw_script::ast::Axis;
use mw_world::convert::script_turn;
use serde::{Deserialize, Serialize};

/// An object's pose as its scripts see it (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptPose {
    /// Morrowind units, in its cell's space.
    pub at: [f64; 3],
    /// Degrees per axis, clockwise-positive, never wrapped.
    pub angle: [f64; 3],
    /// The angles apply X first, not Z first ([`script_turn`]); only where that turns it another way.
    pub inverse: bool,
}

impl ScriptPose {
    /// Its rotation in Morrowind's axes.
    #[must_use]
    pub fn turn(&self) -> DQuat {
        script_turn(self.angle, self.inverse)
    }

    /// The pose after `call` ran for a script tick of `seconds`; `start`: where the record has the object.
    #[must_use]
    pub fn change(mut self, call: MoveCall, start: &Self, seconds: f64) -> Self {
        match call {
            MoveCall::Rotate(axis, by) => self.angle[axis.index()] += by * seconds,
            MoveCall::RotateWorld(axis, by) => {
                let turned = DQuat::from_axis_angle(unit(axis), -(by * seconds).to_radians()) * self.turn();
                self.angle = nearest_angles(turned, self.angle);
                self.inverse = false;
            }
            MoveCall::Move(axis, by) => self.shift(self.turn() * unit(axis) * (by * seconds)),
            MoveCall::MoveWorld(axis, by) => self.shift(unit(axis) * (by * seconds)),
            MoveCall::SetAngle(axis, to) => {
                self.angle[axis.index()] = to;
                self.inverse |= self.angle.iter().filter(|a| **a != 0.0).count() > 1;
            }
            MoveCall::AtStart => return *start,
        }
        self
    }

    fn shift(&mut self, by: DVec3) {
        self.at = (DVec3::from_array(self.at) + by).to_array();
    }

    /// What `GetAngle` or `GetPos` answers here; for the starting ones, ask the record's pose.
    #[must_use]
    pub fn read(&self, read: PlaceRead, axis: Axis) -> f64 {
        match read {
            PlaceRead::Angle | PlaceRead::StartAngle => self.angle[axis.index()],
            PlaceRead::Pos | PlaceRead::StartPos => self.at[axis.index()],
        }
    }

    /// Position, angles, order; little endian (a save's state blob).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.at.iter().chain(&self.angle).flat_map(|v| v.to_le_bytes()).chain([u8::from(self.inverse)]).collect()
    }

    /// `None`: not one of [`Self::encode`]'s.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (words, rest) = bytes.as_chunks::<8>();
        let &[x, y, z, ax, ay, az] = words else { return None };
        let (&[inverse @ (0 | 1)], [x, y, z, ax, ay, az]) = (rest, [x, y, z, ax, ay, az].map(f64::from_le_bytes)) else { return None };
        [x, y, z, ax, ay, az].iter().all(|v| v.is_finite()).then_some(Self { at: [x, y, z], angle: [ax, ay, az], inverse: inverse == 1 })
    }
}

fn unit(axis: Axis) -> DVec3 {
    DVec3::AXES[axis.index()]
}

/// The angles (Z first) that turn as `turn` does, the nearest to `from`: a turn past 360 counts on.
fn nearest_angles(turn: DQuat, from: [f64; 3]) -> [f64; 3] {
    let (x, y, z) = turn.to_euler(EulerRot::XYZ);
    let near = |a: f64, from: f64| a + ((from - a) / 360.0).round() * 360.0;
    let [x, y, z] = [x, y, z].map(|a| -a.to_degrees());
    // Each rotation has two such triples.
    let two = [[x, y, z], [x + 180.0, 180.0 - y, z + 180.0]].map(|a| [near(a[0], from[0]), near(a[1], from[1]), near(a[2], from[2])]);
    let far = |a: &[f64; 3]| a.iter().zip(from).map(|(a, f)| (a - f).abs()).sum::<f64>();
    if far(&two[1]) < far(&two[0]) { two[1] } else { two[0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: f64 = 1.0 / 60.0;

    fn pose(angle: [f64; 3]) -> ScriptPose {
        ScriptPose { at: [300_000.0, -20.5, 8.0], angle, inverse: false }
    }

    fn run(from: ScriptPose, call: MoveCall, ticks: u32) -> ScriptPose {
        (0..ticks).fold(from, |p, _| p.change(call, &from, TICK))
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
    }

    #[test]
    fn rotate_turns_by_the_second_and_never_wraps() {
        let start = pose([0.0, 0.0, 355.0]);
        assert!(near(run(start, MoveCall::Rotate(Axis::Z, 10.0), 60).angle, [0.0, 0.0, 365.0]));
        assert!(near(run(start, MoveCall::RotateWorld(Axis::Z, 10.0), 60).angle, [0.0, 0.0, 365.0]));
        assert_eq!(run(start, MoveCall::Rotate(Axis::Z, 10.0), 60).change(MoveCall::AtStart, &start, TICK), start);
    }

    #[test]
    fn rotate_world_turns_a_tilted_object_about_the_worlds_axis() {
        for (axis, inverse) in [(Axis::X, false), (Axis::Y, true), (Axis::Z, false)] {
            let start = ScriptPose { inverse, ..pose([20.0, -35.0, 100.0]) };
            let turned = run(start, MoveCall::RotateWorld(axis, 30.0), 60);
            let want = DQuat::from_axis_angle(unit(axis), -30f64.to_radians()) * start.turn();
            assert!(turned.turn().angle_between(want) < 1e-6, "{axis:?}: {turned:?}");
        }
    }

    #[test]
    fn move_goes_along_the_objects_axes_and_move_world_along_the_worlds() {
        // Clockwise: its X looks south.
        let start = pose([0.0, 0.0, 90.0]);
        assert!(near(run(start, MoveCall::Move(Axis::X, 12.0), 60).at, [300_000.0, -32.5, 8.0]));
        assert!(near(run(start, MoveCall::MoveWorld(Axis::X, 0.6), 60).at, [300_000.6, -20.5, 8.0]), "a slow move adds up far out");
    }

    #[test]
    fn set_angle_puts_x_first_only_where_that_matters() {
        let set = |p: ScriptPose, axis, to| p.change(MoveCall::SetAngle(axis, to), &p, TICK);
        assert_eq!(set(pose([0.0, 0.0, 40.0]), Axis::Z, 40.0), pose([0.0, 0.0, 40.0]), "nothing to change");
        let tilted = set(pose([0.0, 0.0, 40.0]), Axis::X, 10.0);
        assert!(tilted.inverse && near(tilted.angle, [10.0, 0.0, 40.0]));
        assert!(run(tilted, MoveCall::Rotate(Axis::Z, 5.0), 1).inverse, "a turn after it does not jump");
    }

    #[test]
    fn a_blob_reads_back_and_a_bad_one_does_not() {
        let kept = ScriptPose { inverse: true, ..pose([270.0, -90.0, 0.1]) };
        let blob = kept.encode();
        assert_eq!(ScriptPose::decode(&blob), Some(kept));
        let mut order = blob.clone();
        order[48] = 2;
        let mut nan = blob.clone();
        nan[..8].copy_from_slice(&f64::NAN.to_le_bytes());
        for bad in [&blob[..48], &[blob.as_slice(), &[0]].concat(), &order, &nan, &[]] {
            assert_eq!(ScriptPose::decode(bad), None);
        }
    }
}
