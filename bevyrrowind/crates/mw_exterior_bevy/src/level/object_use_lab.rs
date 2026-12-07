//! The object-use lab (`view level:object-use`, scene `level-object-use`; `docs/specs/test-levels.md` "Object-use
//! lab", `OU5`, owner check IN-OU): one NPC at a table runs one held cup through its uses, then the chair's lead-in,
//! and starts again. Everything it shows is the game's own code: the walker's directives walk it, the one link holds
//! the cup (`mw_walkers_bevy::npc_hold`: [`HoldProp`], [`UseHeld`]), the use clips and their marks drive the hand
//! (`held_host`), the seat's lead-in pulls the chair out and pushes it back (`lead_in`).
//!
//! **The round** ([`next`], a pure step function over what the driver sees each frame, [`Seen`]):
//! walk to the cup's approach spawn, then to its spot (a `GoTo` each: arriving from the approach, the NPC faces the
//! table, as the in-place use clips need), hold the cup with `tankard.pick_up` first, carry it
//! [`CARRY_S`], `tankard.drink`, carry again, `tankard.put_down`, wait [`SETTLE_S`], use a seat near it (`use_verb::use_near`:
//! the chair leads in through `chair.pull_out`), sit [`SIT_S`], stand (the `UseNear` cancelled: the exit and
//! `chair.push_in`), and once the chair is free again, start over. A step that does not finish within [`STEP_TIMEOUT_S`]
//! starts the round over (the cup let go, the lab's directives cancelled), saying where it stuck. Each round starts
//! with the cup back where the level placed it if it is not there (BG-215: the put-down can drop it off the table),
//! and placed again as a new placement if it is gone from the world ([`recover_cup`], BG-218: taken by the player,
//! or broken: the first lab cup was redware, pottery, and the drop's impact broke it, `interaction-destruction.md`
//! "Impacts"; the lab's cup is now a pewter tankard, no breakable class: owner 2026-12-04).
//!
//! Controls: the scene kit (`levels/object-use.kit.ron`, Ctrl+Backspace; quick keys Alt+5 and Alt+6, free in the
//! game's bindings). The toast names every step the NPC starts, and:
//! - **Restart** (`restart`, Alt+5): the round from the start.
//! - **Reload** (`reload`, Alt+6): what the last object-use rebuild loaded; every rebuild (a dev build reloads the base
//!   mod's record files on save) shows `object_use.ron reloaded: N uses, K issues` (the grip lab's toast).

use bevy::prelude::*;
use mw_ai::MorrowindPolicy;
use mw_walkers_bevy::npc_hold::{HoldProp, LetGo, UseHeld};
use mw_walkers_bevy::slot_use::WalkerSlotUse;
use mw_walkers_bevy::walkers::{ActorSpace, Walker};
use sf_ai::{ActorKey, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStatus, GameTime};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogical};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::UserKey;
use sf_interaction_bevy::{ActiveUse, InteractionClaims, ObjectUseChanged, StartUse};
use sf_level::Level;
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};
use sf_records::RecordId;
use sf_scenekit_bevy::{KitAppExt, KitToast};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Scope, Source, Unit, def};
use sf_world::{IndexedPlacement, Location, Placement, PlacementId, WorldspaceId};
use sf_world_bevy::{PlacementSpawners, SpawnWhenReady, Streaming, WorldOverlay};

use crate::level::actors::LevelActor;

/// The level's name: the lab runs in it.
pub const LEVEL: &str = "object-use";
/// The record of the level's cup: a metal one (the base mod binds tankards to the `tankard` class), so no drop breaks it.
pub const CUP: &str = "misc_com_tankard_01";
/// The level's spawns the NPC walks through to the cup: the approach, then the spot it uses the cup from.
pub const APPROACH: &str = "cup_approach";
pub const SPOT: &str = "cup_spot";
/// The cup's uses the round runs, in order (`object_use.ron`); the carry between them is the class's own.
pub const PICK_UP: &str = "tankard.pick_up";
pub const CARRY: &str = "tankard.carry";
pub const DRINK: &str = "tankard.drink";
pub const PUT_DOWN: &str = "tankard.put_down";
/// The slot tag the NPC sits on (a pose family, as `ai.use seat`).
pub const SEAT_TAG: &str = "seat";
/// How far off its placed pose the cup may be at a round's start before it is put back there, m.
// tunables: const (lab fixture: "the cup is still where the level placed it", not a quality or feel value)
const RESET_TOLERANCE_M: f32 = 0.05;
/// The kit's action ids.
pub const ACTIONS: [&str; 2] = ["restart", "reload"];

