//! What this game says of the things that are shot ([`ShotItems`], the seam of `sf_shots_bevy`): ammunition and thrown weapons, which
//! lie in the world as any loose item does and are taken by the normal prompt.
//!
//! - **The piece** is the one that was shot: its condition, charge and other properties lie with it ([`LooseItem`](mw_interaction::LooseItem)).
//!   It is nobody's.
//! - **Shot** ([`shoot`]): [`crate::shot`].
//! - **Drawn** as the model of its own record, the one that lies in the world. Every model the importer reads faces the content's +Y
//!   (north), the engine's -Z, so it flies without a turn of its own: `OpenMW` (ca5e2576) flies ammunition and bolts along
//!   `orient * (0, 1, 0)` and hangs the model under that same `orient` (`apps/openmw/mwworld/projectilemanager.cpp:433-449`
//!   `launchProjectile`, 270-288 `createModel`).
//! - **Missed**: the spill's own question ([`missed`]).
//! - **Kept** by the body that took it: [`crate::shot_body`].

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_combat_bevy::ShotReleased;
use sf_combat_bevy::lodge::ShotTaken;
use sf_coords::WorldTransform;
use sf_records::RecordId;
use sf_rpg::{ActorKey, Attrs};
use sf_shots_bevy::flight::Loosed;
use sf_shots_bevy::{ItemsShot, SfShotsPlugin, ShotItems};
use sf_vfs::VfsPath;
use sf_world::{Placement, PlacementId, PlacementOverlay, WorldspaceId};

use crate::breakable::{lay_loose, loose_of, missed, remove_broken, spawn_live};
use crate::inventory::ItemRecords;
use crate::shot::shoot;

/// The overlay owner of a shot's mark: its number, `u64` LE, one more than the highest in the world.
// content: code (save format word)
pub(crate) const MARK: &str = "mw.shot";

/// Registers what shots leave ([`crate::shot::add`] calls it).
pub(crate) fn add(app: &mut App) {
    app.insert_resource(ItemsShot(Arc::new(Ammunition))).add_plugins(SfShotsPlugin);
    crate::shot_body::add(app);
}

struct Ammunition;

impl ShotItems for Ammunition {
    fn shoot(&self, world: &mut World, released: &ShotReleased) -> Result<Loosed, &'static str> {
        shoot(world, released)
    }

    fn model(&self, world: &World, item: &RecordId) -> Option<String> {
        let db = world.get_resource::<LiveRecords>().map(|l| &*l.0).or_else(|| Some(&*world.get_resource::<ItemRecords>()?.0))?;
        crate::item_pictures::model(db, item)
    }

    fn body_model(&self, world: &World, item: &RecordId) -> Option<String> {
        let db = &world.get_resource::<ItemRecords>()?.0;
        Some(VfsPath::new(&mw_world::source::resolve_base(db, item.as_str())?.model?).ok()?.as_str().to_owned())
    }

    fn missed(&self, world: &World, item: &RecordId, piece: &Attrs) -> bool {
        world.get_resource::<ItemRecords>().is_some_and(|r| missed(world, &r.0, item, piece))
    }

    fn lay(&self, world: &World, overlay: &mut PlacementOverlay, worldspace: &WorldspaceId, item: &RecordId, piece: &Attrs, transform: WorldTransform) -> Option<Placement> {
        lay_loose(overlay, &world.get_resource::<ItemRecords>()?.0, worldspace, item, &loose_of(piece, 1)?, transform)
    }

    fn show(&self, world: &mut World, worldspace: &WorldspaceId, placement: Placement) {
        spawn_live(world, worldspace, vec![placement]);
    }

    fn remove(&self, world: &mut World, id: PlacementId) {
        remove_broken(world, id);
    }

    fn keep(&self, world: &mut World, taken: &ShotTaken, item: &RecordId, piece: &Attrs) -> Option<ActorKey> {
        crate::shot_body::keep(world, taken, item, piece)
    }

    fn mark(&self) -> &'static str {
        MARK
    }
}

#[cfg(test)]
#[path = "shot_stick_tests.rs"]
mod tests;
