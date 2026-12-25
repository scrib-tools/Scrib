//! The game API (scripting-adapter.md "The game API (`mw_rpg::api`)"): what an `MWScript` run may
//! read and ask for, independent of who runs it. Script hosts (the results host, `runner.rs`; the
//! script host, DQ-4b1b) only bind `mw_script::Host` calls onto it.
//!
//! - [`GameView`] answers reads: `sf_rpg` state (quests, the context player's inventory) and,
//!   through [`MwWorld`], what `mw_rpg` cannot own (globals, script variables, items held by world
//!   objects, sheets).
//! - A run ([`GameRun`]) mutates nothing: it produces [`GameOp`]s in call order, serde data the
//!   authoritative host applies on its tick (net rules 2, 5), so a run is replayable.
//! - Its [`Overlay`] makes later reads in the same run see the run's own writes, as in the
//!   original engine where every call takes effect at once.
//! - Morrowind's rules are pure functions ([`journal_stage`], [`add_count`], [`remove_count`],
//!   [`disposition`], [`stored_value`]); stat, faction and crime rules stay in `script_stats`.
//!
//! Families covered (the spec table's "built for results"): variables, journal and topics, items,
//! disposition, `Choice`/`Goodbye`, `MessageBox`/`PlaySound` events, stats.

use std::collections::HashMap;
use std::sync::Arc;

use mw_script::{AiCall, AskCall, AskFn, CrimeFn, MoveCall, PlaceCall, PlaceRead, StatCall, WorldRead};
use mw_script::ast::{Axis, Ident, Target as AstTarget, VarRef, VarType};
use mw_script::interp::store;
use mw_ui::message::{MessageArg, message_box_from_args};
use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use sf_rpg::{ActorKey, CharacterRpg, Choice, ConversationCtx, WorldRpg};
use sf_stats::StatOp;

use crate::activation::UseVerb;
use crate::barter::gold_as_001;
use crate::filter::ActorFacts;
use crate::questions::Asker;
use crate::script_ai::{AiPush, MwAi, NoAi, fights, pushes_to};
use crate::script_pose::ScriptPose;
use crate::script_stats::StatOverlay;
use crate::stats::{MwSheets, NoSheets};
use crate::text::GlobalNumber;

/// Whose state an op targets: `Speaker` is the spec's `SelfRef` (the running instance: the
/// speaker for results, the placement for local scripts), `Player` the context player
/// (`Player->`), `Actor` the spec's `Id(record)` (`"arrille"->`: an object by base id, which the
/// host resolves to a live reference).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    Speaker,
    /// The context player (`ctx.player`).
    Player,
    /// An object by base id; the host resolves it (to an `ActorKey` for actors).
    Actor(RecordId),
    /// One exact reference by its `PlacementId` (`sf_world::PlacementId.0`): a local script's
    /// self (DQ-5b), never resolved by base id, so other references of the same base are not
    /// touched.
    Ref(u128),
    /// One stack in an inventory (`mw_script::LocalKey::Stack`: the holder's id and the
    /// `StackId`): the self of a carried item's local script (DQ-5b3). Only its locals are
    /// addressable; it holds no items, sheet or disposition, so those ops do nothing.
    Stack { holder: u128, stack: u64 },
}

