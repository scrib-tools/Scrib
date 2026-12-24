//! Bodies cross navmesh links with their own moves (`docs/specs/nav.md`, "Links"): an action body whose
//! [`NavCorridor`] waits at a link gets a [`Crossing`], waits for its turn at the ledge, and is then
//! driven through the move rules by commands ([`sf_ai::link_cross`]), as a player's body is. Whether
//! it crossed goes back to the corridor.
//!
//! A mover without action rules never crosses: its host gives it an action body for the time
//! ([`NavCorridor::at_link`]), or the corridor goes another way after `ai.nav.link.body_wait_s`.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_time::prelude::*;
use glam::{Vec2, Vec3};
use sf_action::{ActionClass, Command, MoveKind, RuleSet};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, ActionTick, Operated, PhysicsHeld};
use sf_ai::link_cross::{CrossFail, CrossPress, CrossRules, CrossSense, LinkClaims, LinkCross};
use sf_combat_bevy::Combatant;
use sf_controller_bevy::{Locomotion, Mover, MoverMode};
use sf_coords::WorldPos;
use sf_nav::{CorridorLink, NavBackend, NavPoint, TraverseKind};
use sf_nav_bevy::{LinkAnswer, LinkFailure, NavCorridor, NavMeshes};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::Location;

use crate::rest::links_awake;

/// `ai.nav.link.timeout_s`: [`CrossRules::timeout_s`].
pub const LINK_TIMEOUT_S: Def<f32> = def!(float "ai.nav.link.timeout_s" = 4.0)
    .range(0.5, 30.0)
    .unit(Unit::Seconds)
    .help("Seconds a body may take to cross a link of no length")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.timeout_per_m_s`: [`CrossRules::timeout_per_m_s`].
pub const LINK_TIMEOUT_PER_M_S: Def<f32> = def!(float "ai.nav.link.timeout_per_m_s" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Seconds more for each meter of a link")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.start_s`: [`CrossRules::start_s`].
pub const LINK_START_S: Def<f32> = def!(float "ai.nav.link.start_s" = 0.25)
    .range(0.05, 5.0)
    .unit(Unit::Seconds)
    .help("Seconds after a press until the move of a link must have begun")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.line_up_m`: [`CrossRules::line_up_m`].
pub const LINK_LINE_UP_M: Def<f32> = def!(float "ai.nav.link.line_up_m" = 0.12)
    .range(0.01, 1.0)
    .unit(Unit::Meters)
    .help("How near a link's start a body lines up before its move")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.run_up_m`: [`CrossRules::run_up_m`].
pub const LINK_RUN_UP_M: Def<f32> = def!(float "ai.nav.link.run_up_m" = 2.0)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("Run-up a body takes before a jump link, as far as there is ground")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.land_m`: [`CrossRules::land_m`].
pub const LINK_LAND_M: Def<f32> = def!(float "ai.nav.link.land_m" = 1.0)
    .range(0.1, 5.0)
    .unit(Unit::Meters)
    .help("How near a link's far end the feet must land to have crossed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.wait_s`: [`LinkCrossSettings::wait_s`].
