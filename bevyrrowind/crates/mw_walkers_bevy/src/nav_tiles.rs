//! The walking tiles this game's bake left out, built during play (nav.md "Runtime rebuild", `NV10c`): [`GameTiles`] is the
//! ring's [`LiveTiles`] over a finished bake ([`mw_bake::nav::live`]).
//!
//! The builder reads one file per worldspace, so it is opened with the first tile that is really missing: a run over a
//! complete bake never opens it, although its ring asks about every place outside each room ([`GameTiles::exists`]).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use mw_bake::nav::live::{CannotBuild, LIVE_DIR, SpaceFacts, can_build, space_of, tile_builder};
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
    builder: OnceLock<Result<TileBuilder, String>>,
}

impl GameTiles {
    /// Over the bake `products` in `bake`, for a ring that asks for the tiles of the agents `now`. Reads one small file.
    ///
    /// # Errors
    /// [`CannotBuild`]: this bake's missing tiles can't be built.
    pub fn new(products: Arc<Manifest>, bake: Store, now: &[BuildConfig]) -> Result<Self, CannotBuild> {
        let classes = can_build(&products, &bake, now)?;
        Ok(Self { products, bake, classes, spaces: Mutex::default(), builder: OnceLock::new() })
    }

    fn space(&self, ws: &WorldspaceId) -> Result<Option<SpaceFacts>, CannotBuild> {
        if let Some(known) = self.spaces.lock().unwrap_or_else(PoisonError::into_inner).get(ws) {
            return Ok(*known);
        }
        // Read outside the lock; two askers at once read the same.
        let space = space_of(&self.products, &self.bake, ws)?;
        self.spaces.lock().unwrap_or_else(PoisonError::into_inner).insert(ws.clone(), space);
        Ok(space)
    }

    fn open(&self) -> Result<TileBuilder, String> {
        let folder = self.bake.root().join(LIVE_DIR);
        let live = Store::open(&folder).map_err(|e| format!("no store for them in {}: {e}", folder.display()))?;
        tile_builder(self.products.clone(), self.bake.clone(), live).map_err(|e| e.to_string())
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
            // Said once, by `make`: opening the builder meets the same damage.
            Err(_) => true,
        }
    }

    fn make(&self, key: &TileKey) -> Result<MadeTile, NoTile> {
        match self.builder.get_or_init(|| self.open()) {
            Ok(builder) => make_tile(builder, key),
            Err(why) => Err(NoTile::Never(why.clone())),
        }
    }
}
