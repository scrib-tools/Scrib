//! `AI12h`: the owner's verb that sends an NPC through a load door (`docs/specs/ai-adapter.md`
//! "Doors and followers"). No content pushes a cross-worldspace `GoTo` yet (`AiTravel` stays in
//! the actor's worldspace), so the console's `ai.sendto <cell>` does: the selected actor
//! (`ai.select`, else the console's clicked reference) gets a [`DirectiveSource::Script`] `GoTo`
//! to the inside of the first door into `<cell>`, pushed through [`MorrowindPolicy`] as a script
//! `AITravel` is (`crate::script_ai`: it ends the record wander), and the directive drive walks
//! it as any other (`AI12d`: the first leg to the door, `AI12e2`: the crossing once unseen).
//!
//! - **The goal** ([`cell_entry`]): the cell's worldspace id is its name (case-blind, as
//!   `RecordId`), and its door front inside is the `depart` of the first exit leaving it
//!   (`WorldGraph::exits_from`, lowest link first). A cell only one-way links lead into has no
//!   such exit and is refused (the gap `AI12f` names).
//! - **Checked first** ([`plan`]): the actor stands elsewhere, may open doors
//!   (`crate::walkers::record_opens_doors`), and a passable route exists at its walk speed with
//!   the live door states (no lock opened); otherwise nothing is pushed and the line says why. The
//!   answer names the route's first door, so the owner knows where to look.

use bevy_app::App;
use bevy_ecs::prelude::*;
use mw_ai::MorrowindPolicy;
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, GameTime};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogical, AiSelected};
use sf_character_bevy::Character;
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{CommandSpec, Param};
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;
use sf_nav::{DoorState, RouteLeg, RouteRules, TraverseTimes, WorldGraph};
use sf_nav_bevy::{NavDoorStates, NavWorldGraph};
use sf_sky_bevy::GameClock;
use sf_world::{LinkId, Location, WorldspaceId};

use crate::walkers::{ActorSpace, Walker, WalkerContent, record_opens_doors};

/// The console verb.
pub const COMMAND: &str = "ai.sendto";

/// What [`plan`] found: the goal inside the cell, the route's first leg and its door count.
#[derive(Clone, Debug, PartialEq)]
pub struct SendPlan {
    pub goal: Location,
    pub first: RouteLeg,
    pub links: usize,
}

/// The door front inside `cell`: the `depart` of the first exit leaving it (module docs).
pub fn cell_entry(graph: &WorldGraph, cell: &WorldspaceId) -> Option<Location> {
    graph.exits_from(cell).next().map(|e| e.depart.clone())
}

/// The goal and first leg of a walk from `from` into `cell` at `speed_mps`, no lock opened.
pub fn plan(
    graph: &WorldGraph,
    door: &dyn Fn(LinkId) -> DoorState,
    traverse: TraverseTimes,
    from: &Location,
    cell: &str,
    speed_mps: f32,
) -> Result<SendPlan, String> {
    let ws = mw_world::ids::interior(cell);
    if ws == from.worldspace {
        return Err(format!("{cell}: the actor is already there"));
    }
    let goal = cell_entry(graph, &ws)
        .ok_or_else(|| format!("{cell}: no door leaves that cell (an interior cell name, with a two-way door)"))?;
    let unlock = |_: LinkId| false;
    let rules = RouteRules { speed_mps: f64::from(speed_mps), traverse, unlock: &unlock };
    let route = graph
        .route(from, &goal, door, &rules)
        .ok_or_else(|| format!("{cell}: no passable chain of doors from {} (locked, trapped or scripted doors are refused)", from.worldspace))?;
    let links = route.legs.len();
    let first = route.legs.into_iter().next().ok_or_else(|| format!("{cell}: the route takes no door"))?;
    Ok(SendPlan { goal, first, links })
}