pub const LINK_WAIT_S: Def<f32> = def!(float "ai.nav.link.wait_s" = 8.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Seconds a body waits its turn at a ledge before it looks for another way")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.wait_back_m`: [`LinkCrossSettings::wait_back_m`].
pub const LINK_WAIT_BACK_M: Def<f32> = def!(float "ai.nav.link.wait_back_m" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("How far back from a ledge a body waits its turn")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.clearance_m`: [`LinkCrossSettings::clearance_m`].
pub const LINK_CLEARANCE_M: Def<f32> = def!(float "ai.nav.link.clearance_m" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("Two links nearer than this, seen from above, are used by one body at a time")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.body_wait_s`: [`LinkCrossSettings::body_wait_s`].
pub const LINK_BODY_WAIT_S: Def<f32> = def!(float "ai.nav.link.body_wait_s" = 2.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Seconds a walker without moves stands at a link before it looks for another way")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.loan_s`: [`LinkCrossSettings::loan_s`].
pub const LINK_LOAN_S: Def<f32> = def!(float "ai.nav.link.loan_s" = 8.0)
    .range(1.0, 60.0)
    .unit(Unit::Seconds)
    .help("Seconds a walker's lent body may go without standing or swimming before the walker is put back at the link's start")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.presses`: [`CrossRules::presses`].
pub const LINK_PRESSES: Def<u32> = def!(count "ai.nav.link.presses" = 2)
    .range(1, 10)
    .unit(Unit::Count)
    .help("Times a body tries to begin the move of a link before it gives up")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.walkers`: [`LinkCrossSettings::walkers`].
pub const LINK_WALKERS: Def<bool> = def!(bool "ai.nav.link.walkers" = false)
    .help("Walkers route over navmesh links and cross them with their own moves")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.fighters`: [`LinkCrossSettings::fighters`].
pub const LINK_FIGHTERS: Def<bool> = def!(bool "ai.nav.link.fighters" = false)
    .help("Fighters follow a path to a target they cannot walk straight to, over navmesh links too, with their own moves")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &LINK_TIMEOUT_S,
    &LINK_TIMEOUT_PER_M_S,
    &LINK_START_S,
    &LINK_LINE_UP_M,
    &LINK_RUN_UP_M,
    &LINK_LAND_M,
    &LINK_WAIT_S,
    &LINK_WAIT_BACK_M,
    &LINK_CLEARANCE_M,
    &LINK_BODY_WAIT_S,
    &LINK_LOAN_S,
    &LINK_PRESSES,
    &LINK_WALKERS,
    &LINK_FIGHTERS,
];

/// How bodies cross links (bound live from [`TUNABLES`]).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LinkCrossSettings {
    pub rules: CrossRules,
    /// Seconds a body waits its turn before it looks for another way.
    pub wait_s: f32,
    /// How far back from the ledge it waits, meters.
    pub wait_back_m: f32,
    /// Ways nearer than this, seen from above, are used by one body at a time, meters.
    pub clearance_m: f32,
    /// Seconds a walker without moves of its own waits for its host to give it an action body.
    pub body_wait_s: f32,
    /// Seconds a lent body may go without a place of its own ([`rests`]) before its host takes it back.
    pub loan_s: f32,
    /// Whether walkers route over links: their host reads it, and lends them the body.
    pub walkers: bool,
    /// Whether fighters follow a path to their target ([`crate::chase`]) and route over links: their host reads it too.
    pub fighters: bool,
}

impl Default for LinkCrossSettings {
    fn default() -> Self {
        Self {
            rules: CrossRules {
                timeout_s: LINK_TIMEOUT_S.default_value(),
                timeout_per_m_s: LINK_TIMEOUT_PER_M_S.default_value(),
                start_s: LINK_START_S.default_value(),
                presses: LINK_PRESSES.default_value(),
                line_up_m: LINK_LINE_UP_M.default_value(),
                run_up_m: LINK_RUN_UP_M.default_value(),
                land_m: LINK_LAND_M.default_value(),
            },
            wait_s: LINK_WAIT_S.default_value(),
            wait_back_m: LINK_WAIT_BACK_M.default_value(),
            clearance_m: LINK_CLEARANCE_M.default_value(),
            body_wait_s: LINK_BODY_WAIT_S.default_value(),
            loan_s: LINK_LOAN_S.default_value(),
            walkers: LINK_WALKERS.default_value(),
            fighters: LINK_FIGHTERS.default_value(),
        }
    }
}

/// Every link in use or waited for.
#[derive(Resource, Default)]
pub struct LinkQueue(pub LinkClaims<Entity>);

/// A body at a link, waiting its turn or crossing: its commands are the crossing's
/// ([`Operated`]) until it stands on the ground again, or swims.
#[derive(Component, Clone, Debug)]
#[require(Operated)]
pub struct Crossing {
    link: CorridorLink,
    cross: LinkCross,
    /// Clear ground behind the start, meters.
    room_behind: f32,
    waited_s: f32,
}

impl Crossing {
    /// A crossing of `link` about to begin, with `room_behind` meters of clear ground behind its start.
    pub fn new(link: CorridorLink, rules: &CrossRules, room_behind: f32) -> Self {
        let cross = LinkCross::new(link.kind, off(&link.from, &link.to), rules);
        Self { link, cross, room_behind, waited_s: 0.0 }
    }

    /// Where its body goes on from if the crossing ended now: where it [`rests`], else the link's start (as
    /// [`LentBody::place`], for a body that is the fighter's own).
    pub fn place(&self, body: &ActionBody) -> WorldPos {
        if rests(&body.loco) { body.loco.position } else { self.link.from.pos }
    }

    pub fn link(&self) -> &CorridorLink {
        &self.link
    }

    /// Whether the body has begun its move, so that nobody may take it away.
    pub fn under_way(&self) -> bool {
        self.cross.under_way()
    }
}

/// A walker its host lent an action body for one link; its own mover waits here. To the AI it is still a
/// walker, not a fighter.
#[derive(Component, Clone, Debug)]
pub struct LentBody(pub Mover);

impl LentBody {
    /// Where its walker goes on from if the loan ended now: where `body` [`rests`], else the link's start, where the
    /// loan began (a body in the air, or inside the edge it is passing through).
    pub fn place<'a>(&'a self, body: &'a ActionBody) -> &'a Locomotion {
        if rests(&body.loco) { &body.loco } else { &self.0.loco }
    }
}

/// Whether a body has a place of its own: it stands on the ground or swims, and no move carries it.
pub fn rests(loco: &Locomotion) -> bool {
    !loco.traversing && (loco.grounded.is_some() || matches!(loco.mode, MoverMode::Swim { .. }))
}

/// How long a walker has stood at a link without an action body.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Bodyless(f32);

pub struct LinkCrossPlugin;

impl Plugin for LinkCrossPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LinkCrossSettings>()
            .init_resource::<LinkQueue>()
            .add_systems(
                FixedUpdate,
                (end_crossings.run_if(links_awake), begin_crossings.in_set(crate::AiThinkSystems))
                    .chain()
                    // No order with the corridor: a host may step its walkers after the actions, and a
                    // link reached is crossed a tick later then.
                    .before(ActionSystems::Command),
            )
            .add_systems(FixedUpdate, cross_links.in_set(ActionSystems::Command).run_if(links_awake));
        let _timeout_s = app.add_tunable(&LINK_TIMEOUT_S).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.timeout_s = v);
        let _timeout_per_m_s = app.add_tunable(&LINK_TIMEOUT_PER_M_S).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.timeout_per_m_s = v);
        let _start_s = app.add_tunable(&LINK_START_S).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.start_s = v);
        let _line_up_m = app.add_tunable(&LINK_LINE_UP_M).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.line_up_m = v);
        let _run_up_m = app.add_tunable(&LINK_RUN_UP_M).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.run_up_m = v);
        let _land_m = app.add_tunable(&LINK_LAND_M).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.land_m = v);
        let _wait_s = app.add_tunable(&LINK_WAIT_S).bind_resource(|s: &mut LinkCrossSettings, v| s.wait_s = v);
        let _wait_back_m = app.add_tunable(&LINK_WAIT_BACK_M).bind_resource(|s: &mut LinkCrossSettings, v| s.wait_back_m = v);
        let _clearance_m = app.add_tunable(&LINK_CLEARANCE_M).bind_resource(|s: &mut LinkCrossSettings, v| s.clearance_m = v);
        let _body_wait_s = app.add_tunable(&LINK_BODY_WAIT_S).bind_resource(|s: &mut LinkCrossSettings, v| s.body_wait_s = v);
        let _loan_s = app.add_tunable(&LINK_LOAN_S).bind_resource(|s: &mut LinkCrossSettings, v| s.loan_s = v);
        let _presses = app.add_tunable(&LINK_PRESSES).bind_resource(|s: &mut LinkCrossSettings, v| s.rules.presses = v);
        let _walkers = app.add_tunable(&LINK_WALKERS).bind_resource(|s: &mut LinkCrossSettings, v| s.walkers = v);
        let _fighters = app.add_tunable(&LINK_FIGHTERS).bind_resource(|s: &mut LinkCrossSettings, v| s.fighters = v);
    }
}

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

fn off(from: &Location, to: &Location) -> Vec3 {
    from.pos.delta_f32(to.pos)
}

/// Clear ground behind a link's start, away from its landing, up to `most` meters.
fn room_behind(nav: &NavCorridor, backend: &dyn NavBackend, link: &CorridorLink, most: f32) -> f32 {
    let back = -flat(off(&link.from, &link.to)).normalize_or_zero() * most;
    let to = Location::new(link.from.worldspace.clone(), link.from.pos.offset(Vec3::new(back.x, 0.0, back.y)));
    let start: Option<NavPoint> = backend.nearest(&link.from, nav.class, sf_nav::DEFAULT_EXTENT, &nav.filter);
    start.and_then(|s| backend.raycast(&s, &to, &nav.filter).ok()).map_or(0.0, |hit| hit.t.clamp(0.0, 1.0) * most)
}

/// Whether the body can make this link's move at all: a jump's gap against its own running jump.
fn can(link: &CorridorLink, c: &ActionCharacter, body: &ActionBody) -> bool {
    link.kind != TraverseKind::Jump || flat(off(&link.from, &link.to)).length() <= c.params.running_jump(body.params.gravity).reach
}

/// Bodies at a link that begin; walkers without an action body wait for one.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub(crate) fn begin_crossings(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<LinkCrossSettings>,
    meshes: Option<Res<NavMeshes>>,
    mut queue: ResMut<LinkQueue>,
    mut bodies: Query<(Entity, &mut NavCorridor, &ActionCharacter, &ActionBody), Without<Crossing>>,
    mut others: Query<(Entity, &mut NavCorridor, Option<&mut Bodyless>), Without<ActionBody>>,
) {
    let Some(meshes) = meshes else { return };
    for (e, mut nav, waited) in &mut others {
        match (nav.at_link().is_some(), waited) {
            (true, None) => {
                commands.entity(e).insert(Bodyless::default());
            }
            (true, Some(mut w)) => {
                w.0 += time.delta_secs();
                if w.0 > settings.body_wait_s {
                    nav.answer_link(LinkAnswer::Failed(LinkFailure::Envelope));
                }
            }
            (false, Some(_)) => {
                commands.entity(e).remove::<Bodyless>();
            }
            (false, None) => {}
        }
    }
    let mut at: Vec<_> = bodies.iter_mut().filter(|b| b.1.at_link().is_some()).collect();
    at.sort_by_key(|b| b.1.actor);
    for (e, mut nav, c, body) in at {
        let Some(link) = nav.at_link().cloned() else { continue };
        if !can(&link, c, body) {
            nav.answer_link(LinkAnswer::Failed(LinkFailure::Envelope));
            continue;
        }
        queue.0.ask(e, &link.from, &link.to);
        let most = settings.rules.run_up_m.max(settings.wait_back_m);
        let room_behind = room_behind(&nav, &*meshes.0, &link, most);
        commands.entity(e).remove::<Bodyless>().insert(Crossing::new(link, &settings.rules, room_behind));
    }
}

type Ending = (Entity, Option<&'static mut NavCorridor>, Has<ActionBody>);

/// Crossings whose body lost its action rules (its host took them, it died) or whose corridor went
/// away end where the body is.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn end_crossings(
    mut commands: Commands,
    mut queue: ResMut<LinkQueue>,
    mut crossings: Query<Ending, With<Crossing>>,
) {
    for (e, nav, acts) in &mut crossings {
        let at_link = nav.as_ref().is_some_and(|n| n.at_link().is_some());
        if acts && at_link {
            continue;
        }
        if let Some(mut nav) = nav.filter(|_| at_link) {
            nav.answer_link(LinkAnswer::Failed(LinkFailure::Interrupted));
        }
        queue.0.release(e);
        commands.entity(e).remove::<(Crossing, Operated)>();
    }
    if !queue.0.is_empty() {
        queue.0.retain(|e| crossings.contains(e));
    }
}

/// What the running move is to a crossing: (a traversal, one that walks or stands).
fn doing(rules: &RuleSet, c: &ActionCharacter) -> (bool, bool) {
    let kind = rules.get(c.state.mov).map(|r| r.rule.kind);
    (kind == Some(MoveKind::Traversal), matches!(kind, Some(MoveKind::Locomotion | MoveKind::Sneak)))
}

/// Everybody's thinking stops ([`crate::think`]): who waits or lines up at a link lets go of it and asks again later; who is in
/// its move, or in the air, lands.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn let_go_of_links(
    mut commands: Commands,
    rules: Option<Res<ActionRules>>,
    queue: Option<ResMut<LinkQueue>>,
    mut bodies: Query<(Entity, &mut ActionCharacter, &ActionBody), With<Crossing>>,
) {
    let (Some(rules), Some(mut queue)) = (rules, queue) else { return };
    for (e, mut c, body) in &mut bodies {
        let (in_move, free) = doing(&rules.rules, &c);
        if free && !in_move && rests(&body.loco) {
            c.command = Command::empty(c.command.tick);
            queue.0.release(e);
            commands.entity(e).remove::<(Crossing, Operated)>();
        }
    }
}

type Crossers = (
    Entity,
    &'static mut Crossing,
    &'static mut NavCorridor,
    &'static mut ActionCharacter,
    &'static ActionBody,
    Option<&'static Combatant>,
    Has<PhysicsHeld>,
);

/// One tick of every crossing: the body's command, and at the end the corridor's answer.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn cross_links(
    mut commands: Commands,
    time: Res<Time>,
    tick: Res<ActionTick>,
    settings: Res<LinkCrossSettings>,
    rules: Option<Res<ActionRules>>,
    mut queue: ResMut<LinkQueue>,
    mut bodies: Query<Crossers>,
) {
    let Some(rules) = rules else { return };
    if queue.0.is_empty() {
        return;
    }
    let tallest = bodies.iter().map(|b| b.4.params.height).fold(0.0, f32::max);
    queue.0.grant(settings.clearance_m, tallest);
    let dt = time.delta_secs();
    for (e, mut x, mut nav, mut c, body, combatant, held) in &mut bodies {
        let x = &mut *x;
        let feet = x.link.from.pos.delta_f32(body.loco.position);
        let mut cmd = Command::empty(tick.0);
        let (in_move, free) = doing(&rules.rules, &c);
        let airborne = rules.rules.get(c.state.mov).is_some_and(|r| r.rule.kind == MoveKind::Air);
        let forced = held || !(in_move || free || airborne);
        let dead = combatant.is_some_and(|c| c.fighter.dead());
        if dead {
            // Nobody waits for a body that will not get up; `end_crossings` drops the rest with it.
            queue.0.release(e);
            c.command = cmd;
            continue;
        }
        if !queue.0.holds(e) {
            x.waited_s += dt;
            let back = -x.cross.dir() * settings.wait_back_m.min(x.room_behind);
            // tunables: const (a proportional stop, slow enough to walk)
            cmd.stick = (back - flat(feet)).clamp_length_max(0.5);
            c.command = cmd;
            let why = if nav.link_lost() { Some(LinkFailure::Disabled) } else { (x.waited_s > settings.wait_s).then_some(LinkFailure::Blocked) };
            if let Some(why) = why {
                finish(&mut commands, &mut queue, &mut nav, e, LinkAnswer::Failed(why));
            }
            continue;
        }
        let sense = CrossSense {
            feet,
            grounded: free && rests(&body.loco),
            in_move,
            forced,
            lost: nav.link_lost(),
            room_behind: x.room_behind,
            dt,
        };
        let (input, end) = x.cross.step(&sense, &settings.rules);
        cmd.stick = input.stick;
        if let Some(press) = input.press {
            let class = match press {
                CrossPress::Up => ActionClass::Up,
                CrossPress::Jump => ActionClass::Jump,
            };
            cmd.buttons.pressed.insert(class);
            cmd.buttons.held.insert(class);
        }
        c.command = cmd;
        if let Some(end) = end {
            let answer = end.map_or_else(|why| LinkAnswer::Failed(failure(why)), |()| LinkAnswer::Done);
            finish(&mut commands, &mut queue, &mut nav, e, answer);
        }
    }
}

fn failure(why: CrossFail) -> LinkFailure {
    match why {
        CrossFail::Timeout => LinkFailure::Timeout,
        CrossFail::Blocked => LinkFailure::Blocked,
        CrossFail::NoMove => LinkFailure::Envelope,
        CrossFail::Lost => LinkFailure::Disabled,
        CrossFail::Interrupted => LinkFailure::Interrupted,
    }
}

fn finish(commands: &mut Commands, queue: &mut LinkQueue, nav: &mut NavCorridor, e: Entity, answer: LinkAnswer) {
    nav.answer_link(answer);
    queue.0.release(e);
    commands.entity(e).remove::<(Crossing, Operated)>();
}
