//! Pick and probe sessions on the host (crime-locks.md "The pick seam", "Host, client, co-op";
//! slice `LW11a` part 2). A `Pick` or `Probe` [`LockRequest`] opens a session that runs one
//! challenge kind (`sf_crime::challenge`); the lock rules settle its results without knowing which
//! kind ran.
//!
//! - **Registry** ([`ChallengeSolvers`]): solver id to `Arc<dyn ChallengeSolver>`, filled by plugins
//!   (the host registers `roll` and `sweet_spot`). [`ChallengeViews`]: the views this client has (`sf_rpg_ui` adds
//!   its own); [`ChallengeKinds`]: the merged kind and slot records (the game builds it from its
//!   records; empty = every slot runs `roll`).
//! - **Open** ([`open_sessions`], fixed tick, after `apply_locks`): the player's held tool and stats
//!   come from [`CrimeView::tools`] (the sender checks reach). An `impossible` lock is
//!   `LockOutcome::Impossible` ("Requires a key"), a session already open on the object by another
//!   player `Busy`, an unlocked lock or a missing trap `Failed`: all at no cost. No held tool with
//!   uses: nothing happens (the verbs are offered only with one). Otherwise the kind is chosen
//!   (the slot's `default`; the lock's and the tool's own kinds come with `LW11b`), resolved to one
//!   that can run, and started: trespass is filed once here, and [`ChallengeStarted`] goes out. A
//!   player holds one session: a new one aborts the old.
//! - **Start**: `seed = session_seed(object, level)` (the spot is the same on return and after a
//!   reload); `attempt` counts the object's sessions since load (the roll replays its first roll
//!   after a reload); `chance` is the rules' chance under `RollMode::Auto` (Modern, floored at
//!   `lock.auto_min_chance`); `term01 = pick_term / lock.term_full` (a probe: its chance over 100,
//!   the rules have no probe term); `rank` the lock's tier (a probe: the tier of the trap's
//!   difficulty); `break_chance` the tier's `lock.snap_chance`. Mastery (`auto_steps`,
//!   `keep_on_break`) is `LW11c`, the Simplified mode `LW11d`.
//! - **Step** ([`step_sessions`]): leaves first ([`ChallengeLeave`]: cancel, reach lost, a hit
//!   taken: `Abort`, no wear, no noise), then every session steps once with the inputs sent up to that tick
//!   ([`ChallengeInputSent`]; movement adds up, buttons stay held). `Wear` and `Jam` cost `LockRules::tool_wear` uses, `Snap` the piece:
//!   each as [`ToolWorn`] for the game to apply; a jam is `LockAttempted` `Jammed`, a snap
//!   `ToolBroken`. Out of uses before an end: the next step takes the piece of the same item the game has put in
//!   [`CrimeView::tools`] by then, or ends `OutOfTools`. Ends: `Success` unlocks (probe:
//!   disarms) with `LockChanged`, `LockAttempted` and the rules' skill use ([`LockSkillUsed`]);
//!   `Failed` and `OutOfTools` are `LockAttempted` `Failed`. Each step with events or an end is one
//!   [`ChallengeEvents`].
//! - Sessions are not saved: a load drops them, nothing was paid beyond the jams already spent.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_crime::challenge::{
    ChallengeCatalog, ChallengeEnd, ChallengeEvent, ChallengeInput, ChallengeKindDef, ChallengeMode, ChallengeSolver,
    ChallengeStart, Params, ROLL, RollSolver, SLOT_PICK, SLOT_PROBE, SolverState, resolve_params, rules_version, session_seed,
};
use sf_crime::sweet_spot::{SWEET_SPOT, SweetSpotSolver};
use sf_crime::{AttemptKind, LockOutcome, LockRules, LockTier, ObjectLaw, PickIn, ProbeIn, RollMode, Tool, VerbClass, effective_chance};
use sf_ids::PlayerId;
use sf_interaction_bevy::{InteractionTick, UseApproved};
use sf_records::RecordId;
use sf_tunables::{AnyDef, Def, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlacementId;

use crate::host::{
    CrimeHostRules, CrimeHostSettings, CrimeView, LockAction, LockAttempted, LockChanged, LockRequest, LockSkillUsed, LockTools,
    ObjectLaws, OffenceAttempted, file_lock_offences, lock_rules,
};

// --- Tunables ---------------------------------------------------------------------------------

const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(sf_tunables::Source::Guess)
        .scope(sf_tunables::Scope::Dev)
        .net(sf_tunables::Net::Gameplay)
        .lifetime(sf_tunables::Lifetime::Live)
}

