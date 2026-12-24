//! A body that walks from one loaded cell into another becomes the new cell's (`AI10c3b2`;
//! streaming.md "Re-homing a placement", `docs/roadmaps/ai.md`).
//!
//! `attach` gives every streamed actor body its [`BodyCell`] (the streaming cell its entity hangs
//! under). [`rehome_crossers`] (`Update`, after the streaming drive and the processing range)
//! compares, per body, the cell it stands in (`Partition::cell_of` of its
//! [`crate::poses::standing_pose`]: a walker's `Mover`, a promoted fighter's `ActionBody`, a dead
//! body's rig where it lies) with that cell. When they differ it asks `Streaming::rehome` (`AI10c3b1`) to move the placement's
//! bookkeeping; on success, in the same system run:
//!
//! - the overlay gets the body's pose (`crate::poses::write_crossing`), so the cell it now stands
//!   in lists it at its next fetch and its home cell's reload does not spawn a twin;
//! - one entity command sets, together, `ChildOf` (the new cell's near group), the local
//!   translation (the drawn world position kept: no jump), the `Mover`'s or `ActionBody`'s
//!   `frame_origin` (the new cell's origin: the root is drawn from it) and the [`BodyCell`].
//!
//! A refusal changes nothing: the comparison asks again next frame. It is a state comparison, so
//! no hysteresis and no tunable: a re-home is a `ChildOf` swap and one overlay write. A tier-0
//! promotion that placed a body in another cell (`AI10c2b`) is caught the same way. When the new
//! cell is only at `Level::Near` (`Rehomed::listed` false) the placement leaves
//! [`ResidentActors`]: no Active list holds it until that cell's activation lists it again from
//! the overlay.
//!
//! - **Living `Held` bodies are skipped** (knocked down, a physics takeover): their
//!   `Transform` is their owner's and their mover's position stays where the hold began (only a
//!   get-up moves it, when the hold ends), so the first frame after the hand-back re-homes them.
//!   A dead body is never handed back: it is re-homed by where its rig lies (a fighter killed
//!   across a border while it chased the player, a ragdoll that slid over one), so no cell lists it
//!   twice and its home cell's unload does not take it away (save.md "Dead actors").
//! - **Ordering:** the entity side is one command, so any reader sees either the old parent, local
//!   translation and frame origin or the new ones, never a mix; the system runs after
//!   `StreamingSystems::Transition` (after the drive), so no stage starts between the bookkeeping
//!   and the command. `head_track` reads only the player's frame origin; `interpolate` (next frame)
//!   is the only reader of an NPC's.
//! - **Gap (counted):** a body whose placement no Active list and no overlay entry holds (spawned
//!   by a cell that was never Active, at its indexed pose, then moved by a promotion) is not
//!   re-homed: nothing can be written for it. The proof line counts those waiting.
//! - **Proof line:** `actors: N re-homed` (`, M without a held placement` when some wait), at most
//!   once a second.

use std::sync::atomic::{AtomicU64, Ordering};

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use bevy_math::IVec3;
use bevy_time::prelude::*;
use bevy_transform::components::Transform;
use sf_action_bevy::ActionBody;
use sf_ai_bevy::link_cross::{Crossing as LinkCrossing, LentBody};
use sf_character_bevy::{CharacterBody, CharacterPlacement, Characters};
use sf_controller_bevy::{Held, Mover};
use sf_coords::WorldPos;
use sf_physics_bevy::{FrameQuery, world_frame};
use sf_world::{Location, Partition, PlacementId, WorldspaceId};
use sf_world_bevy::{Rehomed, StreamCell, Streaming, WorldOverlay, WorldspaceRoot};

use crate::physics::Dead;
use crate::poses::{ResidentActors, content_turn, held_placement, rig_of, stands_at, write_crossing};
use crate::walkers::ActorSpace;

/// The streaming cell a body's entity belongs to (`AI10c3b2`): set by `attach` from its ancestor
/// [`StreamCell`], changed by a re-home.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct BodyCell {
    /// The cell's worldspace.
    pub worldspace: WorldspaceId,
    /// The cell.
    pub cell: IVec3,
}

