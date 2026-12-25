//! The global-script host (scripting-adapter.md "The game API", DQ-4b1b): the sibling of the
//! results host (`runner.rs`) for global script instances. It binds `mw_script`'s calls onto the
//! game API ([`crate::api`]) and brackets each run of [`GlobalInstances::tick`] so a faulted
//! run's writes disappear.
//!
//! - One tick is one [`GameRun`] over one [`GameView`]: each script reads the earlier scripts'
//!   writes of the tick (as in the engine, where every call takes effect at once), and the ops of
//!   every committed run accumulate in call order for the caller to apply after the tick.
//! - [`InstanceHost::begin_run`] takes a [`Checkpoint`] and sets the run's self;
//!   [`InstanceHost::end_run`] with `committed == false` (step limit) rolls back to it.
//! - **Self.** A global started with `ref->StartScript` has that reference as its self: the
//!   implicit target lowers to [`Target::Player`] for `player`, else to [`Target::Actor`] of the
//!   target id, the same target `ref->` calls name. It never lowers to [`Target::Speaker`]: ops
//!   of different runs share one op list and one overlay, so each must name its object. A plain
//!   global has no self: a self-targeted call is reported ([`ScriptReport::NoSelf`]) and does
//!   nothing (reads 0). `GameView::ctx` supplies the context player; its speaker is unused.
//! - **Local runs** (DQ-5b): [`InstanceHost::begin_local_run`] of a placement makes that exact
//!   reference the run's self ([`Target::Ref`]), so a self-targeted call never reaches another
//!   reference of the same base; an inventory stack's run has that stack ([`Target::Stack`],
//!   DQ-5b3). A global a local run starts without `ref->` takes the object's base id as its
//!   target (saved targets are record ids: the reference's base, the stack's item), from
//!   [`ScriptHost::with_ref_bases`]; without it, none.
//! - **Uses** ([`crate::activation`]): `OnActivate` and `Activate` answer for a placement's own script only.
//!   An inventory item's reads 0; a global's, and `ref->` ones, are unhandled.
//! - **Questions** ([`crate::questions`], [`ScriptHost::with_questions`]): `GetButtonPressed` answers the run's own asker, once.
//!   Its -1 lets the script sleep: whoever brings an answer ([`ScriptQuestions::answer`]) moves the version.
//! - **Rest** ([`ScriptHost::with_rest`]): a script that asks for nothing and whose reads did not change is not run again
//!   ([`InstanceHost::version`]). The version stands for the journal, the dead, the globals (not `gamehour`), what the
//!   player carries, `MenuMode`, `CellChanged`, `GetPCCell`, an `OnActivate` or `OnDeath` that answers no for the run's own
//!   placement, a `GetButtonPressed` that answers -1, and calls that do not run yet. Everything else changes without saying so, and a script that reads it runs in
//!   every tick. A run that writes a global (another value than it had), the journal or somebody's things moves the version,
//!   so the scripts after it run in the same tick. A new [`Host`] method calls `restless` unless what it reads is on this list.
//! - `StartScript` / `StopScript` / `ScriptRunning` never reach this host inside a tick: the
//!   instance set takes them (`mw_script::instances`, its `Scoped` host). Outside a tick they
//!   read as unhandled.
//!
//! [`GlobalInstances::tick`]: mw_script::GlobalInstances::tick

use std::collections::HashSet;
use std::fmt;

use mw_script::ast::{Axis, Call, Ident, Target as AstTarget, VarRef};
use mw_script::functions::Function;
use mw_script::interp::{CrimeFn, Host, MessageArg, ScriptOp};
use mw_script::{AiCall, AskCall, InstanceHost, LocalKey, MoveCall, PlaceCall, PlaceRead, StatCall, WorldRead};
use mw_ui::message::MessageArg as UiArg;
use sf_records::RecordId;

use crate::activation::{ActivationFlags, UseRule};
use crate::api::{self, Checkpoint, GameOp, GameRun, GameView, Target};
use crate::questions::{AnswerRule, Asker, ScriptQuestions};

