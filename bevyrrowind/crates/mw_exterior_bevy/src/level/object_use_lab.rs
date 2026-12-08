//! The object-use lab (`view level:object-use`, scene `level-object-use`; `docs/specs/test-levels.md` "Object-use
//! lab", `OU5`, owner check IN-OU): one NPC at a table runs one of the base mod's activities in [`ROUNDS`]
//! (`bevyrrowind/base/records/activities.ron`) and starts again: the standing drink (the walk to the cup and every use on
//! its real clips) or, by default ([`ACTIVITY`]), the seated one (the chair, the tankard taken, drunk from and put back
//! from the seat: the take and the put-back are stand-ins, `mw_walkers_bevy::stand_in`). Everything it does is the game's
//! own code (`mw_walkers_bevy::activity`): the lab gives it the directive and says what it does.
//!
//! **The round** ([`drive`]): once the NPC is free (no activity, nothing held, no use, no slot) the lab puts the cup back
//! where the level placed it if it is not there (BG-215: the put-down can drop it off the table; [`reset_cup`]), places it
//! again as a new placement if it is gone from the world (BG-218: taken by the player; [`recover_cup`]), and pushes the
//! activity's directive, the cup refilled (its quantities forgotten). One that did not finish shows why, and the next round starts [`RETRY_S`] later. The cup is a
//! pewter tankard, no breakable class (`interaction-destruction.md` "Impacts"), so no drop breaks it.
//!
//! Controls: the scene kit (`levels/object-use.kit.ron`, Ctrl+Backspace; quick keys Alt+5 and Alt+6, free in the
//! game's bindings). The toast names every job the NPC starts (its runner's job), and:
//! - **Restart** (`restart`, Alt+5): ends the activity the normal way (the cup put back, the chair pushed in), then the
//!   round from the start.
//! - **Standing** / **Seated** (`standing`, `seated`; Alt+7, Alt+8): that round from now on, started as Restart does.
//! - **Reload** (`reload`, Alt+6): what the last object-use rebuild loaded; every rebuild (a dev build reloads the base
//!   mod's record files on save) shows `object_use.ron reloaded: N uses, K issues` (the grip lab's toast).

use bevy::prelude::*;
use mw_ai::MorrowindPolicy;
use mw_walkers_bevy::activity::{ActivityOver, LifeProps, Outcome, WalkerActivity};
use mw_walkers_bevy::npc_hold::LetGo;
use mw_walkers_bevy::slot_use::WalkerSlotUse;
use mw_walkers_bevy::walkers::Walker;
use sf_ai::{ActorKey, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStatus, GameTime};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogical};
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::UserKey;
use sf_interaction_bevy::{ActiveUse, InteractionClaims, ObjectUseChanged};
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};
use sf_records::RecordId;
use sf_scenekit_bevy::{KitAppExt, KitToast};
use sf_sky_bevy::GameClock;
use sf_world::{IndexedPlacement, Placement, PlacementId, WorldspaceId};
use sf_world_bevy::{PlacementSpawners, SpawnWhenReady, Streaming, WorldOverlay};

use crate::level::actors::LevelActor;

/// The level's name: the lab runs in it.
pub const LEVEL: &str = "object-use";
/// The record of the level's cup: a metal one (the base mod binds tankards to the `tankard` class), so no drop breaks it.
pub const CUP: &str = "misc_com_tankard_01";
/// The activity the NPC runs until a round is chosen (`activities.ron`).
pub const ACTIVITY: &str = "tavern.drink_and_sit";
/// The kit's rounds: its action id, the activity it runs and what the toast calls it.
pub const ROUNDS: [(&str, &str, &str); 2] = [("standing", "tavern.drink_standing", "the standing drink"), ("seated", ACTIVITY, "the seated drink")];
/// How far off its placed pose the cup may be at a round's start before it is put back there, m.
// tunables: const (lab fixture: "the cup is still where the level placed it", not a quality or feel value)
const RESET_TOLERANCE_M: f32 = 0.05;
/// The kit's action ids.
pub const ACTIONS: [&str; 4] = ["restart", "reload", "standing", "seated"];

/// How long after a round that did not finish the next one starts, s.
// tunables: const (lab fixture: long enough to read why, not a quality or feel value)
const RETRY_S: f32 = 1.0;

