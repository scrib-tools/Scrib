//! One tile at a time, while the game runs (nav.md "Runtime rebuild", NV10c): [`TileBuilder`]
//! runs the bake's own `nav.tiles` step over a finished bake and keeps the tiles in a store of
//! its own, so a tile built here is the bake's, byte for byte.

use std::sync::Arc;

use sf_bake::{BakeError, Baker, Digest, Manifest, Outcome, ProductKey, Store};
use sf_nav::TileKey;

use crate::{NavBake, TILES, tile_subject};

/// What is known of a tile ([`TileBuilder::status`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileStatus {
    /// No region of the worldspace covers it, or its class has no navmesh: nothing to build.
    Nowhere,
    /// It exists and is in neither store, or what it was made from has changed since.
    Unbuilt,
    /// Built, and nothing in it can be walked on.
    Empty,
    /// Built, with polygons.
    Ready,
}

/// A tile from [`TileBuilder::tile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltTile {
    /// The `nav.tiles` product ([`sf_nav::BakedTile::decode`]); none for a tile without polygons.
    pub bytes: Vec<u8>,
    pub digest: Digest,
    /// Whether it was built now; false when a store had it.
    pub built: bool,
}

/// Builds single tiles of a finished bake. `Send + Sync`; every method works on the calling
/// thread alone, never waits on another caller and enters no thread pool. Two callers asking for
/// the same tile at once may both build it, with the same result.
///
/// Slow: [`Self::tile`] reads files and builds (tens of milliseconds, a dense tile far more), and
/// [`Self::status`] checks everything the tile was made from. Both belong on a worker.
pub struct TileBuilder {
    baker: Baker,
    bake: NavBake,
    finished: (Arc<Manifest>, Store),
}

impl TileBuilder {
    /// `baker` writes to the live store and has the products that `bake`'s source reads pinned
    /// ([`Baker::pin`]) to the `finished` bake: its manifest and store. That bake's own tiles are
    /// answered from it.
    pub fn new(mut baker: Baker, bake: NavBake, finished: (Arc<Manifest>, Store)) -> Self {
        bake.register(&mut baker);
        Self { baker, bake, finished }
    }

    /// The bake being run: which tiles there are ([`NavBake::tile_keys`], [`NavBake::has_tile`]).
    pub fn bake(&self) -> &NavBake {
        &self.bake
    }

    /// What is known of the tile, building nothing.
    pub fn status(&self, key: &TileKey) -> TileStatus {
        if !self.bake.has_tile(key) {
            return TileStatus::Nowhere;
        }
        let product = product_key(key);
        let finished = self.finished.0.products.get(&product).copied();
        match finished.or_else(|| self.baker.cached(&product)) {
            None => TileStatus::Unbuilt,
            Some(digest) if digest == Digest::of(&[]) => TileStatus::Empty,
            Some(_) => TileStatus::Ready,
        }
    }

    /// The tile: the finished bake's, the live store's, or built now and in the live store when
    /// this returns (atomically: a process that dies in the middle leaves no half tile). A tile
    /// that is [`TileStatus::Nowhere`] is an error.
    pub fn tile(&self, key: &TileKey) -> Result<BuiltTile, BakeError> {
        let product = product_key(key);
        if !self.bake.has_tile(key) {
            return Err(BakeError::step(&product, "no such tile: outside every region, or an unknown class"));
        }
        let (products, store) = &self.finished;
        if let Some(&digest) = products.products.get(&product) {
            return Ok(BuiltTile { bytes: store.get(&digest)?, digest, built: false });
        }
        let (digest, outcome) = self.made(&product)?;
        if let Ok(bytes) = self.kept(&digest) {
            return Ok(BuiltTile { bytes, digest, built: outcome == Outcome::Built });
        }
        // The live store's file of it is broken, and would be at every later run: made once more.
        self.baker.store().discard(&digest)?;
        self.baker.forget(&product);
        let (digest, outcome) = self.made(&product)?;
        Ok(BuiltTile { bytes: self.kept(&digest)?, digest, built: outcome == Outcome::Built })
    }

    fn made(&self, product: &ProductKey) -> Result<(Digest, Outcome), BakeError> {
        let made = self.baker.product_inline(product);
        if made.as_ref().is_err_and(|e| !e.is_failure()) {
            // The disk, not the tile: the next request tries again.
            self.baker.forget(product);
        }
        made
    }

    /// The live store's bytes, if they are what they were.
    fn kept(&self, digest: &Digest) -> std::io::Result<Vec<u8>> {
        let bytes = self.baker.store().get(digest)?;
        if Digest::of(&bytes) == *digest { Ok(bytes) } else { Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "changed on the disk")) }
    }
}

fn product_key(key: &TileKey) -> ProductKey {
    ProductKey::new(TILES, tile_subject(key))
}
