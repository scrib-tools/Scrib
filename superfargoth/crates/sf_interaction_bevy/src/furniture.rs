//! Furniture promotion (`IN6a`, `physics` feature; interaction-carry.md "Furniture is grabbable",
//! "As built (`IN6a`)"): a static furniture placement becomes a kinematic body its owner moves (a
//! chair pulled out by its backrest), its slots follow the body, and the pose it rests at persists.
//!
//! - **Registry** ([`Furniture`]): the game lists each movable piece of its R0 placements (which
//!   ones is the game's data: a bound prop class, or none for a piece only the game moves) with its worldspace, streaming cell and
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
//! - **In a save** ([`persist_moved_furniture`]) and when its cell unloads ([`leave`]) a piece that is not at rest is written
//!   as its rest would: a moving one where it stands, a loose one put down below where it is (`put_down`), standing.
//!
//! - **Handed over** (`Update`, `hand_over`): a moved piece (in use, loose, held or at rest) whose body stands in another
//!   streaming cell than the one listing it becomes that cell's once it is Active (`Streaming::rehome`, as loose items):
//!   its pivot hangs under the new cell, the overlay has it there (a loose one where it lands), and only the new cell's
//!   unload takes it away. Until then it is its old cell's, and leaves with it as above.
//!
//! - **Home** (`crate::home`): a use's first move stores where the piece stood; a loose piece belongs where it rests. A piece without a
//!   prop class (the game moves it, no use does) has none.
//!
//! Without physics resources every system does nothing.

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use glam::{IVec3, Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::object_use::{Bounds, ObjectUse, ObjectUseTable, Then};
use sf_interaction::{Frame, TagId};
use sf_records::RecordId;
use sf_physics_bevy::sf_physics::{BodyId, BodyKind, Layer, PhysicsWorld};
use sf_physics_bevy::{Physics, PhysicsStreaming, PhysicsSystems};
use sf_world::{Level, Location, Placement, PlacementId, PlacementOverlay, WorldspaceId};
use sf_world_bevy::{PromoteToEntity, Streaming, WorldOverlay};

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
    /// The streaming cell whose Active list holds it (what `PromoteToEntity` names), wherever it was carried (`hand_over`).
    pub cell: IVec3,
    /// The placement, at its last rest pose.
    pub placement: Placement,
    /// Its prop class (the game's binding): the uses that move it. `None`: only the game's own moves do, and it has no home.
    pub class: Option<RecordId>,
    pub state: PieceState,
    /// A loose piece's pose when a placement last left, and where it lands from there ([`leave`]).
    lands: Option<(WorldTransform, WorldTransform)>,
}

/// The movable furniture of the resident cells (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct Furniture {
    pieces: BTreeMap<PlacementId, Piece>,
    /// Those in [`PieceState::Loose`]: all that [`leave`] looks at for every placement that unloads.
    loose: BTreeSet<PlacementId>,
}

impl Furniture {
    /// Lists a resident piece (activation); a piece listed again starts over as resident.
    pub fn list(&mut self, worldspace: &WorldspaceId, cell: IVec3, placement: Placement, class: Option<RecordId>) {
        let piece = Piece { worldspace: worldspace.clone(), cell, placement, class, state: PieceState::Resident, lands: None };
        self.loose.remove(&piece.placement.id);
        self.pieces.insert(piece.placement.id, piece);
    }