/// What a run asked for, in call order (also exported as `ResultEffect`). The host applies
/// these on its tick: journal through
/// [`MwDialogue::journal_command`](crate::MwDialogue::journal_command), items as `sf_rpg`
/// commands, choices and goodbye on the session, dispositions in
/// [`NpcStates`](crate::NpcStates), locals and globals in the script runtime, message boxes to
/// the UI, sounds to audio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GameOp {
    Journal {
        quest: RecordId,
        index: i32,
    },
    SetJournalIndex {
        quest: RecordId,
        index: i32,
    },
    AddTopic(RecordId),
    AddItem {
        target: Target,
        item: RecordId,
        count: u32,
    },
    RemoveItem {
        target: Target,
        item: RecordId,
        count: u32,
    },
    Choices(Vec<Choice>),
    Goodbye,
    ModDisposition {
        target: Target,
        delta: i32,
    },
    SetDisposition {
        target: Target,
        value: i32,
    },
    /// A script local of the speaker or another object, already converted to its type.
    SetLocal {
        target: Target,
        name: RecordId,
        value: f32,
    },
    /// A global (GLOB), already converted to its type.
    SetGlobal {
        name: RecordId,
        value: f32,
    },
    /// `MessageBox`: formatted text; no buttons = a notification, else a modal.
    MessageBox {
        text: String,
        buttons: Vec<String>,
        /// Whose `GetButtonPressed` hears the button ([`crate::questions`]); `None` without buttons, and from a dialogue
        /// result or the console.
        asker: Option<Asker>,
    },
    /// `PlaySound`: a sound record id (2D, at the listener).
    PlaySound(RecordId),
    /// A stat, faction or crime function's change to `target`'s sheet (`Target::Player`: the
    /// context player), as `sf_stats` ops in order; the host sends them as one stats command
    /// (stats.md S7, `script_stats.rs`).
    Stats {
        target: Target,
        ops: Vec<StatOp>,
    },
    /// An AI package function's push onto `target`'s AI (never the player or an inventory
    /// item, `script_ai.rs`). The host maps [`AiPush::package`] through
    /// `mw_ai::packages::directive` with a script source and stacks it.
    Ai {
        target: Target,
        push: AiPush,
    },
    /// `StartCombat` (`on`: whom `target` fights from now on) or `StopCombat` (`None`: every fight of `target` ends).
    /// `target` is never the player. Whether anyone involved is dead is the host's to check.
    Fight {
        target: Target,
        on: Option<Target>,
    },
    /// `[ref->]Say`: `target` speaks the voice file `path` (normalized, under `sound/`) with
    /// `subtitle`. Audio and subtitle events, never state (DQ-14).
    Say {
        target: Target,
        path: String,
        subtitle: String,
    },
    /// `StreamMusic`: play the track `path` (normalized, under `music/`) now.
    StreamMusic { path: String },
    /// `PayFine`, `PayFineThief` or `GoToJail`: crime settles the context player's bounty
    /// (dialogue-crime-hooks.md; the host maps it 1:1 to `mw_crime::MwCrimeScript`).
    Crime(CrimeCall),
    /// `ShowMap`: every exterior cell whose name starts with `prefix` (case-insensitive) is
    /// marked visited on the world map. Never empty (the hosts report an empty prefix).
    ShowMap { prefix: String },
    /// `OnDeath` read 1: `target`'s death was seen, so the next read is 0 (`OpenMW` `clearHasDied`).
    DeathSeen { target: Target },
    /// `Activate`: `placement`'s default use runs for the player, with the verb the waiting use had
    /// ([`crate::activation`]).
    Activate { placement: u128, verb: UseVerb },
    /// `ShowRestMenu`: the rest screen, on a bed or not.
    ShowRestMenu { bed: bool },
    /// `ForceGreeting`: `target` opens a talk with the context player. Never the player or an inventory item; whether
    /// `target` is there, alive and able to talk is the host's to check.
    ForceGreeting { target: Target },
    /// `Enable` (`on`) or `Disable`: `target` is back in the world, or out of it with its state kept. Never the player or
    /// an inventory item, and only when that changes something.
    SetEnabled { target: Target, on: bool },
    /// `AddSpell` (`learn`) or `RemoveSpell`: into or out of `target`'s book. A disease, a curse or an ability starts or
    /// ends with it. Whether there is such a spell is the host's to check.
    Spell { target: Target, spell: RecordId, learn: bool },
    /// A script turned or slid `placement` to `pose` ([`MoveCall`]). Absolute, and only when that changes something: of
    /// several in a tick the last one holds.
    MoveObject { placement: u128, pose: ScriptPose },
    /// `Position` (`cell`: `None`) or `PositionCell`: `target` is put at `at` (Morrowind units), turned by `turn` as written
    /// ([`PlaceCall`]). Never an inventory item; whether there is such a cell is the host's to check.
    Place { target: Target, cell: Option<String>, at: [f64; 3], turn: f64 },
}

/// A crime script call ([`GameOp::Crime`]); `mw_rpg`'s own enum, so it needs no crime crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CrimeCall {
    PayFine,
    PayFineThief,
    GoToJail,
}

/// A script's file argument as `OpenMW` resolves it (`Misc::ResourceHelpers::correctSoundPath`
/// / `correctMusicPath` at 4e718b50: `folder / file`, a normalized VFS path): `/` separators,
/// ASCII lowercase, no empty or `.` segments. The `.mp3` fallback for a missing `.wav` is the
/// player's (it needs the VFS).
pub fn asset_path(folder: &str, file: &str) -> String {
    let mut out = String::from(folder);
    for segment in file.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".") {
        out.push('/');
        out.push_str(segment);
    }
    out.make_ascii_lowercase();
    out
}

/// A script variable and its declared type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptVar {
    pub ty: VarType,
    pub value: f32,
}

/// World-side reads the API needs and `mw_rpg` does not own. The host implements it over its
/// world (ECS, placement overlay); tests use doubles.
pub trait MwWorld {
    /// A global (GLOB); `None`: no such global (reads 0, writes are dropped).
    fn global(&self, name: &RecordId) -> Option<GlobalNumber>;
    /// A script variable of `target` (the speaker's locals, `id.var`, `id->` objects);
    /// `None`: no script or no such variable (reads 0, writes are dropped).
    fn var(&self, ctx: &ConversationCtx, target: &Target, name: &RecordId) -> Option<ScriptVar>;
    /// Items held by `target` when it is not the context player (the speaker, `id->`
    /// actors and containers); the player's come from its `CharacterRpg`.
    fn item_count(&self, ctx: &ConversationCtx, target: &Target, item: &RecordId) -> u64;