/// Sends `actor` (a spawned body) into `cell` (module docs): pushes the `GoTo` and answers the
/// console line, or says why nothing was pushed.
pub fn send_to(world: &mut World, actor: ActorKey, cell: &str) -> Result<(DirectiveId, String), String> {
    let mut bodies = world.query::<(&AiActor, &ActorSpace, &Mover, Option<&Walker>, Option<&Character>)>();
    let (from, speed, character) = bodies
        .iter(world)
        .find(|(a, ..)| a.0 == actor)
        .map(|(_, space, mover, walker, character)| {
            (Location::new(space.0.clone(), mover.loco.position), walker.map(|w| w.driver.walk_speed), character.cloned())
        })
        .ok_or_else(|| format!("actor {}: no body in a loaded cell", sf_ai_bevy::actor_hex(actor)))?;
    if let (Some(content), Some(character)) = (world.get_resource::<WalkerContent>(), character.as_ref())
        && !record_opens_doors(content, character)
    {
        return Err("this creature opens no doors (OpenMW canOpenDoors: biped or weapon flag)".to_owned());
    }
    let speed = speed.filter(|s| *s > 0.0 && s.is_finite()).ok_or("the actor has no walker (no walk speed)")?;
    let graph = &world.get_resource::<NavWorldGraph>().ok_or("no worldspace graph in this run")?.0;
    let doors = world.get_resource::<NavDoorStates>();
    let door = |id: LinkId| doors.map_or(DoorState::Closed, |d| d.state(id));
    let traverse = world
        .get_resource::<sf_tunables_bevy::Tunables>()
        .map_or_else(TraverseTimes::default, |t| TraverseTimes::from_tunables(&t.0));
    let plan = plan(graph, &door, traverse, &from, cell, speed)?;
    let now = world.get_resource::<GameClock>().map_or_else(GameTime::default, |c| GameTime::from(c.now));
    let spec = DirectiveSpec::new(DirectiveKind::GoTo(plan.goal.clone()), DirectiveSource::Script);
    let mut events = Vec::new();
    let id = {
        let mut store = world.get_resource_mut::<AiDirectives>().ok_or("no directive store in this run")?;
        let stack = store.get_mut(actor).ok_or("the actor has no directive stack yet")?;
        // A push only cancels (Fight, the cancellable record packages): a cancel never repeats
        // (`MorrowindPolicy::on_end`), so no extras follow a renewal here.
        stack.push(spec, now, &MorrowindPolicy, &mut events)
    };
    if let Some(mut logical) = world.get_resource_mut::<AiLogical>() {
        logical.wake(actor);
    }
    let p = plan.first.depart.pos.to_f64();
    let text = format!(
        "actor {} sent to {}: {} door(s), first from {} at ({:.1}, {:.1}, {:.1}); {} directive(s) cancelled",
        sf_ai_bevy::actor_hex(actor),
        plan.goal.worldspace,
        plan.links,
        plan.first.depart.worldspace,
        p.x,
        p.y,
        p.z,
        events.len(),
    );
    Ok((id, text))
}

/// The actor the verb sends: `ai.select`'s, else the console's clicked reference (`ai.use`
/// chooses the same way).
///
/// # Errors
/// Nobody is selected, or what is selected is no AI actor.
pub fn chosen_actor(world: &World) -> Result<ActorKey, String> {
    if let Some(key) = world.get_resource::<AiSelected>().and_then(|s| s.0) {
        return Ok(key);
    }
    let entity = world
        .get_resource::<sf_console_bevy::overlay::ConsoleSelection>()
        .and_then(|s| s.0)
        .ok_or("no actor: `ai.select <id>`, or click one with the console open")?;
    world.get::<AiActor>(entity).map(|a| a.0).ok_or_else(|| format!("entity {entity} is not an AI actor"))
}

/// Registers [`COMMAND`].
pub(crate) fn add(app: &mut App) {
    app.add_console_command(
        CommandSpec::new(COMMAND)
            .help(
                "Sends the selected (or clicked) NPC into an interior cell by name: a script GoTo to the inside \
                 of its first door, walked through the doors on the way (it crosses once nobody sees either end)",
            )
            .param(Param::rest("cell")),
        |inv| {
            let cell = inv.args.str("cell").unwrap_or_default().trim().trim_matches('"').trim().to_owned();
            if cell.is_empty() {
                return Err(format!("usage: {COMMAND} <cell name>"));
            }
            let actor = chosen_actor(inv.ctx)?;
            let (_, text) = send_to(inv.ctx, actor, &cell)?;
            inv.log.info(&text);
            Ok(())
        },
    );
}

