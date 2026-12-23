//! The pose lab (`view level:pose-lab`, scene `level-pose-lab`; `docs/specs/test-levels.md` "Pose lab", owner check
//! IN-POSE): one piece per pose clip family with a baked loop (chair, stool, bench, prayer stool, bed, bar counter,
//! a wall lean spot) and one NPC. The player uses each piece through the game's own prompts (Sit, Lie, Lean); the
//! NPC visits the pieces in turn through the path NPCs use today, the walker host's `UseNear`
//! (`mw_walkers_bevy::slot_use`), one stop per press.
//!
//! Controls: the scene kit (`levels/pose-lab.kit.ron`, Insert; quick keys Alt+5 and Alt+6, free in the
//! game's bindings). The kit's toast confirms every press and says when the NPC's use starts and ends:
//! - **Next** (`next`, Alt+5): the NPC leaves the piece it uses and goes to the next stop ([`STOPS`], round the row).
//! - **Stand** (`stand`, Alt+6): the NPC gets up and waits.
//!
//! The wall lean spot is the base mod's unbound `mw/lean_wall` def on a level object's `interact` hook
//! ([`sf_level_bevy::points`]): the NPC uses it; the player cannot focus it (the mat has no collider), so the player's lean is the bar
//! counter's.
//!
//! The log (and the kit's toast) names each use by piece: `pose lab: NPC sits on the stool` / `NPC left the stool`
//! for the NPC, and for the player `pose lab: player Sit on the chair: entered (baked enter clip)`, `... left`, or
//! `... dropped: <reason>` (from the seat shell's `SeatReport`s), so the owner's timeline (`owner_watch.mjs`) shows
//! every use and every refusal.

use bevy::prelude::*;
use mw_ai::MorrowindPolicy;
use mw_interaction_bevy::input::{PLAYER_USER, verb_prompt};
use mw_walkers_bevy::slot_use::WalkerSlotUse;
use mw_walkers_bevy::walkers::{ActorSpace, Walker};
use sf_ai::slot_use::SlotPhase;
use sf_ai::{ActorKey, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, GameTime, SlotWant};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogical};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::Side;
use sf_interaction_bevy::{InteractionDefs, InteractionIndex, SeatClipSets, SeatReport, SeatStep};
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
    /// The stop whose use the NPC's body runs (for the toast at its end): the stop it was sent to when the use
    /// started, kept when `next` sends it on before it got up (2026-12-07 sitting: the bench was announced while the NPC was
    /// still getting up from the stool).
    using: Option<usize>,
    /// The side the player's last offered seat use enters from (its enter clip's side).
    player_side: Option<Side>,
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
    app.add_message::<SeatReport>()
        .insert_resource(PoseLab { places: places(level), ..PoseLab::default() })
        .add_systems(Update, (watch, player_uses));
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

/// The toast for the NPC's use starting or ending: `using` is the stop whose use runs, `stop` the stop the NPC was
/// last sent to, `now` whether its body uses a slot this frame. A use that starts belongs to `stop`; one that ends
/// names the stop it started at, whatever `next` changed since.
fn npc_change(using: &mut Option<usize>, stop: Option<usize>, now: bool) -> Option<String> {
    match (*using, now) {
        (None, true) => {
            let s = stop?;
            *using = Some(s);
            Some(format!("NPC {}", STOPS[s].2))
        }
        (Some(s), false) => {
            *using = None;
            Some(format!("NPC left the {}", STOPS[s].0))
        }
        _ => None,
    }
}

/// The NPC's use of its stop starting and ending shows on the kit's toast.
fn watch(world: &mut World) {
    let Some((npc, _)) = lab_npc(world) else { return };
    let now = matches!(world.get::<WalkerSlotUse>(npc).map(WalkerSlotUse::phase), Some(SlotPhase::Using(_)));
    let text = {
        let mut lab = world.resource_mut::<PoseLab>();
        let stop = lab.stop;
        npc_change(&mut lab.using, stop, now)
    };
    if let Some(text) = text {
        toast(world, text);
    }
}

