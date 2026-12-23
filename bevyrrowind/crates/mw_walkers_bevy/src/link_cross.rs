//! The host of a door crossing (`AI12e2`; `ai.md` "Traverse (AI12)", `ai-adapter.md` "Doors and
//! followers"): a body whose `Traverse` crossed a link leaves its cell and becomes a kept bodiless
//! placement at the link's `arrive`, demoted there.
//!
//! [`crate::directive_drive`] steps the game's `GoTo` runner: it feeds a running `Traverse` the
//! door's state and whether any player sees the body at either end, and writes an
//! [`AiLinkCrossed`] message the tick it crosses (both ends unseen). [`cross_bodies`] (exclusive,
//! on the fixed tick right after the drive, outside `StreamingSystems::Drive`) takes each:
//!
//! 1. the body's placement (`CharacterPlacement`) and cell ([`BodyCell`]) say which Active list
//!    holds it; `Streaming::despawn_from` (`AI12e1`) takes it off that list, runs the class
//!    spawner's `deactivate` (`ActorPoseHook`: its pose at the door into the overlay, the
//!    placement into [`ResidentActors`]' away map) and despawns the body;
//! 2. the kept placement moves to `arrive` (`PlacementOverlay::move_to` and the away map, as
//!    [`crate::bodiless::follow`] writes a tier-0 walk into another cell): the old cell's next
//!    fetch spawns no twin, the arrival cell's lists it there;
//! 3. `AiLogical::demote` stores it at `arrive` (a state serving nothing yet: the tier-0 step
//!    serves its stack at once, so the `GoTo` routes on from the arrival). An arrival cell that is
//!    Active gives it a body through `AI10c3c2b1` ([`crate::bodiless::pick`]: its spot, unseen,
//!    snapped to the navmesh); any other keeps it tier 0 until its cell loads.
//!
//! One rule for both arrival states (no body moves between worldspaces), the canonical
//! out-of-view handoff: Bethesda's NPCs move by package while their cell is unloaded, GTA/RDR
//! spawn ambient bodies only out of view. No tunable: no distance, budget or cadence.
//!
//! - **Not moved** (counted in [`LinkCrossStats::unmoved`]): a body without a placement or cell
//!   (not streamed), no `Streaming`, or a refusal (a stage in flight on its cell, a placement no
//!   Active list holds). The body stays where it stood; its `GoTo` routes again from the door
//!   and crosses again when unseen, which retries.
//! - **Proof (`AI12g`):** [`report_links`] logs [`proof_line`] from `sf_ai_bevy::AiLinkStats`
//!   (the drive's crossings, holds and refusals) when it changed, at most once a second.
//! - **Gap (named):** the kept rotation is written unchanged (the facing it had at the door); the
//!   link end's arrival facing is not carried by `LinkCross`.

use std::sync::PoisonError;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_log::{debug, info};
use bevy_time::Time;
use sf_ai_bevy::{AiActor, AiLinkCrossed, AiLinkStats, AiLogical};
use sf_character_bevy::CharacterPlacement;
use sf_ids::{ActorKey, GameInstant};
use sf_sky_bevy::GameClock;
use sf_world::Location;
use sf_world_bevy::{PlacementSpawners, Streaming, WorldOverlay};

use crate::crossing::BodyCell;
use crate::poses::ResidentActors;

/// Crossings since start: bodies moved to their arrival, and crossings the host could not move.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkCrossStats {
    /// Bodies that left through a door and are kept at its arrival.
    pub moved: u32,
    /// Crossings that moved nothing (module docs, "Not moved").
    pub unmoved: u32,
}

/// What one crossing body is: its entity, actor key, placement id and cell.
struct Crosser {
    entity: Entity,
    key: ActorKey,
    id: sf_world::PlacementId,
    cell: BodyCell,
    arrive: Location,
}