pub const TERM_FULL: Def<f32> = gp(def!(float "lock.term_full" = 100.0)
    .range(1.0, 200.0)
    .help("Pick term at which a challenge's skill share term01 reaches 1 (crime-locks.md lock.term_full)"));
pub const AUTO_MIN_CHANCE: Def<f32> = gp(def!(float "lock.auto_min_chance" = 5.0)
    .range(0.0, 50.0)
    .help("Lowest success chance of the roll under Modern auto, percent (a lock is hard, never refused)"));
pub const SNAP_NOVICE: Def<f32> = gp(def!(float "lock.snap_chance.novice" = 0.05)
    .range(0.0, 1.0)
    .help("Chance a jam snaps the pick on a Novice lock (crime-locks.md lock.snap_chance)"));
pub const SNAP_APPRENTICE: Def<f32> = gp(def!(float "lock.snap_chance.apprentice" = 0.1)
    .range(0.0, 1.0)
    .help("Chance a jam snaps the pick on an Apprentice lock"));
pub const SNAP_ADEPT: Def<f32> = gp(def!(float "lock.snap_chance.adept" = 0.15)
    .range(0.0, 1.0)
    .help("Chance a jam snaps the pick on an Adept lock"));
pub const SNAP_EXPERT: Def<f32> = gp(def!(float "lock.snap_chance.expert" = 0.25)
    .range(0.0, 1.0)
    .help("Chance a jam snaps the pick on an Expert lock"));
pub const SNAP_MASTER: Def<f32> = gp(def!(float "lock.snap_chance.master" = 0.4)
    .range(0.0, 1.0)
    .help("Chance a jam snaps the pick on a Master lock"));

const fn view<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(sf_tunables::Source::Guess).scope(sf_tunables::Scope::Dev).lifetime(sf_tunables::Lifetime::Live)
}

pub const BY_HAND: Def<bool> = view(def!(bool "lock.by_hand" = false)
    .help("Locks are picked by hand (the slot's minigame, when this client can draw it); off: the chance roll"));
pub const VIEW_MOUSE: Def<f32> = view(def!(float "lock.view.mouse_deg_per_px" = 0.2)
    .range(0.01, 5.0)
    .help("How far one pixel of mouse movement turns the pick, degrees"));
pub const VIEW_STICK: Def<f32> = view(def!(float "lock.view.stick_deg_per_s" = 90.0)
    .range(5.0, 720.0)
    .help("How fast a full stick (or a navigation key) turns the pick, degrees per second"));

/// The challenge tunables, bound by `CrimeHostPlugin`.
pub const CHALLENGE_TUNABLES: &[&dyn AnyDef] = &[
    &TERM_FULL, &AUTO_MIN_CHANCE, &SNAP_NOVICE, &SNAP_APPRENTICE, &SNAP_ADEPT, &SNAP_EXPERT, &SNAP_MASTER, &BY_HAND,
    &VIEW_MOUSE, &VIEW_STICK,
];

/// The values of [`CHALLENGE_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ChallengeSettings {
    pub term_full: f32,
    pub auto_min_chance: f32,
    /// Per tier, Novice to Master.
    pub snap_chance: [f32; 5],
    /// The switch of the drawn kinds: off, a client offers no view and every lock runs the roll.
    pub by_hand: bool,
    /// How far a pixel of mouse and a second of full stick turn the pick (the view's input).
    pub mouse_deg_per_px: f32,
    pub stick_deg_per_s: f32,
}

