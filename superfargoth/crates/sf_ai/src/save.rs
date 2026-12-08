//! The `sf/ai` save section (ai.md "Saves", save.md "What is saved", slice AI5): the shape, its
//! key and schema version, and the checks a loaded section must pass. Bevy-free and
//! save-agnostic like every owner crate: `sf_save_bevy::sections::ai` registers it and the shell
//! (`sf_ai_bevy`) supplies the accessors.
//!
//! **One world section, not per-placement overlay blobs.** The host keeps every actor's AI state
//! in one store keyed by [`ActorKey`], whether or not the actor's body is streamed in: tier 0
//! simulates every actor in every worldspace (ai.md "Tiers and budget"), so a stack never unloads
//! and streaming never holds a second copy (the thing save.md's "One path for unload and save"
//! guards against). The section snapshots that store at a tick boundary. Actors whose content is
//! missing (a removed mod) stay in the store and in the section untouched (save.md "Mod-list
//! changes"). Why not overlay blobs (`ai` owner in `PlacementOverlay`): a frozen blob is not
//! advanced by tier 0, and the overlay's one-version-per-owner table refuses older blobs until
//! overlay v2 can migrate them (save.md "As built", C7), while this section changes version often.
//!
//! **What is saved** (what can't be re-derived; Bethesda saves runtime package overrides and
//! package data as change-form deltas, `OpenMW` saves each package's parameters and remaining
//! duration): per actor, the directive stack as a [`SavedStack`] (entries with served minutes,
//! the never-reused id sequence, the stack's clock, the serving mode) and, for an actor at tier 0,
//! its [`LogicalState`] with its due instant as a [`SavedLogical`] (v2, `MA22b`: where it walks,
//! how far, until when; tier 0 is the only record of where a bodiless actor is).
//! Either may be absent (a tier-0 state whose stack is not built yet; a body with no tier-0
//! state). Later slices add the schedule cursor, activity claim and running drive to
//! [`ActorSave`] by version steps (frozen types in [`legacy`]). **Not saved**, rebuilt on load:
//! plans, traces, awareness, path requests, [`DirectiveDone`](crate::DirectiveDone) events (a
//! consumer polls [`DirectiveStack::status`], which answers from the saved id sequence; `OpenMW`
//! does not save its `mDone` flag either), and anything a record can rebuild.
//!
//! **Clock:** a stack ignores clock readings older than its own (`DirectiveStack::advance`), so
//! its timers would freeze after a load that put the host clock behind it. Stacks are only ever
//! advanced with the host's logical clock, and `sf/clock` is snapshotted at the same tick
//! boundary, so a load restores both consistently; whoever converts the host clock to
//! [`GameTime`](crate::GameTime) must round down (ai-as-built.md "AI5").

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use sf_ids::ActorKey;

use sf_ids::GameInstant;

use crate::combat::Hostilities;
use crate::directive::{DirectiveStack, SavedStack, StackError};
use crate::logical::LogicalState;

/// Section key (owner `sf`, ai.md "Saves").
pub const AI_SECTION: &str = "sf/ai";
/// Schema version of [`AI_SECTION`]. A shape or meaning change bumps it, freezes the old types
/// in [`legacy`] and adds a typed step (save.md "Versioning and migration").
///
/// v2 (`MA22b`): [`ActorSave`] carries the tier-0 state; v1 is frozen in [`legacy::v1`].
/// v3 (`AI14b`): [`DirectiveKind`](crate::DirectiveKind) gains `UseNear` (appended: v2 bytes decode
/// unchanged, so the step only retypes; the bump makes an older build refuse a v3 save as too new
/// instead of failing on an unknown variant); v2's directive types are frozen in [`legacy::v2`].
/// v4 (`AI27a`): [`DirectiveSource`](crate::DirectiveSource) gains `Ambient` (appended, same
/// reasoning); v3's source and the types holding it are frozen in [`legacy::v3`].
/// v5 (`AI20b`): [`DirectiveSource`](crate::DirectiveSource) gains `Reaction` and
/// [`DirectiveKind`](crate::DirectiveKind) gains `Investigate` (both appended, same reasoning); v4's
/// source, kind and the types holding them are frozen in [`legacy::v4`].
/// v6 (`AI15a`): [`ActorSave`] carries the actor's [`Hostilities`] (who it fights and why); v5's
/// `AiSave` and `ActorSave` are frozen in [`legacy::v5`] (a v5 save loads with no hostilities).
/// v7 (LF-3): [`DirectiveKind`](crate::DirectiveKind) gains `Do` (appended, same reasoning as v3); v6's kind and the types
/// holding it are frozen in [`legacy::v6`].
pub const AI_VERSION: u32 = 7;