/// Re-homes since the last proof line, and the bodies the last run left in their home cell for
/// want of a held placement (module docs, "Gap").
#[derive(Resource, Debug, Default)]
pub struct CrossingStats {
    rehomed: u32,
    unplaced: u32,
    logged_unplaced: u32,
    /// Bodies whose pose [`crossings`] wrote out as a [`Crossing`] since the start: those away from home.
    worked_out: AtomicU64,
}

/// The [`BodyCell`] of an entity: its nearest ancestor (or itself) carrying a [`StreamCell`].
pub(crate) fn body_cell_of(entity: Entity, links: &Query<(Option<&StreamCell>, Option<&ChildOf>)>) -> Option<BodyCell> {
    let mut current = entity;
    // Bounded walk: body -> batch -> near group -> cell.
    for _ in 0..8 {
        let (cell, parent) = links.get(current).ok()?;
        if let Some(c) = cell {
            return Some(BodyCell { worldspace: c.worldspace.clone(), cell: c.cell });
        }
        current = parent?.parent();
    }
    None
}

/// What [`rehome_crossers`] reads and writes apart from the streaming runtime, so a test drives
/// [`crossings`] and [`rehome_found`] with its own `rehome`.
#[derive(SystemParam)]
pub(crate) struct Crossers<'w, 's> {
    commands: Commands<'w, 's>,
    bodies: Query<'w, 's, CrossingBody>,
    rigs: FrameQuery<'w, 's>,
    roots: Query<'w, 's, &'static WorldspaceRoot>,
    resident: ResMut<'w, ResidentActors>,
    overlay: Option<Res<'w, WorldOverlay>>,
    characters: Option<Res<'w, Characters>>,
    stats: ResMut<'w, CrossingStats>,
}

/// What a body's crossing reads: what it stands on (a walker's `Mover`, a fighter's `ActionBody`, a
/// dead body's rig), whether a layer holds it alive, its worldspace, placement and cell.
type CrossingBody = (
    Entity,
    Option<&'static Mover>,
    Option<&'static ActionBody>,
    (Option<&'static LentBody>, Option<&'static LinkCrossing>),
    Option<&'static CharacterBody>,
    Has<Held>,
    Has<Dead>,
    &'static ActorSpace,
    &'static CharacterPlacement,
    &'static BodyCell,
);

/// A body standing outside the cell it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Crossing {
    pub entity: Entity,
    pub worldspace: WorldspaceId,
    pub id: PlacementId,
    pub from: IVec3,
    pub to: IVec3,
    /// The origin of `from`: what a body without a frame origin of its own (a corpse with no
    /// `Mover`) is drawn relative to.
    pub from_origin: WorldPos,
    /// Where it stands and faces: the overlay write.
    pub pose: (Location, f32),
}

/// Every body standing outside its [`BodyCell`] in the same worldspace (`partition_of`: each
/// worldspace's streaming partition). A body that changed worldspace is not this slice's.
///
/// Every body, every frame, but one at home costs its feet's cell against its own only: the movers are
/// marked changed each frame, so change detection could not tell who moved.
pub(crate) fn crossings(cx: &Crossers<'_, '_>, partition_of: impl Fn(&WorldspaceId) -> Option<Partition>) -> Vec<Crossing> {
    let mut found = Vec::new();
    let mut last: Option<(&WorldspaceId, Option<Partition>)> = None;
    for (entity, mover, action, loan, body, held, dead, space, placement, home) in &cx.bodies {
        // A living body a layer holds is its owner's (module docs).
        if space.0 != home.worldspace || (held && !dead) {
            continue;
        }
        let partition = match last {
            Some((ws, p)) if *ws == space.0 => p,
            _ => {
                let p = partition_of(&space.0);
                last = Some((&space.0, p));
                p
            }
        };
        let Some(partition) = partition else { continue };
        let rig = || world_frame(rig_of(entity, body), &cx.rigs, &cx.roots).map(|(_, f, _)| f);
        let Some((pos, yaw)) = stands_at(mover, action, loan, dead, rig) else { continue };
        let to = partition.cell_of(pos);
        if to == home.cell {
            continue;
        }
        cx.stats.worked_out.fetch_add(1, Ordering::Relaxed);
        let (worldspace, pose) = (space.0.clone(), (Location::new(space.0.clone(), pos), yaw));
        found.push(Crossing { entity, worldspace, id: placement.0, from: home.cell, to, from_origin: partition.cell_origin(home.cell), pose });
    }
    found
}

