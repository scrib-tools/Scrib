//! The test player in a running game (spec: `superfargoth/docs/specs/playtest.md`; its Bevy-free half: `sf_playtest`).
//!
//! Per tick of the player ([`PlayerTick`]):
//! 1. [`Sight`] is filled with what a person could see of the last tick (characters in the view's cone and range with nothing solid
//!    between, what their bodies do, the words on the screens); the verb of the step that is on decides; its [`Hands`] go where a
//!    device's input goes: `PlayerInput`'s sampler and the camera's look for the body, key messages for the screens. Nothing
//!    else is written.
//! 2. `FixedLast`: the tick's hits and deaths into the [`EventLog`]; `PictureSeen`, before `Last`: the screens and their words, once per frame.
//!
//! The fixed tick stands still while a screen pauses the game, the person before it does not. So the player has a clock of their own:
//! one tick per fixed tick in `FixedPreUpdate`, before every gameplay system, and while `Time<Virtual>` is paused as many of them by
//! real time in `PreUpdate`. Limits and reactions count these.
//!
//! A verb is a [`Verb`] registered by name ([`PlaytestAppExt::add_verb`]); a game's adapter adds its own the same way. It gets the
//! world to read (`&World`), so it cannot write to it. [`begin`] starts a playthrough once the host stands at its start.
//!
//! [`Play`] does all of it without a window: it has the [`Host`] build the game, plays, writes the page about a step that failed, and
//! plays a red run once more; [`batch`] plays several, in one life of the game where it can. A verb `start_again` waits until the game has ended itself (Quit); the host then builds it anew.

mod frames;
mod keys;
mod leave;
mod phrases;
mod play;
mod screen;
#[cfg(test)]
mod tests;
mod verbs;

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::time::Duration;

use bevy_app::{App, AppExit, First, FixedLast, FixedPreUpdate, Last, MainScheduleOrder, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::ScheduleLabel;
use bevy_enhanced_input::prelude::ContextActivity;
use bevy_input::InputSystems;
use bevy_time::{Fixed, Real, Time, Virtual};
use log::{error, info};
use sf_action::{ActionClass, CharacterId, ClockTime, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick, InputTaken, PlayerControls, PlayerInput};
use sf_camera::Look;
use sf_camera_bevy::PlayerCamera;
use sf_combat::npc::TargetPhase;
use sf_combat_bevy::npc::{NpcTuning, phase_of};
use sf_combat_bevy::{CombatData, Combatant, CombatantDied, HitLanded, LockOwner};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_playtest::{Choose, ChooseArgs, Count, Dice, Doing, EventLog, Expect, Frames, Hands, Me, Playthrough, Progress, Report, Runner, Seen, Spot, Travel, Sight, Skill, State, Step, What, Who, Words};
use sf_diag_bevy::{DiagCounters, FramePhasePlugin};
use sf_ui_bevy::UiLocalizer;

/// For a host that asks which screen hears the keys.
pub use sf_ui_bevy;
pub use leave::leave_unsaved;
pub use play::{Host, LOADS_MOST, Line, Listed, Outcome, Play, Run, batch};

/// One tick of the player: before every gameplay system of a fixed tick, or while the game is paused, by real time.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayerTick;

/// The screens are read, between `PostUpdate`, which has laid the frame out, and `Last`. A schedule of its own: in `Last`, unordered,
/// others change screens for the next frame (a load closes the menus), and which of the two came first was the threads' chance.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct PictureSeen;

/// What a verb decides by.
#[derive(Clone, Copy)]
pub struct Now<'a> {
    pub sight: &'a Sight,
    pub log: &'a EventLog,
    /// Events before the step.
    pub before: usize,
    /// For what the sight has no word for: a verb reads there only what is on the screen.
    pub world: &'a World,
}

/// What a step does, tick by tick.
pub trait Verb: Send + Sync {
    /// One tick.
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress;

    /// What it waits for, for the page of a step that ran out of ticks; `""`: what the file says.
    fn waits_for(&self) -> String {
        String::new()
    }
}

/// What a verb is made of.
pub struct Make<'a> {
    /// Its arguments: [`Step::args`].
    pub step: &'a Step,
    pub skill: &'a Skill,
    pub travel: Travel,
    pub dice: Dice,
    /// The player's language.
    pub words: Words<'a>,
    pub world: &'a World,
}

