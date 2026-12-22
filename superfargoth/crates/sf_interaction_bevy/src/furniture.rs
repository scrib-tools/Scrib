//! Furniture promotion (`IN6a`, `physics` feature; interaction-carry.md "Furniture is grabbable",
//! "As built (`IN6a`)"): a static furniture placement becomes a kinematic body its owner moves (a
//! chair pulled out by its backrest), its slots follow the body, and the pose it rests at persists.
//!
//! - **Registry** ([`Furniture`]): the game lists each movable piece of its R0 placements (which
//!   ones is the game's data: a bound prop class) with its worldspace, streaming cell and
//!   placement at activation, and unlists it at deactivation ([`leave`]).
//! - **Promote** ([`PromoteFurniture`]): the piece's `Fixed` body turns kinematic
//!   (`PhysicsWorld::set_fixed_kinematic`) and streaming is asked to spawn its visuals as an entity
//!   (`PromoteToEntity`: a placement the static scene draws; one the scene does not draw, already
//!   an entity, drops the request). Refused ([`FurnitureRefused`]) when the piece is not listed, has
//!   no body yet, or its body is not static.
//! - **Move** ([`MoveFurniture`], `FixedUpdate` before `PhysicsSystems::Step`): the body's
//!   kinematic target; the step sweeps it there and pushes what it meets. A piece that rested is
//!   made kinematic again by its next move.
//! - **Rest** (`FixedUpdate` after the step): a moving piece that got no move this tick rests: its
//!   body is fixed where it stands, the index moves its slots (`IndexChange::Move`, the claims test
//!   their tolerances), the world overlay records the pose (`PlacementOverlay::move_to`: the next
//!   cell load spawns it there as an entity, the scene no longer draws it, B5b) and
//!   [`FurnitureRested`] is written once.
//! - **Visuals** (`Update`, after `PhysicsSystems::Stream`): each [`FurniturePivot`] of a promoted
//!   piece takes its body's pose interpolated by the fixed step's overstep (as item pivots and
//!   door pivots do), written only when it changed. The game's spawner hook spawns the pivot (the
//!   framework has no placement root of its own).
//!
//! - **Moved by a use** (`IN9b`, [`FurnitureProp`]): an entity standing for the piece as an object use's prop (a
//!   chair pulled out by its backrest). While its `UseProp` exists the piece is promoted and every fixed tick moves
//!   to the use's prop pose (the rigid move from where the use started), so the slide follows the clip's
//!   playhead; when the use ends the moves stop and the piece rests (at once when it ended before the first move). `keep_claims`: the move is its own holder's
//!   (the pull-out before the seat its user claimed), so the rest re-anchors the claims instead of ending them
//!   (`InteractionFrames::reanchor`). [`lead_in`] finds a class's use that leads into a slot verb.
//!
//! - **Loose** (`IN6b`, [`LoosenFurniture`], interaction-carry.md "As built (`IN6b`)"): a listed piece at rest
//!   becomes a dynamic body physics moves (`PhysicsWorld::set_fixed_dynamic`: its convex hull, mass from its
//!   class's `mass_kg` or the density path; on the props' layer), so a carrier can grab it (`GrabBody`: an NPC's
//!   `Relocate`, `IN9c`). A loose piece that is not held and fell asleep **rests** as above (fixed where it lies, its
//!   mesh and layer back, slots follow, overlay, [`FurnitureRested`]). The player's carry and drag input is the rest
//!   of IN6.
//!
//! - **Home** (`crate::home`): a use's first move stores where the piece stood; a loose piece belongs where it rests.
//!
//! Without physics resources every system does nothing.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use glam::IVec3;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::object_use::{Bounds, ObjectUse, ObjectUseTable, Then};
use sf_interaction::{Frame, TagId};
use sf_records::RecordId;
use sf_physics_bevy::sf_physics::{BodyId, BodyKind, Layer};
use sf_physics_bevy::{Physics, PhysicsStreaming, PhysicsSystems};
use sf_world::{Location, Placement, PlacementId, WorldspaceId};
use sf_world_bevy::{PromoteToEntity, WorldOverlay};

use crate::{IndexChange, InteractionFrames, ObjectUseData, UseProp};

/// Where furniture moves, in `FixedUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FurnitureSystems {
    /// Before `PhysicsSystems::Step`: promotions and moves. A host writing [`MoveFurniture`] for this
    /// tick orders it before this set.
    Drive,
    /// After the step: pieces that stopped rest.
    Rest,
}