fn toast(world: &mut World, text: String) {
    info!("pose lab: {text}");
    let now = world.resource::<Time<Real>>().elapsed_secs();
    if let Some(mut toast) = world.get_resource_mut::<KitToast>() {
        toast.show(text, now);
    }
}

/// The lab piece whose place is nearest `at` on the floor, within [`STOP_RADIUS_M`].
fn piece_at(places: &[Option<Vec3>], at: Vec3) -> Option<&'static str> {
    places
        .iter()
        .zip(STOPS)
        .filter_map(|(p, (name, ..))| p.map(|p| ((p - at).with_y(0.0).length(), name)))
        .filter(|(d, _)| *d <= STOP_RADIUS_M)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name)| name)
}

/// A slot's band in whole centimetres, as the seat rules pick a clip chain (`resolve_chain`).
fn band_cm(band: f32) -> u16 {
    let cm = (band * 100.0).round();
    if cm.is_nan() || cm <= 0.0 {
        0
    } else {
        // tunables: const (units: a band in cm, clamped to the key's range)
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to u16 above")]
        let cm = cm.min(f32::from(u16::MAX)) as u16;
        cm
    }
}

/// The player's log line for one seat step on `piece` with `verb` (`how`: the enter's clip path); `None` for the
/// steps that are no use starting, ending or being refused.
fn player_line(step: &SeatStep, verb: &str, piece: &str, how: &str) -> Option<String> {
    let what = format!("player {verb} on the {piece}");
    let reason = match step {
        SeatStep::Entered => return Some(format!("{what}: entered ({how})")),
        SeatStep::Exited => return Some(format!("{what}: left")),
        SeatStep::ClaimRefused(r) => format!("claim refused ({r:?})"),
        SeatStep::NoEntrance => "no free entrance".to_owned(),
        SeatStep::Lost(l) => format!("lost ({l:?})"),
        SeatStep::UserGone => "user gone".to_owned(),
        SeatStep::Busy(p) => format!("already in a use ({p:?})"),
        SeatStep::EnterRefused(r) => format!("the action layer refused the enter ({r:?})"),
        _ => return None,
    };
    Some(format!("{what}: dropped: {reason}"))
}

/// The player's pose uses on the lab's pieces: one line (and toast) when one starts, ends or is refused.
#[allow(clippy::needless_pass_by_value, reason = "system parameters")]
fn player_uses(
    mut reports: MessageReader<SeatReport>,
    mut lab: ResMut<PoseLab>,
    index: Option<Res<InteractionIndex>>,
    defs: Option<Res<InteractionDefs>>,
    sets: Option<Res<SeatClipSets>>,
    time: Res<Time<Real>>,
    mut toast: Option<ResMut<KitToast>>,
) {
    for r in reports.read().filter(|r| r.user == PLAYER_USER) {
        if let SeatStep::Offered { entry, .. } = r.step {
            lab.player_side = entry;
        }
        let at = index.as_deref().and_then(|i| i.0.get(r.slot)).map(|s| s.world.translation);
        let piece = at.and_then(|a| piece_at(&lab.places, a)).unwrap_or("piece");
        let slot = defs.as_deref().and_then(|d| d.get(r.slot.placement)).and_then(|d| d.slots.get(usize::from(r.slot.slot)));
        let verb = slot.and_then(|s| verb_prompt(s.verb.verb)).unwrap_or("use");
        let set = slot.zip(sets.as_deref()).and_then(|(s, sets)| sets.resolve_chain(&s.clips.0, band_cm(s.band)));
        let how = match set {
            None => "no clip set: procedural pose",
            Some(s) if s.enter(lab.player_side.unwrap_or(Side::Front)).is_some() => "baked enter clip",
            Some(_) => "procedural ease-in, baked loop",
        };
        let Some(text) = player_line(&r.step, verb, piece, how) else { continue };
        info!("pose lab: {text}");
        if let Some(t) = toast.as_deref_mut() {
            t.show(text, time.elapsed_secs());
        }
    }
}

#[cfg(test)]
#[path = "pose_lab_tests.rs"]
mod tests;