    #[must_use]
    pub fn get(&self, placement: PlacementId) -> Option<&Piece> {
        self.pieces.get(&placement)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    fn remove(&mut self, placement: PlacementId) -> Option<Piece> {
        self.loose.remove(&placement);
        self.pieces.remove(&placement)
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
pub fn bounds_in(min: Vec3, max: Vec3, body: Quat, frame: Quat) -> Bounds {
    let turn = frame.inverse() * body;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let c = Vec3::new(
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

/// Unlists `placement` (deactivation). A piece moved and not yet at rest rests first, where its body stands or, loose,
/// where it is put down (overlay written, unless `discard`: a save load reloads the cells), before the physics hook
/// removes the body, so call it before the inner spawner's `deactivate`, for every placement: a cell's floor may leave
/// before the piece over it, so where a loose piece lands is found before anything leaves.
pub fn leave(world: &mut World, placement: PlacementId, discard: bool) {
    if !discard && world.get_resource::<Furniture>().is_some_and(|f| !f.loose.is_empty()) {
        world.resource_scope(|world, mut furniture: Mut<Furniture>| {
            if let Some(mut physics) = world.get_resource_mut::<Physics>() {
                note_landings(&mut furniture, &mut physics);
            }
        });
    }
    let Some(piece) = world.get_resource_mut::<Furniture>().and_then(|mut f| f.remove(placement)) else { return };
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
    if discard {
        return;
    }
    let pose = match piece.state {
        PieceState::Moving { .. } => pose,
        PieceState::Loose { .. } => piece.lands.map(|(_, lands)| lands),
        _ => return,
    };
    if let (Some(pose), Some(overlay)) = (pose, world.get_resource::<WorldOverlay>()) {
        write_rest(&mut overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner), &piece, &pose);
    }
}

/// Where each loose piece lands from where it is.
fn note_landings(furniture: &mut Furniture, physics: &mut Physics) {
    for id in &furniture.loose {
        if let Some(piece) = furniture.pieces.get_mut(id) {
            note_landing(piece, physics);
        }
    }
}

/// Where the loose `piece` lands from where it is, unless that is known from there.
fn note_landing(piece: &mut Piece, physics: &mut Physics) {
    let PieceState::Loose { body, .. } = piece.state else { return };
    let Some(w) = physics.world_mut(&piece.worldspace) else { return };
    let Some(pose) = w.pose(body).filter(|pose| piece.lands.is_none_or(|(from, _)| from != *pose)) else { return };
    w.refresh_queries();
    piece.lands = put_down(w, body, piece.placement.transform.rotation).map(|lands| (pose, lands));
}

/// Where the loose piece `body`, which last stood turned `stood`, is put down: upright as it stood (a view that looks up
/// or down tilts what it carries, and a static piece does not right itself), facing as it does now, on what is below it
/// as a save puts an item (`stream::put_down`); nothing below: in place.
fn put_down(world: &PhysicsWorld, body: BodyId, stood: Quat) -> Option<WorldTransform> {
    let pose = world.pose(body)?;
    let turn = pose.rotation * stood.inverse();
    let yaw = Quat::from_xyzw(0.0, turn.y, 0.0, turn.w);
    let yaw = if yaw.length_squared() > f32::EPSILON { yaw.normalize() } else { Quat::IDENTITY };
    let rotation = (yaw * stood).normalize();
    // Raised by what standing it up lowers its bottom, or it starts in the floor it lies on.
    let (min, max) = world.local_bounds(body)?;
    let bottom = |r| bounds_in(min, max, r, Quat::IDENTITY).min.y;
    let up = (bottom(pose.rotation) - bottom(rotation)).max(0.0);
    let from = WorldTransform { pos: pose.pos.offset(Vec3::Y * up), rotation, ..pose };
    Some(sf_physics_bevy::stream::put_down(world, body, from).unwrap_or(from))
}

/// Saving: writes every piece that moved and is not at rest into `overlay` (a copy of the live one, for the snapshot) as
/// its rest would (module docs, "In a save"). Nothing live changes.
pub fn persist_moved_furniture(world: &World, overlay: &mut PlacementOverlay) {
    let (Some(furniture), Some(physics)) = (world.get_resource::<Furniture>(), world.get_resource::<Physics>()) else { return };
    for piece in furniture.pieces.values() {
        let Some(w) = physics.world(&piece.worldspace).filter(|_| !overlay.is_removed(piece.placement.id)) else { continue };
        let pose = match piece.state {
            PieceState::Moving { body, .. } => w.pose(body),
            PieceState::Loose { body, .. } => put_down(w, body, piece.placement.transform.rotation),
            _ => None,
        };
        if let Some(pose) = pose {
            write_rest(overlay, piece, &pose);
        }
    }
}

/// `piece` rests at `pose`; a loose one belongs there from now on (module docs, "Home").
fn write_rest(overlay: &mut PlacementOverlay, piece: &Piece, pose: &WorldTransform) {
    overlay.move_to(&piece.placement, &Location::new(piece.worldspace.clone(), pose.pos), pose.rotation);
    if piece.class.is_some() && matches!(piece.state, PieceState::Loose { .. }) {
        crate::home::store_in(overlay, piece.placement.id, pose);
    }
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
            (
                (bridge, drive, loosen).chain().in_set(FurnitureSystems::Drive).run_if(any_ask),
                (rest, rest_loose).in_set(FurnitureSystems::Rest).run_if(any_moved),
            ),
        )
        .add_systems(Update, (hand_over, follow).chain().after(PhysicsSystems::Stream).run_if(any_moved))
        .add_observer(unmoved);
}

/// Run condition: a use moves a piece, or somebody asks for one.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn any_ask(
    props: Query<(), (With<FurnitureProp>, With<UseProp>)>,
    mut promote: MessageReader<PromoteFurniture>,
    mut moves: MessageReader<MoveFurniture>,
    mut loosen: MessageReader<LoosenFurniture>,
) -> bool {
    // All three are read, so that none asks twice.
    let asked = promote.read().count() + moves.read().count() + loosen.read().count();
    asked > 0 || !props.is_empty()
}

/// Run condition: a piece does not stand where its cell put it.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn any_moved(furniture: Res<Furniture>) -> bool {
    furniture.pieces.values().any(|p| p.state != PieceState::Resident)
}

/// A use that ends between its piece's promotion and the first move (its user was taken from it on that tick) leaves the
/// piece at rest where it always stood: nothing would rest it later, and one that is not at rest cannot be loosened. It did
/// not move, so nothing is recorded or told.
fn unmoved(gone: On<Remove<FurnitureProp>>, props: Query<&FurnitureProp>, mut furniture: ResMut<Furniture>, physics: Option<ResMut<Physics>>) {
    let (Ok(prop), Some(mut physics)) = (props.get(gone.entity), physics) else { return };
    let Some(piece) = furniture.pieces.get_mut(&prop.placement) else { return };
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
        let Some(piece) = furniture.pieces.get(&prop.placement) else { continue };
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
        let Some(piece) = furniture.pieces.get_mut(&placement) else {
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
        let Some(piece) = furniture.pieces.get_mut(&placement) else {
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
            if let Some(overlay) = overlay.as_deref().filter(|_| piece.class.is_some() && !matches!(piece.state, PieceState::Moving { .. }))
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
        let Some(piece) = furniture.pieces.get_mut(&placement) else {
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
        let mass = data.as_deref().and_then(|d| d.table().class(piece.class.as_ref()?)).and_then(|c| c.mass_kg);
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
        furniture.loose.insert(placement);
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
    let furniture = &mut *furniture;
    for (&placement, piece) in &mut furniture.pieces {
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
        furniture.loose.remove(&placement);
        if let Some(overlay) = overlay.as_deref() {
            write_rest(&mut overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner), piece, &pose);
        }
        piece.state = PieceState::Rested { body };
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
    for (&placement, piece) in &mut furniture.pieces {
        let PieceState::Moving { body, this_tick, keep_claims } = piece.state else { continue };
        if this_tick {
            piece.state = PieceState::Moving { body, this_tick: false, keep_claims };
            continue;
        }
        let Some(world) = physics.world_mut(&piece.worldspace) else { continue };
        let Some(pose) = world.pose(body) else { continue };
        world.set_fixed_kinematic(body, false);
        if let Some(overlay) = overlay.as_deref() {
            write_rest(&mut overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner), piece, &pose);
        }
        piece.state = PieceState::Rested { body };
        piece.placement.transform.pos = pose.pos;
        piece.placement.transform.rotation = pose.rotation;
        if keep_claims {
            frames.reanchor(placement, frame_of(&pose));
        }
        index.write(IndexChange::Move { placement, object: frame_of(&pose) });
        rested.write(FurnitureRested { placement, pose });
    }
}

/// Moved pieces whose body stands in another Active cell than the one listing them become that cell's (module docs,
/// "Handed over"). A refusal (a stage of either cell runs, its visuals are still on their way) changes nothing: the next
/// frame asks again.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hand_over(
    mut furniture: ResMut<Furniture>,
    streaming: Option<ResMut<Streaming>>,
    physics: Option<ResMut<Physics>>,
    overlay: Option<Res<WorldOverlay>>,
    pivots: Query<(Entity, &FurniturePivot, &Transform)>,
    mut commands: Commands,
) {
    let (Some(mut streaming), Some(mut physics), Some(overlay)) = (streaming, physics, overlay) else { return };
    for (&placement, piece) in &mut furniture.pieces {
        let (PieceState::Moving { body, .. } | PieceState::Rested { body } | PieceState::Loose { body, .. }) = piece.state else { continue };
        let Some(pose) = physics.world(&piece.worldspace).and_then(|w| w.pose(body)) else { continue };
        let scheduler = streaming.scheduler();
        let Some(to) = scheduler.directory(&piece.worldspace).map(|d| d.partition.cell_of(pose.pos)) else { continue };
        // Only an Active cell has the ground it lands on, and would let it go again.
        if to == piece.cell || scheduler.level(&piece.worldspace, to) != Level::Active {
            continue;
        }
        let mut overlay = overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        if overlay.is_removed(placement) {
            continue;
        }
        let Some(home) = streaming.rehome(&piece.worldspace, placement, piece.cell, to) else { continue };
        piece.cell = to;
        note_landing(piece, &mut physics);
        let rests = if matches!(piece.state, PieceState::Loose { .. }) { piece.lands.map_or(pose, |(_, lands)| lands) } else { pose };
        write_rest(&mut overlay, piece, &rests);
        for (entity, pivot, at) in pivots.iter().filter(|(_, p, _)| p.id == placement && p.worldspace == piece.worldspace) {
            let local = Transform { translation: home.local(pivot.origin.offset(at.translation)), ..*at };
            commands.entity(entity).try_insert((ChildOf(home.parent), local, FurniturePivot { origin: home.origin, ..pivot.clone() }));
        }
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
    let alpha = time.map_or(1.0, |t| t.overstep_fraction());
    for (pivot, mut t) in &mut pivots {
        if furniture.pieces.get(&pivot.id).is_none_or(|p| p.state == PieceState::Resident) {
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
