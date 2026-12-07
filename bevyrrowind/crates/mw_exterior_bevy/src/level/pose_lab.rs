//! The pose lab (`view level:pose-lab`, scene `level-pose-lab`; `docs/specs/test-levels.md` "Pose lab", owner check
//! IN-POSE): one piece per pose clip family with a baked loop (chair, stool, bench, prayer stool, bed, bar counter,
//! a wall lean spot) and one NPC. The player uses each piece through the game's own prompts (Sit, Lie, Lean); the
//! NPC visits the pieces in turn through the path NPCs use today, the walker host's `UseNear`
//! (`mw_walkers_bevy::slot_use`), one stop per press.
//!
//! Controls: the scene kit (`levels/pose-lab.kit.ron`, Ctrl+Backspace; quick keys Alt+5 and Alt+6, free in the
//! game's bindings). The kit's toast confirms every press and says when the NPC's use starts and ends:
//! - **Next** (`next`, Alt+5): the NPC leaves the piece it uses and goes to the next stop ([`STOPS`], round the row).
//! - **Stand** (`stand`, Alt+6): the NPC gets up and waits.
//!
//! The wall lean spot is the base mod's unbound `mw/lean_wall` def on a level object's `interact` hook
//! ([`crate::level::points`]): the NPC uses it; the player cannot focus it (no body), so the player's lean is the bar
//! counter's.

use bevy::prelude::*;
use mw_ai::MorrowindPolicy;
use mw_walkers_bevy::slot_use::WalkerSlotUse;
use mw_walkers_bevy::walkers::{ActorSpace, Walker};
use sf_ai::slot_use::SlotPhase;
use sf_ai::{ActorKey, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, GameTime, SlotWant};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogical};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_scenekit_bevy::{KitAppExt, KitToast};
use sf_sky_bevy::GameClock;
use sf_world::Location;

use crate::level::actors::LevelActor;

/// The level's name: the lab's actions run in it.
pub const LEVEL: &str = "pose-lab";
/// The kit's action ids.
pub const ACTIONS: [&str; 2] = ["next", "stand"];
/// The NPC's stops, in order: (the level's `placed` or object name, the slot tag it wants there, the toast's words).
/// The bed is two stops: lying (`bed`) and sitting on its edge (`seat`).
pub const STOPS: [(&str, &str, &str); 8] = [
    ("chair", "seat", "sits on the chair"),
    ("stool", "seat", "sits on the stool"),
    ("bench", "seat", "sits on the bench"),
    ("prayer stool", "seat", "sits on the prayer stool"),
    ("bed", "bed", "lies on the bed"),
    ("bed", "seat", "sits on the bed's edge"),
    ("counter", "counter", "leans on the bar counter"),
    ("lean spot", "lean", "leans on the wall"),
];
/// How far around a stop's piece the NPC looks for its slot, m.
// tunables: const (lab fixture: the pieces stand 3 m apart, so 1.5 m finds only the stop's own piece)
pub const STOP_RADIUS_M: f32 = 1.5;

/// The lab's state: the stops' places and where the NPC is in the round.
#[derive(Resource, Clone, Debug, Default)]
pub struct PoseLab {
    /// Each stop's piece position (level coordinates = the level worldspace's), [`STOPS`] order.
    pub places: Vec<Option<Vec3>>,
    /// The stop the NPC goes to or uses (`None`: none yet).
    pub stop: Option<usize>,
    /// The lab's `UseNear`.
    directive: Option<DirectiveId>,
    /// Whether the NPC's use of the stop had started (for the toast at its end).
    using: bool,
}

/// Each stop's piece position in `level` ([`STOPS`] order; `None` for a name the level lacks).
#[must_use]
pub fn places(level: &Level) -> Vec<Option<Vec3>> {
    STOPS
        .iter()
        .map(|(name, ..)| {
            let placed = level.placed.iter().find(|p| p.name.as_deref() == Some(*name)).map(|p| p.at);
            placed.or_else(|| level.objects.iter().find(|o| o.name.as_deref() == Some(*name)).map(|o| o.at))
        })
        .collect()
}