/// Make a listed piece movable: kinematic body, visuals as an entity (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromoteFurniture {
    pub placement: PlacementId,
}

/// Where a promoted piece's body should be at the end of this tick's step (world).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct MoveFurniture {
    pub placement: PlacementId,
    pub pose: WorldTransform,
    /// The move is its own holder's (module docs, "Moved by a use"): the rest re-anchors the claims.
    pub keep_claims: bool,
}

/// Make a listed piece at rest a dynamic body physics moves (module docs, "Loose").
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoosenFurniture {
    pub placement: PlacementId,
}

/// A moved piece came to rest at `pose`: its slots and the overlay follow (once per rest).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct FurnitureRested {
    pub placement: PlacementId,
    pub pose: WorldTransform,
}

/// Why a [`PromoteFurniture`] or [`MoveFurniture`] did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FurnitureRefusal {
    /// The placement is not a listed movable piece (not resident, or the game does not move it).
    NotListed,
    /// Its body is not in the physics world (yet).
    NoBody,
    /// Its body is not a static one (an item, a door leaf).
    NotStatic,
    /// A move before the piece was promoted.
    NotPromoted,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FurnitureRefused {
    pub placement: PlacementId,
    pub why: FurnitureRefusal,
}

/// Where a listed piece is in its promotion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceState {
    /// Static, drawn wherever streaming draws it.
    Resident,
    /// Kinematic, not moved yet.
    Promoted { body: BodyId },
    /// Kinematic and moved; `this_tick`: a move arrived this tick; `keep_claims`: one of the run's moves keeps
    /// the claims.
    Moving { body: BodyId, this_tick: bool, keep_claims: bool },
    /// Moved, then fixed where it stopped (its visuals are an entity).
    Rested { body: BodyId },
    /// Dynamic, moved by physics (carried, then put down) until it rests; `layer`: its static layer, for the rest.
    Loose { body: BodyId, layer: Layer },
}

impl PieceState {
    /// The body of a promoted piece.
    #[must_use]
    pub const fn body(self) -> Option<BodyId> {
        match self {
            Self::Resident => None,
            Self::Promoted { body } | Self::Moving { body, .. } | Self::Rested { body } | Self::Loose { body, .. } => Some(body),
        }
    }
}

/// One listed piece.
#[derive(Clone, Debug)]
pub struct Piece {
    pub worldspace: WorldspaceId,
    /// The streaming cell whose Active list holds it (what `PromoteToEntity` names).
    pub cell: IVec3,
    /// The placement, at its last rest pose.
    pub placement: Placement,
    /// Its prop class (the game's binding): the uses that move it.
    pub class: RecordId,
    pub state: PieceState,
}

/// The movable furniture of the resident cells (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct Furniture(BTreeMap<PlacementId, Piece>);

impl Furniture {
    /// Lists a resident piece (activation); a piece listed again starts over as resident.
    pub fn list(&mut self, worldspace: &WorldspaceId, cell: IVec3, placement: Placement, class: RecordId) {
        let piece = Piece { worldspace: worldspace.clone(), cell, placement, class, state: PieceState::Resident };
        self.0.insert(piece.placement.id, piece);
    }

    #[must_use]
    pub fn get(&self, placement: PlacementId) -> Option<&Piece> {
        self.0.get(&placement)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The visual root of a movable piece: the game's spawner hook spawns the placement's visuals under
/// it, and it follows the piece's body while the piece is promoted. Its transform is relative to
/// `origin` (the spawn parent's origin), as `sf_physics_bevy::ItemPivot`'s.
#[derive(Component, Clone, Debug)]
pub struct FurniturePivot {
    pub worldspace: WorldspaceId,
    pub id: PlacementId,
    pub origin: WorldPos,
}

/// The stand-in prop of a piece moved by an object use (module docs, "Moved by a use"): `start` is the
/// `StartUse::prop_world` the host sent (in its use space) and `start_at` the world point that frame's origin is.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FurnitureProp {
    pub placement: PlacementId,
    pub start: Frame,
    pub start_at: WorldPos,
    pub keep_claims: bool,
}

impl FurnitureProp {
    /// The piece's world pose for the use's prop frame `now`, given where the piece was when the use started
    /// (`base`, full precision): the same rigid move.
    #[must_use]
    pub fn pose(&self, base: &WorldTransform, now: &Frame) -> WorldTransform {
        let turn = (now.rotation * self.start.rotation.inverse()).normalize();
        let arm = self.start_at.delta_f32(base.pos);
        let to = now.translation - self.start.translation + turn * arm;
        WorldTransform { pos: self.start_at.offset(to), rotation: (turn * base.rotation).normalize(), scale: base.scale }
    }
}

/// The use of `class` whose `then` is the object's slot of `verb` (the pull-out before the seat).
#[must_use]
pub fn lead_in<'a>(table: &'a ObjectUseTable, class: &'a RecordId, verb: TagId) -> Option<&'a ObjectUse> {
    table.uses_of(class).find(|u| matches!(&u.then, Some(Then::Slot(v)) if TagId::of(v) == verb))
}

/// A body's local bounds (`min`, `max` in the body frame at `body`) as bounds in the frame turned `frame` (the
/// seat's facing, interaction-object-use.md "Seat frame"): the box around the eight turned corners.
#[must_use]
pub fn bounds_in(min: glam::Vec3, max: glam::Vec3, body: glam::Quat, frame: glam::Quat) -> Bounds {
    let turn = frame.inverse() * body;
    let mut lo = glam::Vec3::splat(f32::INFINITY);
    let mut hi = glam::Vec3::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let c = glam::Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        );
        let p = turn * c;
        lo = lo.min(p);
        hi = hi.max(p);
    }
    Bounds { min: lo, max: hi }
}