    /// The character sheets the stat functions read and write (stats.md S7). Default: none,
    /// so every stat read is neutral and writes are dropped.
    fn sheets(&self) -> &dyn MwSheets {
        &NoSheets
    }

    /// What the AI reads (`GetAIPackageDone`, `GetCurrentAIPackage`) see. Default: no AI, so
    /// nothing is done and no package runs (-1).
    fn ai(&self) -> &dyn MwAi {
        &NoAi
    }

    /// `GetPCInJail`: the player was sent to jail and the sentence has not ended. Default:
    /// `false` (no crime host).
    fn pc_in_jail(&self, ctx: &ConversationCtx) -> bool {
        let _ = ctx;
        false
    }

    /// `GetPCTraveling`: the player paid for a trip and has not arrived yet. Default: `false` (no travel host).
    fn pc_traveling(&self, ctx: &ConversationCtx) -> bool {
        let _ = ctx;
        false
    }

    /// `SayDone`: no script line of `target` is coming or audible. `said`: who got a line earlier in this run, which the
    /// world does not know yet. Default: `true` (no voices), so a script that waits for its line goes on.
    fn say_done(&self, ctx: &ConversationCtx, target: &Target, said: &[&Target]) -> bool {
        let _ = (ctx, target, said);
        true
    }

    /// `GetDeadCount`: how many actors with this base record died. Default: none (no death host).
    fn deaths(&self, base: &RecordId) -> i32 {
        let _ = base;
        0
    }

    /// `OnDeath`: `target` died and no script has seen it yet. Default: `false` (no death host).
    fn died_unseen(&self, ctx: &ConversationCtx, target: &Target) -> bool {
        let _ = (ctx, target);
        false
    }

    /// `GetDisabled`: is `target` out of the world, by [`GameOp::SetEnabled`]? Default: `false` (nothing hides).
    fn disabled(&self, ctx: &ConversationCtx, target: &Target) -> bool {
        let _ = (ctx, target);
        false
    }

    /// The object `target` names, if scripts can move it: its placement, its pose now and where its record has it. A name
    /// and the object's own script give the same placement. Default: `None` (nothing moves).
    fn script_pose(&self, ctx: &ConversationCtx, target: &Target) -> Option<(u128, ScriptPose, ScriptPose)> {
        let _ = (ctx, target);
        None
    }

    /// Where `target`, which no script can move, is or was placed ([`PlaceRead`]). Default: `None` (not known).
    fn script_place(&self, ctx: &ConversationCtx, target: &Target, read: PlaceRead, axis: Axis) -> Option<f64> {
        let _ = (ctx, target, read, axis);
        None
    }

    /// A read of the moment or the place ([`WorldRead`]; `target`: whose distance). Default: 0 (no clock, no places).
    fn world_read(&self, ctx: &ConversationCtx, target: &Target, read: WorldRead<'_>) -> f64 {
        let _ = (ctx, target, read);
        0.0
    }

    /// `Random`: a whole number below `sides` (at least 1), another at each call. Default: `None` (no dice).
    fn roll(&self, sides: u32) -> Option<u32> {
        let _ = sides;
        None
    }

    /// One of the other reads of [`AskFn`]. Default: `None` (not known).
    fn ask(&self, ctx: &ConversationCtx, target: &Target, call: &AskCall) -> Option<f64> {
        let _ = (ctx, target, call);
        None
    }

    /// The actor `target` names (`None`: the player, or no such actor). Default: the speaker.
    fn actor(&self, ctx: &ConversationCtx, target: &Target) -> Option<ActorKey> {
        (*target == Target::Speaker).then_some(ctx.speaker)
    }

    /// What the records say about the actor `target` names (faction and record rank, NPC or
    /// creature); `None` for the player. Default: nothing known.
    fn facts(&self, ctx: &ConversationCtx, target: &Target) -> Option<&ActorFacts> {
        let _ = (ctx, target);
        None
    }
}

/// The game as a run sees it at its start: the run's context (`ctx.speaker` is
/// [`Target::Speaker`], `ctx.player` the context player), `sf_rpg` world state, the context
/// player's character and the host's world.
#[derive(Clone, Copy)]
pub struct GameView<'a> {
    pub ctx: &'a ConversationCtx,
    pub world: &'a WorldRpg,
    /// The character of `ctx.player`.
    pub player: &'a CharacterRpg,
    pub env: &'a dyn MwWorld,
}

