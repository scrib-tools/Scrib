//! The world map bake over Morrowind's data (`superfargoth/docs/specs/map.md` "Map bake", `bevyrrowind/docs/specs/ui-adapter.md`
//! "Map (MAP5)"): [`MwMapSource`], the framework's `MapSource` over
//!
//! - the exterior's records ([`mw_world::map::MapWorld`]: bounds, places, regions, water levels),
//! - the baked terrain (`terrain.tile` / `terrain.pyramid`, read from a [`ProductView`]), and
//! - the baked route graph (`nav.routes`), when the profile has one.
//!
//! Layers, styles, place kinds and the place rules are records (`base/records/map.ron`), patchable by mods; nothing here
//! names a place, region, kind or colour.
//!
//! **Reading is separate from writing.** The source reads the terrain and routes from a [`ProductView`] (a store and a
//! manifest, read only), and the map steps live on their own `Baker`, which writes into whatever store the caller gives it:
//! the profile's own store in `bevyrrowind bake`, a separate folder for a trial run. Every product the source reads is a
//! recorded input (`bake.product` records, fingerprinted by the view's manifest digest), so a changed terrain tile re-bakes
//! the tiles under it and nothing else. The map steps are an extra `Baker`: no other step's key can change.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::unused_self,
    reason = "pixel and tile index maths over small counts"
)]

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use glam::Vec2;
use mw_world::ids;
use mw_world::map::MapWorld;
use sf_bake::{BakeError, Baker, Digest, HashedFile, Inputs, Manifest, ProductKey, RunCx, Store};
use sf_coords::WorldPos;
use sf_map::{LAYER_KIND, MapLayer, MapLayerId, MapPlace, MapRegion, Rect2, TILE_PX, TileId};
use sf_map_bake::{
    BakeParams, Grid, LayerBake, MAP_PX, MapIndex, MapSource, MapStyle, RoadPath, STYLE_KIND, bake_layer, register_steps, tile_subject,
};
use sf_nav_bake::{ROUTES, decode_routes};
use sf_records::{RecordDb, RecordId};
use sf_terrain::bake::BakedTerrain;
use sf_terrain::{BASE_SPACING, HeightTile, TILE_QUADS, TILE_SAMPLES, TileCoord};

/// Record kind of a baked product the source read (`<step>|<subject>`, fingerprinted by the view's manifest).
pub const PRODUCT_KIND: &str = "bake.product";
/// Record kind of a table derived from the records (`places`, `regions`, `water`, `bounds`).
pub const DERIVED_KIND: &str = "map.derived";

/// Height of a missing terrain tile when the profile has no layer table: a floor below any seabed.
const FLOOR_M: f32 = -10_000.0; // tunables: const (a sentinel under every seabed, never shown)

/// Baked products read only: a store and the manifest of a profile.
#[derive(Clone)]
pub struct ProductView {
    pub store: Store,
    pub manifest: Manifest,
}

/// [`Inputs`] of the map steps: the base inputs (files, and records if they have them), plus the derived tables and the
/// products of the view.
pub struct MapInputs {
    base: Arc<dyn Inputs>,
    records: Arc<RecordDb>,
    view: Manifest,
    derived: HashMap<String, Digest>,
}

impl Inputs for MapInputs {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        self.base.file_fingerprint(path)
    }

    fn hash_file(&self, path: &str) -> Result<Option<HashedFile>, BakeError> {
        self.base.hash_file(path)
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.base.read_file(path)
    }

    fn record_fingerprint(&self, kind: &str, id: &str) -> Result<Option<Digest>, BakeError> {
        match kind {
            PRODUCT_KIND => Ok(id.split_once('|').and_then(|(step, subject)| self.view.get(step, subject))),
            DERIVED_KIND => Ok(self.derived.get(id).copied()),
            _ => match self.records.fingerprint(kind, &RecordId::new(id)) {
                Ok(fp) => Ok(fp.map(Digest)),
                Err(e) => Err(BakeError::Other(format!("record {kind} {id}: {e}"))),
            },
        }
    }
}

