//! The fighter glue (`AI15c`; ai-combat.md "The combat root", "The C6 seam"): the combat drive's [`AiCombat`] as
//! combat's [`NpcEngage`] (whom) and [`NpcSteer`] (where to stand) on an NPC, so C6's brain (`sf_combat_bevy::npc`)
//! presses the buttons. Combat never depends on the AI; this module is the AI writing combat's seam.
//!
//! - **A walker** (a `Mover`) in an `Engage` fight within its ring radius of the target gets an [`NpcEngage`] naming
//!   the target's character: that asks the host to promote it to an action character (C17a); the walkers' own combat
//!   phase walked it there on the navmesh. With `ai.nav.link.fighters` on it asks from anywhere once its path to the
//!   target failed or ends short of it: a fighter has more ways, and backs off without one ([`crate::chase`]).
//! - **A fighter** (an action character): `Engage` = [`NpcEngage`] with the target, and an [`NpcSteer`] to the point
//!   on the line to the target at the standoff C6 asked for last tick ([`FighterIntent`]: `Close { to_m }`, `Wait {
//!   ring_m }`; before C6 said anything, the drive's ring radius). Before ring slots (AI36) the wait point is on the
//!   current line, so a waiting fighter holds its distance. `Search` = engaged with nobody, steered to the last known
//!   position; `Hold` = engaged with nobody, no steer. The steer slows inside `ai.combat.arrive_m` of its point
//!   (Reynolds' arrival: the stick is the distance over the radius, full beyond it), so a fighter at its point stands.
//! - **The drive drops** (no [`AiCombat`]): the components this module wrote go ([`AiEngaged`] marks them; an engage a
//!   test level or a script wrote is never touched), and the host may demote the fighter when it is idle.
//! - **The fight is over** ([`stand_down`]): combat counts whoever engages a target as a foe (`Fighter::hostile`: locks and
//!   soft aim pick it, sprinting near it costs stamina). One this module engaged ([`AiFoe`]) stops counting once it has no
//!   fight, no target and is hostile to nobody any more ([`AiHostilities`]); losing sight of its enemy, or a search given
//!   up while it still remembers them, changes nothing.
//! - **In cover** ([`crate::cover`]): it stays engaged, but its place says where it stands.
//! - **It died** ([`end_fight`]): the host takes the fight off the body.
//! - **Noticing** ([`wary_fighters`], BG-428): a fighter with no fight reacts to what it hears or half sees by the rule the
//!   walkers use ([`sf_ai::ReactState`]): Curious turns it to the place, Suspicious also steps toward it, Searching faces it ([`NpcLook`],
//!   [`NpcSteer`], engaged with nobody). Without it a fighter with its back turned never sees who stands there.
//! - **Walking on** ([`walk_fighters`]): a fighter whose routine still walks it (it follows somebody, it leads them) carries
//!   the host's [`AiWalks`] while it has no fight: its [`MoveIntent`] becomes the [`NpcSteer`] (a run a full stick, a walk
//!   its share of the stick under the run threshold), a facing asked for on the spot the [`NpcLook`]. It minds no
//!   noticing meanwhile; a fight or a flight takes over the tick it starts, and the walk goes on when it ends.
//! - **Flight** (`AI37`, [`crate::flight`]): a fighter in flight is engaged with nobody and steered from one point of its way
//!   to the next, full stick up to the last; with no point left (the end, cornered) it stands and looks at the threat. It
//!   notices nothing else meanwhile. A walker in flight is the walkers' own.
//! - **The target**: a [`Perceivable`] body (the player) or an [`AiActor`] that is an action character, by its
//!   `CharacterId`; a target that is not a fighter (a walker) leaves the NPC engaged with nobody, and [`challenge`] marks it
//!   [`AiChallenged`] once whoever means to fight it stands within its ring: the host makes it a fighter, so the two can come
//!   to blows (BG-476).
//! - **Order**: [`AiFighterSystems`], `FixedUpdate`, after [`crate::AiCombatSystems`]; combat's command step reads it on
//!   the next tick (its `ActionSystems::Command` runs before the hits the drive answers).

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_action::CharacterId;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{AwarenessBand, CombatMethod, PerceptTarget, Pin, ReactGoal, ReactState};
use sf_combat::npc::NpcIntent;
use sf_combat_bevy::Combatant;
use sf_combat_bevy::npc::{FighterIntent, NpcEngage, NpcLook, NpcSteer};
use sf_controller::{Gait, LocomotionIntent};
use sf_controller_bevy::{ControllerSystems, MoveIntent};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav_bevy::NavCorridor;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::AiActor;
use crate::alloc::AiPin;
use crate::body::{AiBody, loco};
use crate::chase::{AiChase, Footing, leads_to};
use crate::combat::{AiCombat, AiCombatConfig, AiCombatSystems, AiHostilities};
use crate::cover::AiCover;
use crate::flight::AiFlight;
use crate::link_cross::{LentBody, LinkCrossSettings, rests};
use crate::perception::{AiAwareness, AiPerceptionSettings, Perceivable};
use crate::sight::AiPerceptClock;

