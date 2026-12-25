//! [`TileBuilder`] over a made-up bake: a row of slabs, each a product of the bake, and tiles over them.

use std::sync::Arc;

use glam::Vec2;
use sf_bake::{BakeError, Baker, Manifest, NoInputs, ProductKey, RunCx, Step, Store};
use sf_coords::WorldPos;
use sf_nav::{AgentClass, AgentClassId, NavLinks, TileKey};
use sf_nav_recast::{BAKE_TAG, RecastBackend, RecastConfig};
use sf_world::WorldspaceId;

use crate::tests::{HUMANOID, areas, classes, push_quad};
use crate::{
    NavBake, NavBakeConfig, NavGeometrySource, NavRegion, NavTileBounds, NavTileSource, TILES,
    TileBuilder, TileStatus,
};

const SLAB: &str = "made.slab";
/// Tiles along X; the last ones have no slab.
const TILES_X: i32 = 4;

/// How high slab `x` lies, `None` where there is none.
struct Slabs(Vec<f32>);

impl Step for Slabs {
    fn id(&self) -> &'static str {
        SLAB
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut sf_bake::PlanCx) -> Result<(), BakeError> {
        cx.param("height", self.bytes(subject));
        Ok(())
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        Ok(self.bytes(subject))
    }
}

impl Slabs {
    fn bytes(&self, subject: &str) -> Vec<u8> {
        postcard::to_stdvec(&self.0.get(subject.parse::<usize>().unwrap())).unwrap()
    }
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test/slabs")
}

struct Source;

fn tile_size() -> f32 {
    classes(0.3, 32)[0].tile_size()
}

impl NavGeometrySource for Source {
    #[allow(clippy::cast_precision_loss, reason = "a few tiles")]
    fn regions(&self, at: &WorldspaceId) -> Vec<NavRegion> {
        let max = Vec2::new(TILES_X as f32, 1.0) * tile_size();
        let region = NavRegion { region: 0, origin: WorldPos::ORIGIN, min: Vec2::ZERO, max };
        if *at == ws() { vec![region] } else { Vec::new() }
    }

    #[allow(clippy::cast_precision_loss, reason = "a few tiles")]
    fn tile_input(
        &self,
        cx: &mut RunCx<'_>,
        _: &WorldspaceId,
        _: &AgentClass,
        b: &NavTileBounds,
    ) -> Result<NavTileSource, BakeError> {
        let mut src = NavTileSource::default();
        for x in (b.tile_x - 1..=b.tile_x + 1).filter(|x| (0..TILES_X).contains(x)) {
            let height: Option<f32> = postcard::from_bytes(&cx.product(SLAB, &x.to_string())?).unwrap();
            if let Some(y) = height {
                let lo = Vec2::new(x as f32, 0.0) * tile_size();
                push_quad(&mut src.input, lo, lo + tile_size(), y);
            }
        }
        Ok(src)
    }

    fn links(&self, _: &mut RunCx<'_>, _: &WorldspaceId) -> Result<NavLinks, BakeError> {
        Ok(NavLinks::default())
    }
}

fn nav() -> NavBake {
    let classes = classes(0.3, 32)[..1].to_vec();
    let backend = RecastBackend::new(RecastConfig::new(classes.clone())).unwrap();
    let cfg = NavBakeConfig { classes, areas: areas(), backend_tag: BAKE_TAG.into() };
    NavBake::new(Arc::new(Source), Arc::new(backend), cfg).unwrap()
}

fn key(x: i32) -> TileKey {
    TileKey { ws: ws(), class: HUMANOID, region: 0, x, z: 0 }
}

fn product(x: i32) -> ProductKey {
    ProductKey::new(TILES, crate::tile_subject(&key(x)))
}

/// The bake: every slab, and the tiles `xs`.
fn bake(dir: &tempfile::TempDir, slabs: &[f32], xs: impl Iterator<Item = i32>) -> Arc<Manifest> {
    let mut baker = Baker::new(Store::open(dir.path().join("bake")).unwrap(), Arc::new(NoInputs));
    baker.register(Slabs(slabs.to_vec()));
    nav().register(&mut baker);
    let mut keys: Vec<_> = (0..TILES_X).map(|x| ProductKey::new(SLAB, x.to_string())).collect();
    keys.extend(xs.map(product));
    assert_eq!(baker.bake(&keys).failures().count(), 0);
    Arc::new(baker.manifest())
}

fn builder(dir: &tempfile::TempDir, products: &Arc<Manifest>) -> TileBuilder {
    let finished = Store::open(dir.path().join("bake")).unwrap();
    let mut baker = Baker::new(Store::open(dir.path().join("live")).unwrap(), Arc::new(NoInputs));
    baker.pin([SLAB], products.clone(), finished.clone());
    TileBuilder::new(baker, nav(), (products.clone(), finished))
}