impl Default for ChallengeSettings {
    fn default() -> Self {
        Self {
            term_full: TERM_FULL.default_value(),
            auto_min_chance: AUTO_MIN_CHANCE.default_value(),
            snap_chance: [
                SNAP_NOVICE.default_value(),
                SNAP_APPRENTICE.default_value(),
                SNAP_ADEPT.default_value(),
                SNAP_EXPERT.default_value(),
                SNAP_MASTER.default_value(),
            ],
            by_hand: BY_HAND.default_value(),
            mouse_deg_per_px: VIEW_MOUSE.default_value(),
            stick_deg_per_s: VIEW_STICK.default_value(),
        }
    }
}

// --- Registry and records -----------------------------------------------------------------------

/// Solver id to solver (module docs). Plugins add theirs; the host registers [`ROLL`].
#[derive(Resource, Clone, Default)]
pub struct ChallengeSolvers(BTreeMap<String, Arc<dyn ChallengeSolver>>);

impl ChallengeSolvers {
    pub fn insert(&mut self, id: impl Into<String>, solver: Arc<dyn ChallengeSolver>) {
        self.0.insert(id.into(), solver);
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Arc<dyn ChallengeSolver>> {
        self.0.get(id)
    }
}

/// The challenge views this client can show (`sf_rpg_ui` adds its own ids).
#[derive(Resource, Clone, Debug, Default)]
pub struct ChallengeViews(pub BTreeSet<String>);

/// The merged kind and slot records (the game builds it from its record db).
#[derive(Resource, Clone, Debug, Default)]
pub struct ChallengeKinds(pub ChallengeCatalog);

// --- Sessions -----------------------------------------------------------------------------------

/// One open session (host-internal state; clients see [`ChallengeStarted`] and [`ChallengeEvents`]).
#[derive(Clone)]
pub struct Session {
    pub id: u64,
    pub player: PlayerId,
    pub attempt: AttemptKind,
    pub start: ChallengeStart,
    pub tool: Tool,
    params: Params,
    solver: Arc<dyn ChallengeSolver>,
    state: SolverState,
    /// Ticks stepped since the start.
    tick: u32,
    inputs: VecDeque<ChallengeInput>,
    /// The buttons held at the last step.
    buttons: u8,
}

impl Session {
    /// The solver's state and the kind's resolved numbers, for a view.
    #[must_use]
    pub fn state(&self) -> (&SolverState, &Params) {
        (&self.state, &self.params)
    }

    /// Ticks stepped since the start: the tick of the next input.
    #[must_use]
    pub const fn tick(&self) -> u32 {
        self.tick
    }

    /// Everything sent up to this tick: movement adds up, so a late input is never lost; buttons stay as they were
    /// last sent.
    fn input(&mut self) -> ChallengeInput {
        let mut axes = [0_i16; 2];
        while let Some(i) = self.inputs.pop_front_if(|i| i.tick <= self.tick) {
            axes = [axes[0].saturating_add(i.axes[0]), axes[1].saturating_add(i.axes[1])];
            self.buttons = i.buttons;
        }
        ChallengeInput { tick: self.tick, axes, buttons: self.buttons }
    }

    /// Takes the next piece of the same item from the player's hand.
    fn next_piece(&mut self, held: Option<&LockTools>) -> bool {
        let next = held.and_then(|t| match self.attempt {
            AttemptKind::Pick => t.pick.as_ref(),
            AttemptKind::Probe => t.probe.as_ref(),
        });
        let Some(next) = next.filter(|t| t.item == self.tool.item && t.uses > 0) else { return false };
        self.tool = next.clone();
        true
    }
}

/// The open sessions (one per object) and each object's attempts since load.
#[derive(Resource, Clone, Default)]
pub struct ChallengeSessions {
    open: BTreeMap<PlacementId, Session>,
    attempts: BTreeMap<PlacementId, u32>,
    next: u64,
}

impl ChallengeSessions {
    /// Nobody works at a lock.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// The session open on `object`.
    #[must_use]
    pub fn on(&self, object: PlacementId) -> Option<&Session> {
        self.open.get(&object)
    }

    /// The object and session a player holds.
    #[must_use]
    pub fn of(&self, player: PlayerId) -> Option<(PlacementId, &Session)> {
        self.open.iter().find(|(_, s)| s.player == player).map(|(o, s)| (*o, s))
    }
}

// --- Messages -----------------------------------------------------------------------------------

/// Client to host: one tick of a session's input.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChallengeInputSent {
    pub player: PlayerId,
    pub session: u64,
    pub input: ChallengeInput,
}

