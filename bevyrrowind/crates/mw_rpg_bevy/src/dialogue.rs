//! Dialogue and the journal in the game (ROADMAP 2.4 / 2.2): the stock `sf_ui_screens` dialogue
//! window and journal, driven by `mw_rpg` sessions and the result runner.
//!
//! - [`Rpg`] (Bevy-free core, a resource): the game's `MwView` + `MwWorld` over the live state
//!   (actors met, player facts, globals, locals, journal), conversations ([`Talk`]) and the
//!   effects of result scripts, applied as `OpenMW` does (see [`Rpg::apply`]). It is also the
//!   journal's [`JournalSource`] (`Content` gives the labels).
//! - [`add`]: the app glue (after `DefaultPlugins`). Unthemed (the screens' fallback look); the
//!   HUD and Morrowind theme are later slices.
//!
//! Opening a conversation: the player activates an NPC (E on the focused placement,
//! `scripts.rs` writes `Activated`); an approved use (`UseApproved`: no script handled it, no gate
//! refused it) opens the window
//! ([`talk_on_activate`]). The journal opens and closes by its action (J) or from the pause menu ([`journal_open`]). While a menu is
//! open the player's controls are paused (`PlayerMode::paused`).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, PoisonError};

use bevy_app::prelude::*;
use bevy_camera_controller::free_camera::FreeCameraState;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use mw_rpg::{
    ActorFacts, BoundItems, DispositionExtras, DispositionInput, GlobalNumber, MwDialogue, MwRuleDialogue, MwResults, MwSheets,
    MwAi, MwView, MwWorld, NoSheets, NpcStates, PersuasionSession, ResultCall, ResultEffect, ResultRunner, ResultState, ScriptVar, Target, VarType, clothing_value, rank_name, MwLookRules,
};
use mw_rpg::checks::PackTexts;
use mw_rpg::replies::PackReplies;
use mw_walkers_bevy::script_ai::{AiPackageKind, AiRuns, ScriptAiPush};
use mw_walkers_bevy::script_fights::ScriptFight;
use sf_ai::PerceptTarget;
use mw_script::aifn::package_type;
use serde::{Deserialize, Serialize};
use sf_character_bevy::death::CharacterDied;
use sf_character_bevy::{Character, CharacterPlacement};
use mw_interaction::{DefaultAction, runs_default};
use sf_interaction_bevy::{ActivationSystems, UseApproved};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{
    ActorKey, CharacterRpg, ConversationCtx, DialogueOutput, DialogueSession,
    Holder, JournalEntry, PlayerId, RpgCommand, RpgEvent, SessionState, WorldRpg,
};
use sf_rpg::service::{ServiceEvent, ServiceSessions, WorldServices};
use sf_rpg::talk::TalkCause;
use sf_rpg_ui::{DialogueRequest, DialogueView, JournalLabels, JournalSeen};
use sf_script_bevy::{PLAYER, ScriptPlacements};
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, Net, Scope, Source, def};
use sf_ui::Layer;
use sf_ui_bevy::{
    MessageBoxConfig, MessageBoxes, ScreenStackRes, SfUiPlugin, UiRegistryRes,
    UiTextPlugin,
};
#[cfg(test)]
use sf_ui_screens::DialogueRequestEvent;
use sf_ui_screens::{
    JournalSeenChanged, JournalSource,
    JournalUiPlugin, QuestLinePlugin, ScreenSystems, SfScreensPlugin,
    talk_host::{Conversation, DIALOGUE_SCREEN, OpenTalk, TalkEnd, TalkWindow},
};
use tes3::esp::{FilterComparison, FilterFunction, FilterType, FilterValue, GlobalValue, GlobalVariable, Npc, Script};
use sf_world::PlacementId;
use sf_world_bevy::{WorldOverlay, WorldPosOf};
use bevy_ecs::system::SystemParam;
use mw_game_core::player::HOST_KEY;
use mw_stats::{MwGmst, MwTable};
use sf_rpg::PlayerKey;
use sf_rpg::rules::{FactPath, FactValue, Outside};
use sf_stats_bevy::sf_stats::{CauseKind, Rules, Sheet, StatOwner};
use sf_stats_bevy::{StatCommand, StatIndex, StatRules, StatTick, Stats};
use sf_tunables_bevy::rest::when;

use sf_effects_bevy::sf_effects::SourceClass;
use sf_effects_bevy::{EffectTableRes, Effects, SourceTableRes};

use crate::cast::EffectsOff;
use crate::cast::bolts::BoltSettings;
use crate::effects::{MwEffectGmstRes, MwEffectsRes};
use crate::magic_window::Acting;
use crate::stats::MwStats;

/// The player as dialogue filters and texts read them. Without an identity (an old save, no creation flow):
/// a nameless, raceless outlander, so race and sex filters stay neutral.
fn player_facts(records: &RecordDb, identity: Option<&crate::chargen::PlayerIdentity>) -> ActorFacts {
    let nobody = ActorFacts { id: id("player"), name: "Outlander".into(), npc: true, rank: -1, ..ActorFacts::default() };
    let Some(i) = identity else { return nobody };
    ActorFacts {
        name: i.name.clone(),
        race_name: records.get::<tes3::esp::Race>(&i.race).map(|r| r.name.clone()).unwrap_or_default(),
        class_name: records.get::<tes3::esp::Class>(&i.class).map(|c| c.name.clone()).unwrap_or_default(),
        race: Some(i.race.clone()),
        class: Some(i.class.clone()),
        female: i.female,
        ..nobody
    }
}

pub mod barks;
pub mod checks;
pub mod crime_hooks;
pub mod exchanges;
pub mod fight_disposition;
mod global_scripts;
#[cfg(test)]
mod hidden_tests;
mod in_combat;
pub(crate) mod item_flags;
#[cfg(test)]
mod item_flags_tests;
pub(crate) mod item_memory;
#[cfg(test)]
mod item_memory_tests;
pub mod journal_open;
pub(crate) mod key_words;
mod lab_voices;
mod local_scripts;
pub mod look;
#[cfg(test)]
mod notice_tests;
mod notices;
mod persuasion;
mod pin;
#[cfg(test)]
mod regreet_tests;
mod reply_panel;
mod questions;
#[cfg(test)]
mod questions_tests;
pub mod replies;
mod script_audio;
mod script_items;
#[cfg(test)]
mod script_items_tests;
#[cfg(test)]
mod script_text_tests;
#[cfg(test)]
mod script_rest_tests;
mod script_lines;
mod script_places;
mod script_reads;
mod script_uses;
#[cfg(test)]
mod script_uses_tests;
#[cfg(test)]
mod script_fights_tests;
mod services;
pub mod service_list_screen;
mod shop_stock;
pub mod spellmaking;
pub mod spellmaking_screen;
#[cfg(test)]
mod sheet_change_tests;
#[cfg(test)]
mod speaker_cell_tests;
#[cfg(test)]
mod standing_tests;
mod talk_camera;
#[cfg(test)]
mod talked_tests;
pub mod talk_requests;
pub mod trade_screen;
mod travel;
mod walk_away;
#[cfg(test)]
mod closed_windows_tests;
pub mod words;
pub use global_scripts::{GlobalScripts, ScriptsSave};
pub(crate) use local_scripts::base_script;
pub use local_scripts::{RegionCell, ScriptRegion};
pub use talk_requests::{restore_greetings, unheard_greetings};
pub use script_audio::{ScriptMusic, ScriptSay};
pub use script_lines::{ScriptLines, ScriptSaysSent, add_script_alone};
use global_scripts::ScriptLocals;
/// The `mw/scripts` section's parts ([`ScriptsSave`]; v1 held a `GlobalsSnapshot` only) and the
/// local instances' key ([`GlobalScripts::locals`]).
pub use mw_script::{GlobalsSnapshot, LocalKey, LocalsSnapshot};
pub(crate) use persuasion::gmst_text;
pub use persuasion::{PERSUASION_ACTION, PERSUASION_OPTIONS, PersuadeRefused, Persuaded, persuasion_kind};
pub use services::{GoodsSold, SaleVetoed, ServiceEventMessage, TradeQuotes, start_calendar, trade_config};

/// Fargoth's ring.
#[cfg(test)]
const RING: &str = "ring_keley";

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

// ============================================================ the Bevy-free core

/// What a [`DispositionModel`] reads: one speaker's disposition towards one player (co-op: the
/// player by id, never a singleton).
pub struct DispositionCtx<'a> {
    pub sheets: &'a dyn MwSheets,
    pub records: &'a RecordDb,
    pub speaker: ActorKey,
    pub facts: &'a ActorFacts,
    pub player: PlayerId,
    /// The player's race id (`None`: the raceless placeholder player, until chargen).
    pub player_race: Option<&'a RecordId>,
    /// The NPC record's disposition.
    pub base: i32,
    /// The sum of permanent changes: `ModDisposition` / `SetDisposition` from result scripts and
    /// persuasion ([`Rpg::persuade`]).
    pub modifier: i32,
}

/// The speaker's disposition towards the player, as the filters and persuasion read it. A seam
/// (rule-hooks.md; future rule id `mw.disposition.derived`): the game's model is
/// [`DerivedDisposition`] (stats-adapter.md open question 2, owner 2026-11-08: `OpenMW`'s
/// formula ported); [`ContentDisposition`] is the content-only value.
pub trait DispositionModel: Send + Sync {
    /// The disposition, 0..=100.
    fn disposition(&self, cx: &DispositionCtx<'_>) -> i32;

    /// The unclamped value with a zero base and modifier and without Charm (`goodbyeSelected`'s
    /// `zero`: persuasion's goodbye keeps the derived value inside 0..=100 with it).
    fn without_base(&self, cx: &DispositionCtx<'_>) -> i32 {
        let _ = cx;
        0
    }
}

/// Content data only: record base plus permanent changes, clamped to 0..=100 as `OpenMW`
/// clamps the value the filters see.
pub struct ContentDisposition;

impl DispositionModel for ContentDisposition {
    fn disposition(&self, cx: &DispositionCtx<'_>) -> i32 {
        (cx.base + cx.modifier).clamp(0, 100)
    }
}

/// `OpenMW`'s `getDerivedDisposition` ([`mw_rpg::derived_disposition`]: race, the player's
/// Personality, faction standing, bounty), over the GMSTs the records give. Falls back to
/// [`ContentDisposition`] where the formula has no input: a creature, or no stats loaded.
pub struct DerivedDisposition {
    pub gmst: MwGmst,
}

impl DerivedDisposition {
    /// The formula's input with this base and modifier. Not ours yet, so 0 / false:
    /// TODO(crime system, ROADMAP crime): `crime_modifier` (`getCrimeDispositionModifier`);
    /// TODO(effect runtime, `sf_effects`): `diseased` (common or blight) and `charm` (Charm
    /// magnitude on the speaker); TODO(combat stance, `mw_player_bevy::combat`): `weapon_drawn`.
    fn input(cx: &DispositionCtx<'_>, base: i32, modifier: i32) -> Option<DispositionInput> {
        let extras = DispositionExtras { base, modifier, ..DispositionExtras::default() };
        mw_rpg::disposition_input(cx.sheets, cx.records, cx.player, cx.player_race, cx.facts, extras)
    }
}

impl DispositionModel for DerivedDisposition {
    fn disposition(&self, cx: &DispositionCtx<'_>) -> i32 {
        match Self::input(cx, cx.base, cx.modifier) {
            Some(i) => mw_rpg::derived_disposition(&i, &self.gmst),
            None => ContentDisposition.disposition(cx),
        }
    }

    /// Charm is 0 until the effect runtime (see [`DerivedDisposition::input`]), so this is the
    /// unclamped formula over a zero base.
    fn without_base(&self, cx: &DispositionCtx<'_>) -> i32 {
        Self::input(cx, 0, 0).map_or(0, |i| mw_rpg::derived_disposition_unclamped(&i, &self.gmst))
    }
}

/// An actor the player can talk to: its record facts and script locals' declarations.
#[derive(Clone, Debug)]
struct Actor {
    facts: ActorFacts,
    base_disposition: i32,
    declared: HashMap<RecordId, VarType>,
}

/// The saved part of the RPG state (the `saves` lane serializes it; ROADMAP 2.5).
/// Actor keys are entity bits for now: persistent reference ids arrive with saves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RpgState {
    pub world: WorldRpg,
    pub pc: CharacterRpg,
    pub npcs: NpcStates,
    pub inventories: BTreeMap<ActorKey, CharacterRpg>,
    pub locals: BTreeMap<(ActorKey, RecordId), f32>,
    pub globals: BTreeMap<RecordId, f32>,
    pub deaths: Deaths,
    pub put_in: PutIn,
    pub talked: Talked,
}

/// Who has talked with a player before, for the `TalkedToPc` condition: from their first greeting on (`OpenMW`'s
/// `hasTalkedToPlayer`, `mwdialogue/dialoguemanagerimp.cpp` `startDialogue` @ 6b464b5f). TODO(co-op): the host's only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talked(pub std::collections::BTreeSet<ActorKey>);

/// What players put into containers, by container: a break never destroys or clears it (`breakable.rs` "Kept"). By item, not
/// by piece: pieces that joined loot of the same kind are not told apart, so the whole stack counts as put in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutIn(pub BTreeMap<ActorKey, std::collections::BTreeSet<RecordId>>);

impl PutIn {
    /// A player put `item` into `store`.
    pub fn note(&mut self, store: ActorKey, item: RecordId) {
        self.0.entry(store).or_default().insert(item);
    }

    /// `store` holds no `item` any more.
    pub fn forget(&mut self, store: ActorKey, item: &RecordId) {
        if let Some(items) = self.0.get_mut(&store) {
            items.remove(item);
            if items.is_empty() {
                self.0.remove(&store);
            }
        }
    }
}

/// Who died, for `GetDeadCount`, the dialogue `Dead` filter and `OnDeath` ([`count_deaths`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deaths {
    /// Deaths per base record, whoever killed (`OpenMW` 4e718b50 `mwmechanics/actors.cpp` `mDeathCount`).
    pub counts: BTreeMap<RecordId, u32>,
    /// Actors whose death no `OnDeath` read yet (`OpenMW`'s `hasDied`).
    pub unseen: std::collections::BTreeSet<ActorKey>,
}

impl Deaths {
    /// An `OnDeath` read `actor`'s death (`None`: no such actor).
    fn seen(&mut self, actor: Option<ActorKey>) {
        if let Some(actor) = actor {
            self.unseen.remove(&actor);
        }
    }

    fn count(&self, base: &RecordId) -> i32 {
        self.counts.get(base).map_or(0, |&n| i32::try_from(n).unwrap_or(i32::MAX))
    }
}

