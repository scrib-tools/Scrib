//! Riding, pure (spec: `superfargoth/docs/specs/mounts.md`). Nothing here knows who rides or how a body moves:
//!
//! - [`kinds`]: a mount as a text file, its gaits, turning, jump, courage and saddle.
//! - [`reins`]: one tick of a rider's input to the speed, heading and turn rate the mount's mover gets.
//! - [`ground`]: how fast it dares to go on over the ground ahead (it stops before an edge).
//! - [`saddle`]: where the rider sits, and which side it gets off on.

pub mod ground;
pub mod kinds;
pub mod reins;
pub mod saddle;
pub mod settings;

#[cfg(test)]
mod tests;

pub use ground::{Ahead, dares};
pub use kinds::{Gait, Mount, MountFile};
pub use reins::{Reins, Ride, Wish};
pub use saddle::{Side, get_off, seat};