/// Files only: `inputs` answers for files, the records come from `db` (what a map bake without a mounted install uses).
pub struct NoFiles;

impl Inputs for NoFiles {
    fn file_fingerprint(&self, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Err(BakeError::Other(format!("no file {path}")))
    }

    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

/// The map source over Morrowind's exterior.
pub struct MwMapSource {
    db: Arc<RecordDb>,
    world: MapWorld,
    terrain: BakedTerrain,
    manifest: Manifest,
    store: Store,
    /// Level-0..n height tiles decoded so far (bake workers share them).
    tiles: Mutex<HashMap<TileCoord, Option<Arc<HeightTile>>>>,
    fill_m: f32,
    routes: OnceLock<Option<Vec<(Rect2, RoadPath)>>>,
}

fn digest_text(s: &str) -> Digest {
    Digest::of(s.as_bytes())
}

impl MwMapSource {
    /// The source over `db` (records of the content, map records included) and the products of `view`.
    pub fn new(db: Arc<RecordDb>, layer: &MapLayerId, view: &ProductView) -> Self {
        let world = MapWorld::build(&db, layer);
        let terrain = BakedTerrain::new(view.store.clone(), &view.manifest, ids::exterior());
        let fill_m = terrain.layer_table().and_then(Result::ok).map_or(FLOOR_M, |t| t.fill_height);
        Self { db, world, terrain, manifest: view.manifest.clone(), store: view.store.clone(), tiles: Mutex::default(), fill_m, routes: OnceLock::new() }
    }

    pub fn world(&self) -> &MapWorld {
        &self.world
    }

    /// The inputs to give the map `Baker`.
    pub fn inputs(&self, base: Arc<dyn Inputs>) -> Arc<MapInputs> {
        let w = &self.world;
        let derived = HashMap::from([
            ("places".to_owned(), digest_text(&w.places_text())),
            ("regions".to_owned(), digest_text(&w.regions_text())),
            ("water".to_owned(), digest_text(&w.water_text())),
            ("bounds".to_owned(), digest_text(&format!("{:?}", w.bounds))),
        ]);
        Arc::new(MapInputs { base, records: self.db.clone(), view: self.manifest.clone(), derived })
    }

    fn read_product(&self, cx: &mut RunCx<'_>, step: &str, subject: &str) -> Result<(), BakeError> {
        cx.record(PRODUCT_KIND, &format!("{step}|{subject}")).map(drop)
    }

    fn tile(&self, cx: &mut RunCx<'_>, c: TileCoord) -> Result<Option<Arc<HeightTile>>, BakeError> {
        let mut tiles = self.tiles.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(t) = tiles.get(&c) {
            let t = t.clone();
            drop(tiles);
            self.record_tile(cx, c)?;
            return Ok(t);
        }
        let tile = match self.terrain.tile(c) {
            Some(Ok(p)) => Some(Arc::new(p.height_tile())),
            Some(Err(e)) => return Err(BakeError::Other(format!("terrain tile {c:?}: {e}"))),
            None => None,
        };
        tiles.insert(c, tile.clone());
        drop(tiles);
        self.record_tile(cx, c)?;
        Ok(tile)
    }

    fn record_tile(&self, cx: &mut RunCx<'_>, c: TileCoord) -> Result<(), BakeError> {
        self.read_product(cx, sf_terrain::bake::tile_step(c), &sf_terrain::bake::tile_subject(&ids::exterior(), c))
    }