impl Make<'_> {
    /// Other verbs, by name and with their arguments as a file has them, one after the other as one: what a game's own verb is made of.
    ///
    /// # Errors
    /// One is not registered, or its arguments are wrong.
    pub fn chain(&self, parts: &[(&str, String)]) -> Result<Box<dyn Verb>, String> {
        let known = self.world.get_resource::<Verbs>().ok_or("no verbs")?;
        let make = |(name, with): &(&str, String)| {
            let make = known.0.get(*name).ok_or_else(|| format!("no verb {name}"))?;
            make(&Make { step: &Step::new(name, with)?, skill: self.skill, travel: self.travel, dice: self.dice.clone(), words: self.words, world: self.world }).map_err(|e| format!("{name}: {e}"))
        };
        let says = parts.iter().map(|(name, with)| format!("{name} {with}")).collect();
        Ok(Box::new(Chain { parts: parts.iter().map(make).collect::<Result<_, _>>()?, says, at: 0 }))
    }
}

struct Chain {
    parts: Vec<Box<dyn Verb>>,
    /// Each part as a file would have it.
    says: Vec<String>,
    at: usize,
}

impl Verb for Chain {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        let Some(verb) = self.parts.get_mut(self.at) else { return Progress::Done };
        match verb.tick(now, hands) {
            Progress::Done => {
                self.at += 1;
                if self.at == self.parts.len() { Progress::Done } else { Progress::Going }
            }
            other => other,
        }
    }

    fn waits_for(&self) -> String {
        let Some(part) = self.parts.get(self.at) else { return String::new() };
        Some(part.waits_for()).filter(|w| !w.is_empty()).unwrap_or_else(|| self.says[self.at].clone())
    }
}

/// What a person knows of the world beyond what is in view, told by the game: signposts and a map. `None` where it has none.
#[derive(Resource, Clone, Copy)]
pub struct Guide {
    /// Where a place of this name is, world m.
    pub place: fn(&World, &str) -> Option<glam::DVec3>,
    /// The corners of the way between two places on foot.
    pub way: fn(&World, glam::DVec3, glam::DVec3) -> Option<Vec<glam::DVec3>>,
}

/// How the game takes the player somewhere in one step (`travel: Jump`): the path its doors and fast travel take, so the place loads, its
/// scripts run and who follows comes. It changes the world, as [`Rule`] does, and only [`deeds`] calls the two.
#[derive(Resource, Clone, Copy)]
pub struct Jumps {
    /// Where somebody, something or a place of this name is, near or far, loaded or not: who is there in the flesh first.
    pub find: fn(&World, &str) -> Option<Spot>,
    /// The part of the world the player is in ([`Spot::space`]).
    pub here: fn(&World) -> String,
    /// Whether the ground around a place of that part is there to be felt.
    pub loaded: fn(&World, glam::DVec3) -> bool,
    /// What the arrival still waits for, in words; `None`: nothing.
    pub waits: fn(&World) -> Option<String>,
    pub go: fn(&mut World, &Spot),
}

/// What the player could count in this game ([`Expect::Is`], [`Expect::Gained`]): coins, the dead, how far a job is in the journal.
#[derive(Resource, Clone, Copy)]
pub struct Tally {
    /// How many there are now; before a game has begun, 0.
    ///
    /// # Errors
    /// The game has no such thing to count.
    pub count: fn(&World, &str) -> Result<i64, String>,
}

/// How somebody dies in this game without a fight (`kill` with `by: Rule`), by the path a death takes there, so that whatever hears of deaths hears of it.
/// Beside [`Jumps`] the only thing of the test player that changes the world.
#[derive(Resource, Clone, Copy)]
pub struct Rule {
    /// The nearest of this name who lives, where the player is; nobody there yet: nothing.
    pub kill: fn(&mut World, &str),
    /// How many of this name have died so far.
    pub dead: fn(&World, &str) -> i64,
}

/// The buttons this game hears from the keymap itself and not from its player's input, each as `<context>.<action>`: the test player
/// presses their key too.
#[derive(Resource, Clone, Default)]
pub struct HeardAsKeys(pub Vec<(ActionClass, String)>);

/// Makes a verb for a step.
pub type MakeVerb = fn(&Make) -> Result<Box<dyn Verb>, String>;

/// The verbs a playthrough can use, by name.
#[derive(Resource, Default)]
pub struct Verbs(BTreeMap<String, MakeVerb>);