/// Adds the lab's actions and toasts to a run of `level`.
pub fn add(app: &mut App, level: &Level) {
    app.insert_resource(PoseLab { places: places(level), ..PoseLab::default() }).add_systems(Update, watch);
    app.kit_action("next", |world, _| next(world));
    app.kit_action("stand", |world, _| stand(world));
}

/// The lab's NPC: its entity and actor key.
fn lab_npc(world: &mut World) -> Option<(Entity, ActorKey)> {
    world.query_filtered::<(Entity, &AiActor), (With<LevelActor>, With<Walker>)>().iter(world).next().map(|(e, a)| (e, a.0))
}

/// `next`: the NPC leaves its stop and goes to the next one.
fn next(world: &mut World) -> String {
    let Some((npc, key)) = lab_npc(world) else { return "no lab NPC".to_owned() };
    cancel_ours(world, key);
    let (stop, place) = {
        let lab = world.resource::<PoseLab>();
        let stop = lab.stop.map_or(0, |s| (s + 1) % STOPS.len());
        (stop, lab.places.get(stop).copied().flatten())
    };
    let (name, tag, words) = STOPS[stop];
    let Some(at) = place else { return format!("no {name} in the lab") };
    let Some(ws) = world.get::<ActorSpace>(npc).map(|s| s.0.clone()) else { return "the NPC has no worldspace".to_owned() };
    let kind = DirectiveKind::UseNear {
        place: Location::new(ws, WorldPos::from_f64(at.as_dvec3())),
        radius: STOP_RADIUS_M,
        want: SlotWant { all: vec![tag.to_owned()] },
    };
    let Some(id) = push(world, key, kind) else { return "the NPC has no directive stack".to_owned() };
    let mut lab = world.resource_mut::<PoseLab>();
    lab.stop = Some(stop);
    lab.directive = Some(id);
    lab.using = false;
    format!("NPC goes to the {name} ({words})")
}

/// `stand`: the NPC gets up and waits.
fn stand(world: &mut World) -> String {
    let Some((_, key)) = lab_npc(world) else { return "no lab NPC".to_owned() };
    if cancel_ours(world, key) == 0 {
        return "the NPC uses nothing".to_owned();
    }
    "NPC gets up and waits".to_owned()
}

/// Cancels the lab's `UseNear`, if any; how many directives ended.
fn cancel_ours(world: &mut World, key: ActorKey) -> usize {
    let Some(id) = world.resource_mut::<PoseLab>().directive.take() else { return 0 };
    let now = now(world);
    let mut events = Vec::new();
    world
        .get_resource_mut::<AiDirectives>()
        .and_then(|mut d| d.get_mut(key).map(|s| s.cancel_where(now, &MorrowindPolicy, &mut events, |e| e.id == id)))
        .unwrap_or(0)
}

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

/// The NPC's use of its stop starting and ending shows on the kit's toast.
fn watch(world: &mut World) {
    let Some((npc, _)) = lab_npc(world) else { return };
    let using = matches!(world.get::<WalkerSlotUse>(npc).map(WalkerSlotUse::phase), Some(SlotPhase::Using(_)));
    let (was, stop) = {
        let lab = world.resource::<PoseLab>();
        (lab.using, lab.stop)
    };
    if using == was {
        return;
    }
    world.resource_mut::<PoseLab>().using = using;
    let Some((name, _, words)) = stop.map(|s| STOPS[s]) else { return };
    let text = if using { format!("NPC {words}") } else { format!("NPC left the {name}") };
    info!("pose lab: {text}");
    let now = world.resource::<Time<Real>>().elapsed_secs();
    if let Some(mut toast) = world.get_resource_mut::<KitToast>() {
        toast.show(text, now);
    }
}

#[cfg(test)]
#[path = "pose_lab_tests.rs"]
mod tests;
