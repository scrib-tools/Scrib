//! Playing together, without Bevy and without sockets (spec: `superfargoth/docs/specs/net.md` "First build"). One machine
//! hosts and is the truth; the others send their [`sf_action::Command`]s and hear where everybody is.
//!
//! - [`wire`]: what is said, and who may join ([`Stage::admit`]).
//! - [`near`]: which games are open on the same network.
//! - [`feed`]: the host's side of a guest's commands ([`HostFeed`]).
//! - [`pose`]: other people's bodies, drawn a little in the past ([`ViewClock`], [`PoseTrack`]).
//! - [`own`]: one's own body, which moves at once and is put right by the host ([`OwnPath`]).
//! - [`tunables`]: their numbers ([`Settings`]).

pub mod feed;
pub mod near;
pub mod own;
pub mod pose;
pub mod tunables;
pub mod wire;

pub use feed::HostFeed;
pub use near::{NearGame, NearList, Notice};
pub use own::OwnPath;
pub use pose::{Pose, PoseTrack, Seen, ViewClock};
pub use sf_ids::{MAX_PLAYERS, PlayerId, PlayerKey};
pub use tunables::{Settings, TUNABLES};
pub use wire::{Difference, Hello, Module, News, Place, Refusal, Stage, StageName, Taken, Welcome};