pub trait PlaytestAppExt {
    /// Steps can `do: "<name>"` from now on.
    fn add_verb(&mut self, name: &str, make: MakeVerb) -> &mut Self;
}

impl PlaytestAppExt for App {
    fn add_verb(&mut self, name: &str, make: MakeVerb) -> &mut Self {
        self.world_mut().get_resource_or_init::<Verbs>().0.insert(name.to_owned(), make);
        self
    }
}

/// The playthrough that is running, or how it ended.
#[derive(Resource)]
pub struct Playtest {
    runner: Runner,
    verbs: Vec<Box<dyn Verb>>,
    skill: Skill,
    sight: Sight,
    hands: Hands,
    log: EventLog,
    keys: keys::Keys,
    /// [`Playthrough::dismiss`], in the player's language.
    dismiss: Vec<String>,
    /// The one that is being chosen; the step waits.
    box_up: Option<Choose>,
    /// Real time of a pause that made no tick yet.
    owed: Duration,
    seed: u64,
    /// The first step that failed, as it was in that tick.
    failed: Option<(Sight, usize)>,
    /// Who was to die by rule: how many of them were dead before, and the events until then.
    doomed: Option<(String, i64, usize)>,
    /// The game has ended itself.
    ended: bool,
    /// It was built anew since.
    again: bool,
    /// The host loads: the player waits, and their clock with them.
    pub(crate) waits: bool,
    /// What the frames cost.
    pub(crate) meter: frames::Meter,
}

impl Playtest {
    /// The page about the step that failed; `name`: the playthrough's.
    #[must_use]
    pub fn report(&self, name: &str) -> Option<String> {
        let (State::Failed(failure), Some((sight, events)), Some(step)) = (self.runner.state(), &self.failed, self.runner.current()) else { return None };
        let log = EventLog(self.log.0[..*events].to_vec());
        Some(Report { name, seed: self.seed, failure, step, sight, log: &log }.to_string())
    }

    /// The step that is on fails, for a reason outside the game.
    pub fn give_up(&mut self, why: &str) {
        self.runner.fail(self.sight.tick, why.to_owned());
        self.note_failure();
    }

    /// The game itself broke: that is red even after the last step.
    pub fn broke(&mut self, why: &str) {
        self.runner.break_off(self.sight.tick, why.to_owned());
        self.note_failure();
    }

    fn note_failure(&mut self) {
        if let State::Failed(f) = self.runner.state()
            && self.failed.is_none()
        {
            error!("playtest: {f}");
            self.failed = Some((self.sight.clone(), self.log.0.len()));
        }
    }

    /// The step that is on wants the game built anew, and it has ended.
    pub(crate) fn wants_again(&self) -> bool {
        self.ended && !self.again && self.waits_for_a_new_start()
    }

    /// Goes on in `world`, a new life of the same game.
    pub(crate) fn go_on(mut self, world: &mut World) {
        (self.ended, self.again, self.owed) = (false, true, Duration::ZERO);
        self.meter.breaks();
        self.keys = keys::Keys::default();
        self.sight = Sight { tick: self.sight.tick, counts: std::mem::take(&mut self.sight.counts), ..Sight::default() };
        seed_foes(world, self.seed);
        world.insert_resource(self);
    }

    /// Whether the game loads: the player waits, and their clock with them. For a host that drives the app itself; [`Play`] asks its [`Host`].
    pub fn set_waits(&mut self, loads: bool) {
        self.waits = loads;
    }

    /// What the frames cost so far, up to the end of the last step.
    #[must_use]
    pub fn frames(&self) -> &Frames {
        &self.meter.frames
    }

    #[must_use]
    pub fn state(&self) -> &State {
        self.runner.state()
    }

    /// The step that is on or failed, counted from 1, of how many; past the last one once it has passed.
    #[must_use]
    pub fn step(&self) -> (usize, usize) {
        (self.runner.step() + 1, self.runner.steps())
    }

    /// The step that is on wants the game started again: one process with a window can't.
    #[must_use]
    pub fn waits_for_a_new_start(&self) -> bool {
        self.runner.acting().is_some_and(|i| self.runner.verb(i) == verbs::START_AGAIN)
    }

    /// What the hands do in this tick.
    #[must_use]
    pub fn hands(&self) -> &Hands {
        &self.hands
    }