    /// Baked heights of `grid`, from the finest level whose spacing is within `grid.step_m`.
    fn sample_heights(&self, cx: &mut RunCx<'_>, grid: &Grid) -> Result<Vec<f32>, BakeError> {
        // Level k has spacing 0.5 * 2^k: the coarsest that still resolves one map pixel.
        let level = (grid.step_m / BASE_SPACING).max(1.0).log2().floor().clamp(0.0, 20.0) as u8;
        let spacing = BASE_SPACING * f32::from(1u16 << level);
        let extent = TILE_QUADS as f32 * spacing;
        let mut out = Vec::with_capacity((grid.w * grid.h) as usize);
        let mut held: Option<(TileCoord, Option<Arc<HeightTile>>)> = None;
        for j in 0..grid.h {
            for i in 0..grid.w {
                let p = grid.at(i, j);
                // Absolute metres + 128 is the sample lattice's origin (sf_terrain::tile::global_coords).
                let (gx, gz) = (f64::from(p.x) + 128.0, f64::from(p.y) + 128.0);
                let (tx, tz) = ((gx / f64::from(extent)).floor() as i32, (gz / f64::from(extent)).floor() as i32);
                let coord = TileCoord::new(level, tx, tz);
                if held.as_ref().is_none_or(|(c, _)| *c != coord) {
                    held = Some((coord, self.tile(cx, coord)?));
                }
                let h = match &held {
                    Some((_, Some(t))) => {
                        let u = ((gx - f64::from(tx) * f64::from(extent)) / f64::from(spacing)) as f32;
                        let v = ((gz - f64::from(tz) * f64::from(extent)) / f64::from(spacing)) as f32;
                        bilinear(t, u, v)
                    }
                    _ => self.fill_m,
                };
                out.push(h);
            }
        }
        Ok(out)
    }

    /// Every route edge as a polyline in layer metres with its bounding box (`None`: the profile has no route graph).
    fn road_paths(&self, cx: &mut RunCx<'_>) -> Result<Option<&Vec<(Rect2, RoadPath)>>, BakeError> {
        let subject = ids::exterior().as_str().to_owned();
        self.read_product(cx, ROUTES, &subject)?;
        if self.routes.get().is_none() {
            let built = match self.manifest.get(ROUTES, &subject) {
                None => None,
                Some(d) => {
                    let bytes = self.store.get(&d)?;
                    decode_routes(&bytes)?.map(|g| {
                        g.edges
                            .iter()
                            .filter_map(|e| {
                                let a = WorldPos::ORIGIN.delta_f32(g.nodes[e.a as usize].pos);
                                let pts: Vec<Vec2> = g.points[e.points.start as usize..e.points.end as usize]
                                    .iter()
                                    .map(|o| Vec2::new(a.x + o.x, a.z + o.z))
                                    .collect();
                                let bounds = Rect2::of_points(&pts)?;
                                Some((bounds, RoadPath { kind: format!("{:?}", e.kind).to_ascii_lowercase(), points: pts }))
                            })
                            .collect::<Vec<_>>()
                    })
                }
            };
            let _ = self.routes.set(built);
        }
        Ok(self.routes.get().and_then(Option::as_ref))
    }
}

fn bilinear(t: &HeightTile, u: f32, v: f32) -> f32 {
    let max = (TILE_SAMPLES - 1) as f32;
    let (u, v) = (u.clamp(0.0, max), v.clamp(0.0, max));
    let (i, j) = ((u.floor() as usize).min(TILE_SAMPLES - 2), (v.floor() as usize).min(TILE_SAMPLES - 2));
    let (fu, fv) = (u - i as f32, v - j as f32);
    let top = t.get(i, j) * (1.0 - fu) + t.get(i + 1, j) * fu;
    let bottom = t.get(i, j + 1) * (1.0 - fu) + t.get(i + 1, j + 1) * fu;
    top * (1.0 - fv) + bottom * fv
}

impl MapSource for MwMapSource {
    fn layer(&self, cx: &mut RunCx<'_>, id: &MapLayerId) -> Result<Option<MapLayer>, BakeError> {
        cx.record(LAYER_KIND, id.0.as_str())?;
        cx.record(DERIVED_KIND, "bounds")?;
        let Some(mut layer) = self.db.get::<MapLayer>(&id.0).cloned() else { return Ok(None) };
        layer.id = id.clone();
        // A record that sets no area takes the exterior's land bounds.
        let size = layer.bounds_m.size();
        if !(size.x > 0.0 && size.y > 0.0)
            && let Some(b) = self.world.bounds
        {
            layer.bounds_m = b;
        }
        Ok(Some(layer))
    }