/// `mw.lab.object_use.carry_s`: how long the NPC carries the cup before drinking, and again before putting it down.
pub const CARRY_S: Def<f32> = def!(float "mw.lab.object_use.carry_s" = 0.6)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Object-use lab: seconds the NPC carries the cup before it drinks, and again before it puts the cup down")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live);
/// `mw.lab.object_use.settle_s`: the pause after the put-down before the NPC goes to the chair.
pub const SETTLE_S: Def<f32> = def!(float "mw.lab.object_use.settle_s" = 0.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Object-use lab: seconds the NPC stands after putting the cup down, before it goes to the chair")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live);
/// `mw.lab.object_use.sit_s`: how long the NPC stays seated.
pub const SIT_S: Def<f32> = def!(float "mw.lab.object_use.sit_s" = 8.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("Object-use lab: seconds the NPC stays seated before it stands and pushes the chair back in")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live);
/// `mw.lab.object_use.step_timeout_s`: a step that takes longer starts the round over.
pub const STEP_TIMEOUT_S: Def<f32> = def!(float "mw.lab.object_use.step_timeout_s" = 30.0)
    .range(5.0, 300.0)
    .unit(Unit::Seconds)
    .help("Object-use lab: a step of the NPC's round that has not finished after this many seconds starts the round over")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live);

/// The lab's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&CARRY_S, &SETTLE_S, &SIT_S, &STEP_TIMEOUT_S];

/// The round's timings (the tunables' values).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub carry_s: f32,
    pub settle_s: f32,
    pub sit_s: f32,
    pub step_timeout_s: f32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            carry_s: CARRY_S.default_value(),
            settle_s: SETTLE_S.default_value(),
            sit_s: SIT_S.default_value(),
            step_timeout_s: STEP_TIMEOUT_S.default_value(),
        }
    }
}

impl Pace {
    /// The values in `world`'s tunables store (the declared defaults without one).
    #[must_use]
    pub fn read(world: &World) -> Self {
        let Some(t) = world.get_resource::<sf_tunables_bevy::Tunables>() else { return Self::default() };
        let get = |d: &Def<f32>| t.0.id_of(d).ok().map_or_else(|| d.default_value(), |id| t.0.read(id));
        Self { carry_s: get(&CARRY_S), settle_s: get(&SETTLE_S), sit_s: get(&SIT_S), step_timeout_s: get(&STEP_TIMEOUT_S) }
    }
}

/// A step of the round (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Start,
    ToApproach,
    ToSpot,
    PickUp,
    Carry,
    Drink,
    Drinking,
    CarryAgain,
    PutDown,
    Settle,
    Sit,
    Seated,
    Leave,
}

impl Step {
    /// The toast's words for the step the NPC starts.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "round over",
            Self::ToApproach | Self::ToSpot => "walks to the table",
            Self::PickUp => "picks up the cup",
            Self::Carry | Self::CarryAgain => "carries the cup",
            Self::Drink | Self::Drinking => "drinks",
            Self::PutDown => "puts the cup down",
            Self::Settle => "stands",
            Self::Sit => "pulls the chair out and sits",
            Self::Seated => "sits",
            Self::Leave => "stands up and pushes the chair in",
        }
    }
}