/// Re-homes each of `found` that `rehome` accepts (module docs): the overlay write now, the
/// entity side as one command. A refusal or a body without a held placement changes nothing.
pub(crate) fn rehome_found(
    cx: &mut Crossers<'_, '_>,
    found: Vec<Crossing>,
    mut rehome: impl FnMut(&WorldspaceId, PlacementId, IVec3, IVec3) -> Option<Rehomed>,
) {
    cx.stats.unplaced = 0;
    let Some(overlay) = cx.overlay.as_deref() else { return };
    let turn = content_turn(cx.characters.as_deref());
    for c in found {
        if !cx.bodies.contains(c.entity) {
            continue;
        }
        let Some(placement) = held_placement(&cx.resident, overlay, c.id) else {
            cx.stats.unplaced += 1;
            continue;
        };
        let Some(r) = rehome(&c.worldspace, c.id, c.from, c.to) else { continue };
        write_crossing(overlay, &placement, &c.pose, turn);
        if !r.listed {
            cx.resident.forget(c.id);
        }
        cx.stats.rehomed += 1;
        let cell = BodyCell { worldspace: c.worldspace, cell: c.to };
        let from_origin = c.from_origin;
        cx.commands.entity(c.entity).queue_silenced(move |mut e: EntityWorldMut| {
            if e.world().get_entity(r.parent).is_err() {
                return;
            }
            let old = e.get::<Mover>().map(|m| m.frame_origin).or_else(|| e.get::<ActionBody>().map(|a| a.frame_origin)).unwrap_or(from_origin);
            if let Some(mut t) = e.get_mut::<Transform>() {
                t.translation = r.local(old.offset(t.translation));
            }
            if let Some(mut m) = e.get_mut::<Mover>() {
                m.frame_origin = r.origin;
            }
            if let Some(mut a) = e.get_mut::<ActionBody>() {
                a.frame_origin = r.origin;
            }
            e.insert((ChildOf(r.parent), cell));
        });
    }
}

/// Re-homes every body that crossed into another loaded cell (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn rehome_crossers(mut cx: Crossers, mut streaming: ResMut<Streaming>) {
    let found = crossings(&cx, |ws| streaming.scheduler().directory(ws).map(|d| d.partition));
    if found.is_empty() {
        if cx.stats.unplaced != 0 {
            cx.stats.unplaced = 0;
        }
        return;
    }
    rehome_found(&mut cx, found, |ws, id, from, to| streaming.rehome(ws, id, from, to));
}

/// The proof line for `rehomed` re-homes and `unplaced` bodies waiting (module docs).
pub(crate) fn proof_line(rehomed: u32, unplaced: u32) -> String {
    if unplaced == 0 {
        format!("actors: {rehomed} re-homed")
    } else {
        format!("actors: {rehomed} re-homed, {unplaced} without a held placement")
    }
}

/// `proof line` ([`proof_line`]): when some re-homed or the waiting count changed, at most once a
/// second.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn report_rehomed(time: Res<Time>, mut stats: ResMut<CrossingStats>, mut last: Local<Option<f64>>) {
    let now_s = time.elapsed_secs_f64();
    let changed = stats.rehomed > 0 || stats.unplaced != stats.logged_unplaced;
    if !changed || last.is_some_and(|t| now_s - t < crate::logical::LOG_EVERY_S) {
        return;
    }
    info!("{}", proof_line(stats.rehomed, stats.unplaced));
    stats.rehomed = 0;
    stats.logged_unplaced = stats.unplaced;
    *last = Some(now_s);
}

#[cfg(test)]
#[path = "crossing_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "crossing_wiring_tests.rs"]
mod wiring_tests;
