//! Bevy-free RPG primitives (`docs/specs/rpg.md`): item stacks and inventories, data-driven
//! equipment, loot lists ([`loot`]), items' meters ([`meter`]), a quest store, each player's tracked quest, the journal and known topics, and the dialogue session state
//! machine. No rules and no content format: filters, text macros, formulas and scripts come
//! from the content pack through the adapter hooks ([`DialogueRules`], [`EquipRules`],
//! [`LinkRules`], [`service::ServiceRules`]). Everything saved or sent is plain serde data keyed by
//! stable ids.

pub mod barks;
pub mod chargen;
pub mod checks;
mod dialogue;
mod equip;
pub mod exchange;
mod ids;
pub mod interrupt;
mod item;
pub mod level_up;
pub mod look;
mod link;
pub mod loot;
pub mod meter;
pub mod options;
pub mod recall;
mod quest;
pub mod replies;
pub mod rest;
pub mod rules;
pub mod service;
mod state;
pub mod talk;
pub mod tracked;
pub mod visitors;
pub mod walk;

pub use dialogue::{
    Choice, ConversationCtx, Conversations, Deadline, DialogueDb, DialogueError, DialogueOutput, DialogueRules,
    DialogueSession, LEAVE_RANGE_M, OptionPicked, SessionState, ShownLine, TopicEntry, TopicKind,
};
pub use equip::{EquipChange, EquipPlacement, EquipRules, Loadout, MAX_SLOTS, SlotId, SlotTable, SlotTableError};
pub use ids::{ActorKey, Holder, MAX_PLAYERS, PlayerId, PlayerKey};
pub use item::{AttrValue, Attrs, Inventory, InventoryError, ItemStack, StackId};
pub use link::{LinkError, LinkRules, TopicLinker, TopicSpan};
pub use quest::{
    EntryDraft, GameTime, HeardLine, Journal, JournalEntry, KnownTopic, QuestChange, QuestLog, QuestState, StageFlags,
    Topics,
};
pub use sf_records::RecordId;
pub use walk::{SessionMode, WalkState};
pub use state::{CharacterRpg, RpgCommand, RpgError, RpgEvent, WorldRpg};

/// Every tunable this crate declares (tunables spec "Compile time"): the game catalog lists it and
/// the dialogue host registers it.
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &barks::RANGE_M,
    &barks::OCCLUDED_MUL,
    &barks::MAX_CONCURRENT,
    &barks::SPEAKER_GAP_S,
    &barks::CONCEPT_GAP_S,
    &barks::DEDUPE_RADIUS_M,
    &barks::PREEMPT,
    &barks::CUE_TTL_S,
    &barks::TICK_BUDGET_MS,
    &barks::MAX_QUERIES_PER_TICK,
    &LEAVE_RANGE_M,
    &exchange::MAX_CONCURRENT,
    &exchange::RUN_RANGE_M,
    &exchange::HEAR_M,
    &exchange::OCCLUDED_MUL,
    &exchange::APART_M,
    &exchange::CUE_TTL_S,
    &exchange::WAIT_S,
    &exchange::LINE_GAP_S,
    &exchange::MAX_LINES,
    &exchange::READ_CPS,
    &exchange::READ_BASE_S,
    &exchange::MIN_LINE_S,
    &exchange::MAX_LINE_S,
    &exchange::MAX_QUERIES_PER_TICK,
    &exchange::TICK_BUDGET_MS,
    &interrupt::COMBAT_RADIUS_M,
    &interrupt::RESUME_WINDOW_S,
    &interrupt::RESUME_HISTORY_LINES,
    &options::MAX,
    &options::PASSIVE_MAX,
    &recall::ON,
    &recall::GAP_S,
    &recall::MAX_CANDIDATES,
    &replies::MAX,
    &replies::WINDOW_S,
    &replies::GAP_S,
    &replies::LEAVE_M,
    &rules::RECENCY_WINDOW_S,
    &rules::MAX_ENTRIES,
    &rules::PER_SPEAKER,
    &walk::PAUSE_M,
    &walk::RESUME_M,
    &walk::END_M,
    &walk::PAUSE_TIMEOUT_S,
    &walk::LINE_GAP_S,
    &walk::RESUME_DELAY_S,
];

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_service;
#[cfg(test)]
mod tests_interrupt;
#[cfg(test)]
mod tests_deadline;
#[cfg(test)]
mod tests_replies;
#[cfg(test)]
mod tests_options;
#[cfg(test)]
mod tests_checks;
#[cfg(test)]
mod tests_outcomes;
#[cfg(test)]
mod tests_look;
#[cfg(test)]
mod tests_loot;
#[cfg(test)]
mod tests_visitors;
#[cfg(test)]
mod tests_meter;
#[cfg(test)]
mod tests_exchange;
#[cfg(test)]
mod tests_walking;
#[cfg(test)]
mod tests_recall;
#[cfg(test)]
mod tests_recall_flow;