/// Read-only content and per-session facts.
struct Content {
    records: Arc<RecordDb>,
    dialogue: MwDialogue,
    /// GLOB records: type and initial value (current values are in [`RpgState::globals`]).
    global_types: HashMap<RecordId, GlobalNumber>,
    /// Exterior cell names by grid (the `Cell` filter reads the speaker's cell name).
    exterior_names: HashMap<(i32, i32), String>,
    actors: HashMap<ActorKey, Actor>,
    player: ActorFacts,
    /// How worn items look (`player.look.attire`, DQ-43b).
    look: MwLookRules,
    /// The `mw.look.attire_full_gold` value `look` was built with.
    look_full_gold: f32,
    /// Script locals the skipped chargen left on NPCs, by base id (scaffold `SkipChargen`):
    /// the initial value [`Rpg::add_actor`] gives a local the actor has no value for yet.
    chargen_locals: HashMap<RecordId, Vec<(RecordId, f32)>>,
    disposition: Box<dyn DispositionModel>,
    /// The records' GMSTs (persuasion; vanilla values for missing ones).
    gmst: MwGmst,
    /// Bound item ids (`sMagicBound*`), never traded.
    bound: BoundItems,
    /// The CONT base of every container reference ([`crate::inventory::container_refs`]).
    containers: HashMap<ActorKey, RecordId>,
    /// What the AI script reads see (`GetAIPackageDone`, `GetCurrentAIPackage`): the walkers'
    /// [`AiRuns`] as of the last [`sync_ai_runs`].
    ai_runs: AiRuns,
    /// Whose script line is not over ([`script_lines::sync`]).
    script_lines: ScriptLines,
    /// The pack's quick replies: their line text (the rules and effects are in `dialogue`).
    replies: PackReplies,
    /// Attribute and skill display names by id (GMSTs): option rows and interjections.
    stat_names: BTreeMap<RecordId, String>,
    /// The crime GMSTs the arrest globals read ([`crime_hooks`]).
    crime_gmst: mw_crime::MwCrimeGmst,
    /// Players `GetPCInJail` reads as jailed: a `GoToJail` until crime's [`crime_hooks::JailStatus`] ends it.
    in_jail: crime_hooks::InJail,
    /// Players `GetPCTraveling` reads as travelling: between a trip's departure and its arrival ([`travel`]).
    travelling: std::collections::BTreeSet<PlayerId>,
    /// Speakers the `Alarmed` filter reads as 1: a guard crime sent to arrest the player ([`talk_requests`]).
    alarmed: talk_requests::Alarmed,
    /// What it is like outside, for what people say ([`Rpg::set_outside`]).
    outside: Outside,
    /// Who is in their first talk with the player: they count as strangers until it ends or greets again.
    first_talk: Option<ActorKey>,
    /// The game's placement overlay, where scripts hide and show placements ([`sync_overlay`]); its own without a world.
    overlay: WorldOverlay,
}

/// Bevy's default `Time<Fixed>` rate (64 Hz), the tick rate when the host gives none.
// tunables: const (Bevy's own default, mirrored; the host passes its real rate to `Rpg::new_at`)
pub const DEFAULT_TICK_HZ: f32 = 64.0;

/// One conversation (host side).
pub struct Talk {
    pub session: DialogueSession,
    pub speaker: ActorKey,
    /// Persuasion's bookkeeping for this conversation ([`Rpg::persuade`], settled at goodbye).
    pub persuasion: PersuasionSession,
    /// Lines of the session's history whose passives ran ([`Rpg::options_tick`]).
    pub lines_seen: usize,
    /// A `GoToJail` ran in this conversation: the jail is due once it closes ([`crime_hooks`]).
    pub jail_pending: bool,
    /// The stat tick at which sheet changes were last sent while it is open (`send_stat_commands`): the
    /// next tick applies them, and the lists built before are due again ([`Rpg::refresh_view`]).
    pub sheets_sent: Option<u32>,
    /// A result's `ForceGreeting` is greeting again right now ([`Rpg::greet_again`]).
    regreeting: bool,
}

/// The game's RPG host: content, state, the result runner.
#[derive(Resource)]
#[allow(clippy::struct_excessive_bools)] // independent switches, each its own tunable or fact
pub struct Rpg {
    content: Content,
    pub state: RpgState,
    results: MwResults,
    /// Message boxes and sounds result scripts asked for (UI and audio events, not saved).
    events: Vec<ResultEffect>,
    /// Journal entries written outside a conversation, not told yet ([`notices`]; not saved).
    journal_added: Vec<RpgEvent>,
    /// Levelled lists scripts gave since the start, so two in one minute roll apart ([`script_items`]; not saved).
    lists_rolled: u64,
    /// The player is told what a quest did: tunable `mw.quest.notices`, bound live by [`add`].
    pub show_quest_notices: bool,
    /// Sheet changes result scripts asked for (stats.md S7), sent as `StatCommand`s by
    /// `send_stat_commands`; the next fixed tick applies them.
    stat_commands: Vec<StatCommand>,
    /// Spells bought and not in the player's book yet ([`services::teach_spells`]; not saved).
    paid_spells: Vec<services::PaidSpell>,
    /// Spells scripts gave and took since the last fixed tick ([`services::teach_spells`]; not saved).
    spell_orders: Vec<script_reads::SpellOrder>,
    /// Whom and what scripts put elsewhere, and the player last ([`script_places`]).
    pub(crate) placed: Vec<(sf_world::WorldspaceId, sf_world::Placement)>,
    player_placed: Option<script_places::PlayerPlaced>,
    /// AI package pushes scripts made (`MA2c2`), sent as [`ScriptAiPush`] messages by
    /// `send_ai_pushes`; the walkers stack them on the next fixed tick.
    ai_pushes: Vec<ScriptAiPush>,
    /// What answers asked of the world outside the talk, sent as [`checks::WorldEffect`] messages.
    world_effects: Vec<sf_rpg::rules::DialogueEffect>,
    /// Fights scripts started and stopped, in call order, sent as [`ScriptFight`] messages by `send_ai_pushes`.
    fights: Vec<ScriptFight>,
    /// Whom and what scripts hid or showed, for their bodies in the loaded cells ([`crate::hidden`]).
    pub(crate) toggled: Vec<PlacementId>,
    /// Whom and what the skipped chargen hides or shows (`Rpg::skip_chargen`), until the world's overlay is there
    /// ([`sync_overlay`]) or a load replaces the new game.
    new_game_toggles: Vec<(Target, bool)>,
    /// Uses, talks and the rest screen scripts asked for, sent by [`script_uses`], [`talk_requests`] and `crate::rest`.
    pub(crate) script_uses: script_uses::ScriptUses,
    /// Crime calls, map marks and due jails scripts asked for, sent by [`crime_hooks::send_crime_hooks`].
    crime: crime_hooks::CrimeHooks,
    /// Merchant purses on the game clock, saved as `sf/services` (`mw_saves_bevy`).
    pub services: WorldServices,
    /// The quest the host player follows ([`crate::quest_track`]), saved as `sf/quests` (`mw_saves_bevy`).
    pub quests: sf_rpg::tracked::PlayerQuests,
    /// Open trade sessions, by id and player (not saved: staged items never moved).
    sessions: ServiceSessions,
    /// Service events for the screens since the last [`Rpg::take_service_events`].
    service_events: Vec<ServiceEvent>,
    /// Vetoed deals since the last [`Rpg::take_vetoed_sales`] (crime LW-WIRE2).
    vetoed_sales: Vec<SaleVetoed>,
    /// Goods sold since the last [`Rpg::take_goods_sold`].
    goods_sold: Vec<GoodsSold>,
    /// Open list services (training...), by player and provider, with the rows last listed
    /// (not saved, like sessions).
    lists: Vec<services::OpenList>,
    /// The spell being made with a seller, and whether that is offered ([`spellmaking`]; not saved).
    making: Option<spellmaking::Making>,
    offers_spellmaking: bool,
    /// The travel service: its desk and the trip sold ([`travel`]).
    travel: travel::TravelCounter,
    /// Game milliseconds passed by services since the game clock last took them
    /// ([`services::advance_sky`]).
    sky_ms: u64,
    /// The game clock's instant at the last [`services::sync_clock`] (clock.md): what journal
    /// stamps, purses and [`Rpg::game_time`] read. `None` without a clock (headless): the
    /// `MWScript` calendar globals until C3 derives them from the clock.
    clock: Option<sf_sky_bevy::GameInstant>,
    /// The clock and a calendar were present at the last [`services::sync_clock`]: the `MWScript`
    /// date globals follow the clock, and services passing time only skip it (C3b-2).
    clock_calendar: bool,
    /// The game's calendar ([`services::sync_clock`]), for the journal's day headings.
    calendar: Option<sf_calendar::CalendarView>,
    /// Counts what replaces the words or the calendar: an open journal writes its headings again ([`JournalSource::labels_version`]).
    labels_version: u64,
    /// Global scripts' locals as dialogue results, the console and the globals' own tick read
    /// and write them (`scriptid.var`, DQ-4b2c), published by [`GlobalScripts`].
    script_locals: ScriptLocals,
    /// The Persuasion submenu shows each attempt's exact odds (Modern, DQ-43a; Classic shows
    /// none): tunable `mw.persuasion.show_odds`, bound live by [`add`].
    pub show_persuasion_odds: bool,
    /// The window shows how much the speaker likes the player ([`Rpg::standing`]): tunable `ui.dialogue.standing`, bound live.
    pub show_standing: bool,
    /// The words the host writes for the player (Fluent, [`words`]).
    pub words: words::DialogueWords,
    /// The stats the showcase checks file tests (`checks::tested_stats`): what the talk lab's
    /// raise key lifts (DJ-11).
    pub(crate) lab_skills: Vec<String>,
    /// The crime host's stolen-goods veto for the trade path (`mw_crime_bevy` keeps it current;
    /// `None`: no crime host, every deal passes).
    pub stolen_vet: Option<Arc<dyn mw_rpg::StolenVet>>,
}

impl Rpg {
    /// The journal's quests and their names.
    pub fn journal_db(&self) -> &mw_rpg::MwJournalDb {
        &self.content.dialogue.journal
    }

    /// What it is like outside: the host of the weather tells it here when it changes.
    pub fn set_outside(&mut self, outside: Outside) {
        self.content.outside = outside;
    }

    pub fn outside(&self) -> &Outside {
        &self.content.outside
    }

    /// The stats the showcase checks file tests, lowercase ids: what the talk lab's raise key
    /// lifts (DJ-11).
    pub fn lab_skills(&self) -> &[String] {
        &self.lab_skills
    }
}

impl Content {
    /// The disposition model's context for `speaker` (registered as `actor`) towards `player`.
    /// TODO(co-op): `player`'s race comes from the host's placeholder facts (`Content::player`).
    fn disposition_ctx<'a>(
        &'a self,
        state: &RpgState,
        sheets: &'a dyn MwSheets,
        player: PlayerId,
        speaker: ActorKey,
        actor: &'a Actor,
    ) -> DispositionCtx<'a> {
        DispositionCtx {
            sheets,
            records: &self.records,
            speaker,
            facts: &actor.facts,
            player,
            player_race: self.player.race.as_ref(),
            base: actor.base_disposition,
            modifier: state.npcs.modifier(speaker),
        }
    }

    /// The registered actor with base record `base` and no placed reference (spawned by key,
    /// not from a `CELL` placement): the lowest key, so the pick never depends on map order.
    fn by_base(&self, base: &RecordId) -> Option<ActorKey> {
        self.actors.iter().filter(|(_, a)| a.facts.id == *base).map(|(k, _)| *k).min()
    }

    /// Did a script take `key` out of the world?
    fn is_hidden(&self, key: ActorKey) -> bool {
        self.overlay.0.read().unwrap_or_else(PoisonError::into_inner).is_disabled(PlacementId(key.0))
    }

    /// The key a script target names. A base id (`"arrille"->ModDisposition`, `"chest"->AddItem`)
    /// names the placed reference semantics rule 7 picks ([`ScriptLocals::resolve_base`], the
    /// same one `"arrille".var` reads), else a registered actor of that base ([`Self::by_base`]).
    fn target(&self, ctx: &ConversationCtx, target: &Target, g: &ScriptLocals) -> Option<ActorKey> {
        match target {
            Target::Speaker => Some(ctx.speaker),
            Target::Actor(base) => g.resolve_base(base).map(ActorKey).or_else(|| self.by_base(base)),
            // A placed reference's key is its placement id ([`key`]), registered or not:
            // containers and activators hold items and locals under it too.
            Target::Ref(placement) => Some(ActorKey(*placement)),
            // A carried stack holds no items, sheet or disposition (only locals: `View::var`).
            Target::Player | Target::Stack { .. } => None,
        }
    }
}

/// [`MwView`] + [`MwWorld`] for one speaker. `sheets`: the character sheets the PC and
/// speaker filter functions read ([`DialogueSheets`] in the app).
struct View<'a> {
    c: &'a Content,
    s: &'a RpgState,
    /// Global scripts' locals (`scriptid.var`).
    g: &'a ScriptLocals,
    sheets: &'a dyn MwSheets,
}

impl View<'_> {
    fn global_value(&self, name: &RecordId) -> Option<GlobalNumber> {
        let ty = *self.c.global_types.get(name)?;
        Some(match (ty, self.s.globals.get(name)) {
            #[allow(clippy::cast_possible_truncation)]
            (GlobalNumber::Int(_), Some(v)) => GlobalNumber::Int(*v as i32),
            (GlobalNumber::Float(_), Some(v)) => GlobalNumber::Float(*v),
            (initial, None) => initial,
        })
    }

    /// A declared local of `actor`'s script (`OpenMW`: undeclared reads fail the filter): its
    /// object instance's when the placement has one (one store, `ObjectLocals`), else the NPC
    /// dialogue store's (an actor not spawned from a scripted placement).
    fn actor_local(&self, actor: ActorKey, name: &RecordId) -> Option<(VarType, f32)> {
        if self.g.addresses(actor.0) {
            return self.g.object_local(LocalKey::Placement(actor.0), name);
        }
        let ty = *self.c.actors.get(&actor)?.declared.get(name)?;
        Some((ty, self.s.locals.get(&(actor, name.clone())).copied().unwrap_or(0.0)))
    }

    fn target(&self, ctx: &ConversationCtx, target: &Target) -> Option<ActorKey> {
        self.c.target(ctx, target, self.g)
    }
}

impl MwView for View<'_> {
    fn speaker(&self, ctx: &ConversationCtx) -> Option<&ActorFacts> {
        self.c.actors.get(&ctx.speaker).map(|a| &a.facts)
    }

    fn player(&self, _player: PlayerId) -> Option<&ActorFacts> {
        Some(&self.c.player)
    }

    /// From the player's sheet (factions joined through `MWScript`, stats S7).
    fn player_rank(&self, player: PlayerId, faction: &RecordId) -> Option<i32> {
        mw_rpg::player_rank(self.sheets, player, faction)
    }

    fn global(&self, id: &RecordId) -> Option<GlobalNumber> {
        self.global_value(id)
    }

    fn local(&self, speaker: ActorKey, name: &RecordId) -> Option<f32> {
        self.actor_local(speaker, name).map(|(_, v)| v)
    }

    fn quest_stage(&self, quest: &RecordId) -> i32 {
        self.s.world.quests.stage(quest)
    }

    fn item_count(&self, _player: PlayerId, item: &RecordId) -> u64 {
        self.s.pc.loadout.count(item)
    }

    /// `player.look.*` over what the player wears. TODO(co-op): `RpgState::pc` is the host's loadout.
    fn look(&self, player: PlayerId, path: &FactPath) -> FactValue {
        if player != PlayerId::HOST {
            return FactValue::Missing;
        }
        sf_rpg::look::look_fact(&self.c.look, sf_rpg::look::worn(&self.s.pc.loadout), path)
    }

    fn outside(&self) -> Option<&Outside> {
        Some(&self.c.outside)
    }

    fn dead_count(&self, base: &RecordId) -> i32 {
        self.s.deaths.count(base)
    }

    fn disposition(&self, ctx: &ConversationCtx) -> i32 {
        let Some(actor) = self.c.actors.get(&ctx.speaker) else { return 0 };
        let cx = self.c.disposition_ctx(self.s, self.sheets, ctx.player, ctx.speaker, actor);
        self.c.disposition.disposition(&cx)
    }

    fn rank_name(&self, faction: &RecordId, rank: i32) -> Option<String> {
        rank_name(&self.c.records, faction, rank)
    }

    /// The sheets' functions (`mw_rpg::sheet_function`) and `PcClothingModifier` from what the
    /// player wears. TODO(co-op): `RpgState::pc` is the host's loadout; a guest's needs its own.
    #[allow(clippy::cast_precision_loss)] // item values are far below 2^24
    fn function(&self, ctx: &ConversationCtx, function: FilterFunction) -> Option<f32> {
        if function == FilterFunction::PcClothingModifier {
            let value = clothing_value(&self.c.records, &self.s.pc.loadout);
            return (ctx.player == PlayerId::HOST).then_some(value as f32);
        }
        if function == FilterFunction::Alarmed && self.c.alarmed.contains(&ctx.speaker) {
            return Some(1.0);
        }
        if function == FilterFunction::Weather {
            // Its index in Morrowind's list of ten (`OpenMW` 6b464b5f `mwworld/worldimp.cpp` `getCurrentWeatherScriptId`).
            #[allow(clippy::cast_precision_loss)] // below ten
            return self.c.outside.weather.as_ref().and_then(mw_weather::type_of_preset).map(|ty| ty.index() as f32);
        }
        if let Some(value) = self.person_condition(ctx, function) {
            return Some(value);
        }
        mw_rpg::sheet_function(self.sheets, &self.c.records, ctx, self.speaker(ctx)?, function)
    }
}