/// The crossing body of `m`, when it is a streamed actor body (module docs, "Not moved").
fn crosser(world: &World, m: &AiLinkCrossed) -> Option<Crosser> {
    let entity = world.get_entity(m.entity).ok()?;
    let id = entity.get::<CharacterPlacement>()?.0;
    let cell = entity.get::<BodyCell>()?.clone();
    let key = m.key.or_else(|| entity.get::<AiActor>().map(|a| a.0))?;
    Some(Crosser { entity: m.entity, key, id, cell, arrive: m.arrive.clone() })
}

/// Moves every body that crossed a link this tick to its arrival, bodiless and demoted (module
/// docs).
pub(crate) fn cross_bodies(world: &mut World, mut cursor: Local<MessageCursor<AiLinkCrossed>>) {
    let Some(messages) = world.get_resource::<Messages<AiLinkCrossed>>() else { return };
    let crossed: Vec<AiLinkCrossed> = cursor.read(messages).cloned().collect();
    if crossed.is_empty() {
        return;
    }
    let mut stats = LinkCrossStats::default();
    let spawners = world.get_resource::<PlacementSpawners>().cloned();
    for m in &crossed {
        let left = match (&spawners, crosser(world, m)) {
            (Some(spawners), Some(c)) if world.contains_resource::<Streaming>() => world
                .resource_scope(|world, mut streaming: Mut<Streaming>| {
                    streaming.despawn_from(world, spawners, &c.cell.worldspace, c.cell.cell, c.id, c.entity)
                })
                .map(|placement| (c, placement)),
            _ => None,
        };
        let Some((c, listed)) = left else {
            stats.unmoved += 1;
            debug!("ai.links: the crossing of {:?} over {:?} moved nothing", m.entity, m.link);
            continue;
        };
        arrive(world, &c, listed.placement);
        stats.moved += 1;
    }
    if let Some(mut total) = world.get_resource_mut::<LinkCrossStats>() {
        total.moved = total.moved.saturating_add(stats.moved);
        total.unmoved = total.unmoved.saturating_add(stats.unmoved);
    }
}

/// Steps 2 and 3 of the module docs for a body that left its cell: the kept placement (the
/// deactivation's, else `listed`) moves to the arrival, overlay and away map, and the actor is
/// demoted there.
fn arrive(world: &mut World, c: &Crosser, listed: sf_world::Placement) {
    let mut kept = world
        .get_resource::<ResidentActors>()
        .and_then(|r| r.kept_placement(c.id).map(|(_, p)| p.clone()))
        .unwrap_or(listed);
    if let Some(overlay) = world.get_resource::<WorldOverlay>() {
        overlay.0.write().unwrap_or_else(PoisonError::into_inner).move_to(&kept, &c.arrive, kept.transform.rotation);
    }
    kept.transform.pos = c.arrive.pos;
    if let Some(mut resident) = world.get_resource_mut::<ResidentActors>() {
        resident.away_mut().insert(c.id, (c.arrive.worldspace.clone(), kept));
    }
    let now = world.get_resource::<GameClock>().map_or(GameInstant::ZERO, |clock| clock.now);
    if let Some(mut store) = world.get_resource_mut::<AiLogical>() {
        store.demote(c.key, c.arrive.clone(), now);
    }
}

/// `ai.links: N crossed, M held seen, K refused` (since start; `AI12g`).
pub fn proof_line(s: AiLinkStats) -> String {
    format!("ai.links: {} crossed, {} held seen, {} refused", s.crossed, s.held_seen, s.refused)
}

/// Logs [`proof_line`] when the counts changed, at most once a second (nothing while all are 0).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn report_links(time: Res<Time>, stats: Option<Res<AiLinkStats>>, mut logged: Local<(AiLinkStats, Option<f64>)>) {
    let Some(stats) = stats else { return };
    let now_s = time.elapsed_secs_f64();
    let (last, at) = *logged;
    if *stats != last && at.is_none_or(|t| now_s - t >= crate::logical::LOG_EVERY_S) {
        info!("{}", proof_line(*stats));
        *logged = (*stats, Some(now_s));
    }
}

#[cfg(test)]
#[path = "link_cross_tests.rs"]
pub(crate) mod tests;