/// The lab's round (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct ObjectUseLab {
    /// The round's directive.
    round: Option<DirectiveId>,
    /// Seconds until the next round may start.
    wait_s: f32,
    /// What the toast last said the NPC does.
    said: String,
    /// The activity of the rounds (`None`: [`ACTIVITY`]).
    activity: Option<&'static str>,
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
pub fn add(app: &mut App, cup: Option<(WorldspaceId, Placement)>) {
    app.insert_resource(ObjectUseLab { cup_placed: cup, ..ObjectUseLab::default() })
        .add_message::<LetGo>()
        .add_message::<ActivityOver>()
        .add_message::<ObjectUseChanged>()
        .add_systems(Update, ((over, drive).chain(), crate::level::grip_lab::reloaded));
    app.kit_action("restart", |world, _| restart(world));
    app.kit_action("reload", |world, _| crate::level::grip_lab::summary(world));
    for (action, activity, name) in ROUNDS {
        app.kit_action(action, move |world, _| {
            world.resource_mut::<ObjectUseLab>().activity = Some(activity);
            let restarted = restart(world);
            if restarted.starts_with("no ") { restarted } else { format!("Round: {name} (starts once the NPC is free)") }
        });
    }
}

/// `restart`: the round from the start.
fn restart(world: &mut World) -> String {
    let Some((npc, key)) = lab_npc(world) else { return "no lab NPC".to_owned() };
    if let Some(id) = world.resource_mut::<ObjectUseLab>().round.take() {
        cancel(world, key, id);
    }
    // Something the player gave it, which no activity puts back.
    if world.get::<WalkerActivity>(npc).is_none() && holds(world, npc) {
        world.write_message(LetGo { holder: npc, at: None });
    }
    world.resource_mut::<ObjectUseLab>().wait_s = 0.0;
    "The NPC's round starts again".to_owned()
}

/// The lab's NPC: its entity and actor key.
fn lab_npc(world: &mut World) -> Option<(Entity, ActorKey)> {
    world.query_filtered::<(Entity, &AiActor), (With<LevelActor>, With<Walker>)>().iter(world).next().map(|(e, a)| (e, a.0))
}

fn holds(world: &World, npc: Entity) -> bool {
    world.get::<Holder>(npc).is_some_and(|h| h.carrier.held().is_some())
}

/// Whether the NPC is done with everything a round uses: no activity, nothing held, no use, the chair free.
fn free(world: &World, npc: Entity, key: ActorKey) -> bool {
    use sf_ai::slot_use::SlotPhase;
    let in_slot = world.get::<WalkerSlotUse>(npc).is_some_and(|u| !matches!(u.phase(), SlotPhase::Done | SlotPhase::Seeking { .. }));
    let claimed = world.get_resource::<InteractionClaims>().is_some_and(|c| c.0.hold(UserKey::Actor(key)).is_some());
    world.get::<WalkerActivity>(npc).is_none() && world.get::<ActiveUse>(npc).is_none() && !holds(world, npc) && !in_slot && !claimed
}

/// The toast's words for the job `doing` (the host's words: `enter seat`, `take drink`, ...): `busy`: its hand is on the
/// prop (a use runs, or it holds it); `seated`: it sits.
fn words(doing: &str, busy: bool, seated: bool) -> &'static str {
    let verb = doing.split(' ').next().unwrap_or_default();
    match verb {
        "take" if !busy && !seated => "walks to the table",
        "take" => "picks up the cup",
        "use" => "drinks",
        "put" => "puts the cup down",
        "enter" => "pulls the chair out and sits",
        "leave" => "stands up and pushes the chair in",
        "drop" => "lets go of the cup",
        "abort" => "lets go of everything",
        _ if seated => "sits",
        _ if busy => "carries the cup",
        _ => "stands",
    }
}

/// Says `text` about the NPC, once.
fn say(lab: &mut ObjectUseLab, toast: Option<&mut KitToast>, now: f32, text: &str) {
    if lab.said == text {
        return;
    }
    text.clone_into(&mut lab.said);
    info!("object-use lab: NPC: {text}");
    if let Some(toast) = toast {
        toast.show(format!("NPC: {text}"), now);
    }
}

/// A round that did not finish: why, and a pause before the next.
fn over(mut over: MessageReader<ActivityOver>, time: Res<Time<Real>>, mut lab: ResMut<ObjectUseLab>, mut toast: Option<ResMut<KitToast>>) {
    let round = lab.round;
    for o in over.read().filter(|o| Some(o.directive) == round) {
        let why = match &o.result {
            Ok(Outcome::Done | Outcome::Ended) => continue,
            Ok(Outcome::Failed(why)) | Err(why) => why.clone(),
            Ok(Outcome::Preempted) => "something came first".to_owned(),
        };
        lab.wait_s = RETRY_S;
        say(&mut lab, toast.as_deref_mut(), time.elapsed_secs(), &format!("the round stopped ({why}); it starts again"));
    }
}

