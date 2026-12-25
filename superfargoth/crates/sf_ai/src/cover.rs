//! Places a fighter that shoots hides at (row `ranged-cover`; docs/specs/ranged-cover.md): the search, who has which place, and
//! what a fighter does there. No Bevy, no navmesh and no physics of its own: the host answers [`CoverWorld`].
//!
//! - **A place** ([`CoverPlace`]): `hide`, where it stands unseen, and `out`, a step to the side of it, from where the shot flies.
//! - **The search** ([`CoverSearch`]): candidates on rings round the fighter, first near, then far; cheap tests on all of a ring, then
//!   rays in the order of what they cost to go to, so the first that holds is the best. A hidden candidate too far from the edge of
//!   what hides it is moved along until the shot flies past. It stops when the tick's rays are used up and goes on where it stopped.
//! - **The desk** ([`CoverDesk`]): one search at a time over all fighters, the longest waiting first, and the book ([`CoverBook`]) of
//!   claimed and closed places.
//! - **The run** ([`CoverRun`]): one fighter's states in one fight: open, seek, go, hidden, out, and when it leaves for good.
//! - **Who does it** ([`CoverStyles`]): records `sf.ai.cover` and `sf.ai.cover_of`, as `sf.ai.temperament` and its rows.
//!
//! Places are [`WorldPos`], times ticks of the perception clock, dice the actor's own hash: the same input gives the same place.

mod book;
mod run;
mod search;
mod style;

pub use book::{CoverBook, CoverDesk};
pub use run::{CoverPhase, CoverRun, CoverSeen};
pub use search::{CoverAsk, CoverSearch, CoverWorld, Searched};
pub use style::{COVER_KIND, COVER_OF_KIND, CoverDef, CoverOfDef, CoverStyleId, CoverStyles};
pub(crate) use style::register_cover_kinds;

use glam::Vec3;
use sf_coords::WorldPos;

use crate::sight::mix64;

/// The tunables `ai.cover.*` (declared and bound in `sf_ai_bevy`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverConfig {
    /// Radius of the near ring, m; the far one is searched when the near one has nothing.
    pub near_m: f32,
    pub far_m: f32,
    /// Candidates per ring.
    pub candidates: u32,
    /// Rays per tick over all fighters.
    pub rays_per_tick: u32,
    /// How many times as near the foe as the fighter stands a place (and the way there) may be.
    pub nearer: f32,
    /// The step from the hide to the side, m.
    pub side_m: f32,
    /// How many such steps a hidden candidate is moved along to find the edge.
    pub side_steps: u32,
    /// Metres of way that running straight at the foe counts as.
    pub toward_m: f32,
    /// A place nearer than this to an ally's counts as that much farther, m.
    pub crowd_m: f32,
    /// How far apart two fighters' places are, and how much a closed one takes with it, m.
    pub spacing_m: f32,
    pub closed_s: f32,
    /// Between two looks whether the hide still hides.
    pub recheck_s: f32,
    /// Being seen or struck counts only after this long in a place.
    pub settle_s: f32,
    /// How long it keeps a good place before it looks for a better one, by the actor's dice.
    pub stay_s: (f32, f32),
    /// The share by which another place must be better.
    pub better: f32,
    /// After a search that found none.
    pub retry_s: f32,
    /// The least time it stands outside.
    pub out_min_s: f32,
    /// A way that takes longer is no way (it leads round a house).
    pub go_max_s: f32,
}

/// Where a fighter hides and where it comes out to shoot (feet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverPlace {
    pub hide: WorldPos,
    pub out: WorldPos,
}

/// The distance seen from above, m.
fn flat_m(a: WorldPos, b: WorldPos) -> f32 {
    a.delta_f32(b).with_y(0.0).length()
}

/// How near the straight way from `a` to `b` comes to `at`, seen from above, m.
fn passes_m(a: WorldPos, b: WorldPos, at: WorldPos) -> f32 {
    let (leg, to) = (a.delta_f32(b).with_y(0.0), a.delta_f32(at).with_y(0.0));
    let t = (to.dot(leg) / leg.length_squared().max(f32::EPSILON)).clamp(0.0, 1.0);
    (to - leg * t).length()
}

/// The left of `from`, looking at `to`; the zero vector on the spot.
fn left_of(from: WorldPos, to: WorldPos) -> Vec3 {
    let d = from.delta_f32(to).with_y(0.0).normalize_or_zero();
    Vec3::new(d.z, 0.0, -d.x)
}

/// A die in 0..1 from `seed` and what it is thrown for.
#[allow(clippy::cast_precision_loss)] // 24 bits fit an f32
fn die(seed: u64, salt: u64) -> f32 {
    // tunables: const (maths: the top 24 bits as a fraction)
    const ONE: f32 = 16_777_216.0;
    (mix64(seed ^ mix64(salt)) >> 40) as f32 / ONE
}