pub const ARRIVE_M: Def<f32> = def!(float "ai.combat.arrive_m" = 0.75)
    .range(0.05, 5.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("A fighter's steer slows inside this of its point (full stick beyond, standing at it)");

/// The fighter glue's tunables (the game's catalog lists them).
pub const FIGHTER_TUNABLES: &[&dyn AnyDef] = &[&ARRIVE_M];

/// The fighter glue's values (module docs), bound from the store.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiFighterConfig {
    /// Arrival radius of a steer, m.
    pub arrive_m: f32,
}

impl Default for AiFighterConfig {
    fn default() -> Self {
        Self { arrive_m: ARRIVE_M.default_value() }
    }
}

/// The [`NpcEngage`] / [`NpcSteer`] on this entity are the AI's (module docs, "The drive drops").
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiEngaged;

/// This module's engage made the fighter count as a foe (module docs, "The fight is over"). One that was spawned as a foe
/// never carries it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiFoe;

/// A fighter's reaction to something noticed ([`wary_fighters`]); while it holds a goal, the [`NpcEngage`], [`NpcLook`] and
/// [`NpcSteer`] on this entity are the reaction's.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiWary(pub ReactState);

/// Another actor stands within reach and means to fight this one ([`challenge`]): the host makes it a fighter if it walks, and
/// keeps it one. It says nothing about whether this one fights back.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiChallenged;

/// The host's routine walks this fighter through its [`MoveIntent`] (module docs, "Walking on"): it puts this on a fighter
/// without a fight and takes it off when the walk is over.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiWalks;

/// The [`NpcEngage`] / [`NpcSteer`] / [`NpcLook`] on this entity are [`walk_fighters`]'.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiWalking;

/// The fighter glue on `FixedUpdate`, after [`AiCombatSystems`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiFighterSystems;

/// Adds the glue and its tunable (called by [`crate::AiConcernPlugin`] after the combat drive).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiFighterConfig>()
        .configure_sets(FixedUpdate, AiFighterSystems.in_set(crate::AiThinkSystems).after(AiCombatSystems))
        .add_systems(FixedUpdate, (
                (wary_fighters, engage_fighters, stand_down).chain().run_if(crate::rest::fighters_awake),
                challenge.run_if(any_with_component::<AiCombat>.or_else(any_with_component::<AiChallenged>)),
                walk_fighters.after(ControllerSystems::Drive).run_if(crate::rest::walks_awake),
            )
                .chain()
                .in_set(AiFighterSystems));
    let _ = app.add_tunable(&ARRIVE_M).bind_resource(|c: &mut AiFighterConfig, v| c.arrive_m = v);
}

// tunables: const (a full stick: how fast that is, walk or run, is the character's rules, not the AI's)
const FULL_STICK: f32 = 1.0;