impl GameView<'_> {
    /// A quest's current stage (0: not started).
    pub fn quest_stage(&self, quest: &RecordId) -> i32 {
        self.world.quests.stage(quest)
    }

    /// A global's value and width; `None`: no such global.
    pub fn global(&self, name: &RecordId) -> Option<GlobalNumber> {
        self.env.global(name)
    }

    /// A script variable of `target`; `None`: no script or no such variable.
    pub fn var(&self, target: &Target, name: &RecordId) -> Option<ScriptVar> {
        self.env.var(self.ctx, target, name)
    }

    /// How many `item`s `target` holds: the context player's from its loadout, others' from
    /// the world.
    pub fn item_count(&self, target: &Target, item: &RecordId) -> u64 {
        match target {
            Target::Player => self.player.loadout.count(item),
            other => self.env.item_count(self.ctx, other, item),
        }
    }
}

/// A run's writes, read back by its later reads (dropped with the run; the ops carry them).
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    stages: HashMap<RecordId, i32>,
    /// Item deltas per holder.
    items: HashMap<(Target, RecordId), i64>,
    vars: HashMap<(Target, RecordId), f32>,
    globals: HashMap<RecordId, f32>,
    /// A `GoToJail` ran: `GetPCInJail` reads 1 for the rest of the run (`OpenMW` sets
    /// `mPlayerInJail` at the first call).
    jailed: bool,
    /// Deaths an `OnDeath` of this run read ([`GameOp::DeathSeen`]).
    deaths_seen: Vec<Target>,
    /// Who this run showed (`true`) or hid. By key: an object and its own name are the same one.
    enabled: HashMap<ActorKey, bool>,
    /// Spells this run gave (`true`) or took.
    spells: HashMap<(Target, RecordId), bool>,
    /// Where this run moved things to, by placement: an object and its own name are the same one.
    poses: HashMap<u128, ScriptPose>,
}

/// A point a [`GameRun`] can return to ([`GameRun::rollback`]): the script host drops a faulted
/// script's writes while keeping the earlier scripts' of the same tick.
#[derive(Debug)]
pub struct Checkpoint {
    overlay: Arc<Overlay>,
    stats: StatOverlay,
    ops: usize,
}

#[cfg(test)]
impl Checkpoint {
    /// Whether `run`'s writes are still this checkpoint's, not a copy.
    pub(crate) fn shares(&self, run: &GameRun) -> bool {
        Arc::ptr_eq(&self.overlay, &run.overlay)
    }
}

/// One run: reads through the [`Overlay`] of its own writes over a [`GameView`], ops in call
/// order. Methods that write and can fail say so (`false`: unknown variable, dropped).
pub struct GameRun<'a> {
    view: GameView<'a>,
    /// Shared with the last [`Checkpoint`] until a write copies it.
    overlay: Arc<Overlay>,
    /// The run's copies of the sheets it changed.
    stats: StatOverlay,
    ops: Vec<GameOp>,
}

impl<'a> GameRun<'a> {
    pub fn new(view: GameView<'a>) -> Self {
        Self {
            view,
            overlay: Arc::default(),
            stats: StatOverlay::default(),
            ops: Vec::new(),
        }
    }

