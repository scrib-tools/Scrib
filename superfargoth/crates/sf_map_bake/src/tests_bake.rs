//! `MAP2a` tests of the steps on a synthetic world (a made-up island, regions, roads and styles; no game
//! data): tile counts, determinism, coarsening, authored images, route graph, region raster, style changes.

#![expect(clippy::cast_precision_loss, reason = "small test counts")]

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once, RwLock};

use glam::Vec2;
use sf_bake::{BakeError, Baker, Digest, Inputs, ProductKey, RunCx, Store};
use sf_ids::PlayerId;
use sf_map::*;
use sf_records::RecordId;

use crate::raster::box4;
use crate::vector::coast_segments;
use crate::*;

fn rid(s: &str) -> RecordId {
    RecordId::new(s)
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// A made-up island: a cone of height `peak` metres whose foot (sea level) is `radius` from the centre.
struct World {
    layer: MapLayer,
    style_id: RecordId,
    style: RwLock<MapStyle>,
    places: Vec<MapPlace>,
    regions: Vec<MapRegion>,
    graph: bool,
    radius: f32,
    heights_calls: AtomicUsize,
}

impl World {
    fn height(&self, p: Vec2) -> f32 {
        100.0 * (1.0 - p.distance(self.layer.bounds_m.centre()) / self.radius)
    }
}

fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
    vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]
}

impl MapSource for World {
    fn layer(&self, cx: &mut RunCx<'_>, _: &MapLayerId) -> Result<Option<MapLayer>, BakeError> {
        cx.record(LAYER_KIND, self.layer.id.0.as_str())?;
        Ok(Some(self.layer.clone()))
    }

    fn style(&self, cx: &mut RunCx<'_>, style: &RecordId) -> Result<Option<MapStyle>, BakeError> {
        cx.record(STYLE_KIND, style.as_str())?;
        Ok((*style == self.style_id).then(|| self.style.read().unwrap().clone()))
    }

    fn places(&self, _: &mut RunCx<'_>, _: &MapLayerId) -> Result<Vec<MapPlace>, BakeError> {
        Ok(self.places.clone())
    }

    fn regions(&self, _: &mut RunCx<'_>, _: &MapLayerId) -> Result<Vec<MapRegion>, BakeError> {
        Ok(self.regions.iter().rev().cloned().collect())
    }

    fn region_at(&self, _: &mut RunCx<'_>, _: &MapLayerId, at: Vec2) -> Result<Option<RecordId>, BakeError> {
        Ok(Some(rid(if at.x < self.layer.bounds_m.centre().x { "reg_a" } else { "reg_b" })))
    }

    fn heights(&self, _: &mut RunCx<'_>, _: &MapLayerId, grid: &Grid) -> Result<Vec<f32>, BakeError> {
        self.heights_calls.fetch_add(1, Ordering::Relaxed);
        Ok((0..grid.h).flat_map(|j| (0..grid.w).map(move |i| (i, j))).map(|(i, j)| self.height(grid.at(i, j))).collect())
    }

    fn water_depth(&self, _: &mut RunCx<'_>, _: &MapLayerId, grid: &Grid) -> Result<Vec<f32>, BakeError> {
        Ok((0..grid.h).flat_map(|j| (0..grid.w).map(move |i| (i, j))).map(|(i, j)| (-self.height(grid.at(i, j))).max(0.0)).collect())
    }

    fn routes(&self, _: &mut RunCx<'_>, _: &MapLayerId, _: &Rect2) -> Result<Option<Vec<RoadPath>>, BakeError> {
        let c = self.layer.bounds_m.centre();
        Ok(self.graph.then(|| {
            vec![
                RoadPath { kind: "track".into(), points: vec![v(100.0, c.y), v(c.x * 2.0 - 100.0, c.y)] },
                RoadPath { kind: "lane".into(), points: vec![v(c.x, 100.0), v(c.x + 300.0, c.y)] },
                RoadPath { kind: "unstyled".into(), points: vec![v(0.0, 0.0), v(900.0, 900.0)] },
            ]
        }))
    }
}

/// The world's files and record fingerprints, as the bake host gives them.
struct Env {
    world: Arc<World>,
    files: RwLock<HashMap<String, Vec<u8>>>,
}

