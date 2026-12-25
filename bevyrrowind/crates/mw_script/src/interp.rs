//! Native `MWScript` interpreter over the resolved AST (rpg-adapter.md "As built (W3)").
//!
//! The vertical slice runs dialogue results here while the Luau runtime is parked (owner
//! 2026-10-18). It walks the same AST the emitter translates and keeps the emitter's numeric
//! semantics (`emit.rs` "Numeric semantics"): expressions evaluate in `f64`, comparisons
//! compare values, and only **assignment** converts through [`store`].
//!
//! The interpreter owns control flow and the running instance's locals; everything that
//! touches game state goes through a [`Host`]: variables outside the instance (globals,
//! `id.var`, speaker locals), the [`Builtin`] functions, and [`Host::unhandled`] for the
//! rest of the function table (neutral value, the host reports it). Runaway loops stop at
//! [`Interpreter::step_limit`] with [`RunError::StepLimit`].
//!
//! `MessageBox` is not formatted here: the interpreter evaluates the number arguments and hands
//! the format and the [`MessageArg`]s, split as the parser kept them, to
//! [`Host::message_box`]; the host formats with `mw_ui::message::message_box_from_args`
//! (`OpenMW`'s formatter and button rule; this crate stays dependency-free).

use crate::ast::{
    Arg, ArithOp, Axis, Call, Expr, Ident, Script, Stmt, StmtKind, Target, VarRef, VarType,
};
use crate::functions::{Function, FunctionTable, Returns};
use crate::lexer::CmpOp;
use crate::aifn::{AiCall, AiFn};
use crate::askfn::{AskCall, AskFn};
use crate::statfn::{StatCall, StatFn};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