    /// What happened since [`begin`]; it goes on after the last step.
    #[must_use]
    pub fn log(&self) -> &EventLog {
        &self.log
    }
}

/// Starts `play`, played by `skill`, in a game that stands at its start. The foes' dice are set from its seed too.
///
/// # Errors
/// A step names no verb, or its arguments are wrong; the message names the step.
pub fn begin(world: &mut World, play: &Playthrough, skill: &Skill) -> Result<(), String> {
    world.init_resource::<Verbs>();
    let (world_now, known) = (&*world, world.resource::<Verbs>());
    let strings = world.get_resource::<UiLocalizer>();
    let words = |key: &str| strings.and_then(|s| s.0.text(key)).unwrap_or_else(|| key.to_owned());
    let make = |(i, step): (usize, &Step)| {
        let at = |e: String| format!("step {} ({}): {e}", i + 1, step.verb);
        let make = known.0.get(&step.verb).ok_or_else(|| at(format!("no such verb; there are {:?}", known.0.keys())))?;
        make(&Make { step, skill, travel: play.travel, dice: Dice::new(play.seed, i as u64), words: &words, world: world_now }).map_err(at)
    };
    let verbs = play.steps.iter().enumerate().map(make).collect::<Result<_, _>>()?;
    let counts = counted(world_now, play)?;
    let runner = Runner::new(play.steps.clone(), &words);
    let dismiss = play.dismiss.iter().map(|k| words(k)).collect();
    let tick = world.get_resource::<ActionTick>().map_or_else(Tick::default, |t| t.0);
    seed_foes(world, play.seed);
    world.insert_resource(Playtest {
        runner,
        verbs,
        skill: skill.clone(),
        sight: Sight { tick, counts, ..Sight::default() },
        hands: Hands::default(),
        log: EventLog::default(),
        keys: keys::Keys::default(),
        dismiss,
        box_up: None,
        owed: Duration::ZERO,
        seed: play.seed,
        failed: None,
        doomed: None,
        ended: false,
        again: false,
        waits: false,
        meter: frames::Meter::default(),
    });
    Ok(())
}

/// What the steps' conditions want counted, with what there is of it now.
fn counted(world: &World, play: &Playthrough) -> Result<BTreeMap<String, Count>, String> {
    let mut counts = BTreeMap::new();
    for (i, step) in play.steps.iter().enumerate() {
        let waits = (step.verb == verbs::WAIT_FOR).then(|| step.args::<Expect>().ok()).flatten();
        for expect in step.expect.iter().chain(&waits) {
            let at = |e: &str| format!("step {} ({}): {expect:?}: {e}", i + 1, step.verb);
            if expect.asks_where() && !world.contains_resource::<Jumps>() {
                return Err(at("this game does not say where the player is"));
            }
            if let Some(what) = expect.counted() {
                let tally = world.get_resource::<Tally>().ok_or_else(|| at("this game counts nothing"))?;
                let now = (tally.count)(world, what).map_err(|e| at(&e))?;
                counts.insert(what.to_owned(), Count { now, before: now });
            }
        }
    }
    Ok(counts)
}

/// Counts anew what the steps ask for, and where the player is.
fn count(world: &World, sight: &mut Sight) {
    if let Some(tally) = world.get_resource::<Tally>() {
        for (what, count) in &mut sight.counts {
            count.now = (tally.count)(world, what).unwrap_or(count.now);
        }
    }
    if let Some(jumps) = world.get_resource::<Jumps>() {
        sight.here = (jumps.here)(world);
    }
}

fn seed_foes(world: &mut World, seed: u64) {
    if let Some(mut foes) = world.get_resource_mut::<NpcTuning>() {
        foes.seed = seed;
    }
}

