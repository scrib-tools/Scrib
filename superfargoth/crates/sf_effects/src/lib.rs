//! Magic effects, Bevy-free (`docs/specs/effects.md`): content defines effects ([`EffectTable`]
//! of [`EffectDef`]s, each an [`Archetype`] with data), every character holds an [`ActiveSet`] of
//! active sources, and the pure [`apply`] / [`tick`] step turns them into `sf_stats` ops with one
//! [`sf_stats::SourceId`] per effect ([`InstanceId::source_id`]).
//!
//! Canonical technique: spec-then-instance with aggregated modifiers (UE GAS gameplay effects,
//! Creation `MagicEffect`), grouped by source as `OpenMW` `ActiveSpellParams`. The step reads no
//! sheet and writes none: it returns [`EffectOut`] for the host to run through `sf_stats::apply`
//! in the same tick. No clock and no RNG inside (net rule 4): rolls come from the op's
//! [`RollSeed`], the tick and its length from [`EffectCtx`]. No game's effect names live here.
//!
//! Slice E1 (core): the stat archetypes, inflict / end / skip, stacking, events, [`TestRules`].
//! Slice E2 (rules seam): [`EffectRules`] with [`CastModel`], [`LandModel`], [`ItemModel`], and the
//! modern defaults [`StandardEffectRules`] as pure `sf.effects.*` rule functions.
//! Slice E3 (book + casting): [`SpellBook`] and [`SourceTable`], [`apply_book`] with `Cast`,
//! `Learn` / `Forget` / `Select`, cures, powers recharging on [`GameMinutes`], cooldowns, and the
//! `Request` archetype ([`EffectRequest`]). Slice E4 (saves): [`EffectsSave`] with tick rebasing and
//! drift reports, and [`reregister`] for loaded sheets; the Bevy shell is `sf_effects_bevy`.
//! Magic as files (magic.md): tags ([`Tagged`]), `needs` ([`Conditions`]), and spells as sentences of words ([`MagicTables`],
//! [`compile`]); [`Trigger`]s ([`fire`], [`every`]) release one source from another, and
//! [`run_cast`] keeps the time of a cast.
//! What magic does to things and places: [`WorldRules`].
//! Worn items: [`worn_ops`]; casting an item and its charge come later. What moves an item's meters: [`item`].

pub use sf_records::RecordId;

mod active;
mod book;
mod casting;
mod data;
mod def;
mod draft;
mod facts;
pub mod item;
mod op;
pub mod page;
mod rules;
mod save;
mod settings;
mod standard;
mod step;
mod tags;
mod trigger;
mod words;
mod world;
mod worn;

pub use active::{
    ActiveEffect, ActiveSet, ActiveSource, ActorRef, EffectIdAlloc, InstanceFlags, InstanceId, ItemKey,
    MAX_EFFECTS_PER_SOURCE, Phase, SourceClass, SourceRef, StackKey,
};
pub use def::{
    ArgKind, ArgRef, Archetype, CureFilter, EffectDef, EffectFlags, EffectIdx, EffectKey, EffectTable, EffectTableError,
    LayerRule,
    PoolMode, StackPolicy, StatTarget, Tag,
};
pub use book::{BookRejection, GameMinutes, SourceDef, SourceFlags, SourceTable, SourceTableError, SpellBook};
pub use facts::{Body, Conditions, MagicFacts, MagicNamespaces, Party, nobody};
pub use casting::{
    BrokenBy, Breaks, CastClock, CastEnv, CastInput, CastPhase, CastStep, CastSteps, Casting, cast_failed, cast_input, cast_time,
    release_op, run_cast,
};
pub use data::{
    Change, EFFECT_RECORD, EffectData, Learn, MagicIssue, MagicTables, Quantity, SPELL_RECORD, Shape, SpellData, WORD_RECORD, Word,
    WordData, register_kinds,
};
pub use op::{
    Delivery, EffectCtx, EffectEntry, EffectEvent, EffectList, EffectOp, EffectOut, EffectRequest, EndReason, Range,
    Rejection, RequestPhase, RollSeed,
};
pub use rules::{
    CastFailReason, CastModel, CastPlan, CastQuery, EffectRules, ItemModel, ItemQuery, LandModel, ProtectQuery, Protection,
    ResistQuery, RollQuery, TestRules, roll,
};
pub use standard::{
    CastIn, CostConsts, CostEntryIn, ItemCharge, ItemIn, MagnitudeIn, ProtectIn, ResistIn, StandardEffectRules, cast_rule,
    entry_cost, item_charge_rule, magnitude_rule, protect_rule, resist_rule,
};
pub use save::{EffectsLoadReport, EffectsSave, reregister};
pub use step::{EffectEnv, apply, apply_book, refusal, tick};
pub use settings::{
    Limits, TRIGGER_MAX_DEPTH, TRIGGER_MAX_PER_TICK, TUNABLES, TriggerLimits, WORDS_ENABLED, WORDS_MAX, WORDS_MAX_THEN, WORDS_MIN_COST_SHARE,
    WORDS_REPEAT_SHARE, count,
};
pub use tags::{Carried, SILENCED, Tagged};
pub use trigger::{Released, Toward, Trigger, TriggerClock, TriggerEnv, TriggerFact, When, every, fire, refuse_rings};
pub use draft::{Grammar, SpellDraft};
pub use words::{At, SentenceError, Words, compile};
pub use world::{GROUND, GivesOff, Harms, Pulse, REACTION_RECORD, ReactionData, STATE_RECORD, Spills, StateData, THING_RECORD, ThingData, Ticked, WorldRules, WorldStates, pulse_op};
pub use worn::{WornSource, worn_ops};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rules;
#[cfg(test)]
mod tests_book;
#[cfg(test)]
mod tests_save;
#[cfg(test)]
mod tests_worn;
#[cfg(test)]
mod tests_lab;
#[cfg(test)]
mod tests_tags;
#[cfg(test)]
mod tests_casting;
#[cfg(test)]
mod tests_trigger;
#[cfg(test)]
mod tests_words;
#[cfg(test)]
mod tests_world;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_item;