/// The stored form of `sf/ai`: every actor the host holds AI state for, by stable key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AiSave {
    pub actors: BTreeMap<ActorKey, ActorSave>,
}

/// A loaded section's live stacks and tier-0 states, each in key order ([`AiSave::into_parts`]).
pub type AiParts = (Vec<DirectiveStack>, Vec<(ActorKey, SavedLogical)>);

/// One actor's saved AI state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActorSave {
    /// Its directive stack (`None`: a tier-0 state whose stack the host had not built yet).
    pub directives: Option<SavedStack>,
    /// Its tier-0 state (`None`: not at tier 0; its body is streamed in, or it has none yet).
    pub logical: Option<SavedLogical>,
    /// Who it is hostile to (v6, `AI15a`; `None`: no one).
    pub combat: Option<Hostilities>,
}

/// A tier-0 state as the host's store holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLogical {
    pub state: LogicalState,
    /// When the store steps it next: its `until`, or earlier when the host woke it (a push or a
    /// cancel since its last step) or it serves nothing yet; `None` when nothing is due. Saved as
    /// is so a load steps the same actors at the same instants, in the same order.
    pub due: Option<GameInstant>,
}

/// A saved stack that breaks the stack's invariants (corrupt or forged data).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiSaveError {
    pub actor: ActorKey,
    pub error: StackError,
}

impl fmt::Display for AiSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "actor {:032x}: {}", self.actor.0, self.error)
    }
}

impl std::error::Error for AiSaveError {}

impl AiSave {
    /// The save form of `stacks` (keyed by their actors), no tier-0 states.
    pub fn from_stacks<'a>(stacks: impl IntoIterator<Item = &'a DirectiveStack>) -> Self {
        Self::from_parts(stacks, std::iter::empty())
    }

    /// The save form of `stacks` and the tier-0 `states` (by actor; a key may be in either or
    /// both).
    pub fn from_parts<'a>(
        stacks: impl IntoIterator<Item = &'a DirectiveStack>,
        states: impl IntoIterator<Item = (ActorKey, SavedLogical)>,
    ) -> Self {
        let mut actors: BTreeMap<ActorKey, ActorSave> = stacks
            .into_iter()
            .map(|s| (s.actor(), ActorSave { directives: Some(s.to_saved()), logical: None, combat: None }))
            .collect();
        for (actor, state) in states {
            actors.entry(actor).or_insert(ActorSave { directives: None, logical: None, combat: None }).logical = Some(state);
        }
        Self { actors }
    }

    /// Adds each actor's hostilities (`AI15a`); an empty list is not stored.
    #[must_use]
    pub fn with_combat(mut self, combat: impl IntoIterator<Item = (ActorKey, Hostilities)>) -> Self {
        for (actor, h) in combat {
            if !h.is_empty() {
                self.actors.entry(actor).or_insert(ActorSave { directives: None, logical: None, combat: None }).combat = Some(h);
            }
        }
        self
    }

    /// Every actor's saved hostilities, in key order.
    pub fn combat(&self) -> impl Iterator<Item = (ActorKey, &Hostilities)> {
        self.actors.iter().filter_map(|(k, a)| a.combat.as_ref().map(|h| (*k, h)))
    }

    /// Refuses a section whose stacks break their invariants, naming the first such actor. Run
    /// before anything is applied (`SaveSection::check`). A tier-0 state needs no check: any
    /// value is one the host can step (a missing route end or placement holds the actor).
    pub fn check(&self) -> Result<(), AiSaveError> {
        for (actor, a) in &self.actors {
            if let Some(d) = &a.directives {
                d.check().map_err(|error| AiSaveError { actor: *actor, error })?;
            }
        }
        Ok(())
    }

    /// The live stacks, in key order (tier-0 states dropped). Fails like [`check`](Self::check).
    pub fn into_stacks(self) -> Result<Vec<DirectiveStack>, AiSaveError> {
        self.into_parts().map(|(stacks, _)| stacks)
    }

    /// The live stacks and the tier-0 states, each in key order. Fails like [`check`](Self::check).
    pub fn into_parts(self) -> Result<AiParts, AiSaveError> {
        let mut stacks = Vec::new();
        let mut states = Vec::new();
        for (actor, a) in self.actors {
            if let Some(d) = a.directives {
                stacks.push(DirectiveStack::from_saved(actor, d).map_err(|error| AiSaveError { actor, error })?);
            }
            if let Some(l) = a.logical {
                states.push((actor, l));
            }
        }
        Ok((stacks, states))
    }
}