impl Inputs for Env {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(self.files.read().unwrap().get(path).map(|b| Digest::of(b)))
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.files.read().unwrap().get(path).cloned().ok_or_else(|| BakeError::Other(format!("no file {path}")))
    }

    fn record_fingerprint(&self, kind: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        let text = if kind == STYLE_KIND { format!("{:?}", self.world.style.read().unwrap()) } else { format!("{:?}", self.world.layer) };
        Ok(Some(Digest::of(text.as_bytes())))
    }
}

fn style(color: ColorRule, paper: bool) -> MapStyle {
    MapStyle {
        background: [20, 20, 30],
        color,
        light_azimuth_deg: 315.0,
        light_altitude_deg: 45.0,
        exaggeration: Some(2.0),
        shade_strength: 1.0,
        water: WaterStyle { shallow: [90, 150, 200], deep: [20, 50, 110], depth_m: 60.0 },
        coast: Stroke { color: [40, 30, 20, 255], width_px: 1.5 },
        shallow_band: Some(Stroke { color: [150, 200, 230, 120], width_px: 6.0 }),
        roads: vec![
            RoadStyle { kind: "track".into(), stroke: Stroke { color: [255, 255, 0, 255], width_px: 4.0 } },
            RoadStyle { kind: "lane".into(), stroke: Stroke { color: [255, 0, 255, 255], width_px: 2.0 } },
        ],
        footprint: Some(FootprintStyle { fill: [200, 60, 60, 255], outline: Stroke { color: [60, 0, 0, 255], width_px: 1.0 } }),
        paper: paper.then_some(PaperStyle { strength: 0.12, grain_px: 6.0, seed: 7 }),
    }
}

/// Layer `id`: `size` metres wide, half as tall; the island's foot radius is 500 m.
fn world(id: &str, size: Vec2, m_per_px: f32, graph: bool, color: ColorRule) -> Arc<World> {
    let layer_id = MapLayerId::new(id);
    let region = |name: &str| MapRegion { id: rid(name), layer: layer_id.clone(), name: LocKey(name.into()) };
    Arc::new(World {
        layer: MapLayer {
            id: layer_id.clone(),
            bounds_m: Rect2::new(Vec2::ZERO, size),
            reveal_cell_m: Some(64.0),
            m_per_px,
            style: rid("parchment"),
        },
        style_id: rid("parchment"),
        style: RwLock::new(style(color, false)),
        places: vec![MapPlace {
            id: rid("hut"),
            layer: layer_id.clone(),
            name: LocKey("hut".into()),
            match_name: String::new(),
            kind: rid("mark"),
            pos: v(1450.0, 440.0),
            footprint: Some(square(1400.0, 400.0, 1500.0, 480.0)),
            region: None,
            discover: DiscoverRule::Always,
        }],
        regions: vec![region("reg_a"), region("reg_b")],
        graph,
        radius: 500.0,
        heights_calls: AtomicUsize::new(0),
    })
}

fn isle(id: &str, graph: bool) -> Arc<World> {
    world(id, v(2560.0, 1280.0), 4.0, graph, ColorRule::Macro)
}

fn env(world: &Arc<World>) -> Arc<Env> {
    Arc::new(Env { world: Arc::clone(world), files: RwLock::new(HashMap::new()) })
}

fn baker(env: &Arc<Env>, dir: &Path, params: BakeParams) -> Baker {
    let mut b = Baker::new(Store::open(dir).unwrap(), Arc::<Env>::clone(env));
    register_steps(&mut b, Arc::clone(&env.world) as Arc<dyn MapSource>, params);
    b
}

fn ids(w: &World) -> (MapLayerId, RecordId) {
    (w.layer.id.clone(), w.style_id.clone())
}

fn product(b: &Baker, step: &str, subject: &str) -> Vec<u8> {
    let d = b.product(&ProductKey::new(step, subject)).unwrap();
    b.store().get(&d).unwrap()
}

fn px(b: &Baker, w: &World, t: TileId) -> Vec<u8> {
    let (l, s) = ids(w);
    product(b, MAP_PX, &tile_subject(&l, &s, t))
}

fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    let o = (y * 256 + x) * 4;
    [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
}

fn t0(x: u32, y: u32) -> TileId {
    TileId { level: 0, x, y }
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, r: &log::Record<'_>) {
        LOG.lock().unwrap().push(r.args().to_string());
    }

    fn flush(&self) {}
}

fn capture_log() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Info);
    });
}

fn logged(needle: &str) -> Vec<String> {
    LOG.lock().unwrap().iter().filter(|l| l.contains(needle)).cloned().collect()
}

#[test]
fn the_tile_count_per_level_and_the_bake_line() {
    capture_log();
    let w = isle("isle_count", true);
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&env(&w), dir.path(), BakeParams::default());
    let (l, s) = ids(&w);
    let bake = bake_layer(&b, &l, &s).unwrap();
    // 2560 x 1280 m at 4 m/px: tiles of 1024 m (3 x 2), 2048 m (2 x 1), 4096 m (1 x 1).
    assert_eq!(bake.index.tiles_per_level, [(3, 2), (2, 1), (1, 1)]);
    assert_eq!((bake.index.levels, bake.index.tile_count(), bake.tiles.len()), (3, 9, 9));
    assert_eq!(bake.tiles.iter().map(|(t, _)| t.level).collect::<Vec<_>>(), [0, 0, 0, 0, 0, 0, 1, 1, 2]);
    // The shape of the top level is what MapView expects.
    assert_eq!(MapView::top_level(&w.layer), 2);
    let ktx = b.store().get(&bake.tiles[0].1).unwrap();
    assert_eq!(&ktx[1..7], b"KTX 20", "a KTX2 file");
    assert!(bake.mib > 0.0 && !bake.index.coarsened);
    let line = &logged("map: bake isle_count")[0];
    assert!(line.starts_with("map: bake isle_count style=parchment levels=3 tiles=9 MiB="), "{line}");
    assert!(line.contains(" wall_ms="), "{line}");
}

#[test]
fn a_parent_tile_is_the_linear_box_filter_of_its_children_px() {
    let w = isle("isle_parent", true);
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&env(&w), dir.path(), BakeParams::default());
    let parent = px(&b, &w, TileId { level: 1, x: 0, y: 0 });
    let child = px(&b, &w, t0(0, 0));
    for (x, y) in [(0, 0), (37, 90), (127, 127)] {
        let expect = box4([pixel(&child, 2 * x, 2 * y), pixel(&child, 2 * x + 1, 2 * y), pixel(&child, 2 * x, 2 * y + 1), pixel(&child, 2 * x + 1, 2 * y + 1)]);
        assert_eq!(pixel(&parent, x, y), expect);
    }
    // The second quadrant is the (1, 0) child.
    let east = px(&b, &w, t0(1, 0));
    assert_eq!(pixel(&parent, 128, 0), box4([pixel(&east, 0, 0), pixel(&east, 1, 0), pixel(&east, 0, 1), pixel(&east, 1, 1)]));
}