/// Something the host should log; [`ScriptReports`] keeps each one once.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScriptReport {
    /// A function the interpreter does not run yet: the call read its neutral value.
    Unhandled(String),
    /// A variable nobody declares (`"global x"`, `"id.x"`): read 0, write dropped.
    UnknownVariable(String),
    /// A self-targeted call in a global started without `ref->`: nothing done.
    NoSelf { script: String, function: String },
    /// A dialogue-session call (`Choice`, `Goodbye`) in a global script: nothing done.
    OutsideDialogue { script: String, function: String },
    /// `ShowMap` with an empty prefix: nothing marked (`OpenMW` ends the script there).
    EmptyShowMap { script: String },
    /// The script reads its object's uses, but `missing` does not run yet: the object keeps its default use.
    UseKept { script: String, missing: String },
    /// The script reads an answer, but `missing` does not run yet: it reads that nothing was chosen.
    AnswerKept { script: String, missing: String },
    /// `Enable`, `Disable` or `GetDisabled` of a name nothing in the world answers to: nothing done.
    NamesNothing { script: String, function: String, name: String },
}

impl fmt::Display for ScriptReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unhandled(name) => write!(f, "global scripts: {name} not implemented yet"),
            Self::UnknownVariable(name) => write!(f, "global scripts: unknown variable {name}"),
            Self::NoSelf { script, function } => {
                write!(f, "global script {script}: {function} needs a target (no ref->StartScript)")
            }
            Self::OutsideDialogue { script, function } => {
                write!(f, "global script {script}: {function} outside dialogue")
            }
            Self::EmptyShowMap { script } => write!(f, "global script {script}: ShowMap with an empty prefix ignored"),
            Self::UseKept { script, missing } => {
                write!(f, "local script {script}: {missing} not implemented yet, so using its object does the default")
            }
            Self::AnswerKept { script, missing } => {
                write!(f, "script {script}: {missing} not implemented yet, so it never hears which button was chosen")
            }
            Self::NamesNothing { script, function, name } => write!(f, "script {script}: {function}: {name} names nothing"),
        }
    }
}

/// The report-once log; lives as long as the game (or the session) and outlasts the hosts.
#[derive(Debug, Default)]
pub struct ScriptReports {
    seen: HashSet<ScriptReport>,
    fresh: Vec<ScriptReport>,
}

impl ScriptReports {
    fn push(&mut self, report: ScriptReport) {
        if self.seen.insert(report.clone()) {
            self.fresh.push(report);
        }
    }

    /// Reports since the last call, each at most once per log; the host logs them.
    pub fn drain(&mut self) -> Vec<ScriptReport> {
        std::mem::take(&mut self.fresh)
    }
}

/// How each script reads the answers, by its lower-cased id.
type AnswerRules<'a> = &'a dyn Fn(&str) -> AnswerRule<'a>;

/// One tick of global runs over the game API (see the module docs).
pub struct ScriptHost<'a> {
    run: GameRun<'a>,
    reports: &'a mut ScriptReports,
    /// The running script (lower-cased id).
    script: String,
    /// The running instance's self: its `StartScript` target.
    self_target: Option<Target>,
    /// Where the running script's writes start.
    checkpoint: Option<Checkpoint>,
    /// A local instance's base record id (its implicit `StartScript` target).
    ref_bases: Option<&'a dyn Fn(LocalKey) -> Option<String>>,
    /// The placements' uses, and what each one's script may do with them.
    uses: Option<(&'a mut ActivationFlags, &'a dyn Fn(u128) -> UseRule<'a>)>,
    /// What the scripts asked the player, and how each reads the answers.
    questions: Option<(&'a mut ScriptQuestions, AnswerRules<'a>)>,
    /// The running local instance; `None`: a global runs.
    local: Option<LocalKey>,
    /// [`InstanceHost::version`]; `None`: every script runs.
    version: Option<u64>,
    /// The run asked for something, or read what no version covers. Every [`Host`] method says so with
    /// [`Self::restless`], except where the module docs ("Rest") let a script sleep over it.
    busy: bool,
    /// Scripts run so far.
    runs: usize,
    /// Scripts skipped so far.
    rested: usize,
}

impl<'a> ScriptHost<'a> {
    pub fn new(view: GameView<'a>, reports: &'a mut ScriptReports) -> Self {
        Self {
            run: GameRun::new(view),
            reports,
            script: String::new(),
            self_target: None,
            checkpoint: None,
            ref_bases: None,
            uses: None,
            questions: None,
            local: None,
            version: None,
            busy: true,
            runs: 0,
            rested: 0,
        }
    }

    /// Scripts whose reads did not change are skipped (module docs, "Rest"). `version` is what [`Self::version`] said at
    /// the end of the last tick, moved on when anything but the tick itself may have changed what they read.
    #[must_use]
    pub fn with_rest(mut self, version: u64) -> Self {
        self.version = Some(version);
        self
    }

