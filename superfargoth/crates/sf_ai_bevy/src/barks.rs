//! What NPCs say when they notice something (`AI30`; ai.md "Overlays", dialogue-rules.md "Barks"): the AI decides
//! **when** an actor speaks and sends a [`BarkCue`]; `sf_rpg::barks` (in the game's rpg host) picks the line, gates,
//! dedupes and budgets it. One cue per notice, on the fixed tick after discovery ([`AiBarkSystems`]):
//!
//! - **Bark rung** ([`sf_ai::NoticeAct::Bark`]): the concern kind's concept ([`sf_ai::ConcernKindDef::say`], data:
//!   trespass and loitering say `bark.intruder`), else [`NOTICE`]; urgency `Reaction`; the kind's name as
//!   `event.reason`, so a rule pack can answer any kind under the one generic concept.
//! - **Flee rung** ([`Rung::Flee`], whatever act stands in for it until the flee drive, `AI37`): [`FLEE`], urgency
//!   `Alarm` (a call for help; combat's own flee, `AI37`, sends it at `Combat`), the kind as `event.reason`.
//! - Every other rung says nothing here: a glance is silent, a heavy rung speaks through its own directive (`AI22`
//!   confront and report).
//! - **Tier 0** (no body) says nothing: nobody is there to hear it.
//!
//! Greetings are the walkers' greeting machine asking the rpg host for its Hello (`bark.greet`, `MA4c2`/`DQ-25b`),
//! not a cue from here. Combat start ([`ATTACK`]) and combat flight are sent by the combat drive (`AI15`, `AI37`)
//! through [`cue`], the one constructor, when they land.
//!
//! The cue's tick is the dialogue's [`DialogueTick`] when the rpg host runs (its TTL counts in those ticks), else 0.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{ConcernFeeds, NoticeAct, Rung};
use sf_ids::ActorKey;
use sf_records::RecordId;
pub use sf_rpg::barks::{BarkCue, BarkUrgency};
pub use sf_rpg::rules::DialogueTick;
use sf_rpg::rules::{FactValue, event};

use crate::discovery::{AiDiscoverySystems, AiNoticed};
use crate::AiConcernFeeds;

/// The generic concept of a noticed concern whose kind names none (`event.reason` = the kind).
pub const NOTICE: &str = "bark.notice";
/// Running away (dialogue-rules.md "Barks" standard concepts).
pub const FLEE: &str = "bark.flee";
/// Starting a fight (standard concept; sent by the combat drive, `AI15`).
pub const ATTACK: &str = "bark.attack";

/// Being hurt or run into (standard concept; the game's body code sends it for a push).
pub const HIT: &str = "bark.hit";

/// The cue step on `FixedUpdate`, after [`AiDiscoverySystems`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiBarkSystems;

/// A cue from the AI: `speaker` says `concept` at `urgency`, with the concern kind (if any) as `event.reason`.
#[must_use]
pub fn cue(speaker: ActorKey, concept: impl Into<RecordId>, urgency: BarkUrgency, reason: Option<&str>, tick: DialogueTick) -> BarkCue {
    let cue = BarkCue::new(speaker, concept, urgency, tick);
    match reason {
        Some(kind) => cue.with(event::REASON, FactValue::Id(RecordId::new(kind))),
        None => cue,
    }
}

/// The cue of one notice (module docs), or `None` when the notice says nothing.
#[must_use]
pub fn notice_cue(noticed: &AiNoticed, feeds: &ConcernFeeds, tick: DialogueTick) -> Option<BarkCue> {
    noticed.entity?;
    let n = &noticed.noticed;
    let reason = feeds.name(n.kind);
    if n.rung == Rung::Flee {
        return Some(cue(noticed.actor, FLEE, BarkUrgency::Alarm, reason, tick));
    }
    if n.act != NoticeAct::Bark {
        return None;
    }
    let concept = feeds.say(n.kind).cloned().unwrap_or_else(|| RecordId::new(NOTICE));
    Some(cue(noticed.actor, concept, BarkUrgency::Reaction, reason, tick))
}

/// Registers the cue step (called by [`crate::AiConcernPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.add_message::<BarkCue>()
        .configure_sets(FixedUpdate, AiBarkSystems.in_set(crate::AiThinkSystems).after(AiDiscoverySystems))
        .add_systems(FixedUpdate, cue_notices.in_set(AiBarkSystems).in_set(crate::rest::NoticeStage));
}

#[allow(clippy::needless_pass_by_value)]
pub(crate) fn cue_notices(
    mut noticed: MessageReader<AiNoticed>,
    feeds: Res<AiConcernFeeds>,
    tick: Option<Res<DialogueTick>>,
    mut cues: MessageWriter<BarkCue>,
) {
    let now = tick.as_deref().copied().unwrap_or_default();
    for n in noticed.read() {
        if let Some(c) = notice_cue(n, &feeds.table, now) {
            cues.write(c);
        }
    }
}
