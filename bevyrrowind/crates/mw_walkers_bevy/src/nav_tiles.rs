//! The walking tiles this game's bake left out, built during play (nav.md "Runtime rebuild", `NV10c`): [`GameTiles`] is the
//! ring's [`LiveTiles`] over a finished bake ([`mw_bake::nav::live`]).
//!
//! The builder reads one file per worldspace, so it is opened with the first tile that is really missing: a run over a
//! complete bake never opens it, although its ring asks about every place outside each room ([`GameTiles::exists`]). A disk
//! that doesn't answer is asked again ([`NoTile::Later`]); a damaged worldspace loses its own tiles only.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bevy_log::warn;
use mw_bake::nav::live::{CannotBuild, LIVE_DIR, SpaceFacts, can_build, other_tiles, space_of, tile_builder};
use sf_bake::{Manifest, Store};
use sf_nav::{BuildConfig, TileKey};
use sf_nav_bake::{TileBuilder, region_has_tile};
use sf_nav_bevy::rebuild::{LiveTiles, MadeTile, NoTile, make_tile};
use sf_world::WorldspaceId;

/// Builds what `products` lacks into a store of its own under the bake's.
pub struct GameTiles {
    products: Arc<Manifest>,
    bake: Store,
    /// The walking agents as the bake has them: another one has no tiles to build.
    classes: Vec<BuildConfig>,
    /// Worldspaces asked about so far; `None` has no navmesh.
    spaces: Mutex<BTreeMap<WorldspaceId, Option<SpaceFacts>>>,
    /// Opened, or refused for good.
    builder: OnceLock<Result<TileBuilder, String>>,
    /// Held while one opens it.
    opening: Mutex<()>,
}

impl GameTiles {
    /// Over the bake `products` in `bake`, for a ring that asks for the tiles of the agents `now`. Reads one small file.
    ///
    /// # Errors
    /// [`CannotBuild`]: this bake's missing tiles can't be built.
    pub fn new(products: Arc<Manifest>, bake: Store, now: &[BuildConfig]) -> Result<Self, CannotBuild> {
        let classes = match can_build(&products, &bake) {
            Ok(baked) => baked.into_iter().filter(|c| now.iter().any(|n| n.class.id == c.class.id)).collect(),
            // Taken for the bake's until the builder opens and compares them.
            Err(why) if why.passes() => now.to_vec(),
            Err(why) => return Err(why),
        };
        Ok(Self { products, bake, classes, spaces: Mutex::default(), builder: OnceLock::new(), opening: Mutex::default() })
    }

    /// What the bake says of `ws`. A damaged one is said once and has no navmesh from then on.
    fn space(&self, ws: &WorldspaceId) -> Result<Option<SpaceFacts>, CannotBuild> {
        if let Some(known) = self.spaces.lock().unwrap_or_else(PoisonError::into_inner).get(ws) {
            return Ok(*known);
        }
        // Read outside the lock; two askers at once read the same.
        let (space, damage) = match space_of(&self.products, &self.bake, ws) {
            Ok(space) => (space, None),
            Err(why @ CannotBuild::Damaged { .. }) => (None, Some(why)),
            Err(why) => return Err(why),
        };
        let before = self.spaces.lock().unwrap_or_else(PoisonError::into_inner).insert(ws.clone(), space);
        if let Some(why) = damage.filter(|_| before.is_none()) {
            warn!("nav: missing navmesh tiles of {} stay missing this run: {why}", ws.as_str());
        }
        Ok(space)
    }

    /// The builder, opened with the first call. A fault that may pass is no answer for good.
    fn builder(&self) -> Result<&TileBuilder, NoTile> {
        if self.builder.get().is_none() {
            let _one = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
            if self.builder.get().is_none() {
                let folder = self.bake.root().join(LIVE_DIR);
                let live = Store::open(&folder).map_err(|e| NoTile::Later(format!("no store for them in {}: {e}", folder.display())))?;
                let opened = match tile_builder(self.products.clone(), self.bake.clone(), live) {
                    Err(why) if why.passes() => return Err(NoTile::Later(why.to_string())),
                    opened => opened.map_err(|e| e.to_string()).and_then(|b| match other_tiles(&self.products, &self.bake, &self.classes).first() {
                        Some(other) => Err(other.to_string()),
                        None => Ok(b),
                    }),
                };
                let _ = self.builder.set(opened);
            }
        }
        match self.builder.get() {
            Some(Ok(builder)) => Ok(builder),
            Some(Err(why)) => Err(NoTile::Never(why.clone())),
            None => Err(NoTile::Later("the builder is not open".into())),
        }
    }

    /// Whether the builder was opened, well or not.
    #[cfg(test)]
    pub fn opened(&self) -> bool {
        self.builder.get().is_some()
    }
}

impl LiveTiles for GameTiles {
    fn exists(&self, key: &TileKey) -> bool {
        let Some(class) = self.classes.iter().find(|c| c.class.id == key.class) else {
            return false;
        };
        match self.space(&key.ws) {
            Ok(space) => space.is_some_and(|s| {
                let region = s.region();
                region.region == key.region && region_has_tile(&region, class, key.x, key.z)
            }),
            // `make` finds out, on a thread that may wait.
            Err(_) => true,
        }
    }

    fn make(&self, key: &TileKey) -> Result<MadeTile, NoTile> {
        match self.space(&key.ws) {
            Ok(None) => Err(NoTile::Nowhere),
            // Opening the builder reads the same file, so it says what is wrong.
            Ok(Some(_)) | Err(_) => make_tile(self.builder()?, key),
        }
    }
}