/// The test player (module docs); does nothing before [`begin`]. `G` is the ground probe its eyes are stopped by (the one
/// `sf_action_bevy::SfActionPlugin` has).
pub struct PlaytestPlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for PlaytestPlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for PlaytestPlugin<G> {
    fn build(&self, app: &mut App) {
        verbs::add::<G>(app);
        phrases::add(app);
        let begun = resource_exists::<Playtest>;
        // The run owns the gauges, as a benchmark does: a panel that finds the counters there leaves them alone.
        if !app.world().contains_resource::<DiagCounters>() {
            app.init_resource::<DiagCounters>();
        }
        if !app.is_plugin_added::<FramePhasePlugin>() {
            app.add_plugins(FramePhasePlugin);
        }
        sf_diag_bevy::set_gauges_live(true);
        let plays = |test: Option<Res<Playtest>>| test.is_some_and(|t| !t.waits);
        app.init_schedule(PlayerTick)
            .add_systems(First, frames::measure.run_if(begun))
            .add_systems(PlayerTick, (look::<G>, by_rule, act, press, deeds).chain())
            .add_systems(FixedPreUpdate, (|world: &mut World| world.run_schedule(PlayerTick)).run_if(plays))
            .add_systems(PreUpdate, (paused.run_if(plays), keys::type_keys).chain().before(InputSystems).run_if(begun))
            .add_systems(FixedLast, (blows, by_rule).chain().run_if(begun))
            .init_schedule(PictureSeen)
            .add_systems(PictureSeen, screen::read.run_if(begun))
            .add_systems(Last, ends.run_if(begun));
        app.world_mut().resource_mut::<MainScheduleOrder>().insert_before(Last, PictureSeen);
    }
}

/// Whether the game asked to end: without a runner of its own nothing else hears it.
fn ends(mut test: ResMut<Playtest>, mut exits: MessageReader<AppExit>) {
    test.ended |= exits.read().count() > 0;
}

/// The player's ticks while the game stands still.
fn paused(world: &mut World) {
    let (Some(game), Some(real), Some(fixed)) = (world.get_resource::<Time<Virtual>>(), world.get_resource::<Time<Real>>(), world.get_resource::<Time<Fixed>>()) else { return };
    // After a long frame the player is as late as the game would be.
    let (stands, passed, step) = (game.is_paused(), real.delta().min(game.max_delta()), fixed.timestep());
    let mut test = world.resource_mut::<Playtest>();
    test.owed = if stands { test.owed + passed } else { Duration::ZERO };
    while world.resource::<Playtest>().owed >= step {
        world.resource_mut::<Playtest>().owed -= step;
        world.run_schedule(PlayerTick);
    }
}

type Body = (Entity, &'static ActionCharacter, &'static ActionBody, &'static Combatant, Option<&'static Name>);

/// What a person at the screen sees.
fn look<G: GroundProbe + Resource>(
    tick: Res<ActionTick>,
    data: Res<CombatData>,
    ground: Option<Res<G>>,
    mut test: ResMut<Playtest>,
    players: Query<(Entity, Has<LockOwner>), With<PlayerControls>>,
    cameras: Query<&PlayerCamera>,
    bodies: Query<Body>,
) {
    let test = &mut *test;
    let typing = test.keys.typing;
    test.sight = Sight { tick: test.sight.tick.next(), screen: std::mem::take(&mut test.sight.screen), counts: std::mem::take(&mut test.sight.counts), typing, ..Sight::default() };
    let Some((me, can_lock)) = players.iter().next() else { return };
    let (Ok((_, mine, body, fighter, _)), Some(camera)) = (bodies.get(me), cameras.iter().find(|c| c.follow == me)) else { return };
    let look = camera.look();
    let locked = mine.state.lock.map(|t| CharacterId(t.0));
    test.sight.me = Me { alive: !fighter.fighter.dead(), dead: fighter.fighter.dead(), view: sf_action::ViewDir { yaw: look.yaw, pitch: look.pitch }, can_lock, locked, at: body.loco.position.to_f64() };
    let feet = body.loco.position;
    let eye = feet.offset(fighter.fighter.hurt.head);
    let ahead = sf_controller::forward(look.yaw);
    for (_, character, body, other, name) in bodies.iter().filter(|b| b.0 != me) {
        let to = feet.delta_f32(body.loco.position);
        let flat = to.with_y(0.0);
        let to_head = eye.delta_f32(body.loco.position.offset(other.fighter.hurt.head));
        if to.length() > test.skill.sees_m || flat.angle_between(ahead).to_degrees() > test.skill.sees_deg {
            continue;
        }
        if let (Some(ground), Some(way)) = (&ground, to_head.try_normalize())
            && ground.probe_one(ProbeQuery::ray(eye, way, to_head.length())).is_some()
        {
            continue;
        }
        test.sight.seen.push(Seen {
            id: character.id,
            name: name.map_or_else(String::new, |n| n.as_str().to_owned()),
            to,
            gap: flat.length() - mine.params.radius - character.params.radius,
            doing: doing(&data, character, other, tick.0),
            since: character.state.started,
        });
    }
    test.sight.seen.sort_by_key(|s| s.id);
}

