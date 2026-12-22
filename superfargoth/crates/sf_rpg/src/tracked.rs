//! The quest a player follows and what it asks for now (quests.md "Tracked quest"): one per player, presentation only.
//! Gameplay never reads it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::state::WorldRpg;

/// The record kind of [`QuestSteps`].
pub const STEPS_RECORD: &str = "sf.quest.steps";

/// What a player may do about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackCommand {
    Track(RecordId),
    Untrack,
}

/// Which quests the player sees, from the adapter.
pub trait QuestNames {
    /// The quest's name in the list; `None`: it is bookkeeping, never listed. Quests that share a name are one to the
    /// player, finished as soon as any of them is (`OpenMW` `journalviewmodel.cpp`, 4e718b50).
    fn listed_as(&self, quest: &RecordId) -> Option<&str>;
}

/// One player's choice of quest.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerQuests {
    tracked: Option<RecordId>,
    /// The player stopped following: nothing is picked for them until they track a quest again. Nothing tracked
    /// without it means there was no quest to follow yet.
    off: bool,
}

impl PlayerQuests {
    pub fn tracked(&self) -> Option<&RecordId> {
        self.tracked.as_ref()
    }

    /// Whether `quest` is the tracked one, or shares its name.
    pub fn is_tracked(&self, quest: &RecordId, quests: &dyn QuestNames) -> bool {
        self.tracked.as_ref().is_some_and(|own| own == quest || quests.listed_as(quest).is_some_and(|name| quests.listed_as(own) == Some(name)))
    }

    /// Nothing worth saving: never tracked, never turned off.
    pub fn is_default(&self) -> bool {
        self.tracked.is_none() && !self.off
    }

    /// Applies the player's command; `false`: it changed nothing (the quest is finished, unlisted or not in the journal).
    pub fn apply(&mut self, command: TrackCommand, world: &WorldRpg, quests: &dyn QuestNames) -> bool {
        let next = match command {
            TrackCommand::Track(quest) => {
                let open = Open::of(world, quests);
                let Some(name) = open.name(&quest) else { return false };
                let Some(newest) = open.newest(Some(name)) else { return false };
                Self { tracked: Some(newest.clone()), off: false }
            }
            TrackCommand::Untrack => Self { tracked: None, off: true },
        };
        let changed = *self != next;
        *self = next;
        changed
    }

    /// After the world changed: a quest that finished, or left the content, hands over to the unfinished one with the
    /// newest journal entry, and so does having none yet. Of quests that share a name, the one written about last is
    /// tracked. Returns whether the tracked quest changed.
    pub fn follow(&mut self, world: &WorldRpg, quests: &dyn QuestNames) -> bool {
        let next = if self.off {
            None
        } else {
            let open = Open::of(world, quests);
            let own = self.tracked.as_ref().and_then(|q| open.name(q));
            own.and_then(|name| open.newest(Some(name))).or_else(|| open.newest(None)).cloned()
        };
        let changed = self.tracked != next;
        self.tracked = next;
        changed
    }
}

/// Whether [`TrackCommand::Track`] would take `quest`: listed, in the journal and not finished.
pub fn can_track(quest: &RecordId, world: &WorldRpg, quests: &dyn QuestNames) -> bool {
    let open = Open::of(world, quests);
    open.name(quest).is_some_and(|name| open.newest(Some(name)).is_some())
}

/// The listed quests that aren't finished.
struct Open<'a> {
    world: &'a WorldRpg,
    quests: &'a dyn QuestNames,
    finished: BTreeSet<&'a str>,
}

impl<'a> Open<'a> {
    fn of(world: &'a WorldRpg, quests: &'a dyn QuestNames) -> Self {
        let finished = world.quests.iter().filter(|(_, s)| s.finished).filter_map(|(q, _)| quests.listed_as(q)).collect();
        Self { world, quests, finished }
    }

    fn name(&self, quest: &RecordId) -> Option<&'a str> {
        self.quests.listed_as(quest).filter(|name| !self.finished.contains(name))
    }

    /// The quest of the newest journal entry, among those listed as `name` when one is given.
    fn newest(&self, name: Option<&str>) -> Option<&'a RecordId> {
        let mut written = self.world.journal.entries().iter().rev().filter_map(|e| e.quest.as_ref());
        written.find(|q| self.name(q).is_some_and(|n| name.is_none_or(|wanted| n == wanted)))
    }
}

/// What a quest asks for, stage by stage (`sf.quest.steps`, the record's id is the quest's). A quest without one shows
/// its latest journal entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestSteps {
    /// In any order.
    pub steps: Vec<QuestStep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestStep {
    /// The first stage it holds for, until a later step's.
    pub from: i32,
    /// A Fluent key or the words themselves.
    pub text: String,
}

impl QuestSteps {
    /// The step of `stage`: the one with the highest `from` not above it.
    pub fn at(&self, stage: i32) -> Option<&QuestStep> {
        self.steps.iter().filter(|s| s.from <= stage).max_by_key(|s| s.from)
    }
}

/// What to show under a quest's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepText<'a> {
    /// [`QuestStep::text`]: a Fluent key or the words themselves.
    Authored(&'a str),
    /// The latest journal entry, as written.
    Entry(&'a str),
}

/// What `quest` asks for now: its step at the current stage (stages may go down), else its latest journal entry.
pub fn current_step<'a>(world: &'a WorldRpg, quest: &RecordId, steps: Option<&'a QuestSteps>) -> Option<StepText<'a>> {
    let authored = steps.and_then(|s| s.at(world.quests.stage(quest)));
    authored
        .map(|s| StepText::Authored(&s.text))
        .or_else(|| world.journal.last_for_quest(quest).map(|e| StepText::Entry(&e.text)))
}

/// Registers [`STEPS_RECORD`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<QuestSteps>(STEPS_RECORD)
}

#[cfg(test)]
#[path = "tests_tracked.rs"]
mod tests;