/// `mw.script.step_limit`: statements and loop tests one run may execute before it is stopped
/// ([`RunError::StepLimit`]). Vanilla scripts finish in far fewer; only a `While` that never ends
/// reaches it. [`Interpreter::new`] starts from the default; the host sets
/// [`Interpreter::step_limit`] from the tunable store.
pub const STEP_LIMIT: Def<u32> = def!(count "mw.script.step_limit" = 100_000)
    .range(1_000, 10_000_000)
    .unit(Unit::Count)
    .help("Statements one legacy script run may execute before it is stopped and reported")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.script.rest`: skip a script whose last run asked for nothing while nothing it read has changed
/// ([`crate::InstanceHost::version`]). Off: every script runs in every tick, with the same result.
pub const REST: Def<bool> = def!(bool "mw.script.rest" = true)
    .help("Legacy scripts whose inputs did not change are not run again (off: all run in every tick, same result)")
    .source(Source::Reference("no counterpart: OpenMW runs every script in every frame (mwworld/localscripts.cpp)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The interpreter's tunables (the catalogue list).
pub const SCRIPT_TUNABLES: &[&dyn AnyDef] = &[&STEP_LIMIT, &crate::locals::ACTIVE_RADIUS, &REST];

/// The functions the interpreter dispatches to typed [`Host`] methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
    Journal,
    SetJournalIndex,
    GetJournalIndex,
    AddTopic,
    Choice,
    Goodbye,
    AddItem,
    RemoveItem,
    GetItemCount,
    SetDisposition,
    ModDisposition,
    MessageBox,
    PlaySound,
    Say,
    SayDone,
    StreamMusic,
    StartScript,
    StopScript,
    ScriptRunning,
    PayFine,
    PayFineThief,
    GoToJail,
    GetPcInJail,
    GetPcTraveling,
    GetDeadCount,
    OnDeath,
    ShowMap,
    MenuMode,
    GetSecondsPassed,
    GetPcCell,
    CellChanged,
    GetDistance,
    OnActivate,
    Activate,
    ShowRestMenu,
    ForceGreeting,
    Enable,
    Disable,
    GetDisabled,
    Rotate,
    RotateWorld,
    Move,
    MoveWorld,
    SetAngle,
    SetAtStart,
    GetAngle,
    GetPos,
    GetStartingAngle,
    GetStartingPos,
    GetButtonPressed,
    Position,
    PositionCell,
}

/// A call that turns or slides an object ([`Host::move_object`]): degrees or Morrowind units per second, `SetAngle` degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveCall {
    /// Turns it by its own angle of this axis.
    Rotate(Axis, f64),
    /// Turns it about the world's axis.
    RotateWorld(Axis, f64),
    /// Slides it along its own axis.
    Move(Axis, f64),
    /// Slides it along the world's axis.
    MoveWorld(Axis, f64),
    SetAngle(Axis, f64),
    /// `SetAtStart`: back to where its record has it.
    AtStart,
}

impl MoveCall {
    /// The function's name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Rotate(..) => "Rotate",
            Self::RotateWorld(..) => "RotateWorld",
            Self::Move(..) => "Move",
            Self::MoveWorld(..) => "MoveWorld",
            Self::SetAngle(..) => "SetAngle",
            Self::AtStart => "SetAtStart",
        }
    }
}

/// `Position` and `PositionCell` ([`Host::place`]): where somebody or something is put.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceCall {
    /// The cell's name as written (`PositionCell`); `None`: `Position`.
    pub cell: Option<String>,
    /// Morrowind units.
    pub at: [f64; 3],
    /// The turn as written: degrees for the player, for others `OpenMW` converts to radians twice (as `Morrowind.exe`).
    pub turn: f64,
}

impl PlaceCall {
    /// The function's name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        if self.cell.is_some() { "PositionCell" } else { "Position" }
    }
}

/// What a script reads of where an object is ([`Host::placed`]): degrees or Morrowind units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceRead {
    Angle,
    Pos,
    /// Where its record has it.
    StartAngle,
    StartPos,
}

impl PlaceRead {
    /// The function's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Angle => "GetAngle",
            Self::Pos => "GetPos",
            Self::StartAngle => "GetStartingAngle",
            Self::StartPos => "GetStartingPos",
        }
    }
}

/// What a script reads of the moment and the place it runs in ([`Host::world`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldRead<'a> {
    /// `MenuMode`: 1 while a menu is open.
    MenuMode,
    /// `GetSecondsPassed`: the length of this script tick in seconds.
    SecondsPassed,
    /// `GetPCCell`: 1 while the player's cell name starts with this, any case.
    PcCell(&'a Ident),
    /// `CellChanged`: 1 on the first tick in a new cell.
    CellChanged,
    /// `GetDistance`: from the target to the nearest of this, in Morrowind units; the largest `f32` when they are not in the same space.
    Distance(&'a Ident),
}

impl Builtin {
    pub const ALL: [Builtin; 52] = [
        Builtin::Journal,
        Builtin::SetJournalIndex,
        Builtin::GetJournalIndex,
        Builtin::AddTopic,
        Builtin::Choice,
        Builtin::Goodbye,
        Builtin::AddItem,
        Builtin::RemoveItem,
        Builtin::GetItemCount,
        Builtin::SetDisposition,
        Builtin::ModDisposition,
        Builtin::MessageBox,
        Builtin::PlaySound,
        Builtin::Say,
        Builtin::SayDone,
        Builtin::StreamMusic,
        Builtin::StartScript,
        Builtin::StopScript,
        Builtin::ScriptRunning,
        Builtin::PayFine,
        Builtin::PayFineThief,
        Builtin::GoToJail,
        Builtin::GetPcInJail,
        Builtin::GetPcTraveling,
        Builtin::GetDeadCount,
        Builtin::OnDeath,
        Builtin::ShowMap,
        Builtin::MenuMode,
        Builtin::GetSecondsPassed,
        Builtin::GetPcCell,
        Builtin::CellChanged,
        Builtin::GetDistance,
        Builtin::OnActivate,
        Builtin::Activate,
        Builtin::ShowRestMenu,
        Builtin::ForceGreeting,
        Builtin::Enable,
        Builtin::Disable,
        Builtin::GetDisabled,
        Builtin::Rotate,
        Builtin::RotateWorld,
        Builtin::Move,
        Builtin::MoveWorld,
        Builtin::SetAngle,
        Builtin::SetAtStart,
        Builtin::GetAngle,
        Builtin::GetPos,
        Builtin::GetStartingAngle,
        Builtin::GetStartingPos,
        Builtin::GetButtonPressed,
        Builtin::Position,
        Builtin::PositionCell,
    ];

    /// The function table's canonical name.
    pub fn name(self) -> &'static str {
        match self {
            Builtin::Journal => "Journal",
            Builtin::SetJournalIndex => "SetJournalIndex",
            Builtin::GetJournalIndex => "GetJournalIndex",
            Builtin::AddTopic => "AddTopic",
            Builtin::Choice => "Choice",
            Builtin::Goodbye => "Goodbye",
            Builtin::AddItem => "AddItem",
            Builtin::RemoveItem => "RemoveItem",
            Builtin::GetItemCount => "GetItemCount",
            Builtin::SetDisposition => "SetDisposition",
            Builtin::ModDisposition => "ModDisposition",
            Builtin::MessageBox => "MessageBox",
            Builtin::PlaySound => "PlaySound",
            Builtin::Say => "Say",
            Builtin::SayDone => "SayDone",
            Builtin::StreamMusic => "StreamMusic",
            Builtin::StartScript => "StartScript",
            Builtin::StopScript => "StopScript",
            Builtin::ScriptRunning => "ScriptRunning",
            Builtin::PayFine => "PayFine",
            Builtin::PayFineThief => "PayFineThief",
            Builtin::GoToJail => "GoToJail",
            Builtin::GetPcInJail => "GetPCInJail",
            Builtin::GetPcTraveling => "GetPCTraveling",
            Builtin::GetDeadCount => "GetDeadCount",
            Builtin::OnDeath => "OnDeath",
            Builtin::ShowMap => "ShowMap",
            Builtin::MenuMode => "MenuMode",
            Builtin::GetSecondsPassed => "GetSecondsPassed",
            Builtin::GetPcCell => "GetPCCell",
            Builtin::CellChanged => "CellChanged",
            Builtin::GetDistance => "GetDistance",
            Builtin::OnActivate => "OnActivate",
            Builtin::Activate => "Activate",
            Builtin::ShowRestMenu => "ShowRestMenu",
            Builtin::ForceGreeting => "ForceGreeting",
            Builtin::Enable => "Enable",
            Builtin::Disable => "Disable",
            Builtin::GetDisabled => "GetDisabled",
            Builtin::Rotate => "Rotate",
            Builtin::RotateWorld => "RotateWorld",
            Builtin::Move => "Move",
            Builtin::MoveWorld => "MoveWorld",
            Builtin::SetAngle => "SetAngle",
            Builtin::SetAtStart => "SetAtStart",
            Builtin::GetAngle => "GetAngle",
            Builtin::GetPos => "GetPos",
            Builtin::GetStartingAngle => "GetStartingAngle",
            Builtin::GetStartingPos => "GetStartingPos",
            Builtin::GetButtonPressed => "GetButtonPressed",
            Builtin::Position => "Position",
            Builtin::PositionCell => "PositionCell",
        }
    }

    /// It moves an object or reads where one is, which a host answers for the objects it can move only.
    fn places(self) -> bool {
        matches!(
            self,
            Builtin::Rotate
                | Builtin::RotateWorld
                | Builtin::Move
                | Builtin::MoveWorld
                | Builtin::SetAngle
                | Builtin::SetAtStart
                | Builtin::GetAngle
                | Builtin::GetPos
                | Builtin::GetStartingAngle
                | Builtin::GetStartingPos
        )
    }
}

/// How the interpreter runs a function: the dispatch [`Interpreter::new`] builds and the call
/// path follows (stat functions first, then AI package functions, then builtins, then
/// [`Host::unhandled`]). The DQ-2
/// coverage report counts a call site as bound when its function is not [`Binding::Unbound`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Binding {
    /// A stat, faction or crime function, sent to [`Host::stat`] (falls to
    /// [`Host::unhandled`] only when the host answers `None`).
    Stat(StatFn),
    /// An AI package function, sent to [`Host::ai`] (falls to [`Host::unhandled`] only when
    /// the host answers `None`).
    Ai(AiFn),
    /// A read or a spell-book order, sent to [`Host::ask`] (falls to [`Host::unhandled`] only when the host answers `None`).
    Ask(AskFn),
    /// `GetSquareRoot`: the interpreter's own.
    SquareRoot,
    /// A typed [`Host`] method.
    Builtin(Builtin),
    /// No binding: [`Host::unhandled`], the neutral value.
    Unbound,
}

impl Binding {
    /// The binding of a function table name (case-insensitive).
    pub fn of(name: &str) -> Binding {
        if let Some(s) = StatFn::from_name(name) {
            return Binding::Stat(s);
        }
        if let Some(a) = AiFn::from_name(name) {
            return Binding::Ai(a);
        }
        if let Some(a) = AskFn::from_name(name) {
            return Binding::Ask(a);
        }
        if name.eq_ignore_ascii_case("GetSquareRoot") {
            return Binding::SquareRoot;
        }
        Builtin::ALL
            .into_iter()
            .find(|b| b.name().eq_ignore_ascii_case(name))
            .map_or(Binding::Unbound, Binding::Builtin)
    }

    pub fn is_bound(self) -> bool {
        self != Binding::Unbound
    }
}

/// The first call of `script` that does not run as written: a function without a binding, or an
/// `OnActivate` / `Activate` of another object (`ref->`; hosts answer them for the script's own object
/// only), or a call that moves an object or reads where it is (which objects move is the host's to say, and none says so
/// yet). `None`: every call is bound. A host asks this before it lets a script take over an object's use.
pub fn first_unbound(script: &Script, table: &FunctionTable) -> Option<String> {
    let mut found = None;
    script.walk_calls(&mut |call| {
        if found.is_some() {
            return;
        }
        let name = &table.function(call.function).name;
        found = match (Binding::of(name), &call.target) {
            (Binding::Unbound, _) => Some(name.clone()),
            (Binding::Builtin(b), _) if b.places() => Some(name.clone()),
            (Binding::Builtin(Builtin::OnActivate | Builtin::Activate), Target::Explicit(of)) => {
                Some(format!("{}->{name}", of.text))
            }
            _ => None,
        };
    });
    found
}

/// One `MessageBox` argument after the format text, as [`Host::message_box`] receives it. It
/// mirrors `mw_ui::message::MessageArg` variant for variant (this crate has no dependencies;
/// the host converts one to the other).
#[derive(Clone, Debug, PartialEq)]
pub enum MessageArg {
    /// A number argument (literal, variable or expression), evaluated.
    Num(f64),
    /// A quoted string ([`Arg::Str`]).
    Str(String),
    /// A bare word as written ([`Arg::Word`]).
    Word(String),
}

/// A text argument as written (a quoted string, a bare word or an id); empty when missing.
fn text_arg(call: &Call, i: usize) -> String {
    match call.args.get(i) {
        Some(Arg::Str(s) | Arg::Word(s)) => s.clone(),
        Some(Arg::Id(id)) => id.text.clone(),
        _ => String::new(),
    }
}

/// A global script control call, as [`Host::script`] receives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScriptOp {
    /// `[ref->]StartScript id`.
    Start,
    /// `StopScript id`.
    Stop,
    /// `ScriptRunning id`: 1 or 0.
    Running,
}

/// A crime function, as [`Host::crime`] receives it (`OpenMW` `mwscript/miscextensions.cpp`
/// 1351-1393 at 4e718b50; dialogue-crime-hooks.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrimeFn {
    /// `PayFine`: bounty 0, stolen goods confiscated, crimes forgiven, weapon holstered.
    PayFine,
    /// `PayFineThief`: bounty 0, crimes forgiven (the Thieves Guild's fence).
    PayFineThief,
    /// `GoToJail`: settles now; the jail itself comes once the player leaves the dialogue.
    GoToJail,
    /// `GetPCInJail`: 1 from the first `GoToJail` until the sentence ends.
    GetPcInJail,
}

/// What the interpreter needs from the game. Ids arrive as written (`Ident::key` is the
/// lowercase lookup form); counts and indices are already truncated to integers.
pub trait Host {
    /// Reads a variable outside the running instance: [`VarRef::Global`],
    /// [`VarRef::Member`] or [`VarRef::Speaker`]. Unknown variables read 0.
    fn get(&mut self, var: &VarRef) -> f64;
    /// Writes such a variable. The host knows its declared type and converts with
    /// [`store`]; writes to unknown variables are dropped.
    fn set(&mut self, var: &VarRef, value: f64);

    fn journal(&mut self, quest: &Ident, index: i32);
    fn set_journal_index(&mut self, quest: &Ident, index: i32);
    fn get_journal_index(&mut self, quest: &Ident) -> i32;
    fn add_topic(&mut self, topic: &Ident);
    /// `Choice "label" value ...`: the pairs in order.
    fn choice(&mut self, choices: Vec<(String, i32)>);
    fn goodbye(&mut self);
    fn add_item(&mut self, target: &Target, item: &Ident, count: i32);
    fn remove_item(&mut self, target: &Target, item: &Ident, count: i32);
    fn get_item_count(&mut self, target: &Target, item: &Ident) -> i32;
    fn set_disposition(&mut self, target: &Target, value: i32);
    fn mod_disposition(&mut self, target: &Target, delta: i32);
    /// `MessageBox`: the format text unformatted and every argument after it in order (values,
    /// then potential buttons). The host formats and picks the buttons; `mw_ui`'s
    /// `message_box_from_args` takes the same argument kinds ([`MessageArg`]).
    fn message_box(&mut self, format: &str, args: &[MessageArg]);
    fn play_sound(&mut self, sound: &Ident);

    /// `[ref->]Say "file" "text"`: `target` speaks the voice file (`file` as written, a path
    /// under the sound folder) with `text` as its subtitle (`OpenMW` `soundextensions.cpp`
    /// `OpSay`). `false`: this host doesn't play sounds, and the call goes to
    /// [`Host::unhandled`]. Default: `false`.
    fn say(&mut self, target: &Target, file: &str, text: &str) -> bool {
        let _ = (target, file, text);
        false
    }

    /// `[ref->]SayDone`: `target` speaks no script line. Default: `true`, for a host that plays none: a script that
    /// waits for its line goes on.
    fn say_done(&mut self, target: &Target) -> bool {
        let _ = target;
        true
    }

    /// `StreamMusic "file"`: play this track now (`file` as written, a path under the music
    /// folder; `OpStreamMusic`). `false` and default as [`Host::say`].
    fn stream_music(&mut self, file: &str) -> bool {
        let _ = file;
        false
    }

    /// A stat, faction or crime function ([`StatFn`]) on `target`; the call reads the returned
    /// value (ignored for void functions). `None`: this host doesn't run stats, and the call
    /// goes to [`Host::unhandled`] like any other function. Default: `None`.
    fn stat(&mut self, target: &Target, call: &StatCall) -> Option<f64> {
        let _ = (target, call);
        None
    }

    /// A read or a spell-book order ([`AskCall`]); `target` counts where [`AskFn::on_target`] says so. `None`: this host does
    /// not know, and the call goes to [`Host::unhandled`]. Default: `None`.
    fn ask(&mut self, target: &Target, call: &AskCall) -> Option<f64> {
        let _ = (target, call);
        None
    }

    /// An AI function ([`AiCall`]) on `target`: a push (`AIWander`, `AITravel`,
    /// `AIEscort[Cell]`, `AIFollow[Cell]`), a fight order (`StartCombat`, `StopCombat`) or a read (`GetAIPackageDone`,
    /// `GetCurrentAIPackage`); the call reads the returned value (reads only). `None`: this host
    /// doesn't run AI, and the call goes to [`Host::unhandled`]. Default: `None`.
    fn ai(&mut self, target: &Target, call: &AiCall) -> Option<f64> {
        let _ = (target, call);
        None
    }

    /// `StartScript`, `StopScript` or `ScriptRunning` on `script` (`target` is the `ref->` of a
    /// `StartScript`). The call reads the returned value (`ScriptRunning` only). `None`: this
    /// host doesn't run global scripts, and the call goes to [`Host::unhandled`]. Default:
    /// `None`. [`crate::instances::GlobalInstances::tick`] answers these itself.
    fn script(&mut self, target: &Target, op: ScriptOp, script: &Ident) -> Option<f64> {
        let _ = (target, op, script);
        None
    }

    /// A crime function ([`CrimeFn`]); the call reads the returned value (`GetPCInJail` only).
    /// `None`: this host doesn't run crime, and the call goes to [`Host::unhandled`]. Default:
    /// `None`.
    fn crime(&mut self, f: CrimeFn) -> Option<f64> {
        let _ = f;
        None
    }

    /// `GetPCTraveling`: whether the player is on a paid trip now (departed, not arrived yet). `None`: this host
    /// doesn't know, and the call goes to [`Host::unhandled`]. Default: `None`.
    fn pc_traveling(&mut self) -> Option<bool> {
        None
    }

    /// `GetDeadCount id`: how many actors with this base record died, whoever killed them. `None`: this host
    /// doesn't know, and the call goes to [`Host::unhandled`]. Default: `None`.
    fn dead_count(&mut self, base: &Ident) -> Option<i32> {
        let _ = base;
        None
    }

    /// `OnDeath`: true on the first read after `target` died, false from then on (`OpenMW` `OpOnDeath` clears
    /// the actor's `hasDied`). `None` and default as [`Host::dead_count`].
    fn on_death(&mut self, target: &Target) -> Option<bool> {
        let _ = target;
        None
    }

    /// A read of the moment or the place ([`WorldRead`]). `None` and default as [`Host::dead_count`].
    fn world(&mut self, target: &Target, read: WorldRead<'_>) -> Option<f64> {
        let _ = (target, read);
        None
    }

    /// `OnActivate`: was `target` used since the last read? Reading takes the object's default use away until
    /// the script calls `Activate` (`OpenMW` `mwworld/refdata.cpp` `RefData::onActivate` @ 4e718b50). `None` and
    /// default as [`Host::dead_count`].
    fn on_activate(&mut self, target: &Target) -> Option<bool> {
        let _ = target;
        None
    }

    /// `Activate`: give `target` its default use back, and run it if a use waits. `None` and default as
    /// [`Host::dead_count`].
    fn activate(&mut self, target: &Target) -> Option<()> {
        let _ = target;
        None
    }

    /// `ShowRestMenu`: open the rest screen, on `target` as the bed. `None` and default as [`Host::dead_count`].
    fn show_rest_menu(&mut self, target: &Target) -> Option<()> {
        let _ = target;
        None
    }

    /// `ForceGreeting`: `target` opens a talk with the player (`OpenMW` `mwscript/dialogueextensions.cpp`
    /// `OpForceGreeting` @ 4e718b50). `None` and default as [`Host::dead_count`].
    fn force_greeting(&mut self, target: &Target) -> Option<()> {
        let _ = target;
        None
    }

    /// `Enable` (`on`) and `Disable`: `target` is in the world again, or out of it with its state kept (`OpenMW`
    /// `mwscript/miscextensions.cpp` `OpEnable`, `OpDisable` @ 4e718b50). `None` and default as [`Host::dead_count`].
    fn set_enabled(&mut self, target: &Target, on: bool) -> Option<()> {
        let _ = (target, on);
        None
    }

    /// `GetDisabled`: is `target` out of the world ([`Host::set_enabled`])? `None` and default as [`Host::dead_count`].
    fn disabled(&mut self, target: &Target) -> Option<bool> {
        let _ = target;
        None
    }

    /// `GetButtonPressed`: the index of the button chosen on the script's last question, once; -1 before, after and without
    /// one (`OpenMW` `mwscript/guiextensions.cpp` `OpGetButtonPressed` @ 4e718b50). `None` and default as [`Host::dead_count`].
    fn button_pressed(&mut self) -> Option<i32> {
        None
    }

    /// A [`MoveCall`] on `target`, for one script tick (`OpenMW` `mwscript/transformationextensions.cpp` `OpRotate`,
    /// `OpRotateWorld`, `OpMove`, `OpMoveWorld`, `OpSetAngle`, `OpSetAtStart` @ 4e718b50). `None`: this host does not move
    /// `target`, and the call goes to [`Host::unhandled`]. Default: `None`.
    fn move_object(&mut self, target: &Target, call: MoveCall) -> Option<()> {
        let _ = (target, call);
        None
    }

    /// `Position` or `PositionCell` of `target` (`OpenMW` `mwscript/transformationextensions.cpp` `OpPosition`,
    /// `OpPositionCell` @ 6b464b5f). `None` and default as [`Host::move_object`].
    fn place(&mut self, target: &Target, to: PlaceCall) -> Option<()> {
        let _ = (target, to);
        None
    }

    /// Where `target` is or was placed, on `axis`. `None`: this host does not know, and the call goes to
    /// [`Host::unhandled`]. Default: `None`.
    fn placed(&mut self, target: &Target, read: PlaceRead, axis: Axis) -> Option<f64> {
        let _ = (target, read, axis);
        None
    }

    /// `ShowMap "prefix"`: mark every exterior cell whose name starts with `prefix` as visited
    /// on the world map (`OpenMW` `mwscript/guiextensions.cpp` `OpShowMap`; `prefix` as written,
    /// maybe empty: the host reports that). `false`: this host has no map, and the call goes to
    /// [`Host::unhandled`]. Default: `false`.
    fn show_map(&mut self, prefix: &str) -> bool {
        let _ = prefix;
        false
    }

    /// Any other function. Its numeric arguments were evaluated (calls inside them ran);
    /// the call reads the returned value. Default: the function table's neutral value.
    fn unhandled(&mut self, function: &Function, call: &Call) -> f64 {
        let _ = call;
        f64::from(function.status.neutral())
    }
}

/// Why a run stopped early. What the script did before that already reached the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    /// More than [`Interpreter::step_limit`] steps (a `While` that never ends).
    StepLimit { line: u32 },
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::StepLimit { line } => write!(f, "L{line}: step limit reached"),
        }
    }
}

impl std::error::Error for RunError {}

/// The running instance's locals by slot ([`Script::locals`]), stored converted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Locals(pub Vec<f64>);

impl Locals {
    /// Every local zero (instances and dialogue results start like this).
    pub fn new(script: &Script) -> Self {
        Self(vec![0.0; script.locals.len()])
    }
}

/// Assignment conversion (`emit.rs` "Numeric semantics", `mw.luau` `short`/`long`/`float`):
/// integers truncate toward zero and wrap in two's complement (non-finite values become 0),
/// floats round through `f32`.
#[allow(clippy::cast_possible_truncation)]
pub fn store(ty: VarType, value: f64) -> f64 {
    let int = |bits: u32| {
        if !value.is_finite() {
            return 0.0;
        }
        let modulus = f64::from(bits).exp2();
        let mut n = value.trunc() % modulus;
        if n < 0.0 {
            n += modulus;
        }
        if n >= modulus / 2.0 {
            n -= modulus;
        }
        n
    };
    match ty {
        VarType::Short => int(16),
        VarType::Long => int(32),
        VarType::Float => f64::from(value as f32),
    }
}

/// A value as an integer argument (count, index, disposition): truncated toward zero,
/// saturating at the `i32` range, NaN 0.
#[allow(clippy::cast_possible_truncation)]
pub fn to_int(value: f64) -> i32 {
    if value.is_nan() {
        0
    } else {
        value.trunc() as i32
    }
}

/// Runs scripts against a [`Host`]. Built once per function table.
#[derive(Clone, Debug)]
pub struct Interpreter<'t> {
    table: &'t FunctionTable,
    builtins: Vec<Option<Builtin>>,
    /// The table's stat, faction and crime functions, by function id.
    stat_fns: Vec<Option<StatFn>>,
    /// The table's AI package functions, by function id.
    ai_fns: Vec<Option<AiFn>>,
    /// The table's [`AskFn`]s, by function id.
    ask_fns: Vec<Option<AskFn>>,
    /// `GetSquareRoot`, by function id.
    square_root: Option<crate::functions::FnId>,
    pub step_limit: u32,
}

/// How a block ended.
enum Flow {
    Next,
    Return,
}

struct Run<'r, 't> {
    interp: &'r Interpreter<'t>,
    script: &'r Script,
    locals: &'r mut Locals,
    host: &'r mut dyn Host,
    steps: u32,
}

impl<'t> Interpreter<'t> {
    pub fn new(table: &'t FunctionTable) -> Self {
        let mut builtins = Vec::with_capacity(table.functions.len());
        let mut stat_fns = Vec::with_capacity(table.functions.len());
        let mut ai_fns = Vec::with_capacity(table.functions.len());
        let mut ask_fns = Vec::with_capacity(table.functions.len());
        for f in &table.functions {
            let binding = Binding::of(&f.name);
            builtins.push(match binding {
                Binding::Builtin(b) => Some(b),
                _ => None,
            });
            stat_fns.push(match binding {
                Binding::Stat(s) => Some(s),
                _ => None,
            });
            ai_fns.push(match binding {
                Binding::Ai(a) => Some(a),
                _ => None,
            });
            ask_fns.push(match binding {
                Binding::Ask(a) => Some(a),
                _ => None,
            });
        }
        Self {
            table,
            builtins,
            stat_fns,
            ai_fns,
            ask_fns,
            square_root: table.get("GetSquareRoot"),
            step_limit: STEP_LIMIT.default_value(),
        }
    }

    pub fn table(&self) -> &'t FunctionTable {
        self.table
    }

    /// Runs `script` once, top to bottom (`Return` ends the run). `locals` must come from
    /// [`Locals::new`] for this script. The caller checks [`crate::Parsed::is_inert`] first:
    /// inert scripts never run.
    pub fn run(
        &self,
        script: &Script,
        locals: &mut Locals,
        host: &mut dyn Host,
    ) -> Result<(), RunError> {
        let mut run = Run {
            interp: self,
            script,
            locals,
            host,
            steps: 0,
        };
        run.block(&script.body).map(|_| ())
    }
}

impl Run<'_, '_> {
    fn step(&mut self, line: u32) -> Result<(), RunError> {
        self.steps += 1;
        if self.steps > self.interp.step_limit {
            return Err(RunError::StepLimit { line });
        }
        Ok(())
    }

    fn block(&mut self, stmts: &[Stmt]) -> Result<Flow, RunError> {
        for s in stmts {
            if let Flow::Return = self.stmt(s)? {
                return Ok(Flow::Return);
            }
        }
        Ok(Flow::Next)
    }

    fn stmt(&mut self, s: &Stmt) -> Result<Flow, RunError> {
        self.step(s.line)?;
        match &s.kind {
            StmtKind::Set { target, value } => {
                let value = self.expr(value);
                self.assign(target, value);
            }
            StmtKind::If { arms, otherwise } => {
                for arm in arms {
                    if self.truth(&arm.cond) {
                        return self.block(&arm.body);
                    }
                }
                return self.block(otherwise);
            }
            StmtKind::While { cond, body } => {
                while self.truth(cond) {
                    if let Flow::Return = self.block(body)? {
                        return Ok(Flow::Return);
                    }
                    self.step(s.line)?;
                }
            }
            StmtKind::Return => return Ok(Flow::Return),
            StmtKind::Call(call) => {
                self.call(call);
            }
        }
        Ok(Flow::Next)
    }

    fn assign(&mut self, target: &VarRef, value: f64) {
        match target {
            VarRef::Local(slot) => {
                let ty = self.script.locals[*slot].ty;
                self.locals.0[*slot] = store(ty, value);
            }
            VarRef::Undeclared(_) => {}
            other => self.host.set(other, value),
        }
    }

    fn read(&mut self, var: &VarRef) -> f64 {
        match var {
            VarRef::Local(slot) => self.locals.0[*slot],
            VarRef::Undeclared(_) => 0.0,
            other => self.host.get(other),
        }
    }

    fn truth(&mut self, cond: &Expr) -> bool {
        self.expr(cond) != 0.0
    }

    fn expr(&mut self, e: &Expr) -> f64 {
        match e {
            #[allow(clippy::cast_precision_loss)]
            Expr::Int(i) => *i as f64,
            Expr::Float(f) => *f,
            Expr::Var(v) => self.read(v),
            Expr::Call(c) => self.call(c),
            Expr::Neg(x) => -self.expr(x),
            Expr::Arith(op, a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                match op {
                    ArithOp::Add => a + b,
                    ArithOp::Sub => a - b,
                    ArithOp::Mul => a * b,
                    ArithOp::Div => a / b,
                }
            }
            Expr::Cmp(op, a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                // Exact, as the emitter's Luau comparisons (`emit.rs` "Numeric semantics").
                #[allow(clippy::float_cmp)]
                let holds = match op {
                    CmpOp::Eq => a == b,
                    CmpOp::Ne => a != b,
                    CmpOp::Lt => a < b,
                    CmpOp::Le => a <= b,
                    CmpOp::Gt => a > b,
                    CmpOp::Ge => a >= b,
                };
                f64::from(u8::from(holds))
            }
        }
    }

    /// Argument `i` as a number (`Missing` and non-numeric arguments read 0).
    fn num(&mut self, call: &Call, i: usize) -> f64 {
        match call.args.get(i) {
            Some(Arg::Expr(e)) => self.expr(e),
            _ => 0.0,
        }
    }

    fn int(&mut self, call: &Call, i: usize) -> i32 {
        to_int(self.num(call, i))
    }

    /// A stat function's call: the value argument evaluated, the faction id as written.
    fn stat_call(&mut self, function: StatFn, call: &Call) -> f64 {
        let value = function.value_arg().map_or(0.0, |i| self.num(call, i));
        let faction = function.faction_arg().and_then(|i| match call.args.get(i) {
            Some(Arg::Id(id)) if !id.key.is_empty() => Some(id.clone()),
            Some(Arg::Str(s)) if !s.is_empty() => Some(Ident::new(s)),
            _ => None,
        });
        let f = self.interp.table.function(call.function);
        let stat = StatCall { function, value, faction };
        let value = match self.host.stat(&call.target, &stat) {
            Some(v) => v,
            None => self.host.unhandled(f, call),
        };
        if f.returns == Returns::Void { 0.0 } else { value }
    }

    /// An AI package function's call: arguments read as `OpenMW` reads them
    /// ([`crate::aifn`]), then [`Host::ai`], else [`Host::unhandled`]; only the reads have a
    /// value.
    fn ai_call(&mut self, function: AiFn, call: &Call) -> f64 {
        let id = |i: usize| match call.args.get(i) {
            Some(Arg::Id(id)) => id.clone(),
            Some(Arg::Str(s)) => Ident::new(s),
            _ => Ident::new(""),
        };
        let ai = crate::aifn::decode(function, &call.args, &mut |i| self.num(call, i), &id);
        let value = match self.host.ai(&call.target, &ai) {
            Some(v) => v,
            None => self.host.unhandled(self.interp.table.function(call.function), call),
        };
        if ai.is_read() { value } else { 0.0 }
    }

    /// Calls the function and returns its value (0 for void functions).
    #[allow(clippy::too_many_lines)] // one arm per builtin
    fn call(&mut self, call: &Call) -> f64 {
        if let Some(function) = self.interp.stat_fns[usize::from(call.function.0)] {
            return self.stat_call(function, call);
        }
        if let Some(function) = self.interp.ai_fns[usize::from(call.function.0)] {
            return self.ai_call(function, call);
        }
        if let Some(function) = self.interp.ask_fns[usize::from(call.function.0)] {
            let value = self.num(call, 0);
            let value = self.host.ask(&call.target, &AskCall::new(function, &call.args, value));
            return self.answer(value, call);
        }
        if self.interp.square_root == Some(call.function) {
            // A negative number has none (`OpenMW` ends the script there).
            return self.num(call, 0).max(0.0).sqrt();
        }
        let Some(builtin) = self.interp.builtins[usize::from(call.function.0)] else {
            for a in &call.args {
                if let Arg::Expr(e) = a {
                    self.expr(e);
                }
            }
            let f = self.interp.table.function(call.function);
            let value = self.host.unhandled(f, call);
            return if f.returns == Returns::Void {
                0.0
            } else {
                value
            };
        };
        let missing = Ident::new("");
        let id = |i: usize| match call.args.get(i) {
            Some(Arg::Id(id)) => id.clone(),
            Some(Arg::Str(s)) => Ident::new(s),
            _ => missing.clone(),
        };
        let target = &call.target;
        match builtin {
            Builtin::Journal => {
                let index = self.int(call, 1);
                self.host.journal(&id(0), index);
            }
            Builtin::SetJournalIndex => {
                let index = self.int(call, 1);
                self.host.set_journal_index(&id(0), index);
            }
            Builtin::GetJournalIndex => return f64::from(self.host.get_journal_index(&id(0))),
            Builtin::AddTopic => self.host.add_topic(&id(0)),
            Builtin::Choice => {
                let mut choices = Vec::new();
                let mut label = None;
                for a in &call.args {
                    match a {
                        Arg::Str(s) => label = Some(s.clone()),
                        Arg::Expr(e) => {
                            let value = to_int(self.expr(e));
                            if let Some(label) = label.take() {
                                choices.push((label, value));
                            }
                        }
                        _ => {}
                    }
                }
                self.host.choice(choices);
            }
            Builtin::Goodbye => self.host.goodbye(),
            Builtin::AddItem => {
                let count = self.int(call, 1);
                self.host.add_item(target, &id(0), count);
            }
            Builtin::RemoveItem => {
                let count = self.int(call, 1);
                self.host.remove_item(target, &id(0), count);
            }
            Builtin::GetItemCount => {
                return f64::from(self.host.get_item_count(target, &id(0)));
            }
            Builtin::SetDisposition => {
                let value = self.int(call, 0);
                self.host.set_disposition(target, value);
            }
            Builtin::ModDisposition => {
                let delta = self.int(call, 0);
                self.host.mod_disposition(target, delta);
            }
            Builtin::MessageBox => self.message_box_call(call),
            Builtin::PlaySound => self.host.play_sound(&id(0)),
            Builtin::Say | Builtin::StreamMusic => self.sound_call(builtin, call),
            Builtin::SayDone => return f64::from(u8::from(self.host.say_done(target))),
            Builtin::StartScript => return self.script_call(ScriptOp::Start, call, &id(0)),
            Builtin::StopScript => return self.script_call(ScriptOp::Stop, call, &id(0)),
            Builtin::ScriptRunning => return self.script_call(ScriptOp::Running, call, &id(0)),
            Builtin::PayFine => return self.crime_call(CrimeFn::PayFine, call),
            Builtin::PayFineThief => return self.crime_call(CrimeFn::PayFineThief, call),
            Builtin::GoToJail => return self.crime_call(CrimeFn::GoToJail, call),
            Builtin::GetPcInJail => return self.crime_call(CrimeFn::GetPcInJail, call),
            Builtin::GetPcTraveling => return self.traveling_call(call),
            Builtin::GetDeadCount => {
                let count = self.host.dead_count(&id(0)).map(f64::from);
                return self.answer(count, call);
            }
            Builtin::OnDeath
            | Builtin::OnActivate
            | Builtin::Activate
            | Builtin::ShowRestMenu
            | Builtin::ForceGreeting
            | Builtin::Enable
            | Builtin::Disable
            | Builtin::GetDisabled => {
                return self.object_call(builtin, call);
            }
            Builtin::Rotate | Builtin::RotateWorld | Builtin::Move | Builtin::MoveWorld | Builtin::SetAngle | Builtin::SetAtStart => {
                self.move_call(builtin, call);
            }
            Builtin::GetAngle | Builtin::GetPos | Builtin::GetStartingAngle | Builtin::GetStartingPos => return self.place_call(builtin, call),
            Builtin::Position | Builtin::PositionCell => {
                let at = [self.num(call, 0), self.num(call, 1), self.num(call, 2)];
                let to = PlaceCall { cell: (builtin == Builtin::PositionCell).then(|| text_arg(call, 4)), at, turn: self.num(call, 3) };
                let done = self.host.place(target, to).map(|()| 0.0);
                self.answer(done, call);
            }
            Builtin::ShowMap => self.show_map_call(call),
            Builtin::GetButtonPressed => {
                let index = self.host.button_pressed().map(f64::from);
                return self.answer(index, call);
            }
            Builtin::MenuMode | Builtin::GetSecondsPassed | Builtin::GetPcCell | Builtin::CellChanged | Builtin::GetDistance => {
                return self.world_call(builtin, &id(0), call);
            }
        }
        0.0
    }

    /// `OnDeath`, `OnActivate` and `GetDisabled` (1 or 0), `Activate`, `ShowRestMenu`, `ForceGreeting`, `Enable` and
    /// `Disable` through their [`Host`] methods, else [`Host::unhandled`].
    fn object_call(&mut self, builtin: Builtin, call: &Call) -> f64 {
        let target = &call.target;
        let value = match builtin {
            Builtin::OnDeath => self.host.on_death(target).map(|died| f64::from(u8::from(died))),
            Builtin::OnActivate => self.host.on_activate(target).map(|used| f64::from(u8::from(used))),
            Builtin::Activate => self.host.activate(target).map(|()| 0.0),
            Builtin::ShowRestMenu => self.host.show_rest_menu(target).map(|()| 0.0),
            Builtin::ForceGreeting => self.host.force_greeting(target).map(|()| 0.0),
            Builtin::Enable => self.host.set_enabled(target, true).map(|()| 0.0),
            Builtin::Disable => self.host.set_enabled(target, false).map(|()| 0.0),
            Builtin::GetDisabled => self.host.disabled(target).map(|out| f64::from(u8::from(out))),
            _ => None,
        };
        self.answer(value, call)
    }

    /// One of the [`MoveCall`]s through [`Host::move_object`], else [`Host::unhandled`] (void); without an axis it does
    /// nothing, as `OpenMW`.
    fn move_call(&mut self, builtin: Builtin, call: &Call) {
        let by = self.num(call, 1);
        let of: fn(Axis, f64) -> MoveCall = match builtin {
            Builtin::Rotate => MoveCall::Rotate,
            Builtin::RotateWorld => MoveCall::RotateWorld,
            Builtin::Move => MoveCall::Move,
            Builtin::MoveWorld => MoveCall::MoveWorld,
            Builtin::SetAngle => MoveCall::SetAngle,
            _ => |_, _| MoveCall::AtStart,
        };
        let axis = match call.args.first() {
            Some(Arg::Axis(axis)) => *axis,
            _ if builtin == Builtin::SetAtStart => Axis::X,
            _ => return,
        };
        let done = self.host.move_object(&call.target, of(axis, by)).map(|()| 0.0);
        self.answer(done, call);
    }

    /// One of the [`PlaceRead`]s through [`Host::placed`], else [`Host::unhandled`]; 0 without an axis.
    fn place_call(&mut self, builtin: Builtin, call: &Call) -> f64 {
        let read = match builtin {
            Builtin::GetAngle => PlaceRead::Angle,
            Builtin::GetPos => PlaceRead::Pos,
            Builtin::GetStartingAngle => PlaceRead::StartAngle,
            _ => PlaceRead::StartPos,
        };
        let Some(Arg::Axis(axis)) = call.args.first() else { return 0.0 };
        let value = self.host.placed(&call.target, read, *axis);
        self.answer(value, call)
    }

    /// `MessageBox`: the format text and the evaluated arguments after it, to
    /// [`Host::message_box`].
    fn message_box_call(&mut self, call: &Call) {
        let format = match call.args.first() {
            Some(Arg::Str(s) | Arg::Word(s)) => s.as_str(),
            _ => "",
        };
        let mut args = Vec::with_capacity(call.args.len().saturating_sub(1));
        for a in call.args.iter().skip(1) {
            args.push(match a {
                Arg::Expr(e) => MessageArg::Num(self.expr(e)),
                Arg::Str(s) => MessageArg::Str(s.clone()),
                Arg::Word(s) => MessageArg::Word(s.clone()),
                Arg::Id(id) => MessageArg::Word(id.text.clone()),
                Arg::Axis(_) | Arg::Missing => continue,
            });
        }
        self.host.message_box(format, &args);
    }

    /// `ShowMap` through [`Host::show_map`], else [`Host::unhandled`] (void).
    fn show_map_call(&mut self, call: &Call) {
        if !self.host.show_map(&text_arg(call, 0)) {
            self.host.unhandled(self.interp.table.function(call.function), call);
        }
    }

    /// A crime function through [`Host::crime`], else [`Host::unhandled`]; only `GetPCInJail`
    /// has a value.
    fn crime_call(&mut self, f: CrimeFn, call: &Call) -> f64 {
        let value = match self.host.crime(f) {
            Some(v) => v,
            None => self.host.unhandled(self.interp.table.function(call.function), call),
        };
        if f == CrimeFn::GetPcInJail { value } else { 0.0 }
    }

    /// `GetPCTraveling` through [`Host::pc_traveling`] (1 or 0), else [`Host::unhandled`].
    fn traveling_call(&mut self, call: &Call) -> f64 {
        match self.host.pc_traveling() {
            Some(on) => f64::from(u8::from(on)),
            None => self.host.unhandled(self.interp.table.function(call.function), call),
        }
    }

    /// One of the [`WorldRead`]s; `named`: its id argument.
    fn world_call(&mut self, builtin: Builtin, named: &Ident, call: &Call) -> f64 {
        let read = match builtin {
            Builtin::MenuMode => WorldRead::MenuMode,
            Builtin::GetSecondsPassed => WorldRead::SecondsPassed,
            Builtin::GetPcCell => WorldRead::PcCell(named),
            Builtin::CellChanged => WorldRead::CellChanged,
            _ => WorldRead::Distance(named),
        };
        let value = self.host.world(&call.target, read);
        self.answer(value, call)
    }

    /// A read the host answered, else [`Host::unhandled`].
    fn answer(&mut self, value: Option<f64>, call: &Call) -> f64 {
        value.unwrap_or_else(|| self.host.unhandled(self.interp.table.function(call.function), call))
    }

    /// `Say` / `StreamMusic` through [`Host::say`] / [`Host::stream_music`], else
    /// [`Host::unhandled`] (both void).
    fn sound_call(&mut self, builtin: Builtin, call: &Call) {
        let handled = if builtin == Builtin::Say {
            self.host.say(&call.target, &text_arg(call, 0), &text_arg(call, 1))
        } else {
            self.host.stream_music(&text_arg(call, 0))
        };
        if !handled {
            self.host.unhandled(self.interp.table.function(call.function), call);
        }
    }

    /// `StartScript` / `StopScript` / `ScriptRunning` through [`Host::script`], else
    /// [`Host::unhandled`]; only `ScriptRunning` has a value.
    fn script_call(&mut self, op: ScriptOp, call: &Call, script: &Ident) -> f64 {
        let value = match self.host.script(&call.target, op, script) {
            Some(v) => v,
            None => self.host.unhandled(self.interp.table.function(call.function), call),
        };
        if op == ScriptOp::Running { value } else { 0.0 }
    }
}