    fn style(&self, cx: &mut RunCx<'_>, style: &RecordId) -> Result<Option<MapStyle>, BakeError> {
        cx.record(STYLE_KIND, style.as_str())?;
        Ok(self.db.get::<MapStyle>(style).cloned())
    }

    fn places(&self, cx: &mut RunCx<'_>, _: &MapLayerId) -> Result<Vec<MapPlace>, BakeError> {
        cx.record(DERIVED_KIND, "places")?;
        Ok(self.world.places.clone())
    }

    fn regions(&self, cx: &mut RunCx<'_>, _: &MapLayerId) -> Result<Vec<MapRegion>, BakeError> {
        cx.record(DERIVED_KIND, "regions")?;
        Ok(self.world.regions.clone())
    }

    fn region_at(&self, cx: &mut RunCx<'_>, _: &MapLayerId, at: Vec2) -> Result<Option<RecordId>, BakeError> {
        cx.record(DERIVED_KIND, "regions")?;
        Ok(self.world.region_at(at))
    }

    fn heights(&self, cx: &mut RunCx<'_>, _: &MapLayerId, grid: &Grid) -> Result<Vec<f32>, BakeError> {
        self.sample_heights(cx, grid)
    }

    fn water_depth(&self, cx: &mut RunCx<'_>, _: &MapLayerId, grid: &Grid) -> Result<Vec<f32>, BakeError> {
        cx.record(DERIVED_KIND, "water")?;
        let heights = self.sample_heights(cx, grid)?;
        Ok((0..grid.h)
            .flat_map(|j| (0..grid.w).map(move |i| (i, j)))
            .zip(heights)
            .map(|((i, j), h)| self.world.water_level_at(grid.at(i, j)).map_or(0.0, |level| (level - h).max(0.0)))
            .collect())
    }

    fn routes(&self, cx: &mut RunCx<'_>, _: &MapLayerId, rect: &Rect2) -> Result<Option<Vec<RoadPath>>, BakeError> {
        Ok(self.road_paths(cx)?.map(|all| {
            all.iter()
                .filter(|(b, _)| b.min.x <= rect.max.x && b.max.x >= rect.min.x && b.min.y <= rect.max.y && b.max.y >= rect.min.y)
                .map(|(_, p)| p.clone())
                .collect()
        }))
    }
}

/// What [`bake_map`] did.
#[derive(Debug)]
pub struct MapReport {
    pub layer: String,
    pub style: String,
    pub index: MapIndex,
    pub bake: LayerBake,
    pub places: usize,
    pub regions: usize,
    /// Map steps' products, to merge into a profile manifest.
    pub manifest: Manifest,
}

impl std::fmt::Display for MapReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "map {} style={}: {} places, {} regions, roads {}, levels {}, tiles {}, {:.1} MiB, m/px {}{}, {} ms",
            self.layer,
            self.style,
            self.places,
            self.regions,
            if self.index.roads { "yes" } else { "none (no route graph)" },
            self.index.levels,
            self.bake.tiles.len(),
            self.bake.mib,
            self.index.m_per_px,
            if self.index.coarsened { " (coarsened)" } else { "" },
            self.bake.wall_ms
        )
    }
}

/// Bakes `layer` under each of `styles` (the layer's own when empty) into `write`, reading the terrain and routes from
/// `view`. The map steps run on their own `Baker`: nothing else's key can change. `base` answers file questions.
pub fn bake_map(
    write: Store,
    base: Arc<dyn Inputs>,
    db: Arc<RecordDb>,
    view: &ProductView,
    layer: &MapLayerId,
    styles: &[RecordId],
) -> Result<Vec<MapReport>, BakeError> {
    let source = Arc::new(MwMapSource::new(db.clone(), layer, view));
    let mut baker = Baker::new(write, source.inputs(base));
    register_steps(&mut baker, source.clone(), BakeParams::default());
    let layer_record = db.get::<MapLayer>(&layer.0).ok_or_else(|| BakeError::Other(format!("map layer {:?} is not a record", layer.0.as_str())))?;
    let own = [layer_record.style.clone()];
    let styles = if styles.is_empty() { &own[..] } else { styles };
    let mut reports = Vec::new();
    for style in styles {
        let bake = bake_layer(&baker, layer, style)?;
        reports.push(MapReport {
            layer: layer.0.as_str().to_owned(),
            style: style.as_str().to_owned(),
            index: bake.index.clone(),
            bake,
            places: source.world().places.len(),
            regions: source.world().regions.len(),
            manifest: baker.manifest(),
        });
    }
    Ok(reports)
}