    /// Scripts run so far, the skipped ones not counted.
    pub fn runs(&self) -> usize {
        self.runs
    }

    /// Running scripts skipped so far, asleep over an unchanged version.
    pub fn rested(&self) -> usize {
        self.rested
    }

    fn restless(&mut self) {
        self.busy = true;
    }

    /// The run changed what other scripts may be asleep over.
    fn moved(&mut self) {
        self.busy = true;
        self.version = self.version.map(|v| v + 1);
    }

    fn start(&mut self, script: &str) {
        script.clone_into(&mut self.script);
        self.checkpoint = Some(self.run.checkpoint());
        self.busy = false;
        self.runs += 1;
    }

    /// Local runs' implicit `StartScript` target: the base record id of a placement, or the
    /// item of an inventory stack (module docs).
    #[must_use]
    pub fn with_ref_bases(mut self, bases: &'a dyn Fn(LocalKey) -> Option<String>) -> Self {
        self.ref_bases = Some(bases);
        self
    }

    /// Local runs' `OnActivate` and `Activate` (module docs); without it they are unhandled.
    #[must_use]
    pub fn with_uses(mut self, flags: &'a mut ActivationFlags, rule: &'a dyn Fn(u128) -> UseRule<'a>) -> Self {
        self.uses = Some((flags, rule));
        self
    }

    /// The runs' `GetButtonPressed` (module docs), `rule` by script id; without it every one reads -1.
    #[must_use]
    pub fn with_questions(mut self, questions: &'a mut ScriptQuestions, rule: AnswerRules<'a>) -> Self {
        self.questions = Some((questions, rule));
        self
    }

    /// The running instance, as whoever asks the player something.
    fn asker(&self) -> Asker {
        self.local.map_or_else(|| Asker::Global(self.script.clone()), Asker::Local)
    }

    /// The committed runs' ops so far, in call order.
    pub fn ops(&self) -> &[GameOp] {
        self.run.ops()
    }

    /// Ends the tick: every committed run's ops, in call order.
    pub fn into_ops(self) -> Vec<GameOp> {
        self.run.into_ops()
    }

    /// The target a call names: the implicit one is the run's self.
    fn bind(&mut self, target: &AstTarget, function: &str) -> Option<Target> {
        match target {
            AstTarget::Explicit(id) => Some(api::object(id)),
            AstTarget::Implicit => {
                if self.self_target.is_none() {
                    self.reports.push(ScriptReport::NoSelf {
                        script: self.script.clone(),
                        function: function.to_owned(),
                    });
                }
                self.self_target.clone()
            }
        }
    }

    /// [`Self::bind`] for `Enable`, `Disable` and `GetDisabled`; a name nothing answers to is reported.
    fn hides(&mut self, target: &AstTarget, function: &str) -> Option<Target> {
        let bound = self.bind(target, function)?;
        if let Target::Actor(name) = &bound
            && self.run.names_nothing(&bound)
        {
            let name = name.to_string();
            self.reports.push(ScriptReport::NamesNothing { script: self.script.clone(), function: function.to_owned(), name });
        }
        Some(bound)
    }

    /// Where a variable lives, with the speaker's (a bare name nobody resolved) as the self's.
    /// `None`: kept by the interpreter, or reported.
    fn var_owner<'v>(&mut self, var: &'v VarRef) -> Option<(Option<Target>, &'v Ident)> {
        let (owner, name) = api::owner(var)?;
        let owner = match owner {
            Some(Target::Speaker) => {
                let Some(me) = self.self_target.clone() else {
                    self.unknown(Some(&Target::Speaker), name);
                    return None;
                };
                Some(me)
            }
            other => other,
        };
        Some((owner, name))
    }

    fn unknown(&mut self, owner: Option<&Target>, name: &Ident) {
        self.reports
            .push(ScriptReport::UnknownVariable(api::unknown_name(owner, name)));
    }

    fn outside_dialogue(&mut self, function: &str) {
        self.reports.push(ScriptReport::OutsideDialogue {
            script: self.script.clone(),
            function: function.to_owned(),
        });
    }
}

/// The one global that changes without anything saying so: the clock turns it in every tick.
const UNVERSIONED_GLOBAL: &str = "gamehour";

