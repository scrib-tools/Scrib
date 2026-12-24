//! Morrowind interaction adapter core (`bevyrrowind/docs/specs/interaction-adapter.md`), Bevy-free,
//! on `sf_interaction`:
//!
//! - [`furniture`]: census furniture kinds ([`Kind`], [`classify`]) from record ids and model names.
//! - [`defs`]: [`def_for`], a census kind plus its [`Measured`] shape to an `InteractableDef`
//!   (seats, benches, beds, tables, counters); [`door_def`], a swing door's def.
//! - [`measure`](mod@measure): [`measure()`], a census model's triangles and top to its [`Measured`]
//!   shape (seat front from the backrest, bed head from the boards; the bake calls it, `IN32b2`).
//! - [`light`]: [`light_interactable`], a fire `LIGH` record to its `Light` slot def (snuff,
//!   relight; a carryable keeps "Take"), `IN19c`.
//! - [`breakable`]: [`BreakClasses`] crates, barrels, urns, sacks, pottery and
//!   glass (refusing organic and scripted records), their [`destructible_def`] and the
//!   [`damage_rules`] rows, `IN38a`.
//! - [`debris`]: a breakable base's debris set ([`debris_set`]) and its pieces cut from the bounds'
//!   shell ([`shell_pieces`]), `IN1d1`.
//! - [`material`](mod@material): the eight material tags, their [`MaterialDef`](sf_interaction::MaterialDef)s
//!   ([`material_defs`]: impact noise and reach, how they burn) and a furniture id's material
//!   ([`material::classify`]), `IN41a`.
//! - [`owner`]: a ref's owner and faction to its world change's [`ChangeOwner`](sf_interaction::ChangeOwner)
//!   ([`change_owner`]) and the load-time [`OwnerTable`] of every owned ref, `IN14c`.
//! - [`activation`]: the per-record-class activation table ([`ROWS`]): verb, default action and
//!   Classic behaviour; today's prompts unchanged, unbuilt actions listed but never offered;
//!   [`runs_default`], whether a default handler acts on an approved use's verb.
//! - [`bash`](mod@bash): the host player's blow ([`blow`]: strength, readiness, weapon or fists), the
//!   shell's [`bash_rules`], [`fragile`] contents, [`wear_points`] and the `bash` verb ([`with_bash`],
//!   [`bash_def`]: last on the hold list, only while `locked`), `IN37c1`.
//! - [`data`]: the pack's interaction [`vocabulary`](data::vocabulary) (the offered rows' verbs and
//!   prompts, the code's tags, materials and families) that `sf.interact.*` record files are
//!   validated against, `IN48d`.
//! - [`tunables`]: `mw.rules.interaction.sit`, `.snuff`, `.break` and `.bash` (+ the `break_*` healths and
//!   factors, [`BreakParams`]), the `mw.interact.*` furniture lengths
//!   ([`FurnitureParams`]) and the `mw.interact.measure.*` bake thresholds ([`MeasureParams`]).
//!
//! The bake fills [`Measured`] from the census through [`measure()`] and stores the defs as
//! `mw.interact.defs` (`mw_bake::interact`, `IN32b2`); the game shell indexes the defs and registers the verbs
//! (`IN32c`).

pub mod activation;
pub mod bash;
pub mod break_class;
pub mod breakable;
pub mod data;
pub mod debris;
pub mod defs;
pub mod furniture;
pub mod light;
pub mod material;
pub mod measure;
pub mod owner;
pub mod round;
pub mod tunables;

pub use activation::{
    Availability, Classic, Condition, DefaultAction, ROWS, RecordClass, Row, Switch, offered, primary, rows,
    runs_default,
};
pub use bash::{
    BASH_PRIORITY, BashParams, BlowFacts, HeldWeapon, LOCKED, bash_def, bash_material, bash_rules, bash_verb, blow, fragile,
    wear_points, weapon_kind, with_bash,
};
pub use break_class::{BreakClass, BreakClasses};
pub use breakable::{
    BreakFacts, Breakable, Eligibility, LOOSE_STATE_OWNER, LooseItem, Refusal, Scatter, damage_rules, destructible_def,
    health_loss, kept_count, lost_fraction, scatter, spill_draw, without_disable_calls,
};
pub use debris::{ShellPiece, debris_set, shell_pieces};
pub use round::Prism;
pub use defs::{
    Basis, CLASS_VERB_PRIORITY, Facing, Measured, POSE_VERB_PRIORITY, Shape, USER_NPC, bed_verb, class_verb, def_for, door_def,
};
pub use furniture::{Kind, classify};
pub use light::{LIGHT_INTENSITY, LIGHT_SLOT, LightFacts, TAKE_PRIORITY, light_def, light_interactable};
pub use material::{Burn, Material, MaterialField, MaterialParams, material_defs};
pub use measure::measure;
pub use owner::{OwnerCounts, OwnerRef, OwnerTable, change_owner};
/// The def types [`def_for`] fills (re-exported so the bake needs no `sf_interaction` dependency).
pub use sf_interaction::{InteractableDef, Side, SlotDef, TagId};
pub use tunables::{BreakParams, DebrisParams, FurnitureParams, MeasureParams, ShellMaterial, SpillParams, TUNABLES};

#[cfg(test)]
mod tests_activation;
#[cfg(test)]
mod tests_bash;
#[cfg(test)]
mod tests_breakable;
#[cfg(test)]
mod tests_data;
#[cfg(test)]
mod tests_debris;
#[cfg(test)]
mod tests_defs;
#[cfg(test)]
mod tests_light;
#[cfg(test)]
mod tests_material;
#[cfg(test)]
mod tests_measure;
#[cfg(test)]
mod tests_owner;
#[cfg(test)]
mod tests_round;