/// What the driver sees of the NPC this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one observation each, read by the step function")]
pub struct Seen {
    /// The lab's last walk (`GoTo`) has ended.
    pub walk_done: bool,
    /// The NPC's running object use.
    pub running: Option<String>,
    /// The NPC's hands hold something.
    pub holds: bool,
    /// The NPC uses its slot (seated).
    pub seated: bool,
    /// No slot use, no claim, no running use: the chair is back and free.
    pub chair_free: bool,
}

/// What the driver asks for when a step starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Walk to the level's spawn of this name.
    GoTo(&'static str),
    /// Hold the cup, its pick-up first.
    Hold,
    /// Run this use on the held cup.
    Use(&'static str),
    /// Use a seat near the NPC.
    Sit,
    /// End the seat's use (stand, push the chair in).
    Stand,
    /// Start over: let go, cancel the lab's walks and seat.
    Restart,
}

/// The round's next step after `step`, `t` seconds into it, with what to ask as it starts (module docs).
#[must_use]
pub fn next(step: Step, t: f32, seen: &Seen, pace: &Pace) -> Option<(Step, Option<Ask>)> {
    let running = seen.running.as_deref();
    let go = match step {
        // A restarted round waits for the NPC to be up and the chair back: a walk asked for while it still leaves the
        // seat gives up after 2 s, and it then reached for the cup from there (owner 2026-12-07).
        Step::Start if seen.chair_free => Some((Step::ToApproach, Some(Ask::GoTo(APPROACH)))),
        Step::ToApproach if seen.walk_done => Some((Step::ToSpot, Some(Ask::GoTo(SPOT)))),
        Step::ToSpot if seen.walk_done => Some((Step::PickUp, Some(Ask::Hold))),
        Step::PickUp if running == Some(CARRY) => Some((Step::Carry, None)),
        Step::Carry if t >= pace.carry_s => Some((Step::Drink, Some(Ask::Use(DRINK)))),
        Step::Drink if running == Some(DRINK) => Some((Step::Drinking, None)),
        Step::Drinking if running == Some(CARRY) => Some((Step::CarryAgain, None)),
        Step::CarryAgain if t >= pace.carry_s => Some((Step::PutDown, Some(Ask::Use(PUT_DOWN)))),
        Step::PutDown if !seen.holds && running.is_none() => Some((Step::Settle, None)),
        Step::Settle if t >= pace.settle_s => Some((Step::Sit, Some(Ask::Sit))),
        Step::Sit if seen.seated => Some((Step::Seated, None)),
        Step::Seated if t >= pace.sit_s => Some((Step::Leave, Some(Ask::Stand))),
        Step::Leave if seen.chair_free => Some((Step::Start, None)),
        _ => None,
    };
    go.or_else(|| (step != Step::Start && t > pace.step_timeout_s).then_some((Step::Start, Some(Ask::Restart))))
}

/// The lab's round (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct ObjectUseLab {
    pub step: Step,
    /// Seconds into the step.
    pub t: f32,
    /// The spawns the round walks to (level coordinates = the level worldspace's).
    spawns: Vec<(String, Vec3)>,
    /// The lab's last walk and its seat directive.
    walk: Option<DirectiveId>,
    seat: Option<DirectiveId>,
    /// The cup's body pose as the level placed it (taken the first frame the driver sees it).
    cup_rest: Option<WorldTransform>,
    /// The level's cup placement and its worldspace: what [`recover_cup`] places again.
    cup_placed: Option<(WorldspaceId, Placement)>,
    /// The cup placed again and not yet seen in the world.
    cup_coming: Option<PlacementId>,
}

/// The level's cup among its resolved `placed` records (`actors::resolve_placed`), for [`add`].
#[must_use]
pub fn cup_of(worldspace: &WorldspaceId, placed: &[Placement]) -> Option<(WorldspaceId, Placement)> {
    placed.iter().find(|p| p.base.id.as_str().eq_ignore_ascii_case(CUP)).map(|p| (worldspace.clone(), p.clone()))
}