/// The level-0 tiles of a baked layer assembled into one RGBA image, box-reduced so its long side is at most `long_side`
/// pixels (0: as baked). Reads `map.px` products through `manifest` from `store`.
pub fn assemble_image(store: &Store, manifest: &Manifest, layer: &MapLayerId, style: &RecordId, index: &MapIndex, long_side: u32) -> Result<(u32, u32, Vec<u8>), BakeError> {
    let size = index.bounds_m.size();
    let (w, h) = ((size.x / index.m_per_px).ceil() as u32, (size.y / index.m_per_px).ceil() as u32);
    let mut full = vec![0u8; (w * h * 4) as usize];
    let (nx, ny) = index.tiles_per_level[0];
    for ty in 0..ny {
        for tx in 0..nx {
            let subject = tile_subject(layer, style, TileId { level: 0, x: tx, y: ty });
            let d = manifest.get(MAP_PX, &subject).ok_or_else(|| BakeError::Other(format!("no {MAP_PX} product {subject}")))?;
            let px = store.get(&d)?;
            for j in 0..TILE_PX {
                let y = ty * TILE_PX + j;
                if y >= h {
                    break;
                }
                let n = (TILE_PX.min(w.saturating_sub(tx * TILE_PX))) as usize * 4;
                let src = (j * TILE_PX) as usize * 4;
                let dst = ((y * w + tx * TILE_PX) as usize) * 4;
                full[dst..dst + n].copy_from_slice(&px[src..src + n]);
            }
        }
    }
    let k = if long_side == 0 { 1 } else { w.max(h).div_ceil(long_side).max(1) };
    if k == 1 {
        return Ok((w, h, full));
    }
    let (ow, oh) = (w / k, h / k);
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh {
        for x in 0..ow {
            let mut sum = [0u32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let o = (((y * k + dy) * w + x * k + dx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += u32::from(full[o + c]);
                    }
                }
            }
            for c in 0..4 {
                out[((y * ow + x) * 4) as usize + c] = (sum[c] / (k * k)) as u8;
            }
        }
    }
    Ok((ow, oh, out))
}

/// Writes RGBA pixels as a PNG.
pub fn write_png(path: &Path, w: u32, h: u32, rgba: Vec<u8>) -> Result<(), String> {
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("pixel count does not match the size")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    img.save(path).map_err(|e| e.to_string())
}

/// Instant for callers timing a run.
pub fn now() -> Instant {
    Instant::now()
}

#[allow(dead_code, reason = "keeps the key type named for the tests")]
type Key = ProductKey;
#[allow(dead_code)]
type Names = BTreeMap<String, String>;

#[cfg(test)]
mod tests {
    use sf_map::{MapLayer, PlaceKind};
    use sf_map_bake::{MAP_INDEX, MAP_REGIONS, RegionCells, index_subject, regions_subject};
    use tes3::esp::{Cell, Landscape, Region};

    use super::*;

    const LAYER: &str = "test.layer";
    const STYLE: &str = "test.style";

    fn style(shade: f32) -> MapStyle {
        let blue = (shade * 100.0) as u8; // the test world is all sea: its look is the water's
        let text = format!(
            "(background: (1, 2, 3), color: Height([(0.0, (200, 100, 50)), (10.0, (250, 250, 250))]), light_azimuth_deg: 315.0, \
             light_altitude_deg: 45.0, shade_strength: 0.5, water: (shallow: (0, 0, 255), deep: (0, 0, {blue}), depth_m: 10.0), \
             coast: (color: (0, 0, 0, 255), width_px: 1.0))"
        );
        ron::from_str(&text).expect("style parses")
    }