impl MwWorld for View<'_> {
    fn global(&self, name: &RecordId) -> Option<GlobalNumber> {
        self.global_value(name)
    }

    fn pc_in_jail(&self, ctx: &ConversationCtx) -> bool {
        self.c.in_jail.contains(&ctx.player)
    }

    fn pc_traveling(&self, ctx: &ConversationCtx) -> bool {
        self.c.travelling.contains(&ctx.player)
    }

    /// The player is nobody's key; who names no actor speaks no line.
    fn say_done(&self, ctx: &ConversationCtx, target: &Target, said: &[&Target]) -> bool {
        let speaker = |t: &Target| if *t == Target::Player { Some(None) } else { self.target(ctx, t).map(Some) };
        let lines = &self.c.script_lines;
        speaker(target).is_none_or(|who| lines.done(who) && (lines.0.is_none() || said.iter().all(|t| speaker(t) != Some(who))))
    }

    fn roll(&self, sides: u32) -> Option<u32> {
        Some(self.throw(sides))
    }

    fn ask(&self, ctx: &ConversationCtx, target: &Target, call: &mw_script::AskCall) -> Option<f64> {
        self.answer(ctx, target, call)
    }

    fn deaths(&self, base: &RecordId) -> i32 {
        self.s.deaths.count(base)
    }

    fn world_read(&self, ctx: &ConversationCtx, target: &Target, read: mw_script::WorldRead<'_>) -> f64 {
        use mw_script::WorldRead;
        let now = self.g.now();
        match read {
            WorldRead::MenuMode => f64::from(u8::from(now.menu)),
            WorldRead::SecondsPassed => now.seconds,
            WorldRead::CellChanged => f64::from(u8::from(now.cell_changed)),
            WorldRead::PcCell(name) => {
                let cell = self.c.player.cell.as_bytes();
                let starts = cell.get(..name.key.len()).is_some_and(|c| c.eq_ignore_ascii_case(name.key.as_bytes()));
                f64::from(u8::from(starts))
            }
            WorldRead::Distance(other) => {
                let other = if other.key == "player" { Target::Player } else { Target::Actor(id(&other.key)) };
                self.g.distance(ctx, target, &other).unwrap_or(f64::from(f32::MAX))
            }
        }
    }

    fn died_unseen(&self, ctx: &ConversationCtx, target: &Target) -> bool {
        self.target(ctx, target).is_some_and(|k| self.s.deaths.unseen.contains(&k))
    }

    fn disabled(&self, ctx: &ConversationCtx, target: &Target) -> bool {
        self.target(ctx, target).is_some_and(|k| self.c.is_hidden(k))
    }

    /// `id.var` names a global script's local when `id` is a script record, else a local of
    /// the placed object with base record `id` (rule 7) or of the exact reference, else of the
    /// registered actor (see [`ScriptLocals`] for the precedence, `ObjectLocals` for the objects).
    fn var(&self, ctx: &ConversationCtx, target: &Target, name: &RecordId) -> Option<ScriptVar> {
        let (ty, value) = match target {
            Target::Actor(script) if self.g.is_script(script) => self.g.get(script, name)?,
            _ => match self.g.object_of(ctx, target) {
                Some(placement) => self.g.object_local(placement, name)?,
                None => self.actor_local(self.target(ctx, target)?, name)?,
            },
        };
        Some(ScriptVar { ty, value })
    }

    fn item_count(&self, ctx: &ConversationCtx, target: &Target, item: &RecordId) -> u64 {
        match target {
            Target::Player => self.s.pc.loadout.count(item),
            // A container nobody opened yet counts its record's contents (the seed opening it gives).
            other => self.target(ctx, other).map_or(0, |k| match self.c.containers.get(&k) {
                Some(record) => {
                    crate::inventory::container_count(self.s, &self.c.records, k, record, item, crate::inventory::player_level(self.sheets))
                }
                None => self.s.inventories.get(&k).map_or(0, |inv| inv.loadout.count(item)),
            }),
        }
    }

    fn sheets(&self) -> &dyn MwSheets {
        self.sheets
    }

    fn ai(&self) -> &dyn MwAi {
        self
    }

    fn actor(&self, ctx: &ConversationCtx, target: &Target) -> Option<ActorKey> {
        self.target(ctx, target)
    }

    fn facts(&self, ctx: &ConversationCtx, target: &Target) -> Option<&ActorFacts> {
        let key = self.target(ctx, target)?;
        self.c.actors.get(&key).map(|a| &a.facts)
    }
}

/// The AI reads from the walkers' [`AiRuns`] (`mw_walkers_bevy::script_ai`: `OpenMW`'s
/// `isPackageDone` and `getLastRunTypeId`); the player and unknown targets read not done, -1.
impl MwAi for View<'_> {
    fn package_done(&self, ctx: &ConversationCtx, target: &Target) -> bool {
        self.target(ctx, target).is_some_and(|k| self.c.ai_runs.get(k).done)
    }

    fn current_package(&self, ctx: &ConversationCtx, target: &Target) -> i32 {
        self.target(ctx, target).and_then(|k| self.c.ai_runs.get(k).last).map_or(package_type::NONE, |kind| match kind {
            AiPackageKind::Wander => package_type::WANDER,
            AiPackageKind::Travel => package_type::TRAVEL,
            AiPackageKind::Escort => package_type::ESCORT,
            AiPackageKind::Follow => package_type::FOLLOW,
            AiPackageKind::Activate => package_type::ACTIVATE,
        })
    }
}

/// The journal screen reads the host's world state and the content's labels.
impl JournalSource for Rpg {
    fn world(&self) -> &WorldRpg {
        &self.state.world
    }

    fn labels(&self) -> &dyn JournalLabels {
        self
    }

    fn labels_version(&self) -> u64 {
        self.labels_version
    }

    fn tracked(&self) -> Option<&RecordId> {
        self.quests.tracked()
    }

    fn is_tracked(&self, quest: &RecordId) -> bool {
        self.quests.is_tracked(quest, self.journal_db())
    }

    fn can_track(&self, quest: &RecordId) -> bool {
        sf_rpg::tracked::can_track(quest, &self.state.world, self.journal_db())
    }
}

/// Journal labels: quest names from the journal's name INFO, topic names from DIAL, dates from the calendar.
impl JournalLabels for Rpg {
    fn quest_name(&self, quest: &RecordId) -> Option<String> {
        self.content.dialogue.journal.quest(quest).and_then(|q| q.name.clone())
    }

    fn topic_name(&self, topic: &RecordId) -> Option<String> {
        self.content.dialogue.db.topic(topic).map(|t| t.name.clone())
    }

    /// "16 Last Seed (Day 1)", as `OpenMW` dates its entries (`mwgui/journalviewmodel.cpp` at 4e718b50).
    fn day_heading(&self, day: u32) -> String {
        self.words.day_heading(self.calendar.as_ref(), day)
    }

    fn entry_text(&self, _entry: &JournalEntry) -> Option<String> {
        None
    }
}

/// The script locals a script declares (`short state` ...), from its source text.
fn declared_locals(text: &str) -> HashMap<RecordId, VarType> {
    let parsed = mw_script::parse(text, mw_script::SourceKind::Script, mw_script::FunctionTable::vanilla());
    parsed.script.locals.iter().map(|l| (id(&l.name.key), l.ty)).collect()
}

impl Rpg {
    /// Over the loaded records (DIAL/INFO, GLOB, CELL names), at Bevy's default fixed rate.
    pub fn new(records: Arc<RecordDb>) -> Result<Self, String> {
        Self::new_at(records, DEFAULT_TICK_HZ)
    }

    /// [`Self::new`] for a host ticking at `tick_hz`: the pack's quick-reply rules
    /// (`data/dialogue/replies.ron`, DQ-39c), showcase checks (`data/dialogue/checks.ron`,
    /// DQ-42b) and exchanges (`data/dialogue/chat.ron`, DQ-45c) compile beside the INFOs with
    /// their seconds in ticks. The embedded copies; the game reads them through the VFS
    /// ([`Self::new_with`]).
    pub fn new_at(records: Arc<RecordDb>, tick_hz: f32) -> Result<Self, String> {
        Self::new_with(records, tick_hz, &PackTexts::builtin())
    }

    /// [`Self::new_at`] over the pack files `texts` (the mounted profile's, so a mod's file wins).
    pub fn new_with(records: Arc<RecordDb>, tick_hz: f32, texts: &PackTexts) -> Result<Self, String> {
        let (replies, pack) = texts.pack()?;
        let lab_skills = mw_rpg::DialoguePack::parse(&texts.checks).map(|p| mw_rpg::checks::tested_stats(&p)).unwrap_or_default();
        let dialogue = MwDialogue::from_records_with(&records, &pack, tick_hz).map_err(|e| e.to_string())?;
        let stat_names = mw_rpg::checks::stat_names(&records);
        let global_types = records
            .iter::<GlobalVariable>()
            .map(|(gid, g)| {
                let v = match g.value {
                    GlobalValue::Float(f) => GlobalNumber::Float(f),
                    GlobalValue::Long(l) => GlobalNumber::Int(l),
                    GlobalValue::Short(s) => GlobalNumber::Int(i32::from(s)),
                };
                (gid.clone(), v)
            })
            .collect();
        let exterior_names = records
            .iter::<tes3::esp::Cell>()
            .filter(|(_, c)| !c.is_interior() && !c.name.is_empty())
            .map(|(_, c)| (c.data.grid, c.name.clone()))
            .collect();
        let look_full_gold = look::ATTIRE_FULL_GOLD.default_value();
        let look = MwLookRules::from_records(&records, f64::from(look_full_gold));
        let player = player_facts(&records, None);
        // Missing GMSTs take vanilla values (the stats glue logs them).
        let (gmst, _) = MwGmst::from_db(&records);
        let crime_gmst = crime_hooks::gmst(&records);
        let bound = BoundItems::from_records(&records);
        let containers = crate::inventory::container_refs(&records);
        Ok(Self {
            content: Content {
                records,
                dialogue,
                global_types,
                exterior_names,
                actors: HashMap::new(),
                player,
                look,
                look_full_gold,
                chargen_locals: HashMap::new(),
                disposition: Box::new(DerivedDisposition { gmst: gmst.clone() }),
                gmst,
                bound,
                containers,
                ai_runs: AiRuns::default(),
                script_lines: ScriptLines::default(),
                replies,
                stat_names,
                crime_gmst,
                in_jail: crime_hooks::InJail::new(),
                travelling: std::collections::BTreeSet::new(),
                alarmed: talk_requests::Alarmed::new(),
                outside: Outside::default(),
                first_talk: None,
                overlay: WorldOverlay::default(),
            },
            state: RpgState::default(),
            results: MwResults::new(),
            events: Vec::new(),
            stat_commands: Vec::new(),
            paid_spells: Vec::new(),
            spell_orders: Vec::new(),
            placed: Vec::new(),
            player_placed: None,
            ai_pushes: Vec::new(),
            world_effects: Vec::new(),
            fights: Vec::new(),
            toggled: Vec::new(),
            new_game_toggles: Vec::new(),
            script_uses: script_uses::ScriptUses::default(),
            crime: crime_hooks::CrimeHooks::default(),
            services: WorldServices::default(),
            quests: sf_rpg::tracked::PlayerQuests::default(),
            sessions: ServiceSessions::new(),
            service_events: Vec::new(),
            vetoed_sales: Vec::new(),
            goods_sold: Vec::new(),
            lists: Vec::new(),
            making: None,
            offers_spellmaking: false,
            travel: travel::TravelCounter::default(),
            sky_ms: 0,
            script_locals: ScriptLocals::default(),
            clock: None,
            clock_calendar: false,
            calendar: None,
            labels_version: 0,
            journal_added: Vec::new(),
            lists_rolled: 0,
            show_quest_notices: notices::NOTICES.default_value(),
            show_persuasion_odds: persuasion::SHOW_ODDS.default_value(),
            show_standing: sf_rpg_ui::SHOW_STANDING.default_value(),
            words: words::DialogueWords::default(),
            lab_skills,
            stolen_vet: None,
        })
    }