/// The index frame of a world pose: f32 metres, no scale (`InteractionFrames`' space).
#[must_use]
pub fn frame_of(pose: &WorldTransform) -> Frame {
    Frame { translation: pose.pos.to_f64().as_vec3(), rotation: pose.rotation }
}

/// Unlists `placement` (deactivation). A piece moved and not yet at rest rests where its body stands
/// first (overlay written, unless `discard`: a save load reloads the cells), before the physics hook
/// removes the body, so call it before the inner spawner's `deactivate`.
pub fn leave(world: &mut World, placement: PlacementId, discard: bool) {
    let Some(piece) = world.get_resource_mut::<Furniture>().and_then(|mut f| f.0.remove(&placement)) else { return };
    let (PieceState::Promoted { body } | PieceState::Moving { body, .. } | PieceState::Loose { body, .. }) = piece.state else { return };
    let pose = world.get_resource_mut::<Physics>().and_then(|mut p| {
        let w = p.world_mut(&piece.worldspace)?;
        if let PieceState::Loose { layer, .. } = piece.state {
            w.set_fixed_dynamic(body, false, None);
            w.set_layer(body, layer);
        } else {
            w.set_fixed_kinematic(body, false);
        }
        w.pose(body)
    });
    if discard || !matches!(piece.state, PieceState::Moving { .. } | PieceState::Loose { .. }) {
        return;
    }
    if let (Some(pose), Some(overlay)) = (pose, world.get_resource::<WorldOverlay>()) {
        write_overlay(overlay, &piece, &pose);
        if matches!(piece.state, PieceState::Loose { .. }) {
            crate::home::store(overlay, placement, &pose);
        }
    }
}

fn write_overlay(overlay: &WorldOverlay, piece: &Piece, pose: &WorldTransform) {
    let mut o = overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    o.move_to(&piece.placement, &Location::new(piece.worldspace.clone(), pose.pos), pose.rotation);
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<Furniture>()
        .add_message::<PromoteFurniture>()
        .add_message::<MoveFurniture>()
        .add_message::<LoosenFurniture>()
        .add_message::<FurnitureRested>()
        .add_message::<FurnitureRefused>()
        .add_message::<PromoteToEntity>()
        .configure_sets(
            FixedUpdate,
            (FurnitureSystems::Drive.before(PhysicsSystems::Step), FurnitureSystems::Rest.after(PhysicsSystems::Step)),
        )
        .add_systems(
            FixedUpdate,
            ((bridge, drive, loosen).chain().in_set(FurnitureSystems::Drive), (rest, rest_loose).in_set(FurnitureSystems::Rest)),
        )
        .add_systems(Update, follow.after(PhysicsSystems::Stream))
        .add_observer(unmoved);
}

/// A use that ends between its piece's promotion and the first move (its user was taken from it on that tick) leaves the
/// piece at rest where it always stood: nothing would rest it later, and one that is not at rest cannot be loosened. It did
/// not move, so nothing is recorded or told.
fn unmoved(gone: On<Remove<FurnitureProp>>, props: Query<&FurnitureProp>, mut furniture: ResMut<Furniture>, physics: Option<ResMut<Physics>>) {
    let (Ok(prop), Some(mut physics)) = (props.get(gone.entity), physics) else { return };
    let Some(piece) = furniture.0.get_mut(&prop.placement) else { return };
    let PieceState::Promoted { body } = piece.state else { return };
    if physics.world_mut(&piece.worldspace).is_some_and(|w| w.set_fixed_kinematic(body, false)) {
        piece.state = PieceState::Rested { body };
    }
}