/// A `StartScript` target as an object: `player` is the context player.
fn self_object(target: &str) -> Target {
    if target.eq_ignore_ascii_case("player") {
        Target::Player
    } else {
        Target::Actor(RecordId::new(target))
    }
}

impl InstanceHost for ScriptHost<'_> {
    fn begin_run(&mut self, script: &str, target: Option<&str>) {
        self.start(script);
        self.local = None;
        self.self_target = target.map(self_object);
    }

    fn begin_local_run(&mut self, script: &str, key: LocalKey) {
        self.start(script);
        self.local = Some(key);
        self.self_target = match key {
            LocalKey::Placement(p) => Some(Target::Ref(p)),
            LocalKey::Stack { holder, stack } => Some(Target::Stack { holder, stack }),
        };
    }

    fn local_self(&mut self, key: LocalKey) -> Option<String> {
        self.ref_bases.and_then(|bases| bases(key))
    }

    fn end_run(&mut self, _script: &str, committed: bool) {
        let checkpoint = self.checkpoint.take();
        if !committed && let Some(checkpoint) = checkpoint {
            self.run.rollback(checkpoint);
        }
        self.self_target = None;
    }

    fn version(&self) -> Option<u64> {
        self.version
    }

    fn note_rest(&mut self) {
        self.rested += 1;
    }

    fn settled(&self) -> bool {
        !self.busy
    }
}