/// Adds the lab's round, actions and toasts to a run of `level`; `cup`: the level's cup placement ([`cup_of`]).
pub fn add(app: &mut App, level: &Level, cup: Option<(WorldspaceId, Placement)>) {
    for d in [&CARRY_S, &SETTLE_S, &SIT_S, &STEP_TIMEOUT_S] {
        let _ = app.add_tunable(d);
    }
    let spawns = level.spawns.iter().map(|s| (s.name.clone(), s.at)).collect();
    app.insert_resource(ObjectUseLab { spawns, cup_placed: cup, ..ObjectUseLab::default() })
        .add_message::<HoldProp>()
        .add_message::<UseHeld>()
        .add_message::<LetGo>()
        .add_message::<StartUse>()
        .add_message::<ObjectUseChanged>()
        .add_systems(Update, (drive, crate::level::grip_lab::reloaded));
    app.kit_action("restart", |world, _| restart(world));
    app.kit_action("reload", |world, _| crate::level::grip_lab::summary(world));
}

/// `restart`: the round from the start.
fn restart(world: &mut World) -> String {
    if lab_npc(world).is_none() {
        return "no lab NPC".to_owned();
    }
    apply(world, Ask::Restart);
    let mut lab = world.resource_mut::<ObjectUseLab>();
    lab.step = Step::Start;
    lab.t = 0.0;
    "The NPC's round starts again".to_owned()
}

/// The lab's NPC: its entity and actor key.
fn lab_npc(world: &mut World) -> Option<(Entity, ActorKey)> {
    world.query_filtered::<(Entity, &AiActor), (With<LevelActor>, With<Walker>)>().iter(world).next().map(|(e, a)| (e, a.0))
}

/// What the driver sees this frame.
fn seen(world: &mut World, npc: Entity, key: ActorKey) -> Seen {
    let lab = world.resource::<ObjectUseLab>();
    let walk = lab.walk;
    let stack = world.get_resource::<AiDirectives>().and_then(|d| d.get(key));
    let walk_done = walk.is_some_and(|id| stack.is_none_or(|s| s.status(id) == DirectiveStatus::Ended));
    let running = world.get::<ActiveUse>(npc).map(|a| a.use_id.as_str().to_owned());
    let holds = world.get::<Holder>(npc).is_some_and(|h| h.carrier.held().is_some());
    let phase = world.get::<WalkerSlotUse>(npc).map(WalkerSlotUse::phase);
    let seated = matches!(phase, Some(sf_ai::slot_use::SlotPhase::Using(_)));
    let claimed = world.get_resource::<InteractionClaims>().is_some_and(|c| c.0.hold(UserKey::Actor(key)).is_some());
    let in_slot = phase.is_some_and(|p| !matches!(p, sf_ai::slot_use::SlotPhase::Done | sf_ai::slot_use::SlotPhase::Seeking { .. }));
    Seen { walk_done, chair_free: !claimed && !in_slot && running.is_none(), running, holds, seated }
}

/// The round, each frame (module docs).
fn drive(world: &mut World) {
    let Some((npc, key)) = lab_npc(world) else { return };
    if world.resource::<ObjectUseLab>().cup_rest.is_none()
        && let Some(body) = cup_body(world)
        && let Some(pose) = world.get_resource::<Physics>().and_then(|ph| ph.worlds.active_world()).and_then(|w| w.pose(body))
    {
        world.resource_mut::<ObjectUseLab>().cup_rest = Some(pose);
    }
    let pace = Pace::read(world);
    let dt = world.resource::<Time>().delta_secs();
    let seen = seen(world, npc, key);
    let (step, t) = {
        let mut lab = world.resource_mut::<ObjectUseLab>();
        lab.t += dt;
        (lab.step, lab.t)
    };
    let Some((to, ask)) = next(step, t, &seen, &pace) else { return };
    let mut said = None;
    if let Some(ask) = ask {
        said = apply(world, ask);
    }
    {
        let mut lab = world.resource_mut::<ObjectUseLab>();
        lab.step = to;
        lab.t = 0.0;
    }
    let text = match (ask, said) {
        (Some(Ask::Restart), _) => format!("NPC: stuck at '{}'; the round starts again", step.label()),
        (_, Some(problem)) => format!("NPC: {} ({problem})", to.label()),
        _ => format!("NPC: {}", to.label()),
    };
    info!("object-use lab: {text}");
    let now = world.resource::<Time<Real>>().elapsed_secs();
    if let Some(mut toast) = world.get_resource_mut::<KitToast>() {
        toast.show(text, now);
    }
}

