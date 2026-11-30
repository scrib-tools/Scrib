//! Bevy-free RPG primitives (`docs/specs/rpg.md`): item stacks and inventories, data-driven
//! equipment, a quest store, the journal and known topics, and the dialogue session state
//! machine. No rules and no content format: filters, text macros, formulas and scripts come
//! from the content pack through the adapter hooks ([`DialogueRules`], [`EquipRules`],
//! [`LinkRules`], [`service::ServiceRules`]). Everything saved or sent is plain serde data keyed by
//! stable ids.

pub mod barks;
pub mod checks;
mod dialogue;
mod equip;
pub mod exchange;
mod ids;
pub mod interrupt;
mod item;
pub mod look;
mod link;
pub mod options;
pub mod recall;
mod quest;
pub mod replies;
pub mod rules;
pub mod service;
mod state;
pub mod talk;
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
mod tests_exchange;
#[cfg(test)]
mod tests_walking;
#[cfg(test)]
mod tests_recall;
#[cfg(test)]
mod tests_recall_flow;