    /// The view the run started from.
    pub fn view(&self) -> GameView<'a> {
        self.view
    }

    /// The ops so far, in call order.
    pub fn ops(&self) -> &[GameOp] {
        &self.ops
    }

    /// Ends the run: its ops, in call order.
    pub fn into_ops(self) -> Vec<GameOp> {
        self.ops
    }

    /// The run as it is now; costs nothing until a write follows, which copies the overlay once.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            overlay: Arc::clone(&self.overlay),
            stats: self.stats.clone(),
            ops: self.ops.len(),
        }
    }

    /// The overlay to write to.
    fn writes(&mut self) -> &mut Overlay {
        Arc::make_mut(&mut self.overlay)
    }

    /// Back to `checkpoint`: the writes and ops since are dropped.
    pub fn rollback(&mut self, checkpoint: Checkpoint) {
        self.overlay = checkpoint.overlay;
        self.stats = checkpoint.stats;
        self.ops.truncate(checkpoint.ops);
    }

    // Variables.

    /// A global as this run sees it; `None`: no such global.
    pub fn global(&self, name: &RecordId) -> Option<f32> {
        self.overlay
            .globals
            .get(name)
            .copied()
            .or_else(|| self.view.global(name).map(GlobalNumber::as_f32))
    }

    /// Writes a global, converted to its width ([`stored_value`]); `false`: no such global.
    pub fn set_global(&mut self, name: &RecordId, value: f64) -> bool {
        let Some(global) = self.view.global(name) else {
            return false;
        };
        let value = stored_value(global_type(global), value);
        self.writes().globals.insert(name.clone(), value);
        self.ops.push(GameOp::SetGlobal {
            name: name.clone(),
            value,
        });
        true
    }

    /// A script variable of `target` as this run sees it; `None`: unknown.
    pub fn var(&self, target: &Target, name: &RecordId) -> Option<f32> {
        self.overlay
            .vars
            .get(&(target.clone(), name.clone()))
            .copied()
            .or_else(|| self.view.var(target, name).map(|v| v.value))
    }

    /// Writes a script variable of `target`, converted to its type; `false`: unknown.
    pub fn set_var(&mut self, target: &Target, name: &RecordId, value: f64) -> bool {
        let Some(var) = self.view.var(target, name) else {
            return false;
        };
        let value = stored_value(var.ty, value);
        self.writes()
            .vars
            .insert((target.clone(), name.clone()), value);
        self.ops.push(GameOp::SetLocal {
            target: target.clone(),
            name: name.clone(),
            value,
        });
        true
    }

    // Journal and topics.

    /// The quest stage this run sees.
    pub fn quest_stage(&self, quest: &RecordId) -> i32 {
        self.overlay
            .stages
            .get(quest)
            .copied()
            .unwrap_or_else(|| self.view.quest_stage(quest))
    }

    /// `Journal`: raises the stage, never lowers it ([`journal_stage`]).
    pub fn journal(&mut self, quest: &RecordId, index: i32) {
        let stage = journal_stage(self.quest_stage(quest), index);
        self.writes().stages.insert(quest.clone(), stage);
        self.ops.push(GameOp::Journal {
            quest: quest.clone(),
            index,
        });
    }

    /// `SetJournalIndex`: sets the stage, lower or higher.
    pub fn set_journal_index(&mut self, quest: &RecordId, index: i32) {
        self.writes().stages.insert(quest.clone(), index);
        self.ops.push(GameOp::SetJournalIndex {
            quest: quest.clone(),
            index,
        });
    }

    pub fn add_topic(&mut self, topic: RecordId) {
        self.ops.push(GameOp::AddTopic(topic));
    }

    // Items.

    /// How many `item`s `target` holds as this run sees it; a gold pile asks for coins ([`gold_as_001`], as the two below).
    pub fn item_count(&self, target: &Target, item: &RecordId) -> i64 {
        let item = &gold_as_001(item);
        let delta = self
            .overlay
            .items
            .get(&(target.clone(), item.clone()))
            .copied()
            .unwrap_or(0);
        i64::try_from(self.view.item_count(target, item))
            .unwrap_or(i64::MAX)
            .saturating_add(delta)
    }

    /// `AddItem`: nothing for a count below 1 or an empty id ([`add_count`]).
    pub fn add_item(&mut self, target: Target, item: RecordId, count: i32) {
        let Some(count) = add_count(count) else {
            return;
        };
        if item.as_str().is_empty() {
            return;
        }
        let item = gold_as_001(&item);
        self.shift_items(&target, &item, i64::from(count));
        self.ops.push(GameOp::AddItem {
            target,
            item,
            count,
        });
    }

    /// `RemoveItem`: at most what `target` holds ([`remove_count`]); nothing when that is 0.
    pub fn remove_item(&mut self, target: Target, item: RecordId, count: i32) {
        let Some(count) = remove_count(self.item_count(&target, &item), count) else {
            return;
        };
        let item = gold_as_001(&item);
        self.shift_items(&target, &item, -i64::from(count));
        self.ops.push(GameOp::RemoveItem {
            target,
            item,
            count,
        });
    }

    fn shift_items(&mut self, target: &Target, item: &RecordId, delta: i64) {
        *self
            .writes()
            .items
            .entry((target.clone(), item.clone()))
            .or_default() += delta;
    }

    // Disposition (applied and clamped by the host, `NpcStates`, [`disposition`]).

    pub fn set_disposition(&mut self, target: Target, value: i32) {
        self.ops.push(GameOp::SetDisposition { target, value });
    }

    pub fn mod_disposition(&mut self, target: Target, delta: i32) {
        self.ops.push(GameOp::ModDisposition { target, delta });
    }

    // Dialogue session.

    pub fn choice(&mut self, choices: Vec<Choice>) {
        self.ops.push(GameOp::Choices(choices));
    }

    pub fn goodbye(&mut self) {
        self.ops.push(GameOp::Goodbye);
    }

    // Events.

    /// Formats as `OpenMW` (`mw_ui::message::message_box_from_args`: values first, then as many
    /// buttons as there are quoted strings among the rest, at most 10). Text defines
    /// (`^PCName`) are left for the host, as `OpenMW` expands them after formatting. With buttons, `asker` hears the answer.
    /// `true`: it has buttons.
    pub fn message_box(&mut self, format: &str, args: &[MessageArg], asker: Option<Asker>) -> bool {
        let message = message_box_from_args(format, args);
        let asks = message.is_modal();
        self.ops.push(GameOp::MessageBox {
            text: message.text,
            buttons: message.buttons,
            asker: asker.filter(|_| asks),
        });
        asks
    }

    pub fn play_sound(&mut self, sound: RecordId) {
        self.ops.push(GameOp::PlaySound(sound));
    }

    /// `Say` (`OpenMW` `soundextensions.cpp` `OpSay` at 4e718b50): the voice file under
    /// `sound/`, the text as its subtitle.
    pub fn say(&mut self, target: Target, file: &str, text: &str) {
        self.ops.push(GameOp::Say { target, path: asset_path("sound", file), subtitle: text.to_owned() });
    }

    /// `SayDone`: the world's [`MwWorld::say_done`], told whose lines this run already holds. `OpenMW` at 4e718b50
    /// (`soundextensions.cpp` `OpSayDone`, `mwsound/soundmanagerimp.cpp` `sayDone`) answers 0 only while the voice plays,
    /// not while its file still loads (`mSaySoundsQueue`): a script that asks right after its `Say` would go on and cut the
    /// line. We count a line from its `Say` on.
    pub fn say_done(&self, target: &Target) -> bool {
        let said: Vec<&Target> = self.ops.iter().filter_map(|op| if let GameOp::Say { target, .. } = op { Some(target) } else { None }).collect();
        self.view.env.say_done(self.view.ctx, target, &said)
    }

    /// `StreamMusic` (`OpStreamMusic`): the track under `music/`.
    pub fn stream_music(&mut self, file: &str) {
        self.ops.push(GameOp::StreamMusic { path: asset_path("music", file) });
    }

    // Stats, factions, crime (`script_stats`).

    /// Runs a stat function on `target`: what it reads (0 for writes); a write appends its
    /// [`GameOp::Stats`] and later reads in the run see it.
    pub fn stat(&mut self, target: &Target, call: &StatCall) -> f64 {
        self.stats.call(self.view.ctx, self.view.env, target, call, &mut self.ops)
    }

    // Crime and map (dialogue-crime-hooks.md).

    /// `PayFine`, `PayFineThief`, `GoToJail`: appends its [`GameOp::Crime`]; `GoToJail` also
    /// puts the player in jail for the rest of the run ([`GameRun::pc_in_jail`]).
    pub fn crime(&mut self, call: CrimeCall) {
        if call == CrimeCall::GoToJail {
            self.writes().jailed = true;
        }
        self.ops.push(GameOp::Crime(call));
    }

    /// A crime function as both script hosts run it: the three settles append their op (0),
    /// `GetPCInJail` reads [`GameRun::pc_in_jail`] (1 or 0).
    pub fn crime_fn(&mut self, f: CrimeFn) -> f64 {
        match f {
            CrimeFn::PayFine => self.crime(CrimeCall::PayFine),
            CrimeFn::PayFineThief => self.crime(CrimeCall::PayFineThief),
            CrimeFn::GoToJail => self.crime(CrimeCall::GoToJail),
            CrimeFn::GetPcInJail => return f64::from(u8::from(self.pc_in_jail())),
        }
        0.0
    }

    /// `GetPCInJail` as this run sees it: a `GoToJail` earlier in the run, or the world's
    /// [`MwWorld::pc_in_jail`].
    pub fn pc_in_jail(&self) -> bool {
        self.overlay.jailed || self.view.env.pc_in_jail(self.view.ctx)
    }

    /// `GetPCTraveling` as this run sees it: the world's [`MwWorld::pc_traveling`].
    pub fn pc_traveling(&self) -> bool {
        self.view.env.pc_traveling(self.view.ctx)
    }

    /// `GetDeadCount`: the world's [`MwWorld::deaths`].
    pub fn dead_count(&self, base: &RecordId) -> i32 {
        self.view.env.deaths(base)
    }

    /// The world's [`MwWorld::world_read`].
    pub fn world_read(&self, target: &Target, read: WorldRead<'_>) -> f64 {
        self.view.env.world_read(self.view.ctx, target, read)
    }

    /// `OnDeath`: `true` once per death of `target` ([`MwWorld::died_unseen`]); a true read appends
    /// [`GameOp::DeathSeen`], so later reads, in this run too, are false.
    pub fn on_death(&mut self, target: &Target) -> bool {
        if self.overlay.deaths_seen.contains(target) || !self.view.env.died_unseen(self.view.ctx, target) {
            return false;
        }
        self.writes().deaths_seen.push(target.clone());
        self.ops.push(GameOp::DeathSeen { target: target.clone() });
        true
    }

    /// `GetDisabled` as this run sees it: its own `Enable` and `Disable`, else the world's [`MwWorld::disabled`]. The
    /// player, an inventory item and nobody are never hidden.
    pub fn disabled(&self, target: &Target) -> bool {
        self.view.env.actor(self.view.ctx, target).is_some_and(|key| match self.overlay.enabled.get(&key) {
            Some(on) => !on,
            None => self.view.env.disabled(self.view.ctx, target),
        })
    }

    /// `target` is a name no placement or actor answers to: hiding it hides nothing.
    pub fn names_nothing(&self, target: &Target) -> bool {
        matches!(target, Target::Actor(_)) && self.view.env.actor(self.view.ctx, target).is_none()
    }

    /// `Enable` (`on`) or `Disable`: appends [`GameOp::SetEnabled`] when that changes something (scripts say it every
    /// tick); nothing for the player, an inventory item or nobody (`OpenMW` `mwworld/worldimp.cpp` `World::disable`
    /// @ 4e718b50 refuses the player and skips what is in no cell).
    pub fn set_enabled(&mut self, target: &Target, on: bool) {
        let Some(key) = self.view.env.actor(self.view.ctx, target) else { return };
        if self.disabled(target) == on {
            self.writes().enabled.insert(key, on);
            self.ops.push(GameOp::SetEnabled { target: target.clone(), on });
        }
    }

    /// A [`MoveCall`] on `target`: appends [`GameOp::MoveObject`] when that changes its pose. `None`: scripts do not move it.
    pub fn move_object(&mut self, target: &Target, call: MoveCall) -> Option<()> {
        let (placement, now, start) = self.pose_of(target)?;
        let pose = now.change(call, &start, self.world_read(target, WorldRead::SecondsPassed));
        if pose != now {
            self.writes().poses.insert(placement, pose);
            self.ops.push(GameOp::MoveObject { placement, pose });
        }
        Some(())
    }

    /// `Position` or `PositionCell`: appends its [`GameOp::Place`]; nothing for an inventory item. Reads of the same run
    /// still see the old place.
    pub fn place(&mut self, target: &Target, to: PlaceCall) {
        if !matches!(target, Target::Stack { .. }) {
            self.ops.push(GameOp::Place { target: target.clone(), cell: to.cell, at: to.at, turn: to.turn });
        }
    }

    /// Where `target` is or was placed, as this run sees it; `None`: not known.
    pub fn placed(&self, target: &Target, read: PlaceRead, axis: Axis) -> Option<f64> {
        let Some((_, now, start)) = self.pose_of(target) else {
            return self.view.env.script_place(self.view.ctx, target, read, axis);
        };
        let of = if matches!(read, PlaceRead::Angle | PlaceRead::Pos) { now } else { start };
        Some(of.read(read, axis))
    }

    /// [`MwWorld::script_pose`] with this run's own moves.
    fn pose_of(&self, target: &Target) -> Option<(u128, ScriptPose, ScriptPose)> {
        let (placement, now, start) = self.view.env.script_pose(self.view.ctx, target)?;
        Some((placement, self.overlay.poses.get(&placement).copied().unwrap_or(now), start))
    }

    /// An [`AskCall`] on `target`: the world's answer over this run's own spells, or a [`GameOp::Spell`]. `None`: not known.
    pub fn ask(&mut self, target: &Target, call: &AskCall) -> Option<f64> {
        let spell = || (target.clone(), rid(&call.ids[0]));
        match call.function {
            AskFn::Random => {
                // `OpenMW` ends the script over a negative number; 0 reads 0.
                let sides = u32::try_from(mw_script::interp::to_int(call.value)).ok().filter(|&n| n > 0);
                sides.map_or(Some(0.0), |n| self.view.env.roll(n).map(f64::from))
            }
            AskFn::AddSpell | AskFn::RemoveSpell => {
                let learn = call.function == AskFn::AddSpell;
                let key = spell();
                // A carried thing has no book.
                if !matches!(target, Target::Stack { .. }) && !key.1.as_str().is_empty() {
                    self.ops.push(GameOp::Spell { target: key.0.clone(), spell: key.1.clone(), learn });
                    self.writes().spells.insert(key, learn);
                }
                Some(0.0)
            }
            AskFn::HasSpell if let Some(&known) = self.overlay.spells.get(&spell()) => Some(f64::from(u8::from(known))),
            _ => self.view.env.ask(self.view.ctx, target, call),
        }
    }

    /// `ShowMap`: appends its [`GameOp::ShowMap`]; `false` (and no op) for an empty prefix, which
    /// `OpenMW` refuses (`guiextensions.cpp` `OpShowMap` throws and ends the script).
    pub fn show_map(&mut self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return false;
        }
        self.ops.push(GameOp::ShowMap { prefix: prefix.to_owned() });
        true
    }

    /// `Activate` of `placement`.
    pub fn activate(&mut self, placement: u128, verb: UseVerb) {
        self.ops.push(GameOp::Activate { placement, verb });
    }

    /// `ShowRestMenu`.
    pub fn show_rest_menu(&mut self, bed: bool) {
        self.ops.push(GameOp::ShowRestMenu { bed });
    }

    /// `ForceGreeting`; on the player or an inventory item it does nothing (`OpenMW` refuses a non-actor,
    /// `mwscript/dialogueextensions.cpp` `OpForceGreeting` @ 4e718b50).
    pub fn force_greeting(&mut self, target: &Target) {
        if fights(target) {
            self.ops.push(GameOp::ForceGreeting { target: target.clone() });
        }
    }

    // AI packages (`script_ai`).

    /// Runs an AI package function on `target`: a read returns the world's answer
    /// ([`MwWorld::ai`]: `GetAIPackageDone` 1 or 0, `GetCurrentAIPackage` the type id or -1); a
    /// push appends its [`GameOp::Ai`], a fight order its [`GameOp::Fight`], and returns 0.
    pub fn ai(&mut self, target: &Target, call: &AiCall) -> f64 {
        let ai = self.view.env.ai();
        match call {
            AiCall::PackageDone => f64::from(u8::from(ai.package_done(self.view.ctx, target))),
            AiCall::CurrentPackage => f64::from(ai.current_package(self.view.ctx, target)),
            AiCall::StartCombat { .. } | AiCall::StopCombat => {
                if fights(target) {
                    let on = if let AiCall::StartCombat { target } = call { Some(object(target)) } else { None };
                    self.ops.push(GameOp::Fight { target: target.clone(), on });
                }
                0.0
            }
            _ => {
                if let Some(push) = AiPush::from_call(call)
                    && pushes_to(target, &push)
                {
                    self.ops.push(GameOp::Ai { target: target.clone(), push });
                }
                0.0
            }
        }
    }
}