impl Host for ScriptHost<'_> {
    fn get(&mut self, var: &VarRef) -> f64 {
        let Some((owner, name)) = self.var_owner(var) else {
            return 0.0;
        };
        if owner.is_some() || name.key.eq_ignore_ascii_case(UNVERSIONED_GLOBAL) {
            self.restless();
        }
        let key = api::rid(name);
        let value = match &owner {
            None => self.run.global(&key),
            Some(t) => self.run.var(t, &key),
        };
        value.map_or_else(
            || {
                self.unknown(owner.as_ref(), name);
                0.0
            },
            f64::from,
        )
    }

    fn set(&mut self, var: &VarRef, value: f64) {
        self.restless();
        let Some((owner, name)) = self.var_owner(var) else {
            return;
        };
        let key = api::rid(name);
        let known = match &owner {
            None => {
                let before = self.run.global(&key).map(f32::to_bits);
                let known = self.run.set_global(&key, value);
                if self.run.global(&key).map(f32::to_bits) != before {
                    self.moved();
                }
                known
            }
            Some(t) => self.run.set_var(t, &key, value),
        };
        if !known {
            self.unknown(owner.as_ref(), name);
        }
    }

    fn journal(&mut self, quest: &Ident, index: i32) {
        self.moved();
        self.run.journal(&api::rid(quest), index);
    }

    fn set_journal_index(&mut self, quest: &Ident, index: i32) {
        self.moved();
        self.run.set_journal_index(&api::rid(quest), index);
    }

    fn get_journal_index(&mut self, quest: &Ident) -> i32 {
        self.run.quest_stage(&api::rid(quest))
    }

    fn add_topic(&mut self, topic: &Ident) {
        self.restless();
        self.run.add_topic(api::rid(topic));
    }

    fn choice(&mut self, _choices: Vec<(String, i32)>) {
        self.restless();
        self.outside_dialogue("Choice");
    }

    fn goodbye(&mut self) {
        self.restless();
        self.outside_dialogue("Goodbye");
    }

    fn add_item(&mut self, target: &AstTarget, item: &Ident, count: i32) {
        self.moved();
        if let Some(t) = self.bind(target, "AddItem") {
            self.run.add_item(t, api::rid(item), count);
        }
    }

    fn remove_item(&mut self, target: &AstTarget, item: &Ident, count: i32) {
        self.moved();
        if let Some(t) = self.bind(target, "RemoveItem") {
            self.run.remove_item(t, api::rid(item), count);
        }
    }

    fn get_item_count(&mut self, target: &AstTarget, item: &Ident) -> i32 {
        let Some(t) = self.bind(target, "GetItemCount") else {
            return 0;
        };
        if t != Target::Player {
            self.restless();
        }
        let n = self.run.item_count(&t, &api::rid(item));
        i32::try_from(n.max(0)).unwrap_or(i32::MAX)
    }

    fn set_disposition(&mut self, target: &AstTarget, value: i32) {
        self.restless();
        if let Some(t) = self.bind(target, "SetDisposition") {
            self.run.set_disposition(t, value);
        }
    }

    fn mod_disposition(&mut self, target: &AstTarget, delta: i32) {
        self.restless();
        if let Some(t) = self.bind(target, "ModDisposition") {
            self.run.mod_disposition(t, delta);
        }
    }

    fn message_box(&mut self, format: &str, args: &[MessageArg]) {
        self.restless();
        let args: Vec<UiArg> = args
            .iter()
            .map(|a| match a {
                MessageArg::Num(v) => UiArg::Num(*v),
                MessageArg::Str(s) => UiArg::Str(s.clone()),
                MessageArg::Word(s) => UiArg::Word(s.clone()),
            })
            .collect();
        let asker = self.asker();
        if self.run.message_box(format, &args, Some(asker.clone()))
            && let Some((questions, rule)) = &mut self.questions
        {
            if rule(&self.script).barred.is_some() {
                questions.asks_unheard(&asker);
            } else {
                questions.asks(Some(&asker));
            }
        }
    }

    fn button_pressed(&mut self) -> Option<i32> {
        let asker = self.asker();
        let Some((questions, rule)) = &mut self.questions else { return Some(-1) };
        let rule = rule(&self.script);
        if let Some(missing) = rule.barred {
            questions.discard(&asker);
            self.reports.push(ScriptReport::AnswerKept { script: self.script.clone(), missing: missing.to_owned() });
            return Some(-1);
        }
        let index = questions.take((!rule.listens).then_some(&asker));
        if index.is_some() {
            self.restless();
        }
        Some(index.unwrap_or(-1))
    }

    fn play_sound(&mut self, sound: &Ident) {
        self.restless();
        self.run.play_sound(api::rid(sound));
    }

    fn say(&mut self, target: &AstTarget, file: &str, text: &str) -> bool {
        self.restless();
        if let Some(t) = self.bind(target, "Say") {
            self.run.say(t, file, text);
        }
        true
    }

    /// No self: nobody speaks.
    fn say_done(&mut self, target: &AstTarget) -> bool {
        self.restless();
        self.bind(target, "SayDone").is_none_or(|t| self.run.say_done(&t))
    }

    fn stream_music(&mut self, file: &str) -> bool {
        self.restless();
        self.run.stream_music(file);
        true
    }

    fn stat(&mut self, target: &AstTarget, call: &StatCall) -> Option<f64> {
        self.restless();
        // The name is built for the report only: scripts read stats in every tick.
        let name = if *target == AstTarget::Implicit && self.self_target.is_none() {
            format!("{:?}", call.function)
        } else {
            String::new()
        };
        Some(self.bind(target, &name).map_or(0.0, |t| self.run.stat(&t, call)))
    }

    fn ai(&mut self, target: &AstTarget, call: &AiCall) -> Option<f64> {
        self.restless();
        // No self: nothing pushed, reads as no AI.
        Some(self.bind(target, call.name()).map_or_else(
            || if *call == AiCall::CurrentPackage { -1.0 } else { 0.0 },
            |t| self.run.ai(&t, call),
        ))
    }

    /// No self: 0.
    fn ask(&mut self, target: &AstTarget, call: &AskCall) -> Option<f64> {
        self.restless();
        if !call.function.on_target() {
            return self.run.ask(&Target::Player, call);
        }
        let Some(t) = self.bind(target, call.function.name()) else { return Some(0.0) };
        self.run.ask(&t, call)
    }

    /// Crime is the player's, never a self's: no `bind` needed.
    fn crime(&mut self, f: CrimeFn) -> Option<f64> {
        self.restless();
        Some(self.run.crime_fn(f))
    }

    fn pc_traveling(&mut self) -> Option<bool> {
        self.restless();
        Some(self.run.pc_traveling())
    }

    fn dead_count(&mut self, base: &Ident) -> Option<i32> {
        Some(self.run.dead_count(&api::rid(base)))
    }

    /// No self: nothing died.
    fn on_death(&mut self, target: &AstTarget) -> Option<bool> {
        let Some(t) = self.bind(target, "OnDeath") else { return Some(false) };
        let died = self.run.on_death(&t);
        // A base id names the nearest one, whoever that is by then.
        if died || !matches!(t, Target::Ref(_)) {
            self.restless();
        }
        Some(died)
    }

    /// Only a distance is somebody's; without a self nothing is near.
    fn world(&mut self, target: &AstTarget, read: WorldRead<'_>) -> Option<f64> {
        if matches!(read, WorldRead::SecondsPassed | WorldRead::Distance(_)) {
            self.restless();
        }
        let of = match read {
            WorldRead::Distance(_) => self.bind(target, "GetDistance"),
            _ => Some(Target::Player),
        };
        Some(of.map_or(f64::from(f32::MAX), |of| self.run.world_read(&of, read)))
    }

    fn on_activate(&mut self, target: &AstTarget) -> Option<bool> {
        let (AstTarget::Implicit, Some((flags, rule)), Some(me)) = (target, &mut self.uses, &self.self_target) else {
            return None;
        };
        match *me {
            Target::Stack { .. } => Some(false),
            Target::Ref(placement) => {
                if let Some(missing) = rule(placement).blocked {
                    self.reports.push(ScriptReport::UseKept { script: self.script.clone(), missing: missing.to_owned() });
                    return Some(false);
                }
                let used = flags.on_activate(placement);
                if used {
                    self.restless();
                }
                Some(used)
            }
            _ => None,
        }
    }

    fn activate(&mut self, target: &AstTarget) -> Option<()> {
        self.restless();
        let (AstTarget::Implicit, Some((flags, rule)), Some(me)) = (target, &mut self.uses, &self.self_target) else {
            return None;
        };
        match *me {
            Target::Stack { .. } => Some(()),
            Target::Ref(placement) => {
                let rule = rule(placement);
                let waiting = flags.activate(placement);
                // A blocked script's conditions read neutral values: it must not open its object by itself.
                if let Some(verb) = waiting.or((rule.always && rule.blocked.is_none()).then_some(None)) {
                    self.run.activate(placement, verb);
                }
                Some(())
            }
            _ => None,
        }
    }

    /// Without a self or a `ref->` there is no bed: the player can only wait there (`OpenMW`
    /// `mwscript/guiextensions.cpp` `OpShowRestMenu` @ 4e718b50).
    fn show_rest_menu(&mut self, target: &AstTarget) -> Option<()> {
        self.restless();
        let bed = matches!(target, AstTarget::Explicit(_)) || self.self_target.is_some();
        self.run.show_rest_menu(bed);
        Some(())
    }

    fn force_greeting(&mut self, target: &AstTarget) -> Option<()> {
        self.restless();
        if let Some(t) = self.bind(target, "ForceGreeting") {
            self.run.force_greeting(&t);
        }
        Some(())
    }

    fn set_enabled(&mut self, target: &AstTarget, on: bool) -> Option<()> {
        self.restless();
        if let Some(t) = self.hides(target, if on { "Enable" } else { "Disable" }) {
            self.run.set_enabled(&t, on);
        }
        Some(())
    }

    /// No self: nothing is hidden.
    fn disabled(&mut self, target: &AstTarget) -> Option<bool> {
        self.restless();
        Some(self.hides(target, "GetDisabled").is_some_and(|t| self.run.disabled(&t)))
    }

    /// No self: nothing moves. What scripts do not move is unhandled.
    fn move_object(&mut self, target: &AstTarget, call: MoveCall) -> Option<()> {
        self.restless();
        let Some(t) = self.bind(target, call.name()) else { return Some(()) };
        self.run.move_object(&t, call)
    }

    /// No self: nobody goes anywhere.
    fn place(&mut self, target: &AstTarget, to: PlaceCall) -> Option<()> {
        self.restless();
        if let Some(t) = self.bind(target, to.name()) {
            self.run.place(&t, to);
        }
        Some(())
    }

    /// No self: 0.
    fn placed(&mut self, target: &AstTarget, read: PlaceRead, axis: Axis) -> Option<f64> {
        self.restless();
        let Some(t) = self.bind(target, read.name()) else { return Some(0.0) };
        self.run.placed(&t, read, axis)
    }

    fn show_map(&mut self, prefix: &str) -> bool {
        self.restless();
        if !self.run.show_map(prefix) {
            self.reports.push(ScriptReport::EmptyShowMap { script: self.script.clone() });
        }
        true
    }

    /// Script control belongs to the instance set; reached only outside a tick.
    fn script(&mut self, _target: &AstTarget, _op: ScriptOp, _script: &Ident) -> Option<f64> {
        self.restless();
        None
    }

    fn unhandled(&mut self, function: &Function, _call: &Call) -> f64 {
        self.reports
            .push(ScriptReport::Unhandled(function.name.clone()));
        f64::from(function.status.neutral())
    }
}