/// Pieces moved by a use: promoted, then moved to the use's prop pose each tick (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn bridge(
    furniture: Res<Furniture>,
    props: Query<(&FurnitureProp, &UseProp)>,
    mut promote: MessageWriter<PromoteFurniture>,
    mut moves: MessageWriter<MoveFurniture>,
) {
    for (prop, now) in &props {
        let Some(piece) = furniture.0.get(&prop.placement) else { continue };
        if piece.state.body().is_none() {
            promote.write(PromoteFurniture { placement: prop.placement });
            continue;
        }
        let pose = prop.pose(&piece.placement.transform, &now.world);
        moves.write(MoveFurniture { placement: prop.placement, pose, keep_claims: prop.keep_claims });
    }
}

/// Promotions, then moves, in arrival order (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn drive(
    mut furniture: ResMut<Furniture>,
    mut promote_in: MessageReader<PromoteFurniture>,
    mut move_in: MessageReader<MoveFurniture>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<ResMut<Physics>>,
    overlay: Option<Res<WorldOverlay>>,
    mut promote_out: MessageWriter<PromoteToEntity>,
    mut refused: MessageWriter<FurnitureRefused>,
) {
    let (Some(streaming), Some(mut physics)) = (streaming, physics) else {
        promote_in.clear();
        move_in.clear();
        return;
    };
    for &PromoteFurniture { placement } in promote_in.read() {
        let Some(piece) = furniture.0.get_mut(&placement) else {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotListed });
            continue;
        };
        if piece.state.body().is_some() {
            continue; // already promoted
        }
        let Some(body) = streaming.body(&piece.worldspace, placement) else {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NoBody });
            continue;
        };
        if !physics.world_mut(&piece.worldspace).is_some_and(|w| w.set_fixed_kinematic(body, true)) {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotStatic });
            continue;
        }
        piece.state = PieceState::Promoted { body };
        promote_out.write(PromoteToEntity { worldspace: piece.worldspace.clone(), cell: piece.cell, placement });
    }
    for &MoveFurniture { placement, pose, keep_claims } in move_in.read() {
        let Some(piece) = furniture.0.get_mut(&placement) else {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotListed });
            continue;
        };
        let Some(body) = piece.state.body() else {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotPromoted });
            continue;
        };
        let Some(world) = physics.world_mut(&piece.worldspace) else { continue };
        if matches!(piece.state, PieceState::Rested { .. }) {
            world.set_fixed_kinematic(body, true);
        }
        if world.set_kinematic_target(body, pose) {
            if let Some(overlay) = overlay.as_deref().filter(|_| !matches!(piece.state, PieceState::Moving { .. }))
                && crate::home::stored(overlay, placement).is_none()
            {
                crate::home::store(overlay, placement, &piece.placement.transform);
            }
            let kept = matches!(piece.state, PieceState::Moving { keep_claims: true, .. });
            piece.state = PieceState::Moving { body, this_tick: true, keep_claims: kept || keep_claims };
        }
    }
}

/// Listed pieces at rest made dynamic (module docs, "Loose").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn loosen(
    mut furniture: ResMut<Furniture>,
    mut asks: MessageReader<LoosenFurniture>,
    data: Option<Res<ObjectUseData>>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<ResMut<Physics>>,
    mut promote_out: MessageWriter<PromoteToEntity>,
    mut refused: MessageWriter<FurnitureRefused>,
) {
    let (Some(streaming), Some(mut physics)) = (streaming, physics) else {
        asks.clear();
        return;
    };
    for &LoosenFurniture { placement } in asks.read() {
        let Some(piece) = furniture.0.get_mut(&placement) else {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotListed });
            continue;
        };
        let body = match piece.state {
            PieceState::Loose { .. } => continue, // already
            PieceState::Rested { body } => Some(body),
            PieceState::Resident => streaming.body(&piece.worldspace, placement),
            PieceState::Promoted { .. } | PieceState::Moving { .. } => {
                refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotStatic });
                continue;
            }
        };
        let Some(body) = body else {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NoBody });
            continue;
        };
        let mass = data.as_deref().and_then(|d| d.table().class(&piece.class)).and_then(|c| c.mass_kg);
        let Some(world) = physics.world_mut(&piece.worldspace) else { continue };
        let layer = world.layer(body).unwrap_or(Layer::STATIC);
        if !world.set_fixed_dynamic(body, true, mass) {
            refused.write(FurnitureRefused { placement, why: FurnitureRefusal::NotStatic });
            continue;
        }
        // The props' layer: a static layer meets no static.
        world.set_layer(body, Layer::PROP);
        if piece.state == PieceState::Resident {
            promote_out.write(PromoteToEntity { worldspace: piece.worldspace.clone(), cell: piece.cell, placement });
        }
        piece.state = PieceState::Loose { body, layer };
    }
}