    /// A made-up 2 x 1 cell world: a region per cell, a named cell, no terrain products.
    fn db(shade: f32) -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        sf_map::register_kinds(&mut db).unwrap();
        MapStyle::register_kind(&mut db).unwrap();
        mw_world::map::register_kinds(&mut db).unwrap();
        let s = db.add_source("t", &[]);
        for (i, (g, region, name)) in [((0, 0), "Aa", "Zork"), ((1, 0), "Bb", "")].into_iter().enumerate() {
            db.define(s, RecordId::new(&format!("land{i}")), Landscape { grid: g, ..Landscape::default() }).unwrap();
            let mut c = Cell { name: name.into(), region: Some(region.into()), ..Cell::default() };
            c.data.grid = g;
            db.define(s, RecordId::new(&format!("cell{i}")), c).unwrap();
            db.define(s, RecordId::new(region), Region { id: region.into(), name: region.into(), ..Region::default() }).unwrap();
        }
        let layer = MapLayer { id: MapLayerId::new(LAYER), bounds_m: Rect2::new(Vec2::ZERO, Vec2::ZERO), reveal_cell_m: Some(40.0), m_per_px: 2.0, style: RecordId::new(STYLE) };
        db.define(s, RecordId::new(LAYER), layer).unwrap();
        db.define(s, RecordId::new(STYLE), style(shade)).unwrap();
        db.define(s, RecordId::new("any"), mw_world::map::PlaceRule { order: 1, kind: "k".into(), ..Default::default() }).unwrap();
        db.define(s, RecordId::new("k"), PlaceKind { icon: String::new(), label_class: String::new(), label_priority: 1, zoom_min: None, zoom_max: None, compass: sf_map::CompassRule::Never, reveals_footprint: false }).unwrap();
        db
    }

    fn bake(db: RecordDb, dir: &Path) -> (Vec<MapReport>, Store) {
        let store = Store::open(dir).unwrap();
        let view = ProductView { store: Store::open(dir.join("read")).unwrap(), manifest: Manifest::default() };
        let r = bake_map(store.clone(), Arc::new(NoFiles), Arc::new(db), &view, &MapLayerId::new(LAYER), &[]).unwrap();
        (r, store)
    }

    #[test]
    fn no_route_graph_bakes_without_roads_and_regions_follow_the_cells() {
        let dir = tempfile::tempdir().unwrap();
        let (r, store) = bake(db(0.5), dir.path());
        assert!(!r[0].index.roads, "no nav.routes product: no roads");
        assert_eq!((r[0].places, r[0].regions), (1, 2), "one named cell, two regions");
        let cells = RegionCells::decode(&store.get(&r[0].bake.regions_digest).unwrap()).unwrap();
        let cell_m = mw_world::map::CELL_M;
        let at = |x: f32| Vec2::new(x * cell_m, -0.5 * cell_m);
        assert_eq!(cells.index_at(at(0.5)), cells.index_of(&RecordId::new("aa")).unwrap());
        assert_eq!(cells.index_at(at(1.5)), cells.index_of(&RecordId::new("bb")).unwrap());
    }

    #[test]
    fn an_overridden_style_changes_the_picture_and_no_other_product() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (r1, _) = bake(db(0.2), a.path());
        let (r2, _) = bake(db(0.9), b.path());
        assert_eq!(r1[0].bake.regions_digest, r2[0].bake.regions_digest, "map.regions does not read the style");
        assert_ne!(r1[0].bake.tiles[0].1, r2[0].bake.tiles[0].1, "the tiles do");
        let key = |r: &MapReport, step: &str, subject: &str| r.manifest.get(step, subject);
        let rs = regions_subject(&MapLayerId::new(LAYER));
        assert_eq!(key(&r1[0], MAP_REGIONS, &rs), key(&r2[0], MAP_REGIONS, &rs));
        let is = index_subject(&MapLayerId::new(LAYER), &RecordId::new(STYLE));
        assert!(key(&r1[0], MAP_INDEX, &is).is_some());
    }
}