// Morrowind rules (pure).

/// `Journal`'s stage after writing `index` at `current`: it raises, never lowers.
pub fn journal_stage(current: i32, index: i32) -> i32 {
    current.max(index)
}

/// `AddItem`'s count: `None` (nothing happens) below 1.
pub fn add_count(asked: i32) -> Option<u32> {
    u32::try_from(asked).ok().filter(|&n| n >= 1)
}

/// `RemoveItem`'s count: at most what is `held`; `None` (nothing happens) when that is below 1.
pub fn remove_count(held: i64, asked: i32) -> Option<u32> {
    u32::try_from(i64::from(asked).min(held))
        .ok()
        .filter(|&n| n >= 1)
}

/// The disposition filters and scripts see: base plus the scripted modifier, clamped to 0..=100.
pub fn disposition(base: i32, modifier: i32) -> i32 {
    base.saturating_add(modifier).clamp(0, 100)
}

/// A value written to a variable of type `ty`, as the variable keeps it (`mw_script`'s `store`:
/// integer widths wrap, floats narrow).
#[allow(clippy::cast_possible_truncation)]
pub fn stored_value(ty: VarType, value: f64) -> f32 {
    store(ty, value) as f32
}

/// The variable type a global resolves as: integers as `long` (`GlobalNumber` keeps no width).
pub fn global_type(global: GlobalNumber) -> VarType {
    match global {
        GlobalNumber::Int(_) => VarType::Long,
        GlobalNumber::Float(_) => VarType::Float,
    }
}