/// Each frame: what the NPC does, and the next round once it is free (module docs).
fn drive(world: &mut World) {
    let Some((npc, key)) = lab_npc(world) else { return };
    if world.resource::<ObjectUseLab>().cup_rest.is_none()
        && let Some((_, body)) = cup_body(world)
        && let Some(pose) = world.get_resource::<Physics>().and_then(|ph| ph.worlds.active_world()).and_then(|w| w.pose(body))
    {
        world.resource_mut::<ObjectUseLab>().cup_rest = Some(pose);
    }
    let busy = holds(world, npc) || world.get::<ActiveUse>(npc).is_some();
    let seated = world.get::<WalkerSlotUse>(npc).is_some_and(|u| matches!(u.phase(), sf_ai::slot_use::SlotPhase::Using(_)));
    let doing = world.get::<WalkerActivity>(npc).map(|a| words(&a.doing(), busy, seated));
    if let Some(text) = doing {
        let now = world.resource::<Time<Real>>().elapsed_secs();
        world.resource_scope(|world, mut lab: Mut<ObjectUseLab>| {
            say(&mut lab, world.get_resource_mut::<KitToast>().map(Mut::into_inner), now, text);
        });
    }
    let dt = world.resource::<Time>().delta_secs();
    let mut lab = world.resource_mut::<ObjectUseLab>();
    lab.wait_s = (lab.wait_s - dt).max(0.0);
    if lab.wait_s <= 0.0 {
        next_round(world, npc, key);
    }
}

/// Starts a round when the last one is over, the NPC is free and the cup is in the world.
fn next_round(world: &mut World, npc: Entity, key: ActorKey) {
    let lab = world.resource::<ObjectUseLab>();
    let stack = world.get_resource::<AiDirectives>().and_then(|d| d.get(key));
    let running = lab.round.is_some_and(|id| stack.is_some_and(|s| s.status(id) != DirectiveStatus::Ended));
    if running || lab.cup_rest.is_none() || !free(world, npc, key) {
        return;
    }
    if recover_cup(world) {
        info!("object-use lab: the cup was gone from the world (taken, broken or lost): placed again on the table");
    }
    if !cup_present(world) {
        return;
    }
    reset_cup(world);
    refill_cup(world);
    let activity = world.resource::<ObjectUseLab>().activity.unwrap_or(ACTIVITY);
    info!("object-use lab: a round of {activity} starts");
    let id = push(world, key, DirectiveKind::Custom(RecordId::new(activity)));
    world.resource_mut::<ObjectUseLab>().round = id;
}

/// The cup's physics body in the active world, if it streamed in.
fn cup_body(world: &mut World) -> Option<(PlacementId, BodyId)> {
    let id = world.query::<(&ItemPivot, &ItemBase)>().iter(world).find(|(_, b)| b.base.id.as_str().eq_ignore_ascii_case(CUP)).map(|(p, _)| p.id)?;
    let physics = world.get_resource::<Physics>()?;
    let ws = physics.worlds.active()?.clone();
    Some((id, world.get_resource::<PhysicsStreaming>()?.body(&ws, id)?))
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
    let Some((id, body)) = cup_body(world) else { return };
    let rest = world.resource::<ObjectUseLab>().cup_rest;
    let Some(rest) = rest else { return };
    let Some(w) = world.get_resource_mut::<Physics>().and_then(|ph| ph.into_inner().worlds.active_world_mut()) else { return };
    if w.pose(body).is_some_and(|p| p.pos.delta(rest.pos).as_vec3().length() < RESET_TOLERANCE_M) {
        return;
    }
    w.set_pose(body, rest);
    w.set_velocity(body, Vec3::ZERO, Vec3::ZERO);
    w.wake(body);
    if let Some(overlay) = world.get_resource::<WorldOverlay>() {
        // Also after the player put it elsewhere: the lab's cup belongs on its table.
        sf_interaction_bevy::home::store(overlay, id, &rest);
    }
}

/// The cup is full again at a round's start: its quantities (sips left) are forgotten, so the activity starts them anew.
fn refill_cup(world: &mut World) {
    let Some((id, _)) = cup_body(world) else { return };
    world.resource_scope(|world, mut life: Mut<LifeProps>| life.forget(world.get_resource::<WorldOverlay>(), id));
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

/// Cancels `key`'s directive `id`.
fn cancel(world: &mut World, key: ActorKey, id: DirectiveId) {
    let now = now(world);
    if let Some(mut d) = world.get_resource_mut::<AiDirectives>()
        && let Some(stack) = d.get_mut(key)
    {
        stack.cancel_where(now, &MorrowindPolicy, &mut Vec::new(), |e| e.id == id);
    }
}

#[cfg(test)]
#[path = "object_use_lab_tests.rs"]
mod tests;
