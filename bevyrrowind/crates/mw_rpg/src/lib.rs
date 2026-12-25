//! Morrowind RPG adapter (`docs/specs/rpg-adapter.md`): builds `sf_rpg`'s dialogue
//! database and the journal table from DIAL/INFO records, evaluates INFO filters and text
//! macros ([`MwDialogueRules`] over a host [`MwView`]), runs result scripts ([`ResultRunner`],
//! the game's [`MwResults`] over a host [`MwWorld`]) and defines Morrowind's equipment slots
//! ([`MwEquipRules`]). The PC stat filter functions read the host's sheets ([`MwSheets`]).

mod activation;
/// The game API scripts run against (scripting-adapter.md "The game API").
pub mod api;
mod barter;
pub mod checks;
/// Morrowind's calendar globals from the game clock ([`calendar::globals`], clock.md C3).
pub mod calendar;
mod db;
mod disposition;
mod equip;
mod filter;
mod levelled;
pub mod look;
mod persuasion;
pub mod questions;
pub mod replies;
mod result;
mod rule_dialogue;
mod rules;
mod runner;
mod script_ai;
mod script_host;
pub mod script_pose;
mod script_stats;
mod repair;
pub mod self_repair;
mod services;
mod souls;
mod spell_sale;
mod state;
mod stats;
mod text;
pub mod travel;
mod training;

pub use barter::{
    ALL_ITEMS, ATTR_CHARGE, ATTR_HEALTH, ATTR_RESTOCK, BarterOptions, BoundItems, GOLD_IDS, MwItemClass, MwService, MwServiceRules,
    MwTradeHost, ProviderFacts, SERVICE_REFUSAL_TOPIC, StolenSale, StolenVet, TradeItem, can_sell, fence_keys, gold_as_001, is_gold,
    is_restocking, item_health, mercantile_use, provider_facts, record_entry_stack, trade_item,
};
pub use db::{
    DialogueLoadError, INFO_REFUSAL, JournalStage, LINK_RULES, MwDialogue, MwJournalDb, MwQuest, response_id,
};
pub use disposition::{
    DispositionExtras, DispositionInput, PlayerFaction, PlayerStanding, derived_disposition, derived_disposition_unclamped,
    disposition_input, faction_reaction, faction_standing, player_standing,
};
pub use equip::{
    MwEquipKind, MwEquipRules, MwSlot, SLOT_NAMES, clothing_value, give_outfit, record_outfit, slot_table, worn_items,
};
pub use filter::{ActorFacts, MwDialogueRules, MwView, SAY_CHOICE, rank_name};
pub use levelled::{LevelledRoll, initial_items, levelled_creature, levelled_item};
pub use look::MwLookRules;
pub use persuasion::{
    AiNudge, MwPersuasionRules, PersuaderStats, PersuasionInput, PersuasionKind, PersuasionOutcome, PersuasionRatings,
    PersuasionSession, persuader_stats, persuasion_ai_ops, persuasion_change, persuasion_input, persuasion_odds,
    persuasion_ratings, persuasion_roll, session_perm_change, speechcraft_use,
};
pub use rule_dialogue::MwRuleDialogue;
pub use rules::{
    CompileStats, MwFacts, MwKey, MwRules, PackRuleError, SERVICE_REFUSAL_CONCEPT, VOICE_CONCEPTS, voice_concept,
};
pub use result::{ResultCall, ResultEffect, ResultError, ResultRunner, Target};
pub use activation::{ActivationFlags, UseRule, UseVerb};
pub use questions::{AnswerRule, Asker, Question, ScriptQuestions, UnreadAnswer};
pub use api::{Checkpoint, CrimeCall, GameOp, GameRun, GameView, MwWorld, ScriptVar};
pub use runner::{MwResultRunner, MwResults, ResultReport, ResultState, WorldEnv};
pub use script_ai::{AiPush, MwAi, NoAi};
pub use script_pose::ScriptPose;
pub use script_host::{ScriptHost, ScriptReport, ScriptReports};
pub use services::{
    BarterPriceIn, BarterTerms, EffectiveValueIn, FollowerPricing, HaggleIn, HaggleOut, PartyTerms, RULE_BARTER_HAGGLE,
    RULE_BARTER_PRICE, RULE_IDS, RULE_REPAIR_PRICE, RULE_SPELL_PRICE, RULE_TRAINING, RULE_TRAVEL, RepairPriceIn,
    SpellPriceIn, TrainingIn, TrainingOut, TrainingRefusal, TravelIn, TravelOut, barter_haggle, barter_offer,
    barter_price, effective_value, repair_price, spell_price, training_price, travel_price,
};
pub use state::NpcStates;
pub use checks::{DialoguePack, MwSkillCheckRules};
pub use stats::{MwSheets, NoSheets, player_rank, sheet_function, stat_function};
pub use repair::{Damaged, damaged, repair_entries, repair_entry, repair_purchase};
pub use spell_sale::{SpellSale, spell_effects_label, spell_entries, spell_purchase};
pub use training::{
    Calendar, TRAINER_SKILLS, TRAINING_HOURS, TrainingOptions, TrainingSheets, advance_calendar, days_per_month,
    refusal_label, skill_entry, trainer_skills, training_entries, training_purchase,
};
pub use souls::{ATTR_SOUL, SOUL_GEMS, SoulGems, gem_capacity, gem_family, register_kinds as register_soul_kinds, soul_of, soul_size, spend_gem, trap_soul};
pub use text::{GlobalNumber, Macro, MacroSource, expand, format_global};
/// Script variable types ([`ScriptVar`]), from `mw_script`.
pub use mw_script::ast::VarType;

#[cfg(test)]
mod api_tests;
#[cfg(test)]
mod tests_activation;
#[cfg(test)]
mod runner_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_barter;
#[cfg(test)]
mod tests_calendar;
#[cfg(test)]
mod tests_crime_install;
#[cfg(test)]
mod tests_disposition;
#[cfg(test)]
mod tests_levelled;
#[cfg(test)]
mod tests_script_host;
#[cfg(test)]
mod tests_script_stats;
#[cfg(test)]
mod tests_script_ai;
#[cfg(test)]
mod tests_repair;
#[cfg(test)]
mod tests_self_repair;
#[cfg(test)]
mod tests_services;
#[cfg(test)]
mod tests_spell_sale;
#[cfg(test)]
mod tests_stats;
#[cfg(test)]
mod tests_training;
#[cfg(test)]
mod tests_rules;
#[cfg(test)]
mod tests_replies;
#[cfg(test)]
mod tests_checks;
