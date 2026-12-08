//! Activity model 2 (`docs/roadmaps/life.md` section 3): one actor visibly busy. A **base** holds the body (a slot, a
//! spot, or on the move), **riders** run over it on the channels it leaves free, each an activity with a **goal** read
//! off the world and **weighted moves** chosen one at a time; state lives on things ([`Props`]), and every `when` is one
//! condition language (`sf_rpg::rules::Condition`).
//!
//! - [`record`]: the forms, in the existing record kinds (a base is an `sf.interact.clip_family` with `base`, a move an
//!   `sf.interact.use`, an activity an `sf.interact.activity` in the moves form), compiled into a [`LifeTable`].
//! - [`props`]: [`Props`], the quantities of things.
//! - [`run`]: [`Runner`], the brain's [`Wanted`] made into the host's [`Job`]s and [`Report`]s.
//!
//! The ACT1 runner ([`crate::activity`]) still runs the `steps` form until the walker host moves over (LF-2).

pub mod props;
pub mod record;
pub mod run;

pub use props::{Bound, Props, Thing};
pub use record::{
    Activity, Alt, Base, BaseAt, BaseData, Do, Effect, EffectData, Entry, LifeTable, Mark, MarkData, Move, MoveEntryData,
    Part, PartData, Parts, PartsData, Role, RoleKind, TARGET,
};
pub use run::{
    Cause, Fired, Job, JobEvent, JobId, Leave, Need, Out, Report, Runner, Seen, WantBase, WantRider, Wanted, Why,
};