/// Client (or the game) to host: the player left the session (cancel, reach lost, a hit taken).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChallengeLeave {
    pub player: PlayerId,
}

/// Host to clients: a session opened.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ChallengeStarted {
    pub session: u64,
    pub player: PlayerId,
    pub object: PlacementId,
    pub attempt: AttemptKind,
    pub start: ChallengeStart,
    pub tick: u64,
}

/// Host to clients: what one step of a session did; `end` closes it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChallengeEvents {
    pub session: u64,
    pub player: PlayerId,
    pub object: PlacementId,
    pub events: Vec<ChallengeEvent>,
    pub end: Option<ChallengeEnd>,
    pub tick: u64,
}

/// Host to the game: a held tool lost uses (`uses_left` 0: the piece is gone) or broke.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ToolWorn {
    pub player: PlayerId,
    pub item: RecordId,
    pub uses_left: u32,
    pub broken: bool,
    pub tick: u64,
}

// --- Plugin part ----------------------------------------------------------------------------------

/// Resources, messages and tunables of the sessions (called by `CrimeHostPlugin`).
pub(crate) fn build(app: &mut App) {
    let mut solvers = ChallengeSolvers::default();
    // tunables: const (registry entry: the framework's roll solver under its kind id)
    solvers.insert(ROLL, Arc::new(RollSolver));
    // tunables: const (registry entry: the framework's sweet spot solver under its id)
    solvers.insert(SWEET_SPOT, Arc::new(SweetSpotSolver));
    app.insert_resource(solvers)
        .init_resource::<ChallengeViews>()
        .init_resource::<ChallengeKinds>()
        .init_resource::<ChallengeSessions>()
        .init_resource::<ChallengeSettings>()
        .add_message::<ChallengeInputSent>()
        .add_message::<ChallengeLeave>()
        .add_message::<ChallengeStarted>()
        .add_message::<ChallengeEvents>()
        .add_message::<ToolWorn>();
    let _ = app.add_tunable(&TERM_FULL).bind_resource(|s: &mut ChallengeSettings, v| s.term_full = v);
    let _ = app.add_tunable(&AUTO_MIN_CHANCE).bind_resource(|s: &mut ChallengeSettings, v| s.auto_min_chance = v);
    let _ = app.add_tunable(&SNAP_NOVICE).bind_resource(|s: &mut ChallengeSettings, v| s.snap_chance[0] = v);
    let _ = app.add_tunable(&SNAP_APPRENTICE).bind_resource(|s: &mut ChallengeSettings, v| s.snap_chance[1] = v);
    let _ = app.add_tunable(&SNAP_ADEPT).bind_resource(|s: &mut ChallengeSettings, v| s.snap_chance[2] = v);
    let _ = app.add_tunable(&SNAP_EXPERT).bind_resource(|s: &mut ChallengeSettings, v| s.snap_chance[3] = v);
    let _ = app.add_tunable(&SNAP_MASTER).bind_resource(|s: &mut ChallengeSettings, v| s.snap_chance[4] = v);
    let _ = app.add_tunable(&BY_HAND).bind_resource(|s: &mut ChallengeSettings, v| s.by_hand = v);
    let _ = app.add_tunable(&VIEW_MOUSE).bind_resource(|s: &mut ChallengeSettings, v| s.mouse_deg_per_px = v);
    let _ = app.add_tunable(&VIEW_STICK).bind_resource(|s: &mut ChallengeSettings, v| s.stick_deg_per_s = v);
}

// --- Systems --------------------------------------------------------------------------------------

/// What opening and settling read.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Ctx<'w> {
    view: Res<'w, CrimeView>,
    rules: Res<'w, CrimeHostRules>,
    host: Res<'w, CrimeHostSettings>,
    settings: Res<'w, ChallengeSettings>,
    kinds: Res<'w, ChallengeKinds>,
    solvers: Res<'w, ChallengeSolvers>,
    views: Res<'w, ChallengeViews>,
    tick: Res<'w, InteractionTick>,
}

