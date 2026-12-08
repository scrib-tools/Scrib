//! Activity model 2 (`docs/roadmaps/life.md` section 3): one actor visibly busy. A **base** holds the body (a slot, a
//! spot, or on the move), **riders** run over it on the channels it leaves free, each an activity with a **goal** read
//! off the world and **weighted moves** chosen one at a time; state lives on things ([`Props`]), and every `when` is one
//! condition language (`sf_rpg::rules::Condition`).
//!
//! - [`record`]: the forms, in the existing record kinds (a base is an `sf.interact.clip_family` with `base`, a move an
//!   `sf.interact.use`, an activity an `sf.interact.activity`), compiled into a [`LifeTable`].
//! - [`props`]: [`Props`], the quantities of things.
//! - [`can`]: what a body can play and a place can fill, asked before an activity is chosen.
//! - [`run`]: [`Runner`], the brain's [`Wanted`] made into the host's [`Job`]s and [`Report`]s.

pub mod can;
pub mod props;
pub mod record;
pub mod run;

pub use can::{ClipAsk, Count, NoClip, OfferTable, Playable, Stock, fillable, playable};
pub use props::{Bound, Props, Thing};
/// The facts a host answers (`LifeTable::facts` names their keys).
pub use sf_rpg::rules::{FactKey, FactValue};
pub use record::{
    Activity, Alt, Base, BaseAt, BaseData, Do, Effect, EffectData, Entry, Find, LifeTable, Mark, MarkData, Move, MoveEntryData,
    Part, PartData, Parts, PartsData, Role, RoleKind, SLOT_CLIPS, Settle, SettleAlt, SettleData, SpotData, StandSpot, TARGET, slot_clip,
};
pub use run::{
    Cause, Fired, Job, JobEvent, JobId, Leave, Need, Out, Report, Runner, Seen, WantBase, WantRider, Wanted, Why,
};