#[test]
fn two_bakes_give_identical_hashes() {
    let w = isle("isle_det", true);
    let (a, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (l, s) = ids(&w);
    let one = bake_layer(&baker(&env(&w), a.path(), BakeParams::default()), &l, &s).unwrap();
    let two = bake_layer(&baker(&env(&w), c.path(), BakeParams::default()), &l, &s).unwrap();
    assert_eq!((one.index_digest, one.regions_digest), (two.index_digest, two.regions_digest));
    assert_eq!(one.tiles, two.tiles);
}

#[test]
fn the_baked_cone_is_brightest_on_its_north_west_flank() {
    let w = isle("isle_cone", false);
    let dir = tempfile::tempdir().unwrap();
    let rgba = px(&baker(&env(&w), dir.path(), BakeParams::default()), &w, t0(1, 0));
    // The cone's centre (1280, 640) is pixel (64, 160) of tile (1, 0); both samples are 50 px out, on one height.
    let (nw, se) = (pixel(&rgba, 29, 125), pixel(&rgba, 99, 195));
    let sum = |p: [u8; 4]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
    assert!(sum(nw) > sum(se) + 60, "nw {nw:?} se {se:?}");
    // The flat sea beyond the foot is lit as flat ground, over water colour.
    let sea = pixel(&rgba, 250, 250);
    assert_ne!(sea, pixel(&rgba, 64, 160));
}

#[test]
fn the_coast_is_the_zero_level_of_the_water() {
    // 3 px tile: samples left of column 3 are water, the rest land: the line is at pixel x = 2.0.
    let water: Vec<f32> = (0..25).map(|k| if k % 5 <= 2 { 1.0 } else { -1.0 }).collect();
    let seg = coast_segments(&water, 3);
    assert_eq!(seg.len(), 4);
    assert!(seg.iter().all(|(a, b)| (a.x - 2.0).abs() < 1e-6 && (b.x - 2.0).abs() < 1e-6));
    assert_eq!(coast_segments(&[1.0; 25], 3).len(), 0, "no coast in open water");
}

#[test]
fn roads_footprints_and_the_coast_are_drawn_per_style() {
    let w = isle("isle_vec", true);
    let dir = tempfile::tempdir().unwrap();
    let rgba = px(&baker(&env(&w), dir.path(), BakeParams::default()), &w, t0(1, 0));
    // The track (y = 640 m is row 160) in its colour; the lane in another; the footprint filled.
    assert_eq!(pixel(&rgba, 100, 159), [255, 255, 0, 255]);
    assert_eq!(pixel(&rgba, 106, 110), [200, 60, 60, 255]);
    // The coast: the foot of the cone is 500 m (125 px) east of the centre column 64, so near column 189.
    let coast_row: Vec<[u8; 4]> = (180..200).map(|x| pixel(&rgba, x, 150)).collect();
    assert!(coast_row.iter().any(|p| p[0] < 90 && p[1] < 80 && p[2] < 60), "a dark coast line: {coast_row:?}");
}

#[test]
fn no_route_graph_bakes_without_roads_and_logs_it() {
    capture_log();
    let (with, without) = (isle("isle_roads", true), isle("isle_noroads", false));
    let (a, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ba, bc) = (baker(&env(&with), a.path(), BakeParams::default()), baker(&env(&without), c.path(), BakeParams::default()));
    let (l, s) = ids(&without);
    let bake = bake_layer(&bc, &l, &s).unwrap();
    assert!(!bake.index.roads);
    assert_eq!(logged("no route graph for isle_noroads").len(), 1);
    let (l, s) = ids(&with);
    assert!(bake_layer(&ba, &l, &s).unwrap().index.roads);
    assert!(logged("no route graph for isle_roads").is_empty());
    let (roads, bare) = (px(&ba, &with, t0(1, 0)), px(&bc, &without, t0(1, 0)));
    assert_eq!(pixel(&roads, 100, 159), [255, 255, 0, 255]);
    assert_ne!(pixel(&bare, 100, 159), [255, 255, 0, 255]);
}

#[test]
fn over_max_mib_the_bake_doubles_metres_per_pixel_and_says_so() {
    capture_log();
    // 32 km at 8 m/px: 16 x 16 tiles, 341 tiles with the pyramid = 21.3 MiB.
    let w = world("isle_big", Vec2::splat(32_000.0), 8.0, false, ColorRule::Macro);
    let dir = tempfile::tempdir().unwrap();
    let (l, s) = ids(&w);
    let index_of = |max_mib: f32| {
        let params = BakeParams { max_mib, ..BakeParams::default() };
        let b = baker(&env(&w), dir.path(), params);
        MapIndex::decode(&product(&b, MAP_INDEX, &index_subject(&l, &s))).unwrap()
    };
    let roomy = index_of(96.0);
    assert_eq!((roomy.m_per_px, roomy.coarsened, roomy.tile_count()), (8.0, false, 341));
    let tight = index_of(8.0);
    assert!(tight.coarsened);
    assert_eq!((tight.requested_m_per_px, tight.m_per_px), (8.0, 16.0));
    let mib = f64::from(tight.tile_count()) * tile_bytes() as f64 / 1_048_576.0;
    assert!(mib < 8.0 && mib * 4.0 > 8.0, "just under the cap: {mib} MiB");
    assert_eq!(logged("map: coarsened isle_big").len(), 1);
}

fn png_of(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    enc.write_header().unwrap().write_image_data(&data).unwrap();
    out
}

#[test]
fn an_authored_image_replaces_the_raster_pass_and_an_authored_tile_one_tile() {
    let w = isle("isle_auth", true);
    let e = env(&w);
    e.files.write().unwrap().insert("map/isle_auth/parchment.png".into(), png_of(64, 32, [200, 40, 40]));
    e.files.write().unwrap().insert("map/isle_auth/parchment/0/1_0.png".into(), png_of(256, 256, [10, 200, 10]));
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&e, dir.path(), BakeParams::default());
    let (l, s) = ids(&w);
    let bake = bake_layer(&b, &l, &s).unwrap();
    assert!(bake.index.authored);
    // Without a georeference record the image covers the layer's bounds: the colour is everywhere.
    let tile = px(&b, &w, t0(0, 0));
    assert_eq!(pixel(&tile, 10, 10), [200, 40, 40, 255]);
    assert_eq!(pixel(&px(&b, &w, t0(2, 1)), 5, 5), [200, 40, 40, 255]);
    // The vector pass still draws on it (the track at y = 640 m).
    let mid = px(&b, &w, t0(2, 0));
    assert_eq!(pixel(&mid, 100, 160 - 1), [255, 255, 0, 255]);
    // One authored tile is that tile, whole.
    let one = px(&b, &w, t0(1, 0));
    assert!(one.as_chunks::<4>().0.iter().all(|p| *p == [10, 200, 10, 255]));
    // Its parent is filtered from it.
    let up = px(&b, &w, TileId { level: 1, x: 0, y: 0 });
    assert_eq!(pixel(&up, 128, 0), [10, 200, 10, 255]);
    assert_eq!(w.heights_calls.load(Ordering::Relaxed), 0, "no terrain was read under an authored image");
}