    /// New game without character generation (scaffold `SkipChargen`; removal path: chargen,
    /// M7): the player as the end of chargen leaves them, main quest started. As `OpenMW`'s
    /// bypassed new game (`apps/openmw/mwworld/worldimp.cpp` `World::startNewGame`, 0.49.0),
    /// `chargenstate` is -1 (chargen over: chargen-only lines stop matching). Beyond `OpenMW`
    /// (whose bypass leaves Sellus Gravius asking for papers and starts no quest), the chargen
    /// captain's hand-off lines run in the result runner as if chargen had reached them, and
    /// their effects on the player and his own locals are kept, so what is granted is the
    /// data's and a mod's edit of those lines counts:
    /// - `AddTopic`s of his "duties" result (the package for Caius; "latest rumors", "little
    ///   advice", ...): the topics are learned.
    /// - `Journal` / `SetJournalIndex` and the player's `AddItem` / `RemoveItem` of those lines,
    ///   applied as the console applies them ([`Rpg::apply`], same conversation context, so the
    ///   journal text's macros and the item rules are the game's). In the vanilla data the
    ///   "duties" result starts the main quest's first stage and hands over Caius' package, the
    ///   directions to him and his gold; the papers greeting's `RemoveItem` of the release
    ///   papers is applied too and removes nothing (the player never held them; `RemoveItem`
    ///   takes at most what is held).
    /// - his own `set <local>`s from the greeting that takes the release papers
    ///   (`chargen statssheet`; `set state to -1`): his post-chargen greeting. Applied when he is
    ///   registered ([`Rpg::add_actor`]), since his actor key exists only once his cell loads.
    /// - `Enable` and `Disable`, of himself or of anything named: applied once the world's overlay is there
    ///   ([`sync_overlay`]). A name counts only once the scripts are read ([`global_scripts::add`]).
    ///
    /// Their other effects (a message box, `Goodbye`, a choice, another actor's items) are
    /// dropped. Returns the topics learned.
    pub fn skip_chargen(&mut self) -> Vec<RecordId> {
        const HANDOFF_TOPIC: &str = "duties";
        const HANDOFF_SPEAKER: &str = "chargen captain";
        const PAPERS: &str = "chargen statssheet";
        const SPEAKER: ActorKey = ActorKey(u128::MAX);
        self.state.globals.insert(id("chargenstate"), -1.0);
        // The papers hand-in: a greeting that needs the player to hold the papers.
        let takes_papers = |f: &tes3::esp::Filter| {
            f.filter_type == FilterType::Item
                && f.id.eq_ignore_ascii_case(PAPERS)
                && f.comparison == FilterComparison::GreaterEqual
                && f.value == FilterValue::Integer(1)
        };
        let handoff: Vec<(RecordId, RecordId, String)> = self
            .content
            .records
            .iter::<tes3::esp::DialogueInfo>()
            .filter(|(_, info)| info.speaker_id.eq_ignore_ascii_case(HANDOFF_SPEAKER))
            .filter_map(|(key, info)| {
                let (topic, _) = mw_records::keys::split_info(key)?;
                let handoff = topic == HANDOFF_TOPIC
                    || (topic.starts_with("greeting") && info.filters.iter().any(takes_papers));
                handoff.then(|| (id(topic), key.clone(), info.script_text.clone()))
            })
            .collect();
        if handoff.is_empty() || !self.add_actor(SPEAKER, &id(HANDOFF_SPEAKER), "") {
            return Vec::new();
        }
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: SPEAKER, speaker_base: id(HANDOFF_SPEAKER), choice: None };
        // Before the world runs: no sheets yet (the hand-off results read none).
        let sheets = &NoSheets;
        let mut topics = Vec::new();
        let mut locals = Vec::new();
        let mut kept = Vec::new();
        let mut toggles = Vec::new();
        {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let state = ResultState { world: &self.state.world, player: &self.state.pc, env: &v };
            let mut runner = self.results.runner(state);
            for (topic, response, script) in &handoff {
                match runner.run(ResultCall { ctx: &ctx, topic, response, script }) {
                    Ok(effects) => {
                        for e in effects {
                            match e {
                                ResultEffect::AddTopic(t) if topic.as_str() == HANDOFF_TOPIC => topics.push(t),
                                ResultEffect::SetLocal { target: Target::Speaker, name, value } => locals.push((name, value)),
                                // By name: the speaker of this run is gone by then.
                                ResultEffect::SetEnabled { target: Target::Speaker, on } => {
                                    toggles.push((Target::Actor(id(HANDOFF_SPEAKER)), on));
                                }
                                ResultEffect::SetEnabled { target, on } => toggles.push((target, on)),
                                e @ (ResultEffect::Journal { .. }
                                | ResultEffect::SetJournalIndex { .. }
                                | ResultEffect::AddItem { target: Target::Player, .. }
                                | ResultEffect::RemoveItem { target: Target::Player, .. }) => kept.push(e),
                                e => debug!("new game: chargen hand-off {response}: dropped {e:?}"),
                            }
                        }
                    }
                    Err(e) => warn!("new game: chargen hand-off {response}: {e}"),
                }
            }
        }
        for report in self.results.drain_reports() {
            debug!("new game: {report}");
        }
        let told = self.journal_added.len();
        // While he is still registered: the journal text's macros may name the speaker.
        for e in kept.into_iter().chain(topics.iter().cloned().map(ResultEffect::AddTopic)) {
            let _ = self.apply(None, &ctx, e, sheets);
        }
        self.journal_added.truncate(told); // where the game starts, no news
        self.content.actors.remove(&SPEAKER);
        self.new_game_toggles = toggles;
        if !locals.is_empty() {
            self.content.chargen_locals.insert(id(HANDOFF_SPEAKER), locals);
        }
        topics
    }

    /// The `player` record's clothes into the player's bag, worn where the slot is free
    /// ([`mw_rpg::give_outfit`]): a new game, and once for a save from before they were in the
    /// bag (`mw_saves_bevy`, `PLAYER_EXT_VERSION` 2). They are no pickup, so nothing marks them new.
    pub fn give_starting_outfit(&mut self) {
        let records = &self.content.records;
        if let Some(player) = records.get::<Npc>(&id("player")) {
            mw_rpg::give_outfit(records, player, &mut self.state.pc.loadout);
        }
    }

    /// The loaded records (the console's `CenterOnCell` reads CELL, REGN, LAND and GMST).
    pub fn records(&self) -> &RecordDb {
        &self.content.records
    }

    /// As [`Self::records`], to read them while the state changes.
    pub(crate) fn records_arc(&self) -> Arc<RecordDb> {
        self.content.records.clone()
    }

    /// The same content with other records made in play over it (`created.rs`). What is built from the content
    /// (dialogue, scripts, rules) stays.
    pub(crate) fn set_records(&mut self, records: Arc<RecordDb>) {
        self.content.records = records;
    }

    /// The exterior cell name at a Morrowind grid (`None`: wilderness).
    pub fn exterior_name(&self, grid: (i32, i32)) -> Option<&str> {
        self.content.exterior_names.get(&grid).map(String::as_str)
    }

    /// The player's cell name as the dialogue's cell condition reads it (`OpenMW`
    /// `World::getCellName`; `crate::place` writes it from the player's place).
    pub fn player_cell(&self) -> &str {
        &self.content.player.cell
    }

    /// Who the people think they talk to: `identity`, or nobody in particular.
    pub fn set_player_identity(&mut self, identity: Option<&crate::chargen::PlayerIdentity>) {
        let cell = std::mem::take(&mut self.content.player.cell);
        self.content.player = ActorFacts { cell, ..player_facts(&self.content.records, identity) };
    }

    /// The player as the talk's words and conditions read them.
    #[cfg(test)]
    pub(crate) fn player(&self) -> &ActorFacts {
        &self.content.player
    }

    /// Sets [`Rpg::player_cell`].
    pub fn set_player_cell(&mut self, name: &str) {
        name.clone_into(&mut self.content.player.cell);
    }

    /// Registers an NPC the player may talk to (`false`: not an NPC record). Locals the skipped
    /// chargen left on its base record start at their value unless the actor already has one.
    pub fn add_actor(&mut self, key: ActorKey, base: &RecordId, cell: &str) -> bool {
        let db = &self.content.records;
        let Some(npc) = db.get::<Npc>(base) else { return false };
        let declared = db.get::<Script>(&id(&npc.script)).map(|s| declared_locals(&s.text)).unwrap_or_default();
        let actor = Actor {
            facts: ActorFacts::from_npc(db, npc, cell),
            base_disposition: i32::from(npc.data.disposition),
            declared,
        };
        self.content.actors.insert(key, actor);
        // A scripted placement's instance takes them when it starts (`GlobalScripts`).
        let chargen = if self.script_locals.addresses(key.0) { None } else { self.content.chargen_locals.get(base) };
        for (name, value) in chargen.into_iter().flatten() {
            self.state.locals.entry((key, name.clone())).or_insert(*value);
        }
        true
    }

    pub fn actor_name(&self, key: ActorKey) -> Option<&str> {
        self.content.actors.get(&key).map(|a| a.facts.name.as_str())
    }

    /// A registered actor's disposition toward `player`, 0..=100, as the dialogue filters read it (the game's
    /// [`DispositionModel`]); `None`: not a registered actor.
    pub fn disposition_toward(&self, speaker: ActorKey, sheets: &dyn MwSheets, player: PlayerId) -> Option<i32> {
        let actor = self.content.actors.get(&speaker)?;
        let cx = self.content.disposition_ctx(&self.state, sheets, player, speaker, actor);
        Some(self.content.disposition.disposition(&cx))
    }

    /// `base` is an NPC record (activating one talks). Talking creatures are a later slice.
    pub fn is_npc(&self, base: &RecordId) -> bool {
        self.content.records.get::<Npc>(base).is_some()
    }

    /// Is talking to `key` possible (an NPC registered by [`Rpg::add_actor`])?
    pub fn knows_actor(&self, key: ActorKey) -> bool {
        self.content.actors.contains_key(&key)
    }

    /// Result effects or journal news are waiting for [`show_events`] (check before taking, so a
    /// `ResMut<Rpg>` isn't marked changed every frame: the journal re-lays out on changes).
    pub fn has_events(&self) -> bool {
        !(self.events.is_empty() && self.journal_added.is_empty())
    }

    /// What waits here for its reader and what is open, by name: a long session must come back to the same counts.
    pub fn held(&self) -> [(&'static str, usize); 10] {
        [
            ("events", self.events.len()),
            ("journal news", self.journal_added.len()),
            ("stat commands", self.stat_commands.len()),
            ("AI pushes", self.ai_pushes.len()),
            ("trade sessions", self.sessions.len()),
            ("service events", self.service_events.len()),
            ("vetoed sales", self.vetoed_sales.len()),
            ("goods sold", self.goods_sold.len()),
            ("open lists", self.lists.len()),
            ("actors", self.content.actors.len()),
        ]
    }

    /// Message boxes and sounds since the last call.
    pub fn take_events(&mut self) -> Vec<ResultEffect> {
        std::mem::take(&mut self.events)
    }

    /// One dev-console `MWScript` line (vanilla's console, ROADMAP 1.13), run by the result
    /// runner: `selected` (the console's selection, a registered actor) is the implicit target,
    /// else the player. A line that doesn't compile, or calls a function the interpreter doesn't
    /// run yet, fails whole before any effect applies. Returns notes and what it did.
    pub fn run_console(&mut self, text: &str, selected: Option<ActorKey>, sheets: &dyn MwSheets) -> Result<Vec<String>, String> {
        use mw_script::Severity;
        /// The implicit target without a selection (never a registered actor).
        const NO_SELECTION: ActorKey = ActorKey(u128::MAX - 1);
        let speaker_base = match selected {
            Some(key) => self.content.actors.get(&key).map(|a| a.facts.id.clone()).ok_or(
                "the selection is no actor the scripts know yet (NPCs only); deselect to target the player",
            )?,
            None => id("player"),
        };
        let mut out = Vec::new();
        let parsed = mw_script::parse(text, mw_script::SourceKind::DialogueResult, mw_script::FunctionTable::vanilla());
        for d in parsed.diagnostics.iter() {
            match d.severity() {
                Severity::Error => return Err(d.to_string()),
                Severity::Repaired | Severity::Warning => out.push(format!("note: {d}")),
                Severity::Accepted => {}
            }
        }
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: selected.unwrap_or(NO_SELECTION), speaker_base, choice: None };
        // Its own runtime: the dialogue's parse cache and report-once log stay the dialogue's.
        let mut results = MwResults::new();
        let response = id("console");
        let effects = {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let state = ResultState { world: &self.state.world, player: &self.state.pc, env: &v };
            let call = ResultCall { ctx: &ctx, topic: &response, response: &response, script: text };
            results.runner(state).run(call).map_err(|e| e.to_string())?
        };
        for report in results.drain_reports() {
            match report {
                mw_rpg::ResultReport::Unhandled(name) => return Err(format!("{name}: not runnable from the console yet")),
                mw_rpg::ResultReport::Inert { reason, .. } => return Err(reason),
                mw_rpg::ResultReport::UnknownVariable(name) => out.push(format!("note: unknown variable {name}")),
                mw_rpg::ResultReport::EmptyShowMap => out.push("note: ShowMap with an empty prefix ignored".into()),
                mw_rpg::ResultReport::NamesNothing { function, name } => out.push(format!("note: {function}: {name} names nothing")),
            }
        }
        for mut effect in effects {
            if selected.is_none()
                && let ResultEffect::AddItem { target, .. }
                | ResultEffect::RemoveItem { target, .. }
                | ResultEffect::ModDisposition { target, .. }
                | ResultEffect::SetDisposition { target, .. }
                | ResultEffect::SetLocal { target, .. }
                | ResultEffect::Stats { target, .. }
                | ResultEffect::Ai { target, .. }
                | ResultEffect::SetEnabled { target, .. }
                | ResultEffect::Place { target, .. }
                | ResultEffect::Spell { target, .. }
                | ResultEffect::Say { target, .. } = &mut effect
                && *target == Target::Speaker
            {
                *target = Target::Player;
            }
            out.push(match &effect {
                ResultEffect::AddItem { target, item, count } => format!("added {count} {item} to {target:?}"),
                ResultEffect::RemoveItem { target, item, count } => format!("removed up to {count} {item} from {target:?}"),
                e => format!("{e:?}"),
            });
            // Journal/topic events reach the journal on its next change check.
            let _ = self.apply(None, &ctx, effect, sheets);
        }
        Ok(out)
    }

    /// Opens a conversation with a registered actor: the greeting, fed to a new view.
    pub fn open(&mut self, speaker: ActorKey, sheets: &dyn MwSheets) -> Option<(Talk, DialogueView)> {
        let actor = self.content.actors.get(&speaker)?;
        let name = actor.facts.name.clone();
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker, speaker_base: actor.facts.id.clone(), choice: None };
        // The guards' greetings filter on the arrest globals (`OpenMW` `startDialogue`).
        self.write_arrest_globals(ctx.player, sheets);
        let (session, out) = {
            let view = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let rules = MwRuleDialogue::new(&self.content.dialogue, &view);
            DialogueSession::open(&self.content.dialogue.db, &rules, ctx)
        };
        if !session.history().is_empty() {
            self.content.first_talk = self.state.talked.0.insert(speaker).then_some(speaker);
        }
        let mut talk = Talk {
            session,
            speaker,
            persuasion: PersuasionSession::default(),
            lines_seen: 0,
            jail_pending: false,
            sheets_sent: None,
            regreeting: false,
        };
        let mut view = DialogueView::new(name);
        view.set_skill_names(self.content.stat_names.clone());
        self.after(&mut talk, &mut view, &out, sheets);
        Some((talk, view))
    }

    /// Applies a request from the dialogue window and feeds the view: [`Rpg::request_at`] at
    /// tick 0 (tests, tools; the game passes its tick, which seeds persuasion rolls).
    pub fn request(&mut self, talk: &mut Talk, view: &mut DialogueView, request: &DialogueRequest, sheets: &dyn MwSheets) {
        self.request_at(talk, view, request, sheets, 0);
    }

    /// Applies a request from the dialogue window at simulation tick `tick` and feeds the view.
    /// Topics, choices and goodbye are session steps; [`DialogueRequest::Action`] is routed by
    /// [`Rpg::route_action`] (Persuasion options and service buttons).
    pub fn request_at(&mut self, talk: &mut Talk, view: &mut DialogueView, request: &DialogueRequest, sheets: &dyn MwSheets, tick: u64) {
        if let DialogueRequest::Action { action, option } = request {
            let _ = self.route_action(talk, view, action, option.as_ref(), sheets, tick);
            return;
        }
        let out = {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let rules = MwRuleDialogue::new(&self.content.dialogue, &v);
            request.apply(&mut talk.session, &self.content.dialogue.db, &rules)
        };
        match out {
            Ok(out) => self.after(talk, view, &out, sheets),
            Err(e) => warn!("dialogue: {request:?} refused: {e}"),
        }
        if *talk.session.state() == SessionState::Ended {
            self.end_talk(talk, sheets);
        }
    }

    /// After a session call (`OpenMW` `DialogueManager::executeTopic` / `addTopicsFromText`):
    /// learn the linked topics the speaker answers, record heard topic lines for the journal's
    /// topic index (`Journal::addTopic`), run results in the game's runner and apply their
    /// effects in call order; then refresh the view.
    fn after(&mut self, talk: &mut Talk, view: &mut DialogueView, out: &[DialogueOutput], sheets: &dyn MwSheets) {
        let ctx = talk.session.ctx().clone();
        let dlg = &self.content.dialogue;
        view.apply_outputs(&dlg.db, out);
        let mut commands = Vec::new();
        let mut effects = Vec::new();
        {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let rules = MwRuleDialogue::new(dlg, &v);
            let state = ResultState { world: &self.state.world, player: &self.state.pc, env: &v };
            let mut runner = self.results.runner(state);
            for o in out {
                match o {
                    DialogueOutput::Learned(t) if rules.speaker_answers(&ctx, t) => {
                        commands.push(RpgCommand::AddTopic(t.clone()));
                    }
                    DialogueOutput::Line { .. } => commands.extend(o.heard(&dlg.db, &v.c.actors[&ctx.speaker].facts.name)),
                    DialogueOutput::RunResult { topic, response } => {
                        let Some(info) = dlg.info(response) else { continue };
                        let call = ResultCall { ctx: &ctx, topic, response, script: &info.script_text };
                        match runner.run(call) {
                            Ok(e) => effects.extend(e),
                            Err(e) => warn!("dialogue: result of {response}: {e}"),
                        }
                    }
                    _ => {}
                }
            }
        }
        for report in self.results.drain_reports() {
            debug!("dialogue: {report}");
        }
        let mut events = Vec::new();
        for cmd in commands {
            events.extend(self.state.world.apply(cmd).unwrap_or_default());
        }
        for effect in effects {
            if let ResultEffect::ForceGreeting { target } = &effect
                && self.content.target(&ctx, target, &self.script_locals) == Some(talk.speaker)
            {
                // What this line did shows before the new greeting.
                view.apply_events(&std::mem::take(&mut events));
                self.greet_again(talk, view, sheets);
                continue;
            }
            events.extend(self.apply(Some(&mut *talk), &ctx, effect, sheets));
        }
        self.tell(view, ctx.player, &events);
        self.refresh_view(talk, view, sheets);
    }

    /// A result's `ForceGreeting` on its own speaker: the greeting is picked again in the open window, below the lines so
    /// far, and the goodbye or the choices of the line before are gone (`OpenMW` `mwgui/windowmanagerimp.cpp:1419`,
    /// `mwgui/dialogue.cpp:471` @ 4e718b50). Persuasion and a due jail stay the conversation's. Without a greeting the talk
    /// goes on as it was. A greeting that forces itself greets once more, not without end.
    fn greet_again(&mut self, talk: &mut Talk, view: &mut DialogueView, sheets: &dyn MwSheets) {
        if talk.regreeting {
            return;
        }
        self.content.first_talk = None;
        self.write_arrest_globals(talk.session.ctx().player, sheets);
        let ctx = ConversationCtx { choice: None, ..talk.session.ctx().clone() };
        let (session, out) = {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let rules = MwRuleDialogue::new(&self.content.dialogue, &v);
            DialogueSession::open(&self.content.dialogue.db, &rules, ctx)
        };
        if session.history().is_empty() {
            debug!("dialogue: ForceGreeting: {:032x} has no greeting now", talk.speaker.0);
            return;
        }
        talk.session = session;
        talk.lines_seen = 0;
        talk.regreeting = true;
        self.after(talk, view, &out, sheets);
        talk.regreeting = false;
    }

    /// What the window offers, from the state now: the action buttons (a bribe's gold, ...), the topics and the
    /// choices. After every step, and once a sheet change the step queued has landed (a joined faction, BG-403).
    pub fn refresh_view(&mut self, talk: &Talk, view: &mut DialogueView, sheets: &dyn MwSheets) {
        // The next topic list and choices see the gold and bounty the step left (`OpenMW` `updateActorKnownTopics`).
        self.write_arrest_globals(talk.session.ctx().player, sheets);
        self.refresh_actions(talk, view, sheets);
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        let rules = MwRuleDialogue::new(&self.content.dialogue, &v);
        view.refresh_from(&talk.session, &self.content.dialogue.db, &rules, &self.state.world.topics);
    }

    fn character(&mut self, ctx: &ConversationCtx, target: &Target, sheets: &dyn MwSheets) -> Option<(Holder, &mut CharacterRpg)> {
        if *target == Target::Player {
            return Some((Holder::Player(PlayerId::HOST), &mut self.state.pc));
        }
        let key = self.content.target(ctx, target, &self.script_locals)?;
        // A container is seeded from its record first (opening it later must not find an
        // empty store and skip the seed), levelled entries at the player's level.
        if let Some(record) = self.content.containers.get(&key) {
            let store = crate::inventory::container_store(&mut self.state, &self.content.records, key, record, crate::inventory::player_level(sheets));
            return Some((Holder::Actor(key), store));
        }
        Some((Holder::Actor(key), self.npc_store(key, crate::inventory::player_level(sheets))?))
    }

    /// One result-script effect, with `OpenMW`'s semantics (`apps/openmw/mwscript/
    /// dialogueextensions.cpp`, `containerextensions.cpp`, `statsextensions.cpp` at
    /// openmw-0.48.0; the `mw_rpg` runner decodes the calls, this applies them to the world).
    /// `talk`: the conversation (`None`: a console line, where `Choice` and `Goodbye` do nothing).
    fn apply(&mut self, talk: Option<&mut Talk>, ctx: &ConversationCtx, effect: ResultEffect, sheets: &dyn MwSheets) -> Vec<RpgEvent> {
        let mut events = Vec::new();
        let target_key = |rpg: &Self, t: &Target| rpg.content.target(ctx, t, &rpg.script_locals);
        match effect {
            // `Journal`: adds the stage's entry (text with macros expanded now) and sets the index.
            ResultEffect::Journal { quest, index } => {
                let cmd = {
                    let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
                    let rules = MwRuleDialogue::new(&self.content.dialogue, &v);
                    self.content.dialogue.journal_command(&self.state.world, &quest, index, self.game_time(), |t| rules.expand(ctx, t))
                };
                if let Some(cmd) = cmd {
                    events.extend(self.state.world.apply(cmd).unwrap_or_default());
                }
                if talk.is_none() && self.show_quest_notices {
                    self.journal_added.extend(events.iter().filter(|e| matches!(e, RpgEvent::JournalAdded { .. })).cloned());
                }
            }
            ResultEffect::SetJournalIndex { quest, index } => {
                events.extend(self.state.world.apply(MwDialogue::set_journal_index(&quest, index)).unwrap_or_default());
            }
            ResultEffect::AddTopic(t) => events.extend(self.state.world.apply(RpgCommand::AddTopic(t)).unwrap_or_default()),
            ResultEffect::AddItem { target, item, count } => events.extend(self.add_items(ctx, &target, &item, count, sheets)),
            ResultEffect::RemoveItem { target, item, count } => events.extend(self.remove_items(ctx, &target, &item, count, sheets)),
            ResultEffect::Choices(choices) => {
                let Some(talk) = talk else {
                    warn!("console: Choice needs a conversation");
                    return events;
                };
                if let Err(e) = talk.session.offer_choices(choices) {
                    warn!("dialogue: Choice refused: {e}");
                }
            }
            ResultEffect::Goodbye => {
                if let Some(talk) = talk {
                    talk.session.force_goodbye();
                }
            }
            ResultEffect::ModDisposition { target, delta } => {
                if let Some(k) = target_key(self, &target) {
                    self.state.npcs.modify(k, delta);
                }
            }
            ResultEffect::SetDisposition { target, value } => {
                if let Some(k) = target_key(self, &target) {
                    let base = self.content.actors.get(&k).map_or(0, |a| a.base_disposition);
                    self.state.npcs.set(k, base, value);
                }
            }
            // A script record's id names that global script's local (see `View::var`).
            ResultEffect::SetLocal { target: Target::Actor(script), name, value } if self.script_locals.is_script(&script) => {
                if !self.script_locals.set(&script, &name, value) {
                    debug!("result scripts: {script}.{name}: the script declares no such local");
                }
            }
            // A placed object's locals are its instance's (`ObjectLocals`), else the actor's store.
            ResultEffect::SetLocal { target, name, value } => {
                if let Some(placement) = self.script_locals.object_of(ctx, &target) {
                    if !self.script_locals.set_object_local(placement, &name, value) {
                        debug!("result scripts: {target:?}.{name}: its script declares no such local");
                    }
                } else if let Some(k) = target_key(self, &target) {
                    self.state.locals.insert((k, name), value);
                }
            }
            ResultEffect::SetGlobal { name, value } => {
                self.state.globals.insert(name, value);
            }
            // Its names and globals have this moment's value; the key names are the screen's ([`show_events`]).
            ResultEffect::MessageBox { text, buttons, asker } => {
                let text = self.text_for(ctx.player, &text, sheets);
                self.events.push(ResultEffect::MessageBox { text, buttons, asker });
            }
            e @ (ResultEffect::PlaySound(_) | ResultEffect::StreamMusic { .. }) => self.events.push(e),
            e @ ResultEffect::Say { .. } => self.say(ctx, e),
            // The context player's sheet, or the actor's by its key (net rule 6: never a singleton).
            ResultEffect::Stats { target, ops } => {
                let owner = match &target {
                    Target::Player => player_key(ctx.player).map(StatOwner::Player),
                    other => target_key(self, other).map(StatOwner::Actor),
                };
                if let Some(owner) = owner {
                    self.stat_commands.push(StatCommand::new(owner, CauseKind::Script, ops));
                } else {
                    debug!("result scripts: stats of {target:?} have no sheet owner");
                }
            }
            // The actor's directive stack, by its key (the walkers stack it: `send_ai_pushes`).
            ResultEffect::Ai { target, push } => self.push_ai(target_key(self, &target), &push),
            ResultEffect::Fight { target, on } => self.fight(ctx, &target, on.as_ref()),
            ResultEffect::DeathSeen { target } => self.state.deaths.seen(target_key(self, &target)),
            ResultEffect::Activate { placement, verb } => self.script_uses.activations.push((placement, verb)),
            ResultEffect::ShowRestMenu { bed } => self.script_uses.rest = Some(bed),
            ResultEffect::ForceGreeting { target } => self.script_uses.ask_greeting(target_key(self, &target)),
            ResultEffect::Spell { target, spell, learn } => self.order_spell(ctx, &target, spell, learn),
            ResultEffect::SetEnabled { target, on } => self.set_enabled(target_key(self, &target), on),
            ResultEffect::Place { target, cell, at, turn } => self.place(ctx, &target, cell.as_deref(), at, turn),
            // `View` names nothing a script can move yet, so none comes (D-doors slice 3).
            ResultEffect::MoveObject { placement, pose } => debug!("result scripts: {placement:032x} moved to {pose:?}: not in the game yet"),
            e @ (ResultEffect::Crime(_) | ResultEffect::ShowMap { .. }) => self.crime_effect(talk, ctx, e),
        }
        events
    }

    /// A `Say`'s speaker resolves now (its key as a `Ref`): the event outlives the context.
    fn say(&mut self, ctx: &ConversationCtx, say: ResultEffect) {
        let say = script_audio::resolve_say(say, |t| self.content.target(ctx, t, &self.script_locals));
        if let Some(say) = &say {
            self.line_comes(say);
        }
        self.events.extend(say);
    }

    /// A script's AI package for `actor` (`None`: its target names none).
    fn push_ai(&mut self, actor: Option<ActorKey>, push: &mw_rpg::AiPush) {
        if let Some(actor) = actor {
            self.ai_pushes.push(ScriptAiPush { actor, package: push.package() });
        } else {
            debug!("result scripts: AI push {push:?} names no actor");
        }
    }

    /// A script's `Enable` (`on`) or `Disable` of `who`: said in the overlay at once, so the next tick, a save and the
    /// next load of its cell agree; its body follows ([`crate::hidden`]).
    fn set_enabled(&mut self, who: Option<ActorKey>, on: bool) {
        let Some(who) = who else {
            debug!("result scripts: Enable or Disable names nobody");
            return;
        };
        let changed = self.content.overlay.0.write().unwrap_or_else(PoisonError::into_inner).set_disabled(PlacementId(who.0), !on);
        if changed {
            debug!("result scripts: {:032x} {}", who.0, if on { "shown" } else { "hidden" });
            self.toggled.push(PlacementId(who.0));
        }
    }

    /// The new game's own hiding and showing ([`Rpg::skip_chargen`]), once.
    fn apply_new_game_toggles(&mut self) {
        for (target, on) in std::mem::take(&mut self.new_game_toggles) {
            let who = match &target {
                Target::Actor(base) => self.script_locals.resolve_base(base).map(ActorKey),
                Target::Ref(placement) => Some(ActorKey(*placement)),
                Target::Speaker | Target::Player | Target::Stack { .. } => None,
            };
            if who.is_none() {
                debug!("new game: Enable or Disable of {target:?} names nothing placed");
            }
            self.set_enabled(who, on);
        }
    }

    /// A load replaces the new game: what it still had to hide or show is void.
    pub fn forget_new_game_toggles(&mut self) {
        self.new_game_toggles.clear();
    }

    /// A script's `StartCombat` (`on`: whom) or `StopCombat` (`None`) for `target`.
    fn fight(&mut self, ctx: &ConversationCtx, target: &Target, on: Option<&Target>) {
        let key = |t: &Target| self.content.target(ctx, t, &self.script_locals);
        let order = key(target).and_then(|actor| match on {
            None => Some(ScriptFight::Stop { actor }),
            Some(Target::Player) => player_key(ctx.player).map(|p| ScriptFight::Start { actor, target: PerceptTarget::Player(p) }),
            Some(on) => key(on).map(|k| ScriptFight::Start { actor, target: PerceptTarget::Actor(k) }),
        });
        if let Some(order) = order {
            self.fights.push(order);
        } else {
            debug!("result scripts: a fight of {target:?} with {on:?} names nobody");
        }
    }
}