/// The steer toward `to` from `from`, slowing inside `arrive_m` (module docs).
#[must_use]
pub fn arrive(from: WorldPos, to: WorldPos, arrive_m: f32) -> NpcSteer {
    let d = from.delta_f32(to).with_y(0.0).length();
    NpcSteer { to, gait: if arrive_m > 0.0 { (d / arrive_m).min(FULL_STICK) } else { FULL_STICK } }
}

/// The point `standoff_m` from `target` on the line toward `from` (the target itself when they meet).
#[must_use]
pub fn standoff(from: WorldPos, target: WorldPos, standoff_m: f32) -> WorldPos {
    let away = target.delta_f32(from).with_y(0.0).normalize_or_zero();
    target.offset(away * standoff_m.max(0.0))
}

type Actors = (
    Entity,
    Option<&'static AiCombat>,
    AiBody,
    Has<ActionCharacter>,
    Option<&'static NpcEngage>,
    Option<&'static NpcSteer>,
    Option<&'static FighterIntent>,
    Has<AiEngaged>,
    (Option<&'static AiFlight>, Option<&'static NpcLook>, Option<&'static Combatant>, Has<AiFoe>),
    (Has<LentBody>, Option<&'static AiCover>),
    Option<&'static NavCorridor>,
);

type Wary = (
    Entity,
    &'static AiAwareness,
    AiBody,
    Has<ActionCharacter>,
    (Has<AiCombat>, Has<AiWalks>),
    Option<&'static NpcEngage>,
    Has<NpcLook>,
    Option<&'static mut AiWary>,
    Option<&'static AiFlight>,
    Has<LentBody>,
);

/// Turns a fighter with no fight to what it noticed (module docs, "Noticing").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn wary_fighters(
    cfg: Res<AiFighterConfig>,
    perception: Res<AiPerceptionSettings>,
    clock: Res<AiPerceptClock>,
    mut actors: Query<Wary, Or<(With<ActionCharacter>, With<AiWary>)>>,
    mut commands: Commands,
) {
    for (entity, meter, body, fighter, (fighting, walks), engage, looking, wary, flight, lent) in &mut actors {
        let fighter = fighter && !lent;
        // A fight (the drive's, a level's, a script's), a flight, its routine's walk or the walkers' own reaction takes over.
        let fleeing = flight.is_some_and(|f| !f.over);
        if !fighter || fighting || walks || fleeing || engage.is_some_and(|e| e.target.is_some()) {
            if wary.is_some() {
                commands.entity(entity).remove::<(AiWary, NpcLook)>();
            }
            continue;
        }
        let Some(mut wary) = wary else {
            if meter.0.strongest().is_some() {
                commands.entity(entity).insert(AiWary::default());
            }
            continue;
        };
        let pos = loco(body).position;
        let top = meter.0.strongest();
        let goal = wary.0.update(&perception.react, top.map(Into::into), pos, clock.clock());
        let mut e = commands.entity(entity);
        let (look, to) = match goal {
            // Past Suspicious a walker searches; a fighter has no search of its own and faces the place.
            ReactGoal::None => {
                let Some(top) = top.filter(|t| t.band >= AwarenessBand::Searching) else {
                    if looking {
                        e.remove::<(NpcEngage, NpcLook, NpcSteer)>();
                    }
                    continue;
                };
                (top.last_seen.pos, None)
            }
            ReactGoal::Face { toward } => (toward, None),
            ReactGoal::Investigate { to, then_face } => (then_face, Some(to)),
        };
        if engage.is_none() {
            e.insert(NpcEngage { target: None });
        }
        e.insert(NpcLook(look));
        match to {
            Some(to) => e.insert(arrive(pos, to, cfg.arrive_m)),
            None => e.remove::<NpcSteer>(),
        };
    }
}

/// A fleeing fighter's steer to its next point, or its look at the threat (module docs, "Flight").
fn flee(e: &mut EntityCommands, flight: &AiFlight, pos: WorldPos, arrive_m: f32, steer: Option<&NpcSteer>, look: Option<&NpcLook>) {
    let Some(to) = flight.next() else {
        if steer.is_some() {
            e.remove::<NpcSteer>();
        }
        let at = NpcLook(flight.threat_at);
        if look != Some(&at) {
            e.insert(at);
        }
        return;
    };
    let want = if flight.way.len() > 1 { NpcSteer { to, gait: FULL_STICK } } else { arrive(pos, to, arrive_m) };
    if steer != Some(&want) {
        e.insert(want);
    }
    if look.is_some() {
        e.remove::<NpcLook>();
    }
}

/// [`AiCombat`] and [`AiFlight`] to [`NpcEngage`] and [`NpcSteer`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::implicit_hasher)] // system parameters
pub fn engage_fighters(
    cfg: Res<AiFighterConfig>,
    actors: Query<Actors, Or<(With<AiCombat>, With<AiEngaged>, With<AiFlight>)>>,
    perceivable: Query<(&Perceivable, &ActionCharacter, &ActionBody)>,
    npcs: Query<(&AiActor, &ActionCharacter, &ActionBody)>,
    (links, combat): (Option<Res<LinkCrossSettings>>, Option<Res<AiCombatConfig>>),
    mut commands: Commands,
    mut targets: Local<HashMap<PerceptTarget, (CharacterId, WorldPos, bool)>>,
) {
    if actors.is_empty() {
        return;
    }
    let replan_m = combat.filter(|_| links.is_some_and(|l| l.fighters)).map(|c| c.0.chase_replan_m);
    // Its path to where the target was seen, not the last errand's. One that reaches a target from below is no walker any more.
    let no_way = |nav: &NavCorridor, fight: &AiCombat, footing: &Footing| {
        replan_m.is_some_and(|m| nav.goal.as_ref().is_some_and(|g| g.pos.delta_f32(fight.goal).length() <= m))
            && leads_to(nav, fight.goal, fight.ring_m, footing) == Some(false)
    };
    targets.clear();
    for (p, ch, body) in &perceivable {
        targets.insert(p.target, (ch.id, body.loco.position, rests(&body.loco)));
    }
    for (a, ch, body) in &npcs {
        targets.entry(PerceptTarget::Actor(a.0)).or_insert((ch.id, body.loco.position, rests(&body.loco)));
    }
    for (entity, fight, body, fighter, engage, steer, intent, ours, (flight, look, combatant, foe), (lent, cover), nav) in &actors {
        let fighter = fighter && !lent;
        let pos = loco(body).position;
        if let Some(flight) = flight.filter(|f| fighter && !f.over) {
            let mut e = commands.entity(entity);
            if !ours || engage.is_none_or(|g| g.target.is_some()) {
                e.insert((NpcEngage { target: None }, AiEngaged));
            }
            flee(&mut e, flight, pos, cfg.arrive_m, steer, look);
            continue;
        }
        let Some(fight) = fight else {
            // The drive dropped, or the flight ended: only what this module wrote goes.
            if ours {
                let mut e = commands.entity(entity);
                e.remove::<(NpcEngage, NpcSteer, AiEngaged)>();
                if flight.is_some() {
                    e.remove::<NpcLook>();
                }
            }
            continue;
        };
        let target = targets.get(&fight.target.target).copied();
        let (want, want_steer) = if fighter {
            match fight.method {
                CombatMethod::Engage => {
                    // Seen: its live feet; the drive's last known position otherwise.
                    let at = target.map_or(fight.goal, |t| t.1);
                    let stand_m = match intent.and_then(|i| i.0.as_ref()) {
                        Some(NpcIntent::Close { to_m }) => *to_m,
                        Some(NpcIntent::Wait { ring_m }) => *ring_m,
                        _ => fight.ring_m,
                    };
                    (Some(target.map(|t| t.0)), Some(arrive(pos, standoff(pos, at, stand_m), cfg.arrive_m)))
                }
                CombatMethod::Search => (Some(None), Some(arrive(pos, fight.goal, cfg.arrive_m))),
                CombatMethod::Hold => (Some(None), None),
            }
        } else {
            let close = pos.delta_f32(fight.goal).with_y(0.0).length() <= fight.ring_m;
            let far = !close && target.is_some_and(|t| t.2) && nav.zip(body.0).is_some_and(|(n, m)| no_way(n, fight, &Footing::walks(&m.params)));
            let asks = (fight.method == CombatMethod::Engage && (close || far)).then(|| target.map(|t| t.0)).flatten();
            // A walker only ever asks to be promoted; the walkers' combat phase moves it.
            (asks.map(Some), None)
        };
        let mut e = commands.entity(entity);
        match want {
            Some(target) => {
                if engage.is_none_or(|g| g.target != target) {
                    e.insert(NpcEngage { target });
                }
                if !ours {
                    // Where it looked before the fight is the fight's now.
                    e.insert(AiEngaged).remove::<NpcLook>();
                }
                // Before combat's next step, which counts it as a foe; a walker is a fighter by then.
                if !foe && target.is_some() && combatant.is_none_or(|c| !c.fighter.hostile) {
                    e.insert(AiFoe);
                }
            }
            None if ours => {
                e.remove::<(NpcEngage, NpcSteer, AiEngaged)>();
                continue;
            }
            None => continue,
        }
        match want_steer {
            // Its place says where it stands.
            _ if cover.is_some_and(AiCover::steers) => {}
            Some(s) if steer != Some(&s) => {
                e.insert(s);
            }
            None if steer.is_some() => {
                e.remove::<NpcSteer>();
            }
            _ => {}
        }
    }
}

/// Marks whom an actor within its ring means to fight, unmarks the others ([`AiChallenged`]).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn challenge(
    fights: Query<(&AiCombat, AiBody, Option<&Combatant>)>,
    actors: Query<(Entity, &AiActor, Has<AiChallenged>)>,
    mut commands: Commands,
    mut wanted: Local<Vec<ActorKey>>,
) {
    wanted.clear();
    wanted.extend(fights.iter().filter_map(|(fight, body, combatant)| {
        let PerceptTarget::Actor(whom) = fight.target.target else { return None };
        let near = loco(body).position.delta_f32(fight.goal).with_y(0.0).length() <= fight.ring_m;
        // A fighter stands where combat wants it, out of its ring at times.
        let on = fight.method == CombatMethod::Engage && (near || combatant.is_some());
        (on && !combatant.is_some_and(|c| c.fighter.dead())).then_some(whom)
    }));
    for (entity, actor, marked) in &actors {
        match (wanted.contains(&actor.0), marked) {
            (true, false) => drop(commands.entity(entity).insert(AiChallenged)),
            (false, true) => drop(commands.entity(entity).remove::<AiChallenged>()),
            _ => {}
        }
    }
}

