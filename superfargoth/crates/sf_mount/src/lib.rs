//! Riding, pure (spec: `superfargoth/docs/specs/mounts.md`). Nothing here knows who rides or how a body moves:
//!
//! - [`kinds`]: a mount as a text file, its gaits, turning, jump, courage and saddle.
//! - [`places`]: which mount stands where in a place built by hand.
//! - [`reins`]: one tick of a rider's input to the speed, heading and turn rate the mount's mover gets.
//! - [`ground`]: how fast it dares to go on over the ground ahead (it stops before an edge).
//! - [`come`]: what a mount that was called does to get to its caller.
//! - [`saddle`]: where the rider sits, and which side it gets off on.

pub mod come;
pub mod ground;
pub mod kinds;
pub mod places;
pub mod reins;
pub mod saddle;
pub mod settings;

#[cfg(test)]
mod tests;

pub use come::come;
pub use ground::{Ahead, dares};
pub use kinds::{Gait, Mount, MountFile};
pub use places::{PlacesFile, Stands};
pub use reins::{Reins, Ride, Wish};
pub use saddle::{Side, get_off, knelt, seat};
