//! Wild animals of a world, Bevy-free.
// spec: superfargoth/docs/specs/wildlife.md
//!
//! - [`kinds`]: the text file beside a world's species file (`<world>.wildlife.toml`): which kinds live there, in which
//!   climate and ground, how many, awake when, what they fear and hunt.
//! - [`place`]: herds of one square of the world, a function of the file, the seed and the ground alone. Nothing is baked
//!   or kept: a host asks for the squares near the player, so far animals cost nothing and are the same on return.
//! - [`losses`]: who was killed; a herd comes back that much smaller until they have grown back. The one thing a save keeps.
//! - [`mind`]: what a herd does next, decided by the planner of `sf_ai` over `wildlife/minds.ron`.
//! - [`settings`]: the tunables a host binds.
//! - [`herd`]: the walking herd: the plan carried out over a [`herd::Land`].
//!
//! Frame: metres, `x` east, `y` of a [`glam::DVec2`] = world z (south). Yaw as in the engine: 0 looks along -z.

pub mod herd;
pub mod kinds;
pub mod losses;
pub mod mind;
pub mod place;
pub mod settings;

#[cfg(test)]
mod tests;

/// One step of splitmix64 (public domain, Vigna): the hash behind every draw.
pub(crate) fn mix(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9e37_79b9_7f4a_7c15);
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}

/// `h` as a draw in 0..1.
#[allow(clippy::cast_precision_loss)] // 53 bits fit
pub(crate) fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}