#[test]
fn the_region_raster_reveals_exactly_its_cells_through_sf_map() {
    let w = isle("isle_reg", true);
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&env(&w), dir.path(), BakeParams::default());
    let (l, _) = ids(&w);
    let cells = RegionCells::decode(&product(&b, MAP_REGIONS, &regions_subject(&l))).unwrap();
    assert_eq!((cells.w, cells.h, cells.ids.as_slice()), (40, 20, ["reg_a".to_owned(), "reg_b".to_owned()].as_slice()));
    let mut raster = BakedRegions::default();
    raster.insert(l.clone(), cells);

    let params = MapParams::default();
    let regions = ["reg_a", "reg_b"].map(|n| (rid(n), MapRegion { id: rid(""), layer: l.clone(), name: LocKey(n.into()) }));
    let (book, issues) = MapBook::build([(rid("isle_reg"), w.layer.clone())], [], [], regions, [], &params);
    assert_eq!(issues, []);
    let ctx = MapCtx { book: &book, params: &params, raster: &raster };
    let mut reveal = MapReveal::default();
    let p = PlayerId::new(0).unwrap();
    reveal.apply(MapCommand::Reveal { player: p, layer: l.clone(), shape: RevealShape::Region(rid("reg_a")) }, &ctx).unwrap();
    let grid = &reveal.player(p).unwrap().fog[&l];
    for j in 0..20 {
        for i in 0..40 {
            assert_eq!(grid.is_set(i, j), i < 20, "cell {i},{j}");
        }
    }
    reveal.apply(MapCommand::Reveal { player: p, layer: l.clone(), shape: RevealShape::Region(rid("nowhere")) }, &ctx).unwrap();
    assert_eq!(reveal.player(p).unwrap().fog[&l].count(), 400, "an unknown region adds nothing");
    // The anchors are the centroids of the cells.
    let index = MapIndex::decode(&product(&b, MAP_INDEX, &index_subject(&l, &w.style_id))).unwrap();
    assert_eq!(index.region_anchors.len(), 2);
    assert!((index.region_anchors[0].at - v(640.0, 640.0)).length() < 1.0);
}