// ============================================================ the app glue

/// An actor the player can talk to (registered in [`Rpg`]).
#[derive(Component)]
pub struct Talkable;

/// The open conversation, its screen and why it was opened (sent back in [`sf_rpg::talk::TalkClosed`]).
type ActiveTalk = OpenTalk<Talk>;

impl Conversation for Talk {
    fn session(&self) -> &DialogueSession {
        &self.session
    }
}

/// Whether the open talk is with `actor`.
pub(crate) fn talks_with(world: &World, actor: ActorKey) -> bool {
    world.get_resource::<ActiveTalk>().is_some_and(|a| a.talk.speaker == actor)
}

/// The player's journal "new" markers for this session. TODO(saves, ROADMAP 2.5): keep it with
/// the player's profile (`JournalSeenChanged` is the hook), not in the world save.
#[derive(Resource, Default)]
struct JournalSeenStore(JournalSeen);

/// The framework's dialogue tunables, for the game catalog (`mw_devtools_bevy` `CATALOG`).
pub use sf_rpg::TUNABLES as RPG_TUNABLES;
pub use sf_rpg_ui::TUNABLES as RPG_UI_TUNABLES;

/// The game side's dialogue tunables (the framework's are `sf_rpg::TUNABLES` and
/// `sf_rpg_ui::TUNABLES`); the game catalog lists all three.
pub const TUNABLES: &[&dyn sf_tunables_bevy::AnyDef] =
    &[
        &checks::PERCENT_PER_POINT,
        &DEV_LETTER_KEYS,
        &exchanges::EAR_HEIGHT_M,
        &look::ATTIRE_FULL_GOLD,
        &notices::NOTICES,
        &persuasion::SHOW_ODDS,
        &talk_requests::GREETING_WAIT_S,
    ];

/// Registers every dialogue tunable (the systems' own bindings come with their `add`) and binds
/// the ones [`Rpg`] reads.
pub(crate) fn register_tunables(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    app.register_tunables(sf_rpg::TUNABLES).register_tunables(sf_rpg_ui::TUNABLES).register_tunables(TUNABLES);
    app.init_resource::<mw_game_core::dev_keys::DevKeys>();
    let _ = app.add_tunable(&DEV_LETTER_KEYS).bind_resource(|k: &mut mw_game_core::dev_keys::DevKeys, v| k.on = v);
    let _ = app.add_tunable(&persuasion::SHOW_ODDS).bind_resource(|r: &mut Rpg, v| r.show_persuasion_odds = v);
    let _ = app.add_tunable(&notices::NOTICES).bind_resource(|r: &mut Rpg, v| r.show_quest_notices = v);
    let _ = app.add_tunable(&sf_rpg_ui::SHOW_STANDING).bind_resource(|r: &mut Rpg, v| r.show_standing = v);
}

/// The pack's dialogue files from `vfs` (a mod's file at the same path wins), the base folder's
/// without one. A VFS missing one (the builtin mod not mounted, a deleted file) is warned about.
pub fn pack_texts(vfs: Option<&sf_vfs::Vfs>) -> PackTexts {
    let Some(vfs) = vfs else { return PackTexts::builtin() };
    let read = |path: &str| {
        let p = sf_vfs::VfsPath::new(path).ok()?;
        vfs.read(&p).ok().and_then(|bytes| String::from_utf8(bytes).ok())
    };
    let (texts, missing) = PackTexts::read(&read);
    if !missing.is_empty() {
        warn!("dialogue: {missing:?} not in the VFS; taken from the base folder, without their lines if they are gone there too");
    }
    texts
}