fn doing(data: &CombatData, character: &ActionCharacter, fighter: &Combatant, tick: Tick) -> Doing {
    if fighter.fighter.dead() {
        return Doing::Dead;
    }
    let spec = data.movesets.spec(fighter.fighter.moveset, character.state.mov);
    move_of(phase_of(&character.state, spec, tick).0, spec.and_then(|s| s.release), character.state.clock.elapsed)
}

/// What a move looks like `at` that time in it. `release`: when the spell leaves the hand, in a move that casts: the phase has no word for
/// those (`phase_of` reads them as idle).
fn move_of(phase: TargetPhase, release: Option<ClockTime>, at: ClockTime) -> Doing {
    if let Some(release) = release {
        return if at < release { Doing::Casting } else { Doing::Recovering };
    }
    match phase {
        TargetPhase::Idle => Doing::Nothing,
        TargetPhase::Casting => Doing::Casting,
        TargetPhase::Startup { .. } => Doing::WindingUp,
        TargetPhase::Active => Doing::Striking,
        TargetPhase::Recovery { .. } => Doing::Recovering,
        TargetPhase::Guarding => Doing::Guarding,
        TargetPhase::Dodging => Doing::Dodging,
        TargetPhase::Reacting(_) => Doing::Hurt,
        TargetPhase::Down => Doing::Dead,
    }
}

/// The verb of the step that is on decides.
fn act(world: &mut World) {
    world.resource_scope(|world, mut test: Mut<Playtest>| {
        let Playtest { runner, verbs, sight, hands, log, keys, again, dismiss, box_up, .. } = &mut *test;
        *hands = Hands::default();
        count(world, sight);
        if box_up.is_none() && runner.acting().is_some() {
            let up = dismiss.iter().find(|w| sight.screen.rows.iter().any(|r| !r.greyed && r.words.contains(*w)));
            *box_up = up.map(|w| Choose::new(&ChooseArgs { row: w.clone() }, &str::to_owned));
        }
        if let Some(mut choose) = box_up.take()
            && choose.tick(sight, hands) == Progress::Going
        {
            *box_up = Some(choose);
        }
        let progress = match runner.acting().and_then(|i| verbs.get_mut(i)) {
            Some(_) if box_up.is_some() => Progress::Going,
            // Only `start_again` ends the run's old life.
            Some(_) if std::mem::take(again) => Progress::Done,
            Some(verb) => verb.tick(&Now { sight, log, before: runner.before(), world }, hands),
            None => Progress::Going,
        };
        if let (None, Some(heard)) = (&hands.key, world.get_resource::<HeardAsKeys>()) {
            hands.key = heard.0.iter().find(|(class, _)| hands.held.contains(*class)).map(|(_, key)| sf_playtest::Key::Action(key.clone()));
        }
        keys.typing |= hands.key.is_some();
        let asked = keys.asked.get_or_insert_default();
        asked.extend(hands.key.clone().filter(|k| !asked.contains(k)));
        let (before, step) = (runner.state().clone(), runner.step());
        let ran_out = progress == Progress::Going;
        runner.advance(progress, sight, log);
        if let (State::Failed(_), State::Running) = (runner.state(), &before) {
            let what = if box_up.is_some() { "a message box to close".to_owned() } else { verbs.get(step).map_or_else(String::new, |v| v.waits_for()) };
            if ran_out { runner.waited(&what); }
        }
        if runner.step() != step {
            let verb = runner.verb(step).to_owned();
            info!("playtest: step {} ({verb}) done at tick {}", step + 1, sight.tick.0);
            log.push(sight.tick, What::Step { step: step + 1, verb });
            sight.counts.values_mut().for_each(|c| c.before = c.now);
        }
        if *runner.state() != before && *runner.state() == State::Passed {
            info!("playtest: passed at tick {}", sight.tick.0);
        }
        test.note_failure();
    });
}

