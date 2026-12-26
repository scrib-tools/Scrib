//! Where somebody else can stand near a character ([`stand_place`]): over the floor, so far away, with nothing in between.
//!
//! The way there is felt out in strides, each over the floor of the last one, so a slope or a stair is followed and a wall, a
//! ledge, a pit or water that is too deep ends it: whoever stands there can also walk back.

use bevy_math::{Quat, Vec3};
use sf_controller::{GroundProbe, ProbeQuery, forward};
use sf_coords::WorldPos;

/// The room and the way somebody needs, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandRoom {
    /// Half their width.
    pub radius: f32,
    /// How far up or down one stride may lead.
    pub step: f32,
}

/// One stride, metres.
// tunables: const (sampling: how finely the way is felt out)
const STRIDE: f32 = 1.0;

/// Directions tried, the way the character looks first, then right and left of it in turn.
// tunables: const (search capacity)
const WAYS: u8 = 12;

/// On the floor, at least `away.0` and at most `away.1` metres from `feet` and two bodies from each of `taken`: straight ahead if
/// it can be, else to the sides, behind last. `dry`: whether somebody can stand on that floor for all the water over it.
/// `None`: walls, pits or water all round.
#[must_use]
pub fn stand_place(
    probe: &impl GroundProbe,
    feet: WorldPos,
    yaw: f32,
    away: (f32, f32),
    room: StandRoom,
    taken: &[WorldPos],
    dry: impl Fn(WorldPos) -> bool,
) -> Option<WorldPos> {
    (0..WAYS).find_map(|n| {
        let turn = f32::from(n.div_ceil(2)) * std::f32::consts::TAU / f32::from(WAYS) * if n % 2 == 1 { 1.0 } else { -1.0 };
        let to = Quat::from_rotation_y(turn) * forward(yaw);
        let (mut at, mut gone, mut best) = (feet, 0.0_f32, None);
        while gone < away.1 {
            let stride = STRIDE.min(away.1 - gone);
            let Some(next) = stride_to(probe, at, to, stride, room).filter(|p| dry(*p)) else { break };
            (at, gone) = (next, gone + stride);
            let free = taken.iter().all(|t| t.delta(at).as_vec3().length() >= 2.0 * room.radius);
            if gone >= away.0 && free {
                best = Some(at);
            }
        }
        best
    })
}

/// One stride from the floor at `at`: the floor it ends on.
fn stride_to(probe: &impl GroundProbe, at: WorldPos, to: Vec3, stride: f32, room: StandRoom) -> Option<WorldPos> {
    // The body's middle, high enough that a floor rising by `step` does not stop it.
    let up = room.radius + room.step;
    let from = at.offset(Vec3::Y * up);
    if probe.probe_one(ProbeQuery::sphere(from, to, stride, room.radius)).is_some() {
        return None;
    }
    let over = from.offset(to * stride);
    let floor = probe.probe_one(ProbeQuery::ray(over, Vec3::NEG_Y, up + room.step))?;
    Some(over.offset(Vec3::NEG_Y * floor.distance))
}

#[cfg(test)]
mod tests {
    use sf_controller::{GroundHit, SurfaceId};

    use super::*;

    /// A floor rising `slope` per metre along +Z, gone past `edge`, between two walls across the way.
    struct Yard {
        slope: f32,
        edge: f32,
        ahead: f32,
        behind: f32,
    }

    impl GroundProbe for Yard {
        fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
            for (q, out) in queries.iter().zip(out) {
                let at = WorldPos::default().delta(q.origin).as_vec3();
                let d = if q.dir.y < -0.5 {
                    if at.z > self.edge { f32::MAX } else { at.y - at.z * self.slope }
                } else if q.dir.z > 0.01 {
                    (self.ahead - at.z - q.radius) / q.dir.z
                } else if q.dir.z < -0.01 {
                    (at.z + self.behind - q.radius) / -q.dir.z
                } else {
                    f32::MAX
                };
                *out = (d <= q.max).then(|| GroundHit::new(q.origin.offset(q.dir * d), -q.dir, d, SurfaceId::DEFAULT));
            }
        }
    }

    const OPEN: Yard = Yard { slope: 0.0, edge: 99.0, ahead: 99.0, behind: 99.0 };
    const ROOM: StandRoom = StandRoom { radius: 0.5, step: 0.8 };

    fn stand(yard: &Yard, taken: &[WorldPos]) -> Option<Vec3> {
        // Looking along +Z.
        let yaw = if forward(0.0).z > 0.5 { 0.0 } else { std::f32::consts::PI };
        stand_place(yard, WorldPos::default(), yaw, (6.0, 10.0), ROOM, taken, |_| true).map(|p| WorldPos::default().delta(p).as_vec3())
    }

    #[test]
    fn somebody_stands_ahead_on_the_floor_and_behind_when_a_wall_or_a_pit_is_ahead() {
        let open = stand(&OPEN, &[]).unwrap();
        assert!((open.z - 10.0).abs() < 1e-3 && open.y.abs() < 1e-3, "{open}");
        let hill = stand(&Yard { slope: 0.5, ..OPEN }, &[]).unwrap();
        assert!((hill.z - 10.0).abs() < 1e-3 && (hill.y - 5.0).abs() < 1e-2, "{hill}");
        let near = stand(&Yard { ahead: 8.0, ..OPEN }, &[]).unwrap();
        assert!(near.z >= 6.0 && near.z <= 7.5, "this side of the wall: {near}");
        for yard in [Yard { ahead: 2.0, ..OPEN }, Yard { edge: 2.0, ..OPEN }] {
            let away = stand(&yard, &[]).unwrap();
            assert!(away.z < 2.0 && away.length() >= 6.0 - 1e-3, "{away}");
        }
        assert_eq!(stand(&Yard { edge: -99.0, ..OPEN }, &[]), None, "no floor at all");
    }

    #[test]
    fn nobody_stands_in_deep_water_or_beyond_it() {
        let yaw = if forward(0.0).z > 0.5 { 0.0 } else { std::f32::consts::PI };
        let stand = |dry: &dyn Fn(Vec3) -> bool| {
            let dry = |p: WorldPos| dry(WorldPos::default().delta(p).as_vec3());
            stand_place(&OPEN, WorldPos::default(), yaw, (6.0, 10.0), ROOM, &[], dry).map(|p| WorldPos::default().delta(p).as_vec3())
        };
        let shore = stand(&|p| p.z < 8.5).unwrap();
        assert!((shore.z - 8.0).abs() < 1e-3, "at the water's edge: {shore}");
        let brook = stand(&|p| !(2.5..4.5).contains(&p.z)).unwrap();
        assert!(brook.z < 2.5 && brook.length() >= 6.0 - 1e-3, "this side of it: {brook}");
        assert_eq!(stand(&|_| false), None);
    }

    #[test]
    fn a_second_one_stands_beside_the_first() {
        let first = stand(&OPEN, &[]).unwrap();
        let second = stand(&OPEN, &[WorldPos::default().offset(first)]).unwrap();
        assert!(first.distance(second) >= 1.0 && second.length() >= 6.0, "{first} {second}");
    }
}