type Foes = (Entity, &'static AiActor, Option<&'static mut Combatant>, Option<&'static NpcEngage>);

/// Whose fight is over counts as a foe no longer (module docs, "The fight is over").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn stand_down(book: Res<AiHostilities>, mut foes: Query<Foes, (With<AiFoe>, Without<AiCombat>)>, mut commands: Commands) {
    for (entity, actor, combatant, engage) in &mut foes {
        if engage.is_some_and(|g| g.target.is_some()) || book.get(actor.0).is_some_and(|h| !h.is_empty()) {
            continue;
        }
        if let Some(mut c) = combatant {
            c.fighter.hostile = false;
        }
        commands.entity(entity).remove::<AiFoe>();
    }
}

/// A fighter died: what the AI put on it for the fight comes off, or it would keep the AI awake for as long as the body lies
/// there. For the host, once combat gave its tokens back; nobody steps the body any more.
///
/// [`AiCombat`] stays: hosts read whom somebody fought off it. So does an [`AiFlight`], which the host ends together with the
/// corridor it walks. A pin that is not the fight's is another owner's.
pub fn end_fight(e: &mut EntityCommands, pin: Option<&AiPin>) {
    e.try_remove::<(AiChallenged, AiEngaged, AiFoe, AiWary, AiWalking, AiChase, AiCover, NpcEngage, NpcSteer, NpcLook)>();
    if pin.is_some_and(|p| p.0 == Pin::Combat) {
        e.try_remove::<AiPin>();
    }
}