/// Frozen older `sf/ai` shapes, one module per version, each with its step to the next
/// (`sf_save_bevy::sections::ai` registers the steps).
pub mod legacy {
    /// `sf.ai.v1` (AI5 until `MA22b`): stacks only, no tier-0 states.
    pub mod v1 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::ActorKey;

        use super::v2::SavedStack;

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct AiSave {
            pub actors: BTreeMap<ActorKey, ActorSave>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct ActorSave {
            pub directives: SavedStack,
        }

        impl AiSave {
            /// v1 -> v2: every stack kept, no tier-0 states (the host rebuilds them as any load
            /// did before v2).
            pub fn migrate(self) -> super::v2::AiSave {
                let actors = self
                    .actors
                    .into_iter()
                    .map(|(k, a)| (k, super::v2::ActorSave { directives: Some(a.directives), logical: None }))
                    .collect();
                super::v2::AiSave { actors }
            }
        }
    }

    /// `sf.ai.v2` (`MA22b` until `AI14b`): the directive kinds before `UseNear`. Sources are v3's
    /// frozen ones; the other types the bump did not change (limits, serving, tier-0 states) are
    /// the live ones.
    pub mod v2 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::ActorKey;
        use sf_records::RecordId;
        use sf_rpg::GameTime;
        use sf_world::{Location, PlacementId};