#[test]
fn a_style_changed_under_a_made_up_name_changes_the_pixels() {
    let w = isle("isle_style", true);
    let e = env(&w);
    let dir = tempfile::tempdir().unwrap();
    let before = px(&baker(&e, dir.path(), BakeParams::default()), &w, t0(1, 0));
    let same = px(&baker(&e, dir.path(), BakeParams::default()), &w, t0(1, 0));
    assert_eq!(before, same);
    *w.style.write().unwrap() = style(ColorRule::Height(vec![(-50.0, [0, 0, 0]), (100.0, [0, 255, 0])]), false);
    let b = baker(&e, dir.path(), BakeParams::default());
    let after = px(&b, &w, t0(1, 0));
    assert_ne!(before, after);
    // A land pixel is now green-tinted by the gradient.
    let land = pixel(&after, 64, 100);
    assert!(land[1] > land[0] && land[1] > land[2], "{land:?}");
}

#[test]
fn the_region_colour_rule_reads_the_raster() {
    let w = world("isle_rc", v(2560.0, 1280.0), 4.0, false, ColorRule::Regions(vec![[250, 0, 0], [0, 0, 250]]));
    *w.style.write().unwrap() = MapStyle { shade_strength: 0.0, ..style(ColorRule::Regions(vec![[250, 0, 0], [0, 0, 250]]), false) };
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&env(&w), dir.path(), BakeParams::default());
    // Land at the cone centre: west half is region 1 (red), the east region 2 (blue).
    let east = px(&b, &w, t0(1, 0));
    assert_eq!(pixel(&east, 70, 160), [0, 0, 250, 255]);
    assert_eq!(pixel(&east, 60, 160), [250, 0, 0, 255]);
}

/// 50 km at 8 m/px against the budgets (5 s, ~54 MiB). Prints, asserts nothing.
#[test]
#[ignore = "measurement: wall time and MiB of a 50 km layer at 8 m/px (budget 5 s, ~54 MiB)"]
fn measure_a_50_km_layer() {
    capture_log();
    let w = world("isle_50km", Vec2::splat(50_000.0), 8.0, false, ColorRule::Macro);
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&env(&w), dir.path(), BakeParams::default());
    let (l, s) = ids(&w);
    let started = std::time::Instant::now();
    let bake = bake_layer(&b, &l, &s).unwrap();
    println!(
        "50 km layer at {} m/px: {} levels, {} tiles, {:.1} MiB (budget ~54), {} ms in bake_layer, {} ms outside (budget 5000)",
        bake.index.m_per_px,
        bake.index.levels,
        bake.tiles.len(),
        bake.mib,
        bake.wall_ms,
        started.elapsed().as_millis()
    );
    for line in logged("map: bake isle_50km") {
        println!("{line}");
    }
}

/// Writes the finished level-0 map of the synthetic island for a person to look at.
#[test]
#[ignore = "writes a PNG for a person to look at"]
fn write_the_synthetic_map_as_a_png() {
    let w = isle("isle_png", true);
    *w.style.write().unwrap() = MapStyle {
        paper: Some(PaperStyle { strength: 0.1, grain_px: 5.0, seed: 3 }),
        ..style(ColorRule::Height(vec![(0.0, [196, 178, 120]), (40.0, [130, 150, 90]), (100.0, [240, 235, 225])]), false)
    };
    let dir = tempfile::tempdir().unwrap();
    let b = baker(&env(&w), dir.path(), BakeParams::default());
    let (l, s) = ids(&w);
    let bake = bake_layer(&b, &l, &s).unwrap();
    let (nx, ny) = bake.index.tiles_per_level[0];
    let (width, height) = (nx * 256, ny * 256);
    let mut image = vec![0u8; (width * height * 4) as usize];
    for (t, _) in bake.tiles.iter().filter(|(t, _)| t.level == 0) {
        let tile = px(&b, &w, *t);
        for row in 0..256usize {
            let at = (((t.y as usize * 256 + row) * width as usize) + t.x as usize * 256) * 4;
            image[at..at + 1024].copy_from_slice(&tile[row * 1024..(row + 1) * 1024]);
        }
    }
    let folder = Path::new("C:/Users/leogloglo/AppData/Local/Temp/claude/s/534406040316/scratchpad/map");
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join("synthetic_island_level0.png");
    let mut enc = png::Encoder::new(std::fs::File::create(&path).unwrap(), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&image).unwrap();
    println!("wrote {} ({width}x{height})", path.display());
}