fn statuses(b: &TileBuilder) -> Vec<TileStatus> {
    (-1..=TILES_X).map(|x| b.status(&key(x))).collect()
}

#[test]
fn a_tile_built_later_is_the_bakes_and_its_status_says_where_it_stands() {
    use TileStatus::{Empty, Nowhere, Ready, Unbuilt};
    let dir = tempfile::tempdir().unwrap();
    let whole = bake(&dir, &[0.0, 0.0], 0..TILES_X);
    // The same bake with tile 0 alone.
    let part = bake(&dir, &[0.0, 0.0], 0..1);
    let live = builder(&dir, &part);
    assert_eq!(statuses(&live), [Nowhere, Ready, Unbuilt, Unbuilt, Unbuilt, Nowhere]);
    assert!(!live.tile(&key(0)).unwrap().built, "the bake has it");
    for x in 1..TILES_X {
        let made = live.tile(&key(x)).unwrap();
        assert!(made.built);
        assert_eq!(Some(made.digest), whole.get(TILES, &product(x).subject), "tile {x}");
        assert_eq!(live.tile(&key(x)).unwrap(), crate::BuiltTile { built: false, ..made });
    }
    // Tile 2 has only its neighbour's slab, in its border.
    assert_eq!(statuses(&live), [Nowhere, Ready, Ready, Empty, Empty, Nowhere]);
    assert!(live.tile(&key(3)).unwrap().bytes.is_empty());
    assert_eq!(statuses(&builder(&dir, &part)), statuses(&live), "after a restart too");
    assert_eq!(statuses(&builder(&dir, &whole)), statuses(&live), "and from the whole bake");

    // Another slab: the tiles that read it are to be built again.
    let changed = bake(&dir, &[0.0, 0.0, 0.0], 0..1);
    let live = builder(&dir, &changed);
    assert_eq!(statuses(&live), [Nowhere, Ready, Unbuilt, Unbuilt, Unbuilt, Nowhere]);
    live.tile(&key(2)).unwrap();
    assert_eq!(live.status(&key(2)), Ready);
}

#[test]
fn no_tile_is_an_error_and_so_is_an_unknown_class() {
    let dir = tempfile::tempdir().unwrap();
    let live = builder(&dir, &bake(&dir, &[0.0], std::iter::empty()));
    let elsewhere = TileKey { ws: WorldspaceId::new("elsewhere"), ..key(0) };
    let other = TileKey { class: AgentClassId(7), ..key(0) };
    let region = TileKey { region: 1, ..key(0) };
    for key in [elsewhere, other, region, key(TILES_X)] {
        assert_eq!(live.status(&key), TileStatus::Nowhere);
        assert!(live.tile(&key).unwrap_err().to_string().contains("no such tile"), "{key:?}");
    }
    for key in live.bake().tile_keys(&ws(), HUMANOID) {
        assert!(live.bake().has_tile(&key));
    }
}

#[test]
fn a_disk_fault_is_not_the_answer_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let products = bake(&dir, &[0.0], std::iter::empty());
    let live = builder(&dir, &products);
    let hex = products.get(SLAB, "0").unwrap().hex();
    let file = dir.path().join("bake/objects").join(&hex[..2]).join(&hex[2..]);
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(live.tile(&key(0)).unwrap_err().to_string().contains(SLAB));
    assert_eq!(live.status(&key(0)), TileStatus::Unbuilt);
    std::fs::write(&file, bytes).unwrap();
    assert!(live.tile(&key(0)).unwrap().built);
}

/// A file of the live store that is cut, garbled or gone costs one build, now or at a later run.
#[test]
fn a_broken_file_of_a_kept_tile_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let products = bake(&dir, &[0.0], std::iter::empty());
    let first = builder(&dir, &products).tile(&key(0)).unwrap();
    let hex = first.digest.hex();
    let file = dir.path().join("live/objects").join(&hex[..2]).join(&hex[2..]);
    let whole = std::fs::read(&file).unwrap();
    // Still readable, other bytes: a stored-raw object with one of them turned.
    let mut turned = vec![0];
    turned.extend_from_slice(&first.bytes);
    *turned.last_mut().unwrap() ^= 1;
    for (what, bytes) in [("cut", &whole[..whole.len() / 2]), ("empty", &[][..]), ("other bytes", &turned)] {
        std::fs::write(&file, bytes).unwrap();
        let live = builder(&dir, &products);
        for built in [true, false] {
            let tile = live.tile(&key(0)).unwrap();
            assert_eq!((tile.built, tile.digest, &tile.bytes), (built, first.digest, &first.bytes), "{what}");
        }
        assert!(!builder(&dir, &products).tile(&key(0)).unwrap().built, "{what}: whole for the next run");
    }
}
