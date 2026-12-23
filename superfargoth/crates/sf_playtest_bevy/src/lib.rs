//! The test player in a running game (spec: `superfargoth/docs/specs/playtest.md`; its Bevy-free half: `sf_playtest`).
//!
//! Per fixed tick:
//! 1. `FixedPreUpdate`, before every gameplay system: [`Sight`] is filled with what a person could see of the last tick
//!    (characters in the view's cone and range with nothing solid between, what their bodies do); the verb of the step
//!    that is on decides; its [`Hands`] go where a device's input goes (`PlayerInput`'s sampler, the camera's look). Nothing
//!    else is written.
//! 2. `FixedLast`: the tick's hits and deaths into the [`EventLog`]; screens in `Last`, as the UI opens them at frame rate.
//!
//! A verb is a [`Verb`] registered by name ([`PlaytestAppExt::add_verb`]); a game's adapter adds its own the same way. It gets the
//! world to read (`&World`), so it cannot write to it. [`begin`] starts a playthrough once the host stands at its start.
//!
//! The fixed tick stands still while a screen pauses the game: so does the test player.

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use bevy_app::{App, FixedLast, FixedPreUpdate, Last, Plugin};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::ContextActivity;
use log::{error, info};
use sf_action::{ActionClass, CharacterId, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick, InputTaken, PlayerControls, PlayerInput};
use sf_camera::Look;
use sf_camera_bevy::PlayerCamera;
use sf_combat::npc::TargetPhase;
use sf_combat_bevy::npc::{NpcTuning, phase_of};
use sf_combat_bevy::{CombatData, Combatant, CombatantDied, HitLanded, LockOwner};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_playtest::{Dice, Doing, EventLog, Fight, Hands, Me, Playthrough, Progress, Runner, Seen, Sight, Skill, State, Step, What, Who};
use sf_ui_bevy::ScreenStackRes;

/// What a step does, tick by tick.
pub trait Verb: Send + Sync {
    /// One tick. `world` is for what `sight` has no word for: a verb reads there only what is on the screen.
    fn tick(&mut self, sight: &Sight, world: &World, hands: &mut Hands) -> Progress;
}

/// Makes a verb for a step (its arguments: [`Step::args`]), played with this skill and these dice.
pub type MakeVerb = fn(&Step, &Skill, Dice) -> Result<Box<dyn Verb>, String>;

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
    open: BTreeSet<String>,
    log: EventLog,
}

impl Playtest {
    #[must_use]
    pub fn state(&self) -> &State {
        self.runner.state()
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
    let known = world.get_resource_or_init::<Verbs>();
    let make = |(i, step): (usize, &Step)| {
        let at = |e: String| format!("step {} ({}): {e}", i + 1, step.verb);
        let make = known.0.get(&step.verb).ok_or_else(|| at(format!("no such verb; there are {:?}", known.0.keys())))?;
        make(step, skill, Dice::new(play.seed, i as u64)).map_err(at)
    };
    let verbs = play.steps.iter().enumerate().map(make).collect::<Result<_, _>>()?;
    if let Some(mut foes) = world.get_resource_mut::<NpcTuning>() {
        foes.seed = play.seed;
    }
    world.insert_resource(Playtest {
        runner: Runner::new(play.steps.clone()),
        verbs,
        skill: skill.clone(),
        sight: Sight::default(),
        hands: Hands::default(),
        open: BTreeSet::new(),
        log: EventLog::default(),
    });
    Ok(())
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
        app.add_verb("fight", |step, skill, dice| Ok(Box::new(Fight::new(step.args()?, skill.clone(), dice))))
            .add_systems(FixedPreUpdate, (look::<G>, act, press).chain().run_if(resource_exists::<Playtest>))
            .add_systems(FixedLast, blows.run_if(resource_exists::<Playtest>))
            .add_systems(Last, screens.run_if(resource_exists::<Playtest>));
    }
}

impl Verb for Fight {
    fn tick(&mut self, sight: &Sight, _: &World, hands: &mut Hands) -> Progress {
        let (does, progress) = Fight::tick(self, sight);
        *hands = does;
        progress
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
    let now = tick.0.next();
    test.sight = Sight { tick: now, ..Sight::default() };
    let Some((me, can_lock)) = players.iter().next() else { return };
    let (Ok((_, mine, body, fighter, _)), Some(camera)) = (bodies.get(me), cameras.iter().find(|c| c.follow == me)) else { return };
    let look = camera.look();
    let locked = mine.state.lock.map(|t| CharacterId(t.0));
    test.sight.me = Me { alive: !fighter.fighter.dead(), view: sf_action::ViewDir { yaw: look.yaw, pitch: look.pitch }, can_lock, locked };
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
    match phase_of(&character.state, spec, tick).0 {
        TargetPhase::Idle | TargetPhase::Casting => Doing::Nothing,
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
        let Playtest { runner, verbs, sight, hands, log, .. } = &mut *test;
        *hands = Hands::default();
        let progress = match runner.acting().and_then(|i| verbs.get_mut(i)) {
            Some(verb) => verb.tick(sight, world, hands),
            None => Progress::Going,
        };
        let before = runner.state().clone();
        runner.advance(sight.tick, progress, log);
        if *runner.state() != before {
            match runner.state() {
                State::Failed(f) => error!("playtest: {f}"),
                _ => info!("playtest: passed at tick {}", sight.tick.0),
            }
        }
    });
}

/// The hands on the player's input, as a device's would be.
fn press(
    mut commands: Commands,
    test: Res<Playtest>,
    mut players: Query<(Entity, &mut PlayerInput, &ContextActivity<PlayerControls>, Has<InputTaken>)>,
    mut cameras: Query<&mut PlayerCamera>,
) {
    let Some((me, mut input, active, taken)) = players.iter_mut().next() else { return };
    if !taken {
        commands.entity(me).insert(InputTaken);
    }
    let hands = test.hands;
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

/// The tick's hits and deaths; a blow's death right after the blow.
fn blows(
    tick: Res<ActionTick>,
    mut test: ResMut<Playtest>,
    mut hits: MessageReader<HitLanded>,
    mut deaths: MessageReader<CombatantDied>,
    fighters: Query<(&ActionCharacter, Option<&Name>)>,
) {
    let who = |e: Entity| {
        let (id, name) = fighters.get(e).map_or((CharacterId(0), None), |(c, name)| (c.id, name));
        Who { id, name: name.map_or_else(String::new, |n| n.as_str().to_owned()) }
    };
    let mut deaths: Vec<_> = deaths.read().copied().collect();
    let died = |d: CombatantDied| What::Died { who: who(d.who), by: d.killer.map(who) };
    for hit in hits.read() {
        test.log.push(tick.0, What::Hit { by: who(hit.attacker), on: who(hit.defender), damage: hit.damage.total() });
        if let Some(i) = deaths.iter().position(|d| d.who == hit.defender) {
            test.log.push(tick.0, died(deaths.remove(i)));
        }
    }
    for death in deaths {
        test.log.push(tick.0, died(death));
    }
}

fn screens(tick: Res<ActionTick>, stack: Option<Res<ScreenStackRes>>, mut test: ResMut<Playtest>) {
    let Some(stack) = stack else { return };
    let open: BTreeSet<String> = stack.0.visible().map(|s| s.id.to_string()).collect();
    if open == test.open {
        return;
    }
    let was = std::mem::replace(&mut test.open, open.clone());
    for name in was.symmetric_difference(&open) {
        test.log.push(tick.0, What::Screen { name: name.clone(), open: open.contains(name) });
    }
}