        use super::v3::{self, DirectiveSource};
        use super::v4;
        use crate::directive::{Limit, Serving};
        use crate::ids::DirectiveId;
        use crate::save::SavedLogical;

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub enum DirectiveKind {
            StayNear { home: Location, radius: f32 },
            GoTo(Location),
            Follow(ActorKey),
            Escort { who: ActorKey, to: Location },
            Use(PlacementId),
            Fight(ActorKey),
            Custom(RecordId),
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct DirectiveSpec {
            pub kind: DirectiveKind,
            pub source: DirectiveSource,
            pub priority: u8,
            pub repeat: bool,
            pub limit: Option<Limit>,
            pub origin: Option<RecordId>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct Directive {
            pub id: DirectiveId,
            pub spec: DirectiveSpec,
            pub served: u32,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct SavedStack {
            pub entries: Vec<Directive>,
            pub next_id: u32,
            pub clock: GameTime,
            pub serving: Serving,
        }

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct AiSave {
            pub actors: BTreeMap<ActorKey, ActorSave>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct ActorSave {
            pub directives: Option<SavedStack>,
            pub logical: Option<SavedLogical>,
        }

        impl From<DirectiveKind> for v4::DirectiveKind {
            fn from(k: DirectiveKind) -> Self {
                match k {
                    DirectiveKind::StayNear { home, radius } => Self::StayNear { home, radius },
                    DirectiveKind::GoTo(to) => Self::GoTo(to),
                    DirectiveKind::Follow(who) => Self::Follow(who),
                    DirectiveKind::Escort { who, to } => Self::Escort { who, to },
                    DirectiveKind::Use(id) => Self::Use(id),
                    DirectiveKind::Fight(who) => Self::Fight(who),
                    DirectiveKind::Custom(id) => Self::Custom(id),
                }
            }
        }

        impl From<SavedStack> for v3::SavedStack {
            fn from(s: SavedStack) -> Self {
                let entries = s
                    .entries
                    .into_iter()
                    .map(|d| v3::Directive {
                        id: d.id,
                        spec: v3::DirectiveSpec {
                            kind: d.spec.kind.into(),
                            source: d.spec.source,
                            priority: d.spec.priority,
                            repeat: d.spec.repeat,
                            limit: d.spec.limit,
                            origin: d.spec.origin,
                        },
                        served: d.served,
                    })
                    .collect();
                Self { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
            }
        }

        impl AiSave {
            /// v2 -> v3: every stack and tier-0 state kept (each kind maps to its own).
            pub fn migrate(self) -> v3::AiSave {
                let actors = self
                    .actors
                    .into_iter()
                    .map(|(k, a)| (k, v3::ActorSave { directives: a.directives.map(Into::into), logical: a.logical }))
                    .collect();
                v3::AiSave { actors }
            }
        }
    }

    /// `sf.ai.v3` (`AI14b` until `AI27a`): the directive sources before `Ambient`. Kinds are v4's
    /// frozen ones; the other types the bump did not change (limits, serving, tier-0 states) are the live ones.
    pub mod v3 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::ActorKey;
        use sf_records::RecordId;
        use sf_rpg::GameTime;

        use super::v4::{self, DirectiveKind};
        use crate::directive::{Limit, Serving};
        use crate::ids::DirectiveId;
        use crate::save::SavedLogical;

        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum DirectiveSource {
            Record,
            Schedule,
            Memory,
            Script,
            Quest,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct DirectiveSpec {
            pub kind: DirectiveKind,
            pub source: DirectiveSource,
            pub priority: u8,
            pub repeat: bool,
            pub limit: Option<Limit>,
            pub origin: Option<RecordId>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct Directive {
            pub id: DirectiveId,
            pub spec: DirectiveSpec,
            pub served: u32,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct SavedStack {
            pub entries: Vec<Directive>,
            pub next_id: u32,
            pub clock: GameTime,
            pub serving: Serving,
        }

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct AiSave {
            pub actors: BTreeMap<ActorKey, ActorSave>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct ActorSave {
            pub directives: Option<SavedStack>,
            pub logical: Option<SavedLogical>,
        }

        impl From<DirectiveSource> for v4::DirectiveSource {
            fn from(s: DirectiveSource) -> Self {
                match s {
                    DirectiveSource::Record => Self::Record,
                    DirectiveSource::Schedule => Self::Schedule,
                    DirectiveSource::Memory => Self::Memory,
                    DirectiveSource::Script => Self::Script,
                    DirectiveSource::Quest => Self::Quest,
                }
            }
        }

        impl From<SavedStack> for v4::SavedStack {
            fn from(s: SavedStack) -> Self {
                let entries = s
                    .entries
                    .into_iter()
                    .map(|d| v4::Directive {
                        id: d.id,
                        spec: v4::DirectiveSpec {
                            kind: d.spec.kind,
                            source: d.spec.source.into(),
                            priority: d.spec.priority,
                            repeat: d.spec.repeat,
                            limit: d.spec.limit,
                            origin: d.spec.origin,
                        },
                        served: d.served,
                    })
                    .collect();
                Self { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
            }
        }

        impl AiSave {
            /// v3 -> v4: every stack and tier-0 state kept (each source maps to its own).
            pub fn migrate(self) -> v4::AiSave {
                let actors = self
                    .actors
                    .into_iter()
                    .map(|(k, a)| (k, v4::ActorSave { directives: a.directives.map(Into::into), logical: a.logical }))
                    .collect();
                v4::AiSave { actors }
            }
        }
    }

    /// `sf.ai.v4` (`AI27a` until `AI20b`): the directive sources before `Reaction` and the kinds before
    /// `Investigate`. The types the bump did not change (slot wants, limits, serving, tier-0 states) are the
    /// live ones.
    pub mod v4 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::ActorKey;
        use sf_records::RecordId;
        use sf_rpg::GameTime;
        use sf_world::{Location, PlacementId};

        use super::v6;
        use crate::directive::{self, Limit, Serving, SlotWant};
        use crate::ids::DirectiveId;
        use crate::save::SavedLogical;

        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum DirectiveSource {
            Record,
            Schedule,
            Memory,
            Script,
            Quest,
            Ambient,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub enum DirectiveKind {
            StayNear { home: Location, radius: f32 },
            GoTo(Location),
            Follow(ActorKey),
            Escort { who: ActorKey, to: Location },
            Use(PlacementId),
            Fight(ActorKey),
            Custom(RecordId),
            UseNear { place: Location, radius: f32, want: SlotWant },
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct DirectiveSpec {
            pub kind: DirectiveKind,
            pub source: DirectiveSource,
            pub priority: u8,
            pub repeat: bool,
            pub limit: Option<Limit>,
            pub origin: Option<RecordId>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct Directive {
            pub id: DirectiveId,
            pub spec: DirectiveSpec,
            pub served: u32,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct SavedStack {
            pub entries: Vec<Directive>,
            pub next_id: u32,
            pub clock: GameTime,
            pub serving: Serving,
        }

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct AiSave {
            pub actors: BTreeMap<ActorKey, ActorSave>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct ActorSave {
            pub directives: Option<SavedStack>,
            pub logical: Option<SavedLogical>,
        }

        impl From<DirectiveSource> for directive::DirectiveSource {
            fn from(s: DirectiveSource) -> Self {
                match s {
                    DirectiveSource::Record => Self::Record,
                    DirectiveSource::Schedule => Self::Schedule,
                    DirectiveSource::Memory => Self::Memory,
                    DirectiveSource::Script => Self::Script,
                    DirectiveSource::Quest => Self::Quest,
                    DirectiveSource::Ambient => Self::Ambient,
                }
            }
        }

        impl From<DirectiveKind> for v6::DirectiveKind {
            fn from(k: DirectiveKind) -> Self {
                match k {
                    DirectiveKind::StayNear { home, radius } => Self::StayNear { home, radius },
                    DirectiveKind::GoTo(to) => Self::GoTo(to),
                    DirectiveKind::Follow(who) => Self::Follow(who),
                    DirectiveKind::Escort { who, to } => Self::Escort { who, to },
                    DirectiveKind::Use(id) => Self::Use(id),
                    DirectiveKind::Fight(who) => Self::Fight(who),
                    DirectiveKind::Custom(id) => Self::Custom(id),
                    DirectiveKind::UseNear { place, radius, want } => Self::UseNear { place, radius, want },
                }
            }
        }

        impl From<SavedStack> for v6::SavedStack {
            fn from(s: SavedStack) -> Self {
                let entries = s
                    .entries
                    .into_iter()
                    .map(|d| v6::Directive {
                        id: d.id,
                        spec: v6::DirectiveSpec {
                            kind: d.spec.kind.into(),
                            source: d.spec.source.into(),
                            priority: d.spec.priority,
                            repeat: d.spec.repeat,
                            limit: d.spec.limit,
                            origin: d.spec.origin,
                        },
                        served: d.served,
                    })
                    .collect();
                Self { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
            }
        }

        impl AiSave {
            /// v4 -> v5: every stack and tier-0 state kept (each source and kind maps to its own).
            pub fn migrate(self) -> super::v5::AiSave {
                let actors = self
                    .actors
                    .into_iter()
                    .map(|(k, a)| (k, super::v5::ActorSave { directives: a.directives.map(Into::into), logical: a.logical }))
                    .collect();
                super::v5::AiSave { actors }
            }
        }
    }

    /// `sf.ai.v5` (`AI20b` until `AI15a`): no hostilities; its stacks are v6's, its tier-0 states today's.
    pub mod v5 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::ActorKey;

        use super::v6::{self, SavedStack};
        use crate::save::SavedLogical;

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct AiSave {
            pub actors: BTreeMap<ActorKey, ActorSave>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct ActorSave {
            pub directives: Option<SavedStack>,
            pub logical: Option<SavedLogical>,
        }

        impl AiSave {
            /// v5 -> v6: every stack and tier-0 state kept, no one hostile.
            pub fn migrate(self) -> v6::AiSave {
                let actors = self
                    .actors
                    .into_iter()
                    .map(|(k, a)| (k, v6::ActorSave { directives: a.directives, logical: a.logical, combat: None }))
                    .collect();
                v6::AiSave { actors }
            }
        }
    }

    /// `sf.ai.v6` (`AI15a` until LF-3): the directive kinds before `Do`. The types the bump did not change (sources, slot
    /// wants, limits, serving, tier-0 states, hostilities) are the live ones.
    pub mod v6 {
        use std::collections::BTreeMap;

        use serde::{Deserialize, Serialize};
        use sf_ids::ActorKey;
        use sf_records::RecordId;
        use sf_rpg::GameTime;
        use sf_world::{Location, PlacementId};

        use crate::combat::Hostilities;
        use crate::directive::{self, DirectiveSource, Limit, Serving, SlotWant};
        use crate::ids::DirectiveId;
        use crate::save::SavedLogical;

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub enum DirectiveKind {
            StayNear { home: Location, radius: f32 },
            GoTo(Location),
            Follow(ActorKey),
            Escort { who: ActorKey, to: Location },
            Use(PlacementId),
            Fight(ActorKey),
            Custom(RecordId),
            UseNear { place: Location, radius: f32, want: SlotWant },
            Investigate(Location),
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct DirectiveSpec {
            pub kind: DirectiveKind,
            pub source: DirectiveSource,
            pub priority: u8,
            pub repeat: bool,
            pub limit: Option<Limit>,
            pub origin: Option<RecordId>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct Directive {
            pub id: DirectiveId,
            pub spec: DirectiveSpec,
            pub served: u32,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct SavedStack {
            pub entries: Vec<Directive>,
            pub next_id: u32,
            pub clock: GameTime,
            pub serving: Serving,
        }

        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct AiSave {
            pub actors: BTreeMap<ActorKey, ActorSave>,
        }

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct ActorSave {
            pub directives: Option<SavedStack>,
            pub logical: Option<SavedLogical>,
            pub combat: Option<Hostilities>,
        }

        impl From<DirectiveKind> for directive::DirectiveKind {
            fn from(k: DirectiveKind) -> Self {
                match k {
                    DirectiveKind::StayNear { home, radius } => Self::StayNear { home, radius },
                    DirectiveKind::GoTo(to) => Self::GoTo(to),
                    DirectiveKind::Follow(who) => Self::Follow(who),
                    DirectiveKind::Escort { who, to } => Self::Escort { who, to },
                    DirectiveKind::Use(id) => Self::Use(id),
                    DirectiveKind::Fight(who) => Self::Fight(who),
                    DirectiveKind::Custom(id) => Self::Custom(id),
                    DirectiveKind::UseNear { place, radius, want } => Self::UseNear { place, radius, want },
                    DirectiveKind::Investigate(at) => Self::Investigate(at),
                }
            }
        }

        impl From<SavedStack> for directive::SavedStack {
            fn from(s: SavedStack) -> Self {
                let entries = s
                    .entries
                    .into_iter()
                    .map(|d| directive::Directive {
                        id: d.id,
                        spec: directive::DirectiveSpec {
                            kind: d.spec.kind.into(),
                            source: d.spec.source,
                            priority: d.spec.priority,
                            repeat: d.spec.repeat,
                            limit: d.spec.limit,
                            origin: d.spec.origin,
                        },
                        served: d.served,
                    })
                    .collect();
                Self { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
            }
        }

        impl AiSave {
            /// v6 -> v7: everything kept (each kind maps to its own).
            pub fn migrate(self) -> crate::save::AiSave {
                let actors = self
                    .actors
                    .into_iter()
                    .map(|(k, a)| (k, crate::save::ActorSave { directives: a.directives.map(Into::into), logical: a.logical, combat: a.combat }))
                    .collect();
                crate::save::AiSave { actors }
            }
        }
    }
}