/// The one place that writes the world: the step's wish that somebody dies, or to be elsewhere, goes to the game.
fn deeds(world: &mut World) {
    let doomed = world.resource_mut::<Playtest>().hands.kill.take();
    if let Some((name, rule)) = doomed.zip(world.get_resource::<Rule>().copied()) {
        info!("playtest: {name:?} dies by rule");
        // Asked for again, it is the same death.
        if world.resource::<Playtest>().doomed.as_ref().is_none_or(|d| d.0 != name) {
            let dead = (rule.dead)(world, &name);
            let mut test = world.resource_mut::<Playtest>();
            test.doomed = Some((name.clone(), dead, test.log.0.len()));
        }
        (rule.kill)(world, &name);
    }
    let Some(spot) = world.resource_mut::<Playtest>().hands.jump.take() else { return };
    let Some(jumps) = world.get_resource::<Jumps>().copied() else { return };
    info!("playtest: a jump to {spot:?}");
    // What was seen until now is another place's.
    world.resource_mut::<Playtest>().keys.typing = true;
    (jumps.go)(world, &spot);
}

/// The hands on the player's input, as a device's would be.
fn press(
    mut commands: Commands,
    test: Res<Playtest>,
    mut players: Query<(Entity, &mut PlayerInput, &ContextActivity<PlayerControls>, Has<InputTaken>)>,
    mut cameras: Query<&mut PlayerCamera>,
) {
    let Some((me, mut input, active, taken)) = players.iter_mut().next() else { return };
    if *test.state() != State::Running {
        // Over: whoever sits there takes it from here, with no button left down.
        if taken {
            commands.entity(me).remove::<InputTaken>();
            input.sampler.set_stick(bevy_math::Vec2::ZERO);
            ActionClass::ALL.into_iter().filter(|c| *c != ActionClass::Move).for_each(|c| input.sampler.release(c));
        }
        return;
    }
    if !taken {
        commands.entity(me).insert(InputTaken);
    }
    let hands = &test.hands;
    let buttons = ActionClass::ALL.into_iter().filter(|c| *c != ActionClass::Move);
    if !**active {
        input.sampler.set_stick(bevy_math::Vec2::ZERO);
        buttons.for_each(|c| input.sampler.lose(c));
        return;
    }
    input.sampler.set_stick(hands.stick);
    for class in buttons {
        if hands.held.contains(class) { input.sampler.press(class) } else { input.sampler.release(class) }
    }
    if hands.lock != sf_action::LockRequest::None {
        input.sampler.request_lock(hands.lock);
    }
    if let Some(view) = hands.view {
        input.sampler.set_view(view);
        for mut camera in cameras.iter_mut().filter(|c| c.follow == me) {
            camera.set_look(Look { yaw: view.yaw, pitch: view.pitch });
        }
    }
}

/// A death by rule that no fight tells of (whoever does not fight dies another way in the game): in the log once the game counts it, and
/// before the step that waits for the count ends: else a later step would take the old death for its own.
fn by_rule(world: &mut World) {
    let Some(rule) = world.get_resource::<Rule>().copied() else { return };
    let Some((name, before, events)) = world.resource::<Playtest>().doomed.clone() else { return };
    let counted = (rule.dead)(world, &name) > before;
    let mut test = world.resource_mut::<Playtest>();
    let told = test.log.died(&name, events);
    if counted && !told {
        let tick = test.sight.tick;
        test.log.push(tick, What::Died { who: Who { id: CharacterId(0), name }, by: None });
    }
    if counted || told {
        test.doomed = None;
    }
}

/// The tick's hits and deaths; a blow's death right after the blow.
fn blows(
    mut test: ResMut<Playtest>,
    mut hits: MessageReader<HitLanded>,
    mut deaths: MessageReader<CombatantDied>,
    fighters: Query<(&ActionCharacter, Option<&Name>)>,
) {
    let who = |e: Entity| {
        let (id, name) = fighters.get(e).map_or((CharacterId(0), None), |(c, name)| (c.id, name));
        Who { id, name: name.map_or_else(String::new, |n| n.as_str().to_owned()) }
    };
    let tick = test.sight.tick;
    let mut deaths: Vec<_> = deaths.read().copied().collect();
    let died = |d: CombatantDied| What::Died { who: who(d.who), by: d.killer.map(who) };
    for hit in hits.read() {
        test.log.push(tick, What::Hit { by: who(hit.attacker), on: who(hit.defender), damage: hit.damage.total() });
        if let Some(i) = deaths.iter().position(|d| d.who == hit.defender) {
            test.log.push(tick, died(deaths.remove(i)));
        }
    }
    for death in deaths {
        test.log.push(tick, died(death));
    }
}