/// How far ahead of the feet a direction's point lies, m.
// tunables: const (only the direction to it counts)
const AHEAD_M: f32 = 1.0;

/// The stick length that moves `character` as `intent` asks: a run is a full stick, a walk its share of the walk's own
/// speed under the run threshold.
pub(crate) fn stick_of(character: &ActionCharacter, intent: &LocomotionIntent) -> f32 {
    let speed = intent.desired_velocity.with_y(0.0).length();
    if speed <= f32::EPSILON {
        return 0.0;
    }
    if matches!(intent.gait, Gait::Run | Gait::Sprint) {
        return 1.0;
    }
    let p = &character.params;
    let full = p.gaits.get(Gait::Walk).forward * p.profile(character.state.mode.mode).speed_scale;
    // tunables: const (just under the threshold: at it the rules run)
    p.run_threshold * (speed / full.max(f32::EPSILON)).min(0.99)
}

type Walking = (
    Entity,
    AiBody,
    Option<&'static ActionCharacter>,
    &'static MoveIntent,
    (Has<AiWalks>, Has<AiWalking>, Has<AiCombat>),
    (Option<&'static NpcEngage>, Option<&'static AiFlight>),
    (Has<NpcSteer>, Has<NpcLook>),
);

/// A walking fighter's [`MoveIntent`] to its [`NpcSteer`] and [`NpcLook`] (module docs, "Walking on").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn walk_fighters(actors: Query<Walking, Or<(With<AiWalks>, With<AiWalking>)>>, mut commands: Commands) {
    for (entity, body, character, intent, (walks, ours, fighting), (engage, flight), (steered, looking)) in &actors {
        let mut e = commands.entity(entity);
        if character.is_some() && flight.is_some_and(|f| !f.over) {
            // The flight's: it wrote the steer and the look this tick.
            if ours {
                e.remove::<AiWalking>();
            }
            continue;
        }
        if fighting || engage.is_some_and(|g| g.target.is_some()) {
            // The fight's: it wrote the seam this tick.
            if ours {
                e.remove::<(AiWalking, NpcLook)>();
            }
            continue;
        }
        let Some(character) = character else {
            // A walker again: it walks on its own.
            if ours {
                e.remove::<(AiWalking, NpcEngage, NpcSteer, NpcLook)>();
            }
            continue;
        };
        if engage.is_none() {
            e.insert(NpcEngage { target: None });
        }
        if !ours {
            e.insert(AiWalking);
        }
        // The walk is over: it stands, still engaged with nobody, until it fights or is a walker again.
        let intent = if walks { intent.0 } else { LocomotionIntent::IDLE };
        let pos = loco(body).position;
        let stick = stick_of(character, &intent);
        if stick > 0.0 {
            let to = pos.offset(intent.desired_velocity.with_y(0.0).normalize_or_zero() * AHEAD_M);
            e.insert(NpcSteer { to, gait: stick });
        } else if steered {
            e.remove::<NpcSteer>();
        }
        match intent.desired_facing.filter(|_| stick <= 0.0) {
            Some(yaw) => {
                e.insert(NpcLook(pos.offset(glam::Vec3::new(yaw.sin(), 0.0, yaw.cos()) * AHEAD_M)));
            }
            None if looking => {
                e.remove::<NpcLook>();
            }
            None => {}
        }
    }
}