/// The dialogue window, the journal and their hosting, after `DefaultPlugins`. `db`: the
/// loaded records (`None`: no actors, no dialogue). `open_ui`: `--open-ui`, a screen opened at
/// start for dev screenshots ([`OpenAtStart`]). `vfs`: the mounted profile, which serves the
/// pack's dialogue files ([`pack_texts`]).
pub fn add(app: &mut App, db: Option<Arc<RecordDb>>, open_ui: Option<String>, vfs: Option<&sf_vfs::Vfs>) {
    let Some(db) = db else { return };
    let hz = app.world().get_resource::<bevy_time::Time<bevy_time::Fixed>>().map_or(DEFAULT_TICK_HZ, barks::fixed_hz);
    let mut rpg = match Rpg::new_with(Arc::clone(&db), hz, &pack_texts(vfs)) {
        Ok(r) => r,
        Err(e) => {
            warn!("dialogue off: {e}");
            return;
        }
    };
    rpg.give_starting_outfit();
    global_scripts::add(app, &mut rpg);
    // After the scripts: they know the placed things its lines name.
    let granted = rpg.skip_chargen();
    info!("new game without chargen: {} topics from the chargen hand-off", granted.len());
    if !app.is_plugin_added::<EnhancedInputPlugin>() {
        app.add_plugins(EnhancedInputPlugin);
    }
    script_audio::add(app);
    barks::add(app);
    exchanges::add(app);
    fight_disposition::add(app);
    lab_voices::add(app);
    replies::add(app);
    checks::add(app);
    crime_hooks::add(app);
    script_uses::add(app);
    in_combat::add(app);
    talk_requests::add(app);
    talk_camera::add(app);
    crate::hidden::add(app);
    look::add(app);
    journal_open::add(app);
    words::add(app);
    register_tunables(app);
    rest_letter_keys(app);
    app.add_plugins((SfUiPlugin, UiTextPlugin, SfScreensPlugin, QuestLinePlugin, JournalUiPlugin::<Rpg>::default()))
        .add_message::<UseApproved>()
        .add_message::<ServiceEventMessage>()
        .add_message::<SaleVetoed>()
        .add_message::<GoodsSold>()
        .add_message::<ScriptAiPush>()
        .add_message::<ScriptFight>()
        .add_message::<checks::WorldEffect>()
        .add_message::<CharacterDied>()
        .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
        .insert_resource(rpg)
        .insert_resource(OpenAtStart(open_ui))
        .add_systems(
            Update,
            (
                track_actors,
                talk_on_activate.after(ActivationSystems::Default),
                talk_requests::talk_on_request,
                talk_requests::greet_for_scripts,
                open_at_start,
            )
                .chain()
                .before(ScreenSystems::Spawn),
        )
        .add_systems(
            Update,
            (
                services::sync_clock,
                (sync_ai_runs, sync_overlay, script_lines::sync).chain(),
                // The same frame as the death: a save between the two would keep the body and lose the count.
                count_deaths.after(mw_walkers_bevy::deaths::remember_deaths),
                host_dialogue,
                walk_away::close_when_apart,
                end_closed_talk,
                keep_journal_seen,
                (
                    questions::take_answers,
                    show_events.in_set(ScriptSaysSent).run_if(when(|rpg: Res<Rpg>| rpg.has_events())),
                    questions::show,
                )
                    .chain(),
                send_stat_commands,
                services::teach_spells,
                (send_ai_pushes, checks::send_world_effects).chain(),
                services::relist_services.run_if(when(|rpg: Res<Rpg>| !rpg.lists.is_empty())),
                services::send_service_events,
                services::advance_sky,
                free_camera_lock,
                pause_player,
            )
                .chain()
                .after(ScreenSystems::Input),
        );
    service_list_screen::add(app);
    spellmaking::add(app);
    travel::add(app);
    pin::add(app);
    walk_away::add(app);
    crate::quest_track::add(app);
    // The player's theme over the stock screens (records and sheets: the builtin mod's and every other mod's).
    mw_boot_bevy::ui_theme::add(app, &db);
}

/// An actor's key: its placement id (stable across cell loads, what saves address), else the
/// entity (characters not spawned from a placement).
pub fn key(e: Entity, placement: Option<&CharacterPlacement>) -> ActorKey {
    placement.map_or(ActorKey(u128::from(e.to_bits())), |p| ActorKey(p.0.0))
}

/// A player id's character key. TODO(co-op): the session roster maps a joined player's id to
/// its profile key; until then only the host has a character.
fn player_key(player: PlayerId) -> Option<PlayerKey> {
    (player == PlayerId::HOST).then_some(HOST_KEY)
}

/// The live character sheets dialogue reads ([`MwSheets`] over `sf_stats_bevy`): a player's
/// by its key, an actor's by its placement key ([`key`]), through `StatIndex`. Without stats
/// (no records) every sheet function is neutral.
#[derive(SystemParam)]
pub struct DialogueSheets<'w, 's> {
    stats: Option<Res<'w, MwStats>>,
    rules: Option<Res<'w, StatRules>>,
    index: Option<Res<'w, StatIndex>>,
    sheets: Query<'w, 's, &'static Stats>,
    books: Query<'w, 's, &'static Effects>,
    sources: Option<Res<'w, SourceTableRes>>,
    magic: Option<Res<'w, MwEffectsRes>>,
    costs: Option<Res<'w, MwEffectGmstRes>>,
    defs: Option<Res<'w, EffectTableRes>>,
    off: Option<Res<'w, EffectsOff>>,
    bolts: Option<Res<'w, BoltSettings>>,
}

/// [`MwSheets::record_book`]: what a new character of record `base` knows.
fn record_book(stats: &MwStats, base: &RecordId, magic: Option<&MwEffectsRes>, costs: Option<&MwEffectGmstRes>) -> Vec<RecordId> {
    let magic = magic.zip(costs).map(|(fx, costs)| (&*fx.0, &costs.0));
    stats.actor_ops(base).map_or_else(Vec::new, |init| stats.actor_spells(base, &init, magic))
}

/// [`MwSheets::spell_cost`]: of a spell one casts, not of a power, an ability or a disease.
#[allow(clippy::cast_possible_truncation, reason = "a whole number already (`mw_effects::spell_cost`)")]
fn cast_cost(sources: &SourceTableRes, spell: &RecordId) -> Option<i32> {
    let def = sources.0.get(spell).filter(|d| d.class == SourceClass::Cast)?;
    Some(def.cost.unwrap_or_default() as i32)
}

/// [`MwSheets::spell_idle`]: as the magic window says it.
fn spell_idle(sources: &SourceTableRes, defs: Acting, bolts: Option<&BoltSettings>, spell: &RecordId) -> Option<&'static str> {
    crate::magic_window::idle(sources.0.get(spell)?, defs, bolts.is_some_and(|b| b.enabled))
}

impl DialogueSheets<'_, '_> {
    fn book(&self, owner: StatOwner) -> Option<&[RecordId]> {
        let e = self.index.as_ref()?.get(owner)?;
        self.books.get(e).ok().map(|b| b.book.known())
    }

    fn sheet(&self, owner: StatOwner) -> Option<&Sheet> {
        let e = self.index.as_ref()?.get(owner)?;
        self.sheets.get(e).ok().map(|s| &s.sheet)
    }
}

impl MwSheets for DialogueSheets<'_, '_> {
    fn table(&self) -> Option<&MwTable> {
        self.stats.as_deref().map(|s| &*s.table)
    }

    fn player(&self, player: PlayerId) -> Option<&Sheet> {
        self.sheet(StatOwner::Player(player_key(player)?))
    }

    fn actor(&self, actor: ActorKey) -> Option<&Sheet> {
        self.sheet(StatOwner::Actor(actor))
    }

    fn rules(&self) -> Option<&Rules> {
        self.rules.as_deref().map(|r| &*r.0)
    }

    fn player_book(&self, player: PlayerId) -> Option<&[RecordId]> {
        self.book(StatOwner::Player(player_key(player)?))
    }

    fn actor_book(&self, actor: ActorKey) -> Option<&[RecordId]> {
        self.book(StatOwner::Actor(actor))
    }

    fn record_book(&self, base: &RecordId) -> Vec<RecordId> {
        self.stats.as_deref().map_or_else(Vec::new, |s| record_book(s, base, self.magic.as_deref(), self.costs.as_deref()))
    }

    fn spell_cost(&self, spell: &RecordId) -> Option<i32> {
        cast_cost(self.sources.as_deref()?, spell)
    }

    fn spell_idle(&self, spell: &RecordId) -> Option<&'static str> {
        spell_idle(self.sources.as_deref()?, Acting { defs: &self.defs.as_deref()?.0, off: self.off.as_deref() }, self.bolts.as_deref(), spell)
    }
}

/// [`DialogueSheets`] over a `&World` (the console runs with the world; take [`Rpg`] out with
/// `World::resource_scope` first).
pub struct WorldSheets<'w>(pub &'w World);

impl WorldSheets<'_> {
    fn sheet(&self, owner: StatOwner) -> Option<&Sheet> {
        let e = self.0.get_resource::<StatIndex>()?.get(owner)?;
        self.0.get::<Stats>(e).map(|s| &s.sheet)
    }

    fn book(&self, owner: StatOwner) -> Option<&[RecordId]> {
        let e = self.0.get_resource::<StatIndex>()?.get(owner)?;
        self.0.get::<Effects>(e).map(|b| b.book.known())
    }
}

impl MwSheets for WorldSheets<'_> {
    fn table(&self) -> Option<&MwTable> {
        self.0.get_resource::<MwStats>().map(|s| &*s.table)
    }

    fn player(&self, player: PlayerId) -> Option<&Sheet> {
        self.sheet(StatOwner::Player(player_key(player)?))
    }

    fn actor(&self, actor: ActorKey) -> Option<&Sheet> {
        self.sheet(StatOwner::Actor(actor))
    }

    fn rules(&self) -> Option<&Rules> {
        self.0.get_resource::<StatRules>().map(|r| &*r.0)
    }

    fn player_book(&self, player: PlayerId) -> Option<&[RecordId]> {
        self.book(StatOwner::Player(player_key(player)?))
    }

    fn actor_book(&self, actor: ActorKey) -> Option<&[RecordId]> {
        self.book(StatOwner::Actor(actor))
    }

    fn record_book(&self, base: &RecordId) -> Vec<RecordId> {
        let world = self.0;
        world.get_resource::<MwStats>().map_or_else(Vec::new, |s| record_book(s, base, world.get_resource(), world.get_resource()))
    }

    fn spell_cost(&self, spell: &RecordId) -> Option<i32> {
        cast_cost(self.0.get_resource()?, spell)
    }

    fn spell_idle(&self, spell: &RecordId) -> Option<&'static str> {
        spell_idle(self.0.get_resource()?, Acting { defs: &self.0.get_resource::<EffectTableRes>()?.0, off: self.0.get_resource() }, self.0.get_resource(), spell)
    }
}

/// The speaker's cell name for the `Cell` filter: the interior's name, or outside the name of the exterior square it
/// stands on (empty in the wilderness). BG-337: from its place, as [`crate::place`] does it for the player; the streaming
/// cell is another grid.
fn cell_name(rpg: &Rpg, e: Entity, places: &WorldPosOf) -> String {
    let Some(at) = places.location(e) else { return String::new() };
    if at.worldspace == mw_world::ids::exterior() {
        return rpg.exterior_name(mw_world::convert::grid_at(at.pos)).unwrap_or_default().to_owned();
    }
    at.worldspace.as_str().to_owned()
}

/// Characters that appear get their record's name; NPCs become talkable.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
fn track_actors(
    mut commands: Commands,
    mut rpg: ResMut<Rpg>,
    fresh: Query<(Entity, &Character, Option<&CharacterPlacement>), (Added<Character>, Without<mw_game_core::player::PlayerAvatar>)>,
    places: WorldPosOf,
) {
    for (e, character, placement) in &fresh {
        let Character::Record { id, .. } = character else { continue };
        let cell = cell_name(&rpg, e, &places);
        // The console's `find` and `prid` go by name, creatures too.
        commands.entity(e).try_insert(Name::new(id.as_str().to_owned()));
        if rpg.add_actor(key(e, placement), id, &cell) {
            commands.entity(e).try_insert(Talkable);
        }
    }
}

/// A menu (dialogue, journal) or a modal (a message box with buttons) is open: the UI has the
/// pointer, the player's controls pause and the cursor shows (BG-46: a message box alone, with
/// no menu under it, left the cursor grabbed and hidden).
pub(crate) fn menu_open(stack: &ScreenStackRes) -> bool {
    stack.0.top(Layer::Menu).is_some() || stack.0.top(Layer::Modal).is_some()
}

/// [`menu_open`] of a world that may have no screens.
pub fn menu_is_open(world: &World) -> bool {
    world.get_resource::<ScreenStackRes>().is_some_and(menu_open)
}

/// Run condition: a menu or a modal has the keyboard (development letter keys stay quiet then: a menu uses the same
/// letters).
#[allow(clippy::needless_pass_by_value)] // system parameter
pub fn menu_has_keyboard(stack: Option<Res<ScreenStackRes>>) -> bool {
    stack.is_some_and(|s| menu_open(&s))
}

/// `mw.dev.letter_keys`: the developer's plain letters work outside a test scene.
pub const DEV_LETTER_KEYS: Def<bool> = def!(bool "mw.dev.letter_keys" = false)
    .help("The developer's plain letter keys work in the game too: C weather, T and P clock, [ ] hour, V test ball, B bodies, H cloth, Y talking faces, K feet, G, O and Shift+J drawings; off: only in a test scene")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The developer's letter keys rest in the game (BG-394), and in a test scene while a menu has the keyboard: a typed name
/// is no command (BG-486).
pub(crate) fn rest_letter_keys(app: &mut App) {
    use mw_game_core::dev_keys::{DevLetterKeys, dev_keys_on};
    app.configure_sets(Update, (mw_actors_bevy::actors::DevLetterKeys, DevLetterKeys).run_if(dev_keys_on.and_then(not(menu_has_keyboard))));
}

/// The NPC the player talks to from this frame's approved uses: the last player use of an NPC
/// (`is_npc`) whose verb runs dialogue (its primary use or `talk`, [`mw_interaction::runs_default`]).
fn talk_target<'a>(
    approved: impl IntoIterator<Item = &'a UseApproved>,
    is_npc: impl Fn(sf_script_bevy::sf_script::Handle) -> bool,
) -> Option<ActorKey> {
    approved
        .into_iter()
        .filter(|a| a.activation.actor == PLAYER && runs_default(DefaultAction::Dialogue, a.verb))
        .filter(|a| is_npc(a.activation.target))
        .map(|a| ActorKey(a.activation.target.0))
        .last()
}

/// The default action of activating an NPC: talk. Reads the player's approved uses (`UseApproved`:
/// no script handled it, no gate refused it; `IN32c2`) whose target placement is an NPC
/// record ([`talk_target`]). `OpenMW` does the same in `MWClass::Npc::activate` (apps/openmw/mwclass/npc.cpp,
/// 0.49.0: `ActionTalk` for a living, non-hostile NPC); a dead one is searched instead (`body_loot.rs`), one who
/// fights the player is refused before it gets here ([`in_combat`]); sneak-pickpocket is not modelled yet.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // Bevy system params
fn talk_on_activate(
    mut commands: Commands,
    mut approved: MessageReader<UseApproved>,
    placements: Option<Res<ScriptPlacements>>,
    mut rpg: ResMut<Rpg>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    active: Option<Res<ActiveTalk>>,
    sheets: DialogueSheets,
    dead: Query<&CharacterPlacement, With<mw_walkers_bevy::physics::Dead>>,
) {
    let Some(placements) = placements else {
        approved.clear();
        return;
    };
    // A dead body is searched, never talked to (`body_loot.rs`).
    let alive = |h: sf_script_bevy::sf_script::Handle| !crate::body_loot::is_dead_body(dead.iter(), h.0);
    let talk_to = talk_target(approved.read(), |h| alive(h) && placements.get(h).is_some_and(|p| rpg.is_npc(&id(&p.record))));
    let Some(speaker) = talk_to else { return };
    if active.is_some() || menu_open(&stack) {
        return;
    }
    if rpg.knows_actor(speaker) {
        open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, speaker, &sheets, TalkCause::Activate);
    } else {
        warn!("dialogue: activated NPC {:032x} was never registered (no character spawned?)", speaker.0);
    }
}