/// What the sessions write.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Out<'w> {
    started: MessageWriter<'w, ChallengeStarted>,
    events: MessageWriter<'w, ChallengeEvents>,
    attempted: MessageWriter<'w, LockAttempted>,
    offences: MessageWriter<'w, OffenceAttempted>,
    changed: MessageWriter<'w, LockChanged>,
    skill: MessageWriter<'w, LockSkillUsed>,
    worn: MessageWriter<'w, ToolWorn>,
}

const fn tier_index(tier: LockTier) -> usize {
    match tier {
        LockTier::Novice => 0,
        LockTier::Apprentice => 1,
        LockTier::Adept => 2,
        LockTier::Expert => 3,
        LockTier::Master => 4,
    }
}

/// The first kind of the slot that can run here: its solver is registered and its view, if any,
/// is on this client.
fn kind_for(ctx: &Ctx, slot: &str) -> (RecordId, ChallengeKindDef, Arc<dyn ChallengeSolver>) {
    let catalog = &ctx.kinds.0;
    let runnable = |k: &ChallengeKindDef| {
        ctx.solvers.get(&k.solver).is_some() && k.view.as_ref().is_none_or(|v| ctx.views.0.contains(v))
    };
    let id = catalog.resolve(&catalog.choose(slot, None, None), runnable);
    let def = catalog.kind(&id).cloned().unwrap_or_else(|| ChallengeKindDef { solver: ROLL.to_owned(), ..ChallengeKindDef::default() });
    let solver = ctx.solvers.get(&def.solver).or_else(|| ctx.solvers.get(ROLL)).cloned().unwrap_or_else(|| Arc::new(RollSolver));
    (id, def, solver)
}

/// Why a request opens no session (an outcome at no cost), or the start's rule numbers.
struct Opening {
    attempt: AttemptKind,
    tool: Tool,
    chance: f32,
    term01: f32,
    rank: LockTier,
    level: i32,
}

#[allow(clippy::cast_possible_truncation)] // a trap's difficulty is a small number
fn opening(ctx: &Ctx, locks: &dyn LockRules, player: PlayerId, action: &LockAction, law: &ObjectLaw) -> Result<Opening, Option<LockOutcome>> {
    let tools = ctx.view.tools.get(&player);
    let auto = RollMode::Auto { min_chance: ctx.settings.auto_min_chance };
    match action {
        LockAction::Pick { .. } => {
            let lock = law.lock.as_ref().filter(|l| l.locked && !l.broken).ok_or(Some(LockOutcome::Failed))?;
            if lock.impossible {
                return Err(Some(LockOutcome::Impossible));
            }
            let tool = tools.and_then(|t| t.pick.clone()).filter(|t| t.uses > 0).ok_or(None)?;
            let stats = tools.map(|t| t.stats).unwrap_or_default();
            let pick_in = PickIn { lock, tool: &tool, picker: stats };
            let chance = effective_chance(locks.pick_chance(&pick_in), auto).ok_or(Some(LockOutcome::Impossible))?;
            let term01 = (locks.pick_term(&pick_in) / ctx.settings.term_full).clamp(0.0, 1.0);
            Ok(Opening { attempt: AttemptKind::Pick, chance, term01, rank: locks.tier(lock.level), level: lock.level, tool })
        }
        LockAction::Probe { .. } => {
            let trap = law.trap.source.as_ref().ok_or(Some(LockOutcome::Failed))?;
            let tool = tools.and_then(|t| t.probe.clone()).filter(|t| t.uses > 0).ok_or(None)?;
            let difficulty = ctx.view.trap_difficulty.get(trap).copied().unwrap_or(0.0);
            let stats = tools.map(|t| t.stats).unwrap_or_default();
            let probe_in = ProbeIn { trap, difficulty, tool: &tool, prober: stats };
            let chance = effective_chance(locks.probe_chance(&probe_in), auto).ok_or(Some(LockOutcome::Impossible))?;
            let level = law.lock.as_ref().map_or(0, |l| l.level);
            Ok(Opening {
                attempt: AttemptKind::Probe,
                chance,
                term01: (chance / 100.0).clamp(0.0, 1.0),
                rank: locks.tier(difficulty.round() as i32),
                level,
                tool,
            })
        }
        _ => Err(None),
    }
}