/// Loose pieces nobody holds that fell asleep rest (module docs, "Loose").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn rest_loose(
    mut furniture: ResMut<Furniture>,
    physics: Option<ResMut<Physics>>,
    overlay: Option<Res<WorldOverlay>>,
    mut index: MessageWriter<IndexChange>,
    mut rested: MessageWriter<FurnitureRested>,
) {
    let Some(mut physics) = physics else { return };
    for (&placement, piece) in &mut furniture.0 {
        let PieceState::Loose { body, layer } = piece.state else { continue };
        let Some(world) = physics.world_mut(&piece.worldspace) else { continue };
        // Held (the carrier's layer) or carried on a hand (kinematic): not at rest.
        let free = matches!(world.kind(body), Some(BodyKind::Dynamic { .. })) && !world.layer(body).is_some_and(|l| l.contains(Layer::HELD));
        if !free || world.is_sleeping(body) != Some(true) {
            continue;
        }
        let Some(pose) = world.pose(body) else { continue };
        world.set_fixed_dynamic(body, false, None);
        world.set_layer(body, layer);
        piece.state = PieceState::Rested { body };
        if let Some(overlay) = overlay.as_deref() {
            write_overlay(overlay, piece, &pose);
            crate::home::store(overlay, placement, &pose);
        }
        piece.placement.transform.pos = pose.pos;
        piece.placement.transform.rotation = pose.rotation;
        index.write(IndexChange::Move { placement, object: frame_of(&pose) });
        rested.write(FurnitureRested { placement, pose });
    }
}

/// Moving pieces with no move this tick rest (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn rest(
    mut furniture: ResMut<Furniture>,
    physics: Option<ResMut<Physics>>,
    overlay: Option<Res<WorldOverlay>>,
    mut frames: ResMut<InteractionFrames>,
    mut index: MessageWriter<IndexChange>,
    mut rested: MessageWriter<FurnitureRested>,
) {
    let Some(mut physics) = physics else { return };
    for (&placement, piece) in &mut furniture.0 {
        let PieceState::Moving { body, this_tick, keep_claims } = piece.state else { continue };
        if this_tick {
            piece.state = PieceState::Moving { body, this_tick: false, keep_claims };
            continue;
        }
        let Some(world) = physics.world_mut(&piece.worldspace) else { continue };
        let Some(pose) = world.pose(body) else { continue };
        world.set_fixed_kinematic(body, false);
        piece.state = PieceState::Rested { body };
        if let Some(overlay) = overlay.as_deref() {
            write_overlay(overlay, piece, &pose);
        }
        piece.placement.transform.pos = pose.pos;
        piece.placement.transform.rotation = pose.rotation;
        if keep_claims {
            frames.reanchor(placement, frame_of(&pose));
        }
        index.write(IndexChange::Move { placement, object: frame_of(&pose) });
        rested.write(FurnitureRested { placement, pose });
    }
}

/// Promoted pieces' pivots follow their bodies (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(
    furniture: Res<Furniture>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<Res<Physics>>,
    time: Option<Res<Time<Fixed>>>,
    mut pivots: Query<(&FurniturePivot, &mut Transform)>,
) {
    let (Some(streaming), Some(physics)) = (streaming, physics) else { return };
    if furniture.0.values().all(|p| p.state == PieceState::Resident) {
        return;
    }
    let alpha = time.map_or(1.0, |t| t.overstep_fraction());
    for (pivot, mut t) in &mut pivots {
        if furniture.0.get(&pivot.id).is_none_or(|p| p.state == PieceState::Resident) {
            continue;
        }
        let Some(body) = streaming.body(&pivot.worldspace, pivot.id) else { continue };
        let Some(pose) = physics.world(&pivot.worldspace).and_then(|w| w.pose_at(body, alpha)) else { continue };
        let translation = pivot.origin.delta_f32(pose.pos);
        if t.translation != translation || t.rotation != pose.rotation {
            t.translation = translation;
            t.rotation = pose.rotation;
        }
    }
}