/// Opens the dialogue window on `speaker` for `cause`. `false`: no conversation (an unknown
/// speaker); otherwise its [`sf_rpg::talk::TalkClosed`] follows when it ends (at once if the window could not go
/// on the stack: `end_closed_talk` settles it on the next pass).
fn open_dialogue(
    commands: &mut Commands,
    rpg: &mut Rpg,
    stack: &mut ScreenStackRes,
    registry: &UiRegistryRes,
    speaker: ActorKey,
    sheets: &dyn MwSheets,
    cause: TalkCause,
) -> bool {
    let Some((talk, view)) = rpg.open(speaker, sheets) else { return false };
    info!("dialogue: talking to {} ({cause:?})", rpg.actor_name(talk.speaker).unwrap_or("?"));
    ActiveTalk::show(commands, talk, view, cause);
    if let Err(e) = stack.0.push(&registry.0, DIALOGUE_SCREEN) {
        warn!("dialogue: {e:?}");
    }
    true
}

/// Dev scaffold `--open-ui <screen>`: opens `journal`, `dialogue` (with the first NPC tracked, once
/// the cell's characters are in) or a sample `message` box, once at start,
/// so `--screenshot` runs show the theme without keyboard input. Removal path: the UI test
/// scenes (`scene ui-*`) once screens get their own synthetic scene.
#[derive(Resource)]
struct OpenAtStart(Option<String>);

#[allow(clippy::too_many_arguments)] // Bevy system params
fn open_at_start(
    mut commands: Commands,
    mut open: ResMut<OpenAtStart>,
    mut stack: ResMut<ScreenStackRes>,
    mut boxes: ResMut<MessageBoxes>,
    registry: Res<UiRegistryRes>,
    seen: Res<JournalSeenStore>,
    config: Option<Res<MessageBoxConfig>>,
    mut rpg: ResMut<Rpg>,
    sheets: DialogueSheets,
) {
    let Some(screen) = open.0.take() else { return };
    match screen.as_str() {
        "journal" => {
            journal_open::open(&mut commands, &mut stack, &registry, &seen);
        }
        "message" => {
            let config = config.as_deref().cloned().unwrap_or_default();
            let text = "You have found Fargoth's ring. Return it to him?".to_owned();
            boxes.show(text, vec!["Yes".to_owned(), "No".to_owned()], &config);
        }
        "dialogue" => {
            let Some(speaker) = rpg.content.actors.keys().min().copied() else {
                open.0 = Some("dialogue".to_owned());
                return;
            };
            open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, speaker, &sheets, TalkCause::Activate);
        }
        other => warn!("--open-ui: unknown screen `{other}` (journal, dialogue, message)"),
    }
}

/// The journal's seen state outlives its window (the next opening keeps the "new" markers
/// cleared).
fn keep_journal_seen(mut changes: MessageReader<JournalSeenChanged>, mut store: ResMut<JournalSeenStore>) {
    if let Some(change) = changes.read().last() {
        store.0 = change.seen.clone();
    }
}

/// Window requests → the session (action buttons → [`Rpg::route_action`], option rows →
/// [`Rpg::pick_option`]), then the passives and option rows ([`Rpg::options_tick`]); a closed
/// conversation closes its window. The fixed tick (`StatTick`, 0 without the stats plugin)
/// seeds persuasion rolls.
fn host_dialogue(
    mut window: TalkWindow<Talk>,
    mut rpg: ResMut<Rpg>,
    sheets: DialogueSheets,
    tick: Option<Res<StatTick>>,
    mut options: checks::OptionHost,
) {
    let tick = tick.map_or(0, |t| t.0);
    let now = options.tick.as_deref().copied().unwrap_or_default();
    let settings = options.settings();
    window.answer(|mut active, mut window, requests| {
        if active.talk.sheets_sent.is_some_and(|sent| sent != tick) {
            active.talk.sheets_sent = None;
            rpg.refresh_view(&active.talk, &mut window.view, &sheets);
        }
        for request in requests {
            match (request, options.mem.as_deref_mut()) {
                (DialogueRequest::PickOption(value), Some(mem)) => {
                    if let Err(e) = rpg.pick_option(&mut active.talk, &mut window.view, *value, mem, now, &settings, &sheets) {
                        warn!("dialogue: option {value} refused: {e}");
                    }
                }
                (request, _) => rpg.request_at(&mut active.talk, &mut window.view, request, &sheets, u64::from(tick)),
            }
        }
        if *active.talk.session.state() == SessionState::Ended {
            return;
        }
        if let Some(mem) = options.mem.as_deref_mut() {
            rpg.options_tick(&mut active.talk, &mut window.view, mem, now, &settings, &sheets);
        }
        // The Persuasion odds follow the sheet as the option rows do (BG-130).
        if *active.talk.session.state() != SessionState::Ended {
            rpg.refresh_actions(&active.talk, &mut window.view, &sheets);
        }
    });
}

/// The conversation ends with its window, settled as goodbye settles it ([`Rpg::end_talk`];
/// Back closes it without one), once, whoever closed it ([`TalkEnd::settle`]). Tells whoever opened it
/// ([`sf_rpg::talk::TalkClosed`] with its cause, when the app registers the message: `talk_requests::add`).
fn end_closed_talk(
    mut ending: TalkEnd<Talk>,
    mut rpg: ResMut<Rpg>,
    sheets: DialogueSheets,
) {
    ending.settle(|active| {
        rpg.end_talk(&mut active.talk, &sheets);
        rpg.talk_closed(&active.talk);
        if active.cause == TalkCause::Arrest {
            rpg.content.alarmed.remove(&active.talk.speaker);
        }
        // A script that asks until the talk changes something asked during it too. If it still wants a talk, it asks again.
        rpg.script_uses.greetings.retain(|who| *who != active.talk.speaker);
    });
}

/// Test apps: the framework's router (`SfUiPlugin`, as [`add`] adds it), which despawns closed
/// screens' roots.
#[cfg(test)]
pub(crate) fn add_ui_router(app: &mut App) {
    app.add_plugins((bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin, SfUiPlugin));
}

/// Test apps: the ways the dialogue window closes.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum DialogueClose {
    /// A stack close before `Update`, as the router's Back.
    Back,
    /// The window's goodbye (the session ends, the host closes the window).
    Goodbye,
    /// A stack close in `PostUpdate`, after every host system, beside the router's despawn.
    PostUpdate,
    /// A stack close in `Last`, after the router's despawn.
    Last,
}

/// Test apps: closes the dialogue window on `dialogue` that way, then runs two frames (a late
/// close settles on the frame after). Returns whether the talk was still open after the
/// closing frame.
#[cfg(test)]
pub(crate) fn close_dialogue(app: &mut App, dialogue: Entity, how: DialogueClose) -> bool {
    fn close_once(mut stack: ResMut<ScreenStackRes>, mut done: Local<bool>) {
        if !*done {
            *done = stack.0.close("dialogue");
        }
    }
    match how {
        DialogueClose::Back => {
            app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
        }
        DialogueClose::Goodbye => {
            app.world_mut().write_message(DialogueRequestEvent { screen: dialogue, request: DialogueRequest::Goodbye });
        }
        DialogueClose::PostUpdate => {
            app.add_systems(PostUpdate, close_once);
        }
        DialogueClose::Last => {
            app.add_systems(Last, close_once);
        }
    }
    app.update();
    let open = app.world().contains_resource::<ActiveTalk>();
    app.update();
    open
}

/// Result scripts' sheet changes go to `sf_stats_bevy` as commands, applied on its next fixed
/// tick (stats.md S7). Checked before taking, so `Rpg` isn't marked changed every frame. An open conversation
/// rebuilds its lists after that tick ([`Talk::sheets_sent`]).
fn send_stat_commands(mut rpg: ResMut<Rpg>, active: Option<ResMut<ActiveTalk>>, tick: Option<Res<StatTick>>, mut commands: Commands) {
    if rpg.stat_commands.is_empty() {
        return;
    }
    if let (Some(mut active), Some(tick)) = (active, tick) {
        active.talk.sheets_sent = Some(tick.0);
    }
    for command in std::mem::take(&mut rpg.stat_commands) {
        commands.write_message(command);
    }
}

/// Sends the AI pushes and fight orders scripts made ([`Rpg::apply`]) to the walkers (`mw_walkers_bevy::script_ai`,
/// `script_fights`).
fn send_ai_pushes(mut rpg: ResMut<Rpg>, mut commands: Commands) {
    if rpg.ai_pushes.is_empty() && rpg.fights.is_empty() {
        return;
    }
    for order in std::mem::take(&mut rpg.fights) {
        commands.write_message(order);
    }
    for push in std::mem::take(&mut rpg.ai_pushes) {
        commands.write_message(push);
    }
}

/// Counts the walkers' deaths for quests and scripts ([`Deaths`]).
fn count_deaths(mut died: MessageReader<CharacterDied>, mut rpg: ResMut<Rpg>) {
    for d in died.read() {
        let deaths = &mut rpg.state.deaths;
        deaths.unseen.insert(ActorKey(d.placement.0));
        if let Some(record) = &d.record {
            *deaths.counts.entry(record.clone()).or_default() += 1;
            info!("{record} dead: {}", deaths.counts[record]);
        }
    }
}

/// Copies the walkers' [`AiRuns`] for the AI script reads when they changed (before the
/// dialogue on `Update` and the scripts on `FixedUpdate`).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn sync_ai_runs(runs: Option<Res<AiRuns>>, mut rpg: ResMut<Rpg>) {
    if let Some(runs) = runs
        && runs.is_changed()
    {
        rpg.content.ai_runs.clone_from(&runs);
    }
}

/// Points [`Content::overlay`] at the game's placement overlay (before whatever runs scripts: [`sync_ai_runs`]), and
/// does the new game's own hiding there the first time. A front end runs it before it captures its new-game baseline, or
/// the baseline has nobody hidden.
#[allow(clippy::needless_pass_by_value)]
pub fn sync_overlay(overlay: Option<Res<WorldOverlay>>, mut rpg: ResMut<Rpg>) {
    if let Some(overlay) = overlay
        && !Arc::ptr_eq(&overlay.0, &rpg.content.overlay.0)
    {
        rpg.content.overlay.clone_from(&overlay);
        rpg.apply_new_game_toggles();
    }
}

/// Result-script message boxes: with buttons a modal box, without a timed toast (Morrowind's
/// button-less boxes time out) or a line of the open talk, as the journal's news ([`notices`]). Sounds, voices and music go to audio ([`script_audio`], DQ-14).
#[allow(clippy::needless_pass_by_value)]
fn show_events(
    mut rpg: ResMut<Rpg>,
    mut notices: notices::Notices,
    mut scripts: Option<ResMut<GlobalScripts>>,
    keys: key_words::KeyWords,
    mut audio: script_audio::ScriptAudio,
) {
    if !rpg.has_events() {
        return;
    }
    let added = rpg.take_journal_added();
    notices.journal(&rpg, &added);
    for event in rpg.take_events() {
        let Some(event) = audio.send(event, &mut |line| notices.spoken(line)) else { continue };
        match event {
            ResultEffect::MessageBox { text, buttons, .. } if buttons.is_empty() => {
                notices.say(&rpg, keys.expand(&text));
            }
            // On screen by [`questions::show`], next.
            ResultEffect::MessageBox { text, buttons, asker } => {
                if let Some(scripts) = &mut scripts {
                    scripts.questions.pose(asker, mw_rpg::Question { text, buttons });
                }
            }
            _ => {}
        }
    }
}

/// The free camera doesn't look around while a menu is open (the mouse is the pointer), nor while the player's body is
/// driven (`mw_player_bevy::apply_mode` turns it off then; turned back on here, it flew the camera on WASD and its right
/// button grab freed and showed the cursor on the release, owner 2026-10-27).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn free_camera_lock(
    stack: Res<ScreenStackRes>,
    mode: Option<Res<mw_game_core::player::PlayerMode>>,
    mut cameras: Query<&mut FreeCameraState>,
) {
    let driven = mode.is_some_and(|m| m.body.is_some());
    let enabled = !menu_open(&stack) && !driven;
    for mut state in &mut cameras {
        if state.enabled != enabled {
            state.enabled = enabled;
        }
    }
}

/// The player's controls pause while a menu or modal is open (`PlayerMode::paused`, player.rs's
/// seam; `mw_player_bevy::grab_cursor` frees and shows the cursor then).
/// Only on our own open/close edges, so another pauser isn't overridden every frame.
#[allow(clippy::needless_pass_by_value)]
fn pause_player(stack: Res<ScreenStackRes>, mode: Option<ResMut<mw_game_core::player::PlayerMode>>, mut was_open: Local<bool>) {
    let open = menu_open(&stack);
    if open == *was_open {
        return;
    }
    *was_open = open;
    if let Some(mut mode) = mode {
        mode.paused = open;
    }
}

// ============================================================ tests

#[cfg(test)]
mod tests {
    //! The Fargoth's ring flow through the game host and the dialogue view-model (real data;
    //! skips when no Morrowind install is detected), as `mw_rpg/tests/fargoth.rs` checks it.
    use super::*;
    use crate::stats::NewGameSheets;
    use mw_install::MorrowindInstall;
    use sf_rpg::Attrs;
    use sf_rpg_ui::{Alphabet, DialogueMode, JournalScreen};

    const FARGOTH: ActorKey = ActorKey(1);
    const ARRILLE: ActorKey = ActorKey(2);

    /// Refuses every pending use while on (a stand-in for crime's lock gate).
    #[derive(Resource, Default)]
    struct Locked(bool);

    fn lock_gate(locked: Res<Locked>, mut pending: ResMut<sf_interaction_bevy::PendingUses>) {
        if locked.0 {
            for u in pending.uses_mut() {
                u.refuse(mw_interaction::TagId::of("locked"));
            }
        }
    }

    /// The speaker [`talk_target`] picks each frame (the NPC is placement 1).
    #[derive(Resource, Default)]
    struct Spoke(Vec<Option<ActorKey>>);

    fn speak(mut approved: MessageReader<UseApproved>, mut spoke: ResMut<Spoke>) {
        spoke.0.push(talk_target(approved.read(), |h| h.0 == 1));
    }