/// Carries out `ask`; a problem to show, if any.
fn apply(world: &mut World, ask: Ask) -> Option<String> {
    let (npc, key) = lab_npc(world)?;
    match ask {
        Ask::GoTo(spawn) => {
            if spawn == APPROACH {
                if recover_cup(world) {
                    info!("object-use lab: the cup was gone from the world (taken, broken or lost): placed again on the table");
                }
                reset_cup(world);
            }
            let at = world.resource::<ObjectUseLab>().spawns.iter().find(|(n, _)| n == spawn).map(|(_, at)| *at);
            let Some(at) = at else { return Some(format!("no spawn {spawn} in the level")) };
            let ws = world.get::<ActorSpace>(npc)?.0.clone();
            let place = Location::new(ws, WorldPos::from_f64(at.as_dvec3()));
            let id = push(world, key, DirectiveKind::GoTo(place));
            world.resource_mut::<ObjectUseLab>().walk = id;
            id.is_none().then(|| "no directive stack".to_owned())
        }
        Ask::Hold => {
            let cup = world.query::<(Entity, &ItemBase)>().iter(world).find(|(_, b)| b.base.id.as_str().eq_ignore_ascii_case(CUP)).map(|(e, _)| e);
            let Some(cup) = cup else { return Some("no cup in the lab".to_owned()) };
            world.write_message(HoldProp { holder: npc, prop: cup });
            world.write_message(UseHeld { holder: npc, use_id: RecordId::new(PICK_UP) });
            None
        }
        Ask::Use(id) => {
            world.write_message(UseHeld { holder: npc, use_id: RecordId::new(id) });
            None
        }
        Ask::Sit => {
            let radius = mw_walkers_bevy::use_verb::default_radius(world);
            match mw_walkers_bevy::use_verb::use_near(world, key, SEAT_TAG, radius) {
                Ok((id, ..)) => {
                    world.resource_mut::<ObjectUseLab>().seat = Some(id);
                    None
                }
                Err(e) => Some(e),
            }
        }
        Ask::Stand => {
            let seat = world.resource_mut::<ObjectUseLab>().seat.take();
            let cancelled = seat.map_or(0, |id| cancel(world, key, |d| d == id));
            (cancelled == 0).then(|| "the seat directive had ended".to_owned())
        }
        Ask::Restart => {
            if world.get::<Holder>(npc).is_some_and(|h| h.carrier.held().is_some()) {
                world.write_message(LetGo { holder: npc, at: None });
            }
            let ids: Vec<DirectiveId> = {
                let mut lab = world.resource_mut::<ObjectUseLab>();
                lab.walk.take().into_iter().chain(lab.seat.take()).collect()
            };
            cancel(world, key, |d| ids.contains(&d));
            None
        }
    }
}

/// The cup's physics body in the active world, if it streamed in.
fn cup_body(world: &mut World) -> Option<BodyId> {
    let id = world.query::<(&ItemPivot, &ItemBase)>().iter(world).find(|(_, b)| b.base.id.as_str().eq_ignore_ascii_case(CUP)).map(|(p, _)| p.id)?;
    let physics = world.get_resource::<Physics>()?;
    let ws = physics.worlds.active()?.clone();
    world.get_resource::<PhysicsStreaming>()?.body(&ws, id)
}

/// Whether the lab's cup is in the world (an item of its record).
fn cup_present(world: &mut World) -> bool {
    world.query::<&ItemBase>().iter(world).any(|b| b.base.id.as_str().eq_ignore_ascii_case(CUP))
}