// Bindings from `mw_script`'s AST (shared by the hosts).

pub(crate) fn rid(id: &Ident) -> RecordId {
    RecordId::new(&id.key)
}

/// The target a call names (implicit = the running instance).
pub(crate) fn target(t: &AstTarget) -> Target {
    match t {
        AstTarget::Implicit => Target::Speaker,
        AstTarget::Explicit(id) => object(id),
    }
}

/// The target an object name names (`player` = the context player).
pub(crate) fn object(id: &Ident) -> Target {
    if id.key == "player" {
        Target::Player
    } else {
        Target::Actor(rid(id))
    }
}

/// Where a variable lives: `(None, name)` a global, `(Some(target), name)` a script variable of
/// `target`; `None` for what the interpreter keeps itself.
pub(crate) fn owner(var: &VarRef) -> Option<(Option<Target>, &Ident)> {
    match var {
        VarRef::Global(name) => Some((None, name)),
        VarRef::Speaker(name) | VarRef::Name(name) => Some((Some(Target::Speaker), name)),
        VarRef::Member { object: o, var } => Some((Some(object(o)), var)),
        VarRef::Local(_) | VarRef::Undeclared(_) => None,
    }
}

/// How an unknown variable is reported (`global x`, `speaker.x`, `id.x`).
pub(crate) fn unknown_name(owner: Option<&Target>, name: &Ident) -> String {
    match owner {
        None => format!("global {}", name.key),
        Some(Target::Speaker) => format!("speaker.{}", name.key),
        Some(Target::Player) => format!("player.{}", name.key),
        Some(Target::Actor(a)) => format!("{a}.{}", name.key),
        Some(Target::Ref(p)) => format!("ref {p:032x}.{}", name.key),
        Some(Target::Stack { holder, stack }) => format!("stack {holder:032x}/{stack}.{}", name.key),
    }
}