    /// `IN32c2`: an approved primary use (or `talk`) of an NPC, through the activation pipeline's
    /// gates, starts the talk with it; a gate's refusal, another verb or a non-NPC target starts
    /// nothing.
    /// A kill quest ends on the real content: Drarayne pays for her three rats, and not for two.
    #[test]
    fn three_dead_rats_end_the_rat_hunt() {
        let Some(game) = mw_testkit::vanilla() else { return };
        let (quest, rat, gold) = (id("fg_rathunt"), id("rat_cave_fgrh"), id("gold_001"));
        let drarayne = ActorKey(0xF00 << 64 | 3);
        let mut app = App::new();
        app.insert_resource(Rpg::new(game.db.clone()).unwrap()).add_message::<CharacterDied>().add_systems(Update, count_deaths);
        let mut paid = |dead: u128| {
            app.world_mut().write_message(CharacterDied { placement: PlacementId(0xF01 << 64 | dead), record: Some(rat.clone()) });
            app.update();
            let mut rpg = app.world_mut().resource_mut::<Rpg>();
            assert!(rpg.add_actor(drarayne, &id("drarayne thelas"), "Balmora"));
            rpg.state.world.quests.set_stage(quest.clone(), 30, sf_rpg::StageFlags::default());
            rpg.state.world.topics.learn(id("cave rat"));
            let before = rpg.state.pc.loadout.count(&gold);
            let (mut talk, mut view) = rpg.open(drarayne, &NoSheets).unwrap();
            rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(id("cave rat")), &NoSheets);
            rpg.state.pc.loadout.count(&gold) - before
        };
        assert_eq!((paid(1), paid(2)), (0, 0), "one dead, two dead: not done");
        assert_eq!(paid(3), 100, "three dead: paid");
    }

    #[test]
    fn an_approved_use_of_an_npc_talks_and_a_refused_one_does_not() {
        use mw_interaction::activation::verb;
        use sf_script_bevy::sf_script::Handle;
        use sf_script_bevy::{Activated, ActivationOutcome};
        let mut app = App::new();
        app.add_plugins(sf_interaction_bevy::InteractionPlugin)
            .init_resource::<Locked>()
            .init_resource::<Spoke>()
            .add_systems(Update, lock_gate.in_set(ActivationSystems::Gates))
            .add_systems(Update, speak.after(ActivationSystems::Default));
        let uses = |app: &mut App, target: u128, verb: Option<&str>| -> Option<ActorKey> {
            let verb = verb.map(|v| mw_interaction::TagId::of(v).0);
            let activation = Activated { target: Handle(target), actor: PLAYER, verb };
            app.world_mut().write_message(ActivationOutcome { activation, handled: false });
            app.update();
            app.world().resource::<Spoke>().0.last().copied().flatten()
        };
        assert_eq!(uses(&mut app, 1, None), Some(ActorKey(1)));
        assert_eq!(uses(&mut app, 1, Some(verb::TALK)), Some(ActorKey(1)));
        assert_eq!(uses(&mut app, 1, Some(verb::SIT)), None, "a pose verb talked");
        assert_eq!(uses(&mut app, 2, None), None, "not an NPC");
        app.world_mut().resource_mut::<Locked>().0 = true;
        assert_eq!(uses(&mut app, 1, None), None, "a refused use talked");
    }

    /// BG-46: a message box with buttons (Modal layer, no menu under it) pauses the player's
    /// controls, which frees and shows the cursor (`mw_player_bevy::grab_cursor`); answering it
    /// gives them back.
    #[test]
    fn a_message_box_alone_frees_the_cursor() {
        use mw_game_core::player::PlayerMode;
        let mut app = App::new();
        app.init_resource::<ScreenStackRes>()
            .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
            .add_systems(Update, pause_player);
        app.update();
        assert!(!app.world().resource::<PlayerMode>().paused);
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&mw_boot_bevy::ui_screens::screens(), "sf.message_box").unwrap();
        app.update();
        assert!(app.world().resource::<PlayerMode>().paused, "a message box keeps the cursor grabbed");
        app.world_mut().resource_mut::<ScreenStackRes>().0.close("sf.message_box");
        app.update();
        assert!(!app.world().resource::<PlayerMode>().paused);
    }

    fn last_text(view: &DialogueView) -> String {
        view.entries().rev().find_map(|e| match &e.kind { sf_rpg_ui::EntryKind::Line(l) => Some(l.text()), _ => None }).unwrap_or_default()
    }

    /// The journal screen's view-model over the game's [`JournalSource`] after the ring flow:
    /// the quest under its name, finished, both entries in the book, the ring topic indexed.
    fn journal_after_the_ring(rpg: &Rpg, quest: &RecordId, ring: &RecordId) {
        use sf_rpg_ui::{BookContent, FixedWidthMeasure, JournalCtx, LinePaginator, PageMetrics};
        let paginator = LinePaginator::new(FixedWidthMeasure { columns: 40 }, PageMetrics::default());
        let ctx = JournalCtx { world: JournalSource::world(rpg), labels: JournalSource::labels(rpg), paginator: &paginator };
        let mut screen = JournalScreen::new(Alphabet::default(), 2, JournalSeen::default());
        screen.open(&ctx, BookContent::Journal);
        let texts: Vec<_> = screen.blocks().iter().map(|b| b.text.clone()).collect();
        for entry in rpg.state.world.journal.entries() {
            assert!(texts.contains(&entry.text), "entry {:?} in the book: {texts:?}", entry.text);
        }
        assert!(screen.page_count() >= 1);
        assert!(screen.quest_list().is_empty(), "the active list hides the finished quest");
        screen.set_quest_filter(sf_rpg_ui::QuestFilter::Finished);
        assert_eq!(screen.quest_list(), std::slice::from_ref(quest));
        let row = screen.quest_model().get(quest).cloned().unwrap();
        assert_eq!(row.name, "Fargoth's Ring");
        assert!(row.finished, "{row:?}");
        assert_eq!((row.stage, row.entries), (100, 2));
        assert!(row.new, "unseen entries mark the quest new");
        assert!(screen.topic_list().contains(ring), "ring in the topic index");
        screen.open(&ctx, BookContent::Quest(quest.clone()));
        assert!(screen.blocks().iter().any(|b| b.text == "Fargoth's Ring"), "{:?}", screen.blocks());
        screen.open(&ctx, BookContent::Topic(ring.clone()));
        eprintln!("journal topic 'ring': {:?}", screen.blocks().iter().map(|b| &b.text).collect::<Vec<_>>());
        assert!(screen.blocks().len() > 1, "heard lines under the ring topic");
    }

    #[test]
    fn fargoths_ring_through_the_window() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let content = mw_records::load(&vfs, &install.game_files()).unwrap();
        let db = Arc::new(content.db);
        let sheets = NewGameSheets::from_db(db.clone()).unwrap();
        let mut rpg = Rpg::new(db).unwrap();
        rpg.give_starting_outfit(); // undressed, every NPC only says "Cover yourself!"
        assert_eq!(rpg.exterior_name((-2, -9)), Some("Seyda Neen"));
        assert!(rpg.add_actor(FARGOTH, &id("fargoth"), "Seyda Neen"));
        assert!(rpg.add_actor(ARRILLE, &id("arrille"), "Seyda Neen"));
        let (mut talk, mut view) = rpg.open(FARGOTH, &sheets).unwrap();
        assert_eq!(view.speaker(), "Fargoth");
        eprintln!("greeting: {}", last_text(&view));
        let ring = id("ring");
        assert!(rpg.state.world.topics.knows(&ring));
        assert!(view.topics().iter().any(|(k, _)| *k == ring), "ring in the topic list");

        let quest = id("ms_fargothring");
        rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(ring.clone()), &sheets);
        assert_eq!(rpg.state.world.quests.stage(&quest), 10);
        assert_eq!(view.choices().len(), 2, "{:?}", view.choices());
        assert_eq!(view.mode(), DialogueMode::Choosing);

        // "Yes, here" without the ring.
        let yes = view.choices()[1].value;
        rpg.request(&mut talk, &mut view, &DialogueRequest::Choose(yes), &sheets);
        assert_eq!(rpg.state.npcs.modifier(FARGOTH), -5);

        rpg.state.pc.loadout.add(id(RING), 1, Attrs::new()).unwrap();
        rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(ring.clone()), &sheets);
        let yes = view.choices()[1].value;
        rpg.request(&mut talk, &mut view, &DialogueRequest::Choose(yes), &sheets);
        assert_eq!(rpg.state.world.quests.stage(&quest), 100);
        assert_eq!(rpg.state.pc.loadout.count(&id(RING)), 0);
        assert_eq!(rpg.state.inventories[&FARGOTH].loadout.count(&id(RING)), 1);
        assert_eq!(rpg.state.npcs.modifier(FARGOTH), 45);
        assert_eq!(rpg.state.npcs.modifier(ARRILLE), 40);
        let entries = rpg.state.world.journal.entries();
        assert_eq!(entries.iter().map(|e| e.stage).collect::<Vec<_>>(), [Some(10), Some(100)]);
        assert!(entries.iter().all(|e| !e.text.contains('%')), "{entries:?}");
        assert_eq!(rpg.quest_name(&quest).as_deref(), Some("Fargoth's Ring"));
        // The journal's topic index has what Fargoth said about his ring.
        assert!(rpg.state.world.topics.knows(&ring));
        journal_after_the_ring(&rpg, &quest, &ring);

        rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(ring), &sheets);
        eprintln!("afterwards: {}", last_text(&view));
        rpg.request(&mut talk, &mut view, &DialogueRequest::Goodbye, &sheets);
        assert!(view.is_closed());
        let bytes = postcard::to_stdvec(&rpg.state).unwrap();
        let back: RpgState = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(back, rpg.state);
    }

    /// Owner report 2026-10-25: the Census and Excise Office NPCs showed no topics. The basic
    /// topics come from the end of chargen (Sellus Gravius's "duties" result), which a new game
    /// without chargen never ran; `skip_chargen` grants them from that data.
    #[test]
    fn census_topics_after_skipped_chargen() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let content = mw_records::load(&vfs, &install.game_files()).unwrap();
        let db = Arc::new(content.db);
        let sheets = NewGameSheets::from_db(db.clone()).unwrap();
        let cell = "Seyda Neen, Census and Excise Office";
        let topics_of = |rpg: &mut Rpg, base: &str| -> Vec<RecordId> {
            let key = ActorKey(7);
            assert!(rpg.add_actor(key, &id(base), cell));
            let (_, view) = rpg.open(key, &sheets).unwrap();
            let topics: Vec<RecordId> = view.topics().iter().map(|(k, _)| k.clone()).collect();
            eprintln!("{base}: {:?} {topics:?}", last_text(&view));
            topics
        };
        let has = |topics: &[RecordId], names: &[&str]| names.iter().all(|n| topics.contains(&id(n)));
        let basics = ["latest rumors", "little advice", "little secret"];

        // The report: before the grant the door guard lists only what his greeting named.
        let mut before = Rpg::new(db.clone()).unwrap();
        before.give_starting_outfit();
        assert!(!has(&topics_of(&mut before, "chargen door guard"), &basics[..1]));

        let mut rpg = Rpg::new(db).unwrap();
        rpg.give_starting_outfit();
        let granted = rpg.skip_chargen();
        eprintln!("granted: {granted:?}");
        assert_eq!(rpg.state.globals.get(&id("chargenstate")), Some(&-1.0));
        assert!(!rpg.content.actors.contains_key(&ActorKey(u128::MAX)), "the hand-off speaker is not left registered");
        for t in basics.iter().chain(&["my trade", "specific place", "someone in particular", "caius cosades"]) {
            assert!(granted.contains(&id(t)) && rpg.state.world.topics.knows(&id(t)), "{t} granted");
        }
        // The guard (greeting names "Imperial Legion"), Sellus Gravius, then Socucius Ergalla,
        // whose only topics in the data (imperial legion, law in morrowind, morrowind,
        // solstheim) aren't chargen grants: he lists the one the guard taught.
        assert!(has(&topics_of(&mut rpg, "chargen door guard"), &basics), "guard");
        assert!(has(&topics_of(&mut rpg, "chargen captain"), &["my trade", "caius cosades"]), "Sellus Gravius");
        assert!(has(&topics_of(&mut rpg, "chargen class"), &["imperial legion"]), "Socucius Ergalla");
    }

    /// DQ-3b: a new game without chargen starts the main quest as chargen's end does. The
    /// vanilla "duties" result: `Journal A1_1_FindSpymaster 1`, Caius' package, the directions
    /// to him and 87 gold; the papers greeting's `RemoveItem` takes nothing.
    #[test]
    fn main_quest_starts_after_skipped_chargen() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let content = mw_records::load(&vfs, &install.game_files()).unwrap();
        let db = Arc::new(content.db);
        let (quest, package, directions, gold) =
            (id("a1_1_findspymaster"), id("bk_a1_1_caiuspackage"), id("bk_a1_1_directionscaiuscosades"), id("gold_001"));
        let mut rpg = Rpg::new(db).unwrap();
        let gold_before = rpg.state.pc.loadout.count(&gold);
        assert_eq!(rpg.state.world.quests.stage(&quest), 0);
        let granted = rpg.skip_chargen();
        assert!(granted.contains(&id("caius cosades")) && rpg.state.world.topics.knows(&id("caius cosades")));
        assert_eq!(rpg.state.world.quests.stage(&quest), 1, "main quest started");
        let entry = rpg.state.world.journal.for_quest(&quest).find(|e| e.stage == Some(1));
        eprintln!("journal: {entry:?}");
        assert_eq!(entry.map(|e| e.time.day), Some(0), "written on the first day, as the clock counts");
        assert_eq!(rpg.state.pc.loadout.count(&package), 1, "Caius' package");
        assert_eq!(rpg.state.pc.loadout.count(&directions), 1, "directions to Caius");
        assert_eq!(rpg.state.pc.loadout.count(&gold), gold_before + 87, "the hand-off's gold");
        assert_eq!(rpg.state.pc.loadout.count(&id("chargen statssheet")), 0, "no papers");
        assert!(!rpg.content.actors.contains_key(&ActorKey(u128::MAX)), "the hand-off speaker is not left registered");
    }

    /// Owner report 2026-10-25: after a skipped chargen Sellus Gravius greeted "Who are you?
    /// Where are your papers?". That greeting needs no `chargen statssheet` on the player and
    /// his local `state` != -1; chargen's papers hand-in sets it to -1. `skip_chargen` leaves
    /// that local, so he gives his post-chargen greeting.
    #[test]
    fn sellus_greets_after_skipped_chargen() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let content = mw_records::load(&vfs, &install.game_files()).unwrap();
        let db = Arc::new(content.db);
        let sheets = NewGameSheets::from_db(db.clone()).unwrap();
        let cell = "Seyda Neen, Census and Excise Office";
        let (sellus, state) = (ActorKey(7), id("state"));
        let greeting = |rpg: &mut Rpg| {
            assert!(rpg.add_actor(sellus, &id("chargen captain"), cell));
            let (_, view) = rpg.open(sellus, &sheets).unwrap();
            last_text(&view)
        };
        let papers = "Where are your papers?";

        // The report, reproduced on a game that never ran the hand-off.
        let mut before = Rpg::new(db.clone()).unwrap();
        assert!(greeting(&mut before).contains(papers));

        let mut rpg = Rpg::new(db).unwrap();
        rpg.skip_chargen();
        let text = greeting(&mut rpg);
        eprintln!("Sellus Gravius: {text}");
        assert!(!text.contains(papers), "{text}");
        assert!(text.contains("Sellus Gravius"), "the post-chargen greeting names him: {text}");
        assert_eq!(rpg.state.locals.get(&(sellus, state.clone())), Some(&-1.0));
        assert_eq!(rpg.state.pc.loadout.count(&id("chargen statssheet")), 0, "no papers granted");
        // A value he already has (a later `set state`, a loaded save) is kept on re-registering.
        rpg.state.locals.insert((sellus, state.clone()), 3.0);
        assert!(rpg.add_actor(sellus, &id("chargen captain"), cell));
        assert_eq!(rpg.state.locals.get(&(sellus, state)), Some(&3.0));
    }

    /// INV-6b: the game's new-game path (`add`) puts the `player` record's clothes in the bag, worn.
    #[test]
    fn a_new_game_starts_in_the_starting_clothes_worn() {
        use tes3::esp::{Clothing, ClothingData, ClothingType, FixedString};
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for (item, clothing_type) in [("shirt", ClothingType::Shirt), ("pants", ClothingType::Pants), ("shoes", ClothingType::Shoes)] {
            let data = ClothingData { clothing_type, ..Default::default() };
            db.define(src, id(item), Clothing { id: item.into(), data, ..Default::default() }).unwrap();
        }
        let inventory = ["shirt", "pants", "shoes"].map(|i| (1, FixedString(i.into()))).to_vec();
        db.define(src, id("player"), Npc { id: "player".into(), inventory, ..Default::default() }).unwrap();
        let mut app = App::new();
        add(&mut app, Some(Arc::new(db)), None, None);
        let rpg = app.world().resource::<Rpg>();
        let mut worn: Vec<_> = mw_rpg::worn_items(&rpg.state.pc.loadout).iter().map(|i| i.as_str().to_owned()).collect();
        worn.sort();
        assert_eq!(worn, ["pants", "shirt", "shoes"]);
        let mut bag: Vec<_> = rpg.state.pc.loadout.inventory().stacks().iter().map(|s| (s.item.as_str().to_owned(), s.count)).collect();
        bag.sort();
        assert_eq!(bag, [("pants".to_owned(), 1), ("shirt".to_owned(), 1), ("shoes".to_owned(), 1)]);
    }
}
