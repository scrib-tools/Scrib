//! The host side of the overlay's reset (world-reactions.md "Reset and persistence (IN15)", `IN15b`):
//! [`OverlayReset`] carries the game clock, the windows and the place-kind seam. While it exists,
//! change sites stamp their overlay changes ([`OverlayReset::stamp`]) and each cell that becomes
//! resident (its `Unloaded` → first level load) is reconciled before its content is read, so an
//! expired change is undone out of view and never in front of the player. Without it nothing is
//! stamped or reset (a host with no game clock keeps every change, as before IN15).

use std::sync::{Arc, PoisonError};

use bevy_ecs::{resource::Resource, world::World};
use glam::IVec3;
use sf_world::{Delta, PlaceKind, PlacementId, PlacementOverlay, ResetClass, ResetRules, WorldspaceId};

use crate::WorldOverlay;

/// The kind of place a cell is (settled, wild, pinned): the game's rule (named towns, owned
/// interiors, player homes). Unset: every cell is wild.
pub type PlaceKindOf = Arc<dyn Fn(&WorldspaceId, IVec3) -> PlaceKind + Send + Sync>;

/// The clock and windows the overlay's deltas reset by (module docs). The host keeps `now_ms`
/// current from its game clock and fills `rules` from the `world.reset.*` tunables.
#[derive(Resource, Clone, Default)]
pub struct OverlayReset {
    /// Game milliseconds since the world's epoch (the host's game clock), what stamps record.
    pub now_ms: u64,
    pub rules: ResetRules,
    pub place: Option<PlaceKindOf>,
}

impl std::fmt::Debug for OverlayReset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayReset").field("now_ms", &self.now_ms).field("rules", &self.rules).field("place", &self.place.is_some()).finish()
    }
}

impl OverlayReset {
    /// Stamps `id`'s change as `class`, now.
    pub fn stamp(&self, overlay: &mut PlacementOverlay, id: PlacementId, class: ResetClass) {
        overlay.mark_change(id, class, self.now_ms);
    }

    /// [`Self::stamp`] through the world's resources; nothing without an [`OverlayReset`] or a
    /// [`WorldOverlay`].
    pub fn stamp_in(world: &World, id: PlacementId, class: ResetClass) {
        let (Some(reset), Some(overlay)) = (world.get_resource::<Self>(), world.get_resource::<WorldOverlay>()) else { return };
        reset.stamp(&mut overlay.0.write().unwrap_or_else(PoisonError::into_inner), id, class);
    }

    /// The kind of place `cell` of `worldspace` is.
    #[must_use]
    pub fn place_of(&self, worldspace: &WorldspaceId, cell: IVec3) -> PlaceKind {
        self.place.as_ref().map_or(PlaceKind::Wild, |p| p(worldspace, cell))
    }

    /// What one cell's reconcile needs, taken on the main thread for the fetch task: the instant
    /// and the cell's windows (a delta's class decides; the place is the cell's).
    #[must_use]
    pub fn for_cell(&self, worldspace: &WorldspaceId, cell: IVec3) -> CellReset {
        CellReset { now_ms: self.now_ms, place: self.place_of(worldspace, cell), rules: self.rules.clone() }
    }
}

/// One cell's reconcile inputs ([`OverlayReset::for_cell`]).
#[derive(Clone, Debug)]
pub struct CellReset {
    pub now_ms: u64,
    pub place: PlaceKind,
    pub rules: ResetRules,
}

impl CellReset {
    /// A delta's window in this cell.
    #[must_use]
    pub fn window(&self, delta: Delta) -> Option<u64> {
        self.rules.window(delta.class, self.place)
    }
}