fn end_session(out: &mut Out, sessions: &mut ChallengeSessions, object: PlacementId, tick: u64) {
    if let Some(s) = sessions.open.remove(&object) {
        out.events.write(ChallengeEvents { session: s.id, player: s.player, object, events: Vec::new(), end: Some(ChallengeEnd::Abort), tick });
    }
}

/// Opens the tick's `Pick` and `Probe` requests (module docs).
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn open_sessions(
    mut requests: MessageReader<LockRequest>,
    mut sessions: ResMut<ChallengeSessions>,
    laws: Res<ObjectLaws>,
    ctx: Ctx,
    mut out: Out,
) {
    let tick = ctx.tick.0.0;
    let locks = lock_rules(&ctx.rules, &ctx.host);
    for request in requests.read() {
        let (LockAction::Pick { object } | LockAction::Probe { object }) = request.action else { continue };
        let Some(player) = ctx.view.player(request.player) else { continue };
        let Some(law) = laws.get(object) else { continue };
        let refuse = |out: &mut Out, outcome| out.attempted.write(LockAttempted { player: player.id, object, outcome, tick });
        if let Some(open) = sessions.open.get(&object) {
            if open.player != player.id {
                refuse(&mut out, LockOutcome::Busy);
            }
            continue;
        }
        let o = match opening(&ctx, locks.as_ref(), player.id, &request.action, law) {
            Ok(o) => o,
            Err(Some(outcome)) => {
                refuse(&mut out, outcome);
                continue;
            }
            Err(None) => continue,
        };
        // One session per player: a new one leaves the old.
        if let Some(old) = sessions.of(player.id).map(|(o, _)| o) {
            end_session(&mut out, &mut sessions, old, tick);
        }
        let slot = match o.attempt {
            AttemptKind::Pick => SLOT_PICK,
            AttemptKind::Probe => SLOT_PROBE,
        };
        let (kind, def, solver) = kind_for(&ctx, slot);
        // Unknown or out-of-range params fall back to their defaults (the game warns at load).
        let params = resolve_params(solver.params(), &def.params, &mut Vec::new());
        let attempt_n = sessions.attempts.get(&object).copied().unwrap_or(0);
        sessions.attempts.insert(object, attempt_n.saturating_add(1));
        let start = ChallengeStart {
            rules_version: rules_version(&def, solver.version()),
            kind,
            seed: session_seed(object.0, o.level),
            attempt: attempt_n,
            rank: u8::try_from(tier_index(o.rank)).unwrap_or(0),
            term01: o.term01,
            chance: o.chance,
            tools: o.tool.uses,
            break_chance: ctx.settings.snap_chance[tier_index(o.rank)],
            // tunables: const (no mastery until LW11c: no steps kept, none done for free)
            keep_on_break: 0.0,
            auto_steps: 0,
            mode: ChallengeMode::Normal,
        };
        file_lock_offences(&ctx.rules, &ctx.view, player, object, law, None, tick, &mut out.offences);
        let state = solver.start(&start, &params);
        sessions.next += 1;
        let id = sessions.next;
        out.started.write(ChallengeStarted { session: id, player: player.id, object, attempt: o.attempt, start: start.clone(), tick });
        sessions.open.insert(
            object,
            Session { id, player: player.id, attempt: o.attempt, start, tool: o.tool, params, solver, state, tick: 0, inputs: VecDeque::new(), buttons: 0 },
        );
    }
}

/// The default action of the `Pick` and `Probe` verb classes: an approved use by a player becomes its [`LockRequest`].
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn request_sessions(
    mut approved: MessageReader<UseApproved>,
    rules: Res<CrimeHostRules>,
    view: Res<CrimeView>,
    mut out: MessageWriter<LockRequest>,
) {
    for u in approved.read() {
        let object = PlacementId(u.activation.target.0);
        let action = match u.verb.and_then(|v| rules.verbs.get(&v)) {
            Some(VerbClass::Pick) => LockAction::Pick { object },
            Some(VerbClass::Probe) => LockAction::Probe { object },
            _ => continue,
        };
        if let Some(player) = view.players.iter().find(|p| p.handle == u.activation.actor) {
            out.write(LockRequest { player: player.id, action });
        }
    }
}

