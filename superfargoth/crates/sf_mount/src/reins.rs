//! What a rider's input makes of a mount. The stick is a way to go in the world (the camera's turn is already in it): the
//! mount turns towards it as fast as its gait lets it and goes the way it faces, so a fast one rides a wide arc. A tap urges
//! it one gait on, holding keeps it above its cruise; let alone it falls back gait by gait and stands.

use glam::{Vec2, Vec3};

use crate::kinds::Mount;

/// A stick nearer to rest than this asks for nothing.
// tunables: const (numeric: zero of an input that already has its dead zone)
const REST: f32 = 1e-3;

/// One tick of the rider's hands.
#[allow(clippy::struct_excessive_bools)] // four buttons, not states
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reins {
    /// The way to go: world x and z, length up to 1.
    pub stick: Vec2,
    /// Urged on: the press.
    pub faster: bool,
    /// Urged on: still held.
    pub urging: bool,
    /// Reined in: the press.
    pub slower: bool,
    pub jump: bool,
}

/// What the mount's mover gets for this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// World velocity it wants, m/s, horizontal.
    pub velocity: Vec3,
    /// The most it turns, rad/s.
    pub turn_rps: f32,
    /// Its place on the gait ladder; `None`: it stands.
    pub gait: Option<usize>,
    /// It takes off, this fast upwards, m/s.
    pub jump: Option<f32>,
}

/// How a mount is being ridden.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ride {
    /// `None`: it stands.
    gait: Option<usize>,
    /// How long nobody asked for the gait it has, s.
    unasked: f32,
}

impl Ride {
    #[must_use]
    pub fn gait(&self) -> Option<usize> {
        self.gait
    }

    /// One tick. `yaw`: the way it faces (0 along +z); `dares`: the fastest it goes on over the ground ahead
    /// ([`crate::dares`]), m/s; `gravity` in m/s², `grounded`: it can take off.
    pub fn step(&mut self, mount: &Mount, reins: &Reins, yaw: f32, dares: f32, (gravity, grounded): (f32, bool), dt: f32) -> Wish {
        let stick = if reins.stick.is_finite() { reins.stick } else { Vec2::ZERO };
        let pushed = stick.length() > REST;
        let (top, cruise) = (mount.gaits.len() - 1, mount.gait(&mount.cruise).unwrap_or(0));
        if pushed {
            let mut gait = self.gait.unwrap_or(0);
            if reins.faster {
                gait = (gait + 1).min(top);
                self.unasked = 0.0;
            }
            if reins.slower {
                gait = gait.saturating_sub(1);
                self.unasked = 0.0;
            }
            self.gait = Some(gait);
        } else if reins.slower {
            self.gait = None;
        }
        if self.gait.is_some_and(|g| !pushed || (g > cruise && !reins.urging)) {
            self.unasked += dt;
            if self.unasked >= mount.settle {
                self.unasked = 0.0;
                self.gait = self.gait.and_then(|g| g.checked_sub(1));
            }
        } else {
            self.unasked = 0.0;
        }
        let Some(gait) = self.gait else {
            return Wish { velocity: Vec3::ZERO, turn_rps: mount.gaits[0].turn_deg.to_radians(), gait: None, jump: None };
        };
        let paces = &mount.gaits[gait];
        // Let alone it goes on the way it faces.
        let way = if pushed { stick.normalize() } else { Vec2::new(yaw.sin(), yaw.cos()) };
        // Only the slowest gait is measured by the stick: further on a light push must not make it stumble between gaits.
        let share = if gait == 0 && pushed { stick.length().min(1.0) } else { 1.0 };
        // The mover turns it towards a wish of any length, so one that dares nothing still turns away from the edge.
        let speed = (paces.speed * share).min(dares.max(0.0)).max(REST * 2.0);
        let jumps = reins.jump && grounded && mount.jump > 0.0 && Some(gait) >= mount.gait(&mount.jumps_from);
        Wish {
            velocity: Vec3::new(way.x, 0.0, way.y) * speed,
            turn_rps: paces.turn_deg.to_radians(),
            gait: Some(gait),
            jump: jumps.then(|| (2.0 * gravity * mount.jump).sqrt()),
        }
    }
}