/// A round starts with a cup in the world: one that was seen and is gone (the player took it, something broke it,
/// its cell dropped it) is placed again where the level has it, as a new placement of the world overlay queued
/// into its loaded cell (as a spilled item: `mw_rpg_bevy::breakable`). True when it placed one. A cup placed and
/// not yet streamed in is waited for; one the cell refused is forgotten and placed again next round.
fn recover_cup(world: &mut World) -> bool {
    if cup_present(world) {
        world.resource_mut::<ObjectUseLab>().cup_coming = None;
        return false;
    }
    let lab = world.resource::<ObjectUseLab>();
    let (Some((ws, placement)), true) = (lab.cup_placed.clone(), lab.cup_rest.is_some()) else { return false };
    let coming = lab.cup_coming;
    let Some(overlay) = world.get_resource::<WorldOverlay>().map(|o| o.0.clone()) else { return false };
    let id = {
        let mut overlay = overlay.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        if coming.is_some_and(|id| overlay.placed(id).is_some() && !overlay.is_removed(id)) {
            return false;
        }
        overlay.spawn(ws.clone(), placement.clone())
    };
    let placement = Placement { id, ..placement };
    let mut queued = None;
    if world.contains_resource::<Streaming>() && world.contains_resource::<PlacementSpawners>() {
        world.resource_scope(|world, mut streaming: Mut<Streaming>| {
            let cell = streaming.partition(&ws).cell_of(placement.transform.pos);
            let spawners = world.resource::<PlacementSpawners>();
            queued = Some(streaming.spawn_when_ready(world, spawners, &ws, cell, IndexedPlacement { placement, radius: 0.0 }));
        });
    }
    if queued == Some(SpawnWhenReady::Refused) {
        warn!("object-use lab: the cup's cell refused the new cup {:032x}; placed again next round", id.0);
        overlay.write().unwrap_or_else(std::sync::PoisonError::into_inner).remove(id);
        return false;
    }
    world.resource_mut::<ObjectUseLab>().cup_coming = Some(id);
    true
}

/// A new round starts with the cup back where the level placed it, at rest, unless it is there already (the
/// put-down's clip can leave it on the floor: BG-215), so every round's pick-up starts from the table.
fn reset_cup(world: &mut World) {
    let Some(body) = cup_body(world) else { return };
    let rest = world.resource::<ObjectUseLab>().cup_rest;
    let Some(rest) = rest else { return };
    let Some(w) = world.get_resource_mut::<Physics>().and_then(|ph| ph.into_inner().worlds.active_world_mut()) else { return };
    if w.pose(body).is_some_and(|p| p.pos.delta(rest.pos).as_vec3().length() < RESET_TOLERANCE_M) {
        return;
    }
    w.set_pose(body, rest);
    w.set_velocity(body, Vec3::ZERO, Vec3::ZERO);
    w.wake(body);
}

/// The game clock's now, as the directive stacks count it.
fn now(world: &World) -> GameTime {
    world.get_resource::<GameClock>().map_or_else(GameTime::default, |c| GameTime::from(c.now))
}

/// Pushes a script directive of `kind` on `key`'s stack (as `use_verb` does); its id.
fn push(world: &mut World, key: ActorKey, kind: DirectiveKind) -> Option<DirectiveId> {
    let now = now(world);
    let mut events = Vec::new();
    let id = world.get_resource_mut::<AiDirectives>()?.get_mut(key)?.push(DirectiveSpec::new(kind, DirectiveSource::Script), now, &MorrowindPolicy, &mut events);
    if let Some(mut logical) = world.get_resource_mut::<AiLogical>() {
        logical.wake(key);
    }
    Some(id)
}

/// Cancels `key`'s directives whose id `which` accepts; how many.
fn cancel(world: &mut World, key: ActorKey, which: impl Fn(DirectiveId) -> bool) -> usize {
    let now = now(world);
    let mut events = Vec::new();
    world
        .get_resource_mut::<AiDirectives>()
        .and_then(|mut d| d.get_mut(key).map(|s| s.cancel_where(now, &MorrowindPolicy, &mut events, |e| which(e.id))))
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "object_use_lab_tests.rs"]
mod tests;