/// Leaves, inputs, then one step of every session (module docs).
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn step_sessions(
    mut leaves: MessageReader<ChallengeLeave>,
    mut inputs: MessageReader<ChallengeInputSent>,
    mut sessions: ResMut<ChallengeSessions>,
    mut laws: ResMut<ObjectLaws>,
    ctx: Ctx,
    mut out: Out,
) {
    let tick = ctx.tick.0.0;
    for leave in leaves.read() {
        if let Some(object) = sessions.of(leave.player).map(|(o, _)| o) {
            end_session(&mut out, &mut sessions, object, tick);
        }
    }
    for sent in inputs.read() {
        if let Some(s) = sessions.open.values_mut().find(|s| s.id == sent.session && s.player == sent.player) {
            s.inputs.push_back(sent.input);
        }
    }
    let locks = lock_rules(&ctx.rules, &ctx.host);
    let objects: Vec<PlacementId> = sessions.open.keys().copied().collect();
    for object in objects {
        let Some(s) = sessions.open.get_mut(&object) else { continue };
        // The last tick emptied the tool: the next piece of the same item in hand, or it is over.
        if s.tool.uses == 0 && !s.next_piece(ctx.view.tools.get(&s.player)) {
            let (id, player) = (s.id, s.player);
            sessions.open.remove(&object);
            out.events.write(ChallengeEvents { session: id, player, object, events: Vec::new(), end: Some(ChallengeEnd::OutOfTools), tick });
            out.attempted.write(LockAttempted { player, object, outcome: LockOutcome::Failed, tick });
            continue;
        }
        let input = s.input();
        let mut events = Vec::new();
        let end = s.solver.step(&mut s.state, &s.start, &s.params, Some(&input), &mut events);
        s.tick = s.tick.saturating_add(1);
        let player = s.player;
        for event in &events {
            let (spent, broken, outcome) = match event {
                ChallengeEvent::Wear => (locks.tool_wear(&s.tool), false, None),
                ChallengeEvent::Jam => (locks.tool_wear(&s.tool), false, Some(LockOutcome::Jammed)),
                ChallengeEvent::Snap => (s.tool.uses, true, Some(LockOutcome::ToolBroken)),
                ChallengeEvent::Step { .. } => continue,
            };
            s.tool.uses = s.tool.uses.saturating_sub(spent);
            out.worn.write(ToolWorn { player, item: s.tool.item.clone(), uses_left: s.tool.uses, broken, tick });
            if let Some(outcome) = outcome {
                out.attempted.write(LockAttempted { player, object, outcome, tick });
            }
        }
        if events.is_empty() && end.is_none() {
            continue;
        }
        out.events.write(ChallengeEvents { session: s.id, player, object, events, end, tick });
        let Some(end) = end else { continue };
        let attempt = s.attempt;
        sessions.open.remove(&object);
        let outcome = match end {
            ChallengeEnd::Abort => continue,
            ChallengeEnd::Failed | ChallengeEnd::OutOfTools => LockOutcome::Failed,
            ChallengeEnd::Success => {
                let Some(law) = laws.get(object) else { continue };
                let mut next = law.clone();
                let outcome = match attempt {
                    AttemptKind::Pick => {
                        if let Some(l) = next.lock.as_mut() {
                            l.locked = false;
                        }
                        LockOutcome::Unlocked
                    }
                    AttemptKind::Probe => {
                        next.trap.source = None;
                        LockOutcome::Disarmed
                    }
                };
                if next != *law {
                    out.changed.write(LockChanged { object, lock: next.lock.clone(), trap: next.trap.source.clone(), tick });
                    laws.set(object, next);
                }
                outcome
            }
        };
        out.attempted.write(LockAttempted { player, object, outcome, tick });
        if let Some(skill) = locks.skill_use(attempt, outcome) {
            out.skill.write(LockSkillUsed { player, skill, tick });
        }
    }
}
