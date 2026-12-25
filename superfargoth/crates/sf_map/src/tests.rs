//! MAP1 tests (map.md "Tests"): synthetic layers, places and a synthetic region raster; made-up names,
//! no game data.

#![expect(clippy::cast_precision_loss, reason = "small test counts")]

use glam::Vec2;
use sf_ids::PlayerId;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables::{SetBy, Tunables};

use crate::*;

fn rid(s: &str) -> RecordId {
    RecordId::new(s)
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn p(i: u8) -> PlayerId {
    PlayerId::new(i).unwrap()
}

fn layer(id: &str, size: f32, cell: Option<f32>) -> MapLayer {
    MapLayer {
        id: MapLayerId::new(id),
        bounds_m: Rect2::new(Vec2::ZERO, Vec2::splat(size)),
        reveal_cell_m: cell,
        m_per_px: 4.0,
        style: rid("quiet"),
    }
}

fn kind(footprint: bool, priority: u8) -> PlaceKind {
    PlaceKind {
        icon: "icons/x.png".into(),
        label_class: "minor".into(),
        label_priority: priority,
        zoom_min: None,
        zoom_max: None,
        compass: CompassRule::Never,
        reveals_footprint: footprint,
    }
}

fn place(layer: &str, kind: &str, name: &str, pos: Vec2, discover: DiscoverRule) -> MapPlace {
    MapPlace {
        id: rid(""),
        layer: MapLayerId::new(layer),
        name: LocKey(format!("place-{name}")),
        match_name: name.into(),
        kind: rid(kind),
        pos,
        footprint: None,
        region: None,
        discover,
    }
}

fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
    vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]
}

/// Layer `ashfen` 1024 m at 64 m cells (16 x 16), `tarn` 512 m.
fn layers() -> Vec<(RecordId, MapLayer)> {
    vec![(rid("ashfen"), layer("ashfen", 1024.0, None)), (rid("tarn"), layer("tarn", 512.0, None))]
}

fn places() -> Vec<(RecordId, MapPlace)> {
    let mut inside = place("ashfen", "cairn", "Hollow Barrow", v(750.0, 750.0), DiscoverRule::Inside);
    inside.footprint = Some(square(700.0, 700.0, 900.0, 900.0));
    vec![
        (rid("p_always"), place("ashfen", "mark", "Old Ford", v(100.0, 100.0), DiscoverRule::Always)),
        (rid("p_near"), place("ashfen", "mark", "Gull Rock", v(500.0, 500.0), DiscoverRule::Near { radius_m: Some(50.0) })),
        (rid("p_inside"), inside),
        (rid("p_script"), place("ashfen", "mark", "gull Cove", v(900.0, 100.0), DiscoverRule::Scripted)),
        (rid("p_default"), place("ashfen", "mark", "Reed Gate", v(300.0, 900.0), DiscoverRule::Near { radius_m: None })),
        (rid("p_tarn"), place("tarn", "mark", "Tarn Hut", v(100.0, 100.0), DiscoverRule::Scripted)),
    ]
}

fn reveals() -> Vec<(RecordId, RevealRecord)> {
    let rec = |shapes: Vec<RevealShape>, places: &[&str]| RevealRecord {
        id: rid(""),
        layer: MapLayerId::new("ashfen"),
        shapes,
        places: places.iter().map(|s| rid(s)).collect(),
    };
    vec![
        (rid("map_west"), rec(vec![RevealShape::Region(rid("west"))], &["p_script"])),
        (rid("map_disc"), rec(vec![RevealShape::Disc { at: v(512.0, 512.0), r_m: 100.0 }], &[])),
    ]
}

fn regions() -> Vec<(RecordId, MapRegion)> {
    ["west", "east"]
        .iter()
        .map(|n| (rid(n), MapRegion { id: rid(""), layer: MapLayerId::new("ashfen"), name: LocKey((*n).into()) }))
        .collect()
}

fn book_with(layers: Vec<(RecordId, MapLayer)>, places: Vec<(RecordId, MapPlace)>, params: &MapParams) -> MapBook {
    let kinds = vec![(rid("mark"), kind(false, 1)), (rid("cairn"), kind(true, 5))];
    let places = places.into_iter().filter(|(_, p)| layers.iter().any(|(_, l)| l.id == p.layer)).collect::<Vec<_>>();
    let (book, issues) = MapBook::build(layers, kinds, places, regions(), reveals(), params);
    assert_eq!(issues, []);
    book
}

fn book(params: &MapParams) -> MapBook {
    book_with(layers(), places(), params)
}

/// West half (x < 512) is region 1, east region 2.
struct Halves;

impl RegionRaster for Halves {
    fn region_index_at(&self, layer: &MapLayerId, at: Vec2) -> u16 {
        if layer.0 != rid("ashfen") {
            0
        } else if at.x < 512.0 {
            1
        } else {
            2
        }
    }

    fn index_of(&self, _: &MapLayerId, region: &RecordId) -> Option<u16> {
        match region.as_str() {
            "west" => Some(1),
            "east" => Some(2),
            _ => None,
        }
    }
}

struct Env {
    book: MapBook,
    params: MapParams,
}

impl Env {
    fn new() -> Self {
        Self::with(MapParams::default())
    }

    fn with(params: MapParams) -> Self {
        Self { book: book(&params), params }
    }

    fn run(&self, reveal: &mut MapReveal, cmd: MapCommand) -> Vec<PlaceDiscovered> {
        reveal.apply(cmd, &MapCtx { book: &self.book, params: &self.params, raster: &Halves }).unwrap().discovered
    }

    fn explore(&self, reveal: &mut MapReveal, player: u8, layer: &str, at: Vec2) -> Vec<PlaceDiscovered> {
        self.run(reveal, MapCommand::Explore { player: p(player), layer: MapLayerId::new(layer), at })
    }
}

fn ashfen() -> MapLayerId {
    MapLayerId::new("ashfen")
}

fn grid<'a>(r: &'a MapReveal, player: u8, layer: &str) -> &'a RevealGrid {
    &r.player(p(player)).unwrap().fog[&MapLayerId::new(layer)]
}

fn ids(events: &[PlaceDiscovered]) -> Vec<&str> {
    events.iter().map(|e| e.place.as_str()).collect()
}

/// 100 km at 8 m would be 12500 cells wide, more than a texture holds (BG-412): the cells grow, the land stays covered.
#[test]
fn a_land_too_wide_for_a_texture_gets_larger_cells() {
    let dims = |w: f32, h: f32| RevealGrid::dims(&Rect2::new(Vec2::ZERO, v(w, h)), 8.0);
    assert_eq!(dims(65536.0, 100.0), (8.0, 8192, 13));
    assert_eq!(dims(100_000.0, 100.0), (16.0, 6250, 7));
}

#[test]
fn a_disc_reveals_exactly_the_cells_with_centres_within_r() {
    let mut g = RevealGrid::new(&Rect2::new(Vec2::ZERO, Vec2::splat(1024.0)), 64.0);
    assert_eq!((g.width(), g.height()), (16, 16));
    let (at, r) = (v(500.0, 530.0), 130.0);
    let new = g.stamp_disc(at, r);
    let mut expect = 0;
    for j in 0..16 {
        for i in 0..16 {
            let inside = g.cell_centre(i, j).distance(at) <= r;
            assert_eq!(g.is_set(i, j), inside, "cell {i},{j}");
            expect += u32::from(inside);
        }
    }
    assert!(expect > 8, "the fixture reveals something");
    assert_eq!((new, g.count() as u32), (expect, expect));
    assert_eq!(g.stamp_disc(at, r), 0, "a second stamp adds nothing");
}

#[test]
fn a_move_under_step_m_stamps_nothing_and_a_far_one_or_a_new_layer_does() {
    let env = Env::new();
    let mut r = MapReveal::default();
    env.explore(&mut r, 0, "ashfen", v(400.0, 400.0));
    let rev = grid(&r, 0, "ashfen").revision();
    assert!(rev > 0);
    env.explore(&mut r, 0, "ashfen", v(404.0, 400.0));
    assert_eq!(grid(&r, 0, "ashfen").revision(), rev, "4 m < step_m 8");
    env.explore(&mut r, 0, "ashfen", v(500.0, 400.0));
    assert!(grid(&r, 0, "ashfen").revision() > rev);
    env.explore(&mut r, 0, "tarn", v(500.0, 400.0));
    assert!(grid(&r, 0, "tarn").count() > 0, "a changed layer stamps at once");
    // An unknown surface (an interior) stamps nothing and is not an error.
    assert_eq!(env.explore(&mut r, 0, "cellar", v(1.0, 1.0)), []);
    assert!(!r.player(p(0)).unwrap().fog.contains_key(&MapLayerId::new("cellar")));
}

#[test]
fn apply_twice_is_once() {
    let env = Env::new();
    let mut r = MapReveal::default();
    let cmd = MapCommand::Apply { player: p(0), record: rid("map_disc") };
    env.run(&mut r, cmd.clone());
    let once = grid(&r, 0, "ashfen").clone();
    assert!(once.count() > 0);
    env.run(&mut r, cmd);
    assert_eq!(grid(&r, 0, "ashfen"), &once, "same bits and same revision");
    // Even after the fog was otherwise stamped away from the shape, an applied record is not re-applied.
    let events = env.run(&mut r, MapCommand::Apply { player: p(0), record: rid("map_west") });
    assert_eq!(ids(&events), ["p_script"]);
    assert_eq!(env.run(&mut r, MapCommand::Apply { player: p(0), record: rid("map_west") }), []);
    let err = r.apply(
        MapCommand::Apply { player: p(0), record: rid("nope") },
        &MapCtx { book: &env.book, params: &env.params, raster: &Halves },
    );
    assert_eq!(err, Err(MapError::UnknownRecord(rid("nope"))));
}

#[test]
fn region_reveals_exactly_its_raster_cells() {
    let env = Env::new();
    let mut r = MapReveal::default();
    env.run(&mut r, MapCommand::Reveal { player: p(0), layer: ashfen(), shape: RevealShape::Region(rid("west")) });
    let g = grid(&r, 0, "ashfen");
    for j in 0..16 {
        for i in 0..16 {
            assert_eq!(g.is_set(i, j), i < 8, "cell {i},{j}");
        }
    }
    // A region the raster does not know reveals nothing.
    env.run(&mut r, MapCommand::Reveal { player: p(1), layer: ashfen(), shape: RevealShape::Region(rid("ghost")) });
    assert_eq!(grid(&r, 1, "ashfen").count(), 0);
    // The whole layer.
    env.run(&mut r, MapCommand::Reveal { player: p(1), layer: ashfen(), shape: RevealShape::Layer });
    assert_eq!(grid(&r, 1, "ashfen").count(), 256);
}

#[test]
fn players_and_layers_are_isolated() {
    let env = Env::new();
    let mut r = MapReveal::default();
    env.explore(&mut r, 0, "ashfen", v(400.0, 400.0));
    env.explore(&mut r, 1, "ashfen", v(900.0, 900.0));
    assert!(grid(&r, 0, "ashfen").is_revealed(v(400.0, 400.0)) && !grid(&r, 0, "ashfen").is_revealed(v(900.0, 900.0)));
    assert!(grid(&r, 1, "ashfen").is_revealed(v(900.0, 900.0)) && !grid(&r, 1, "ashfen").is_revealed(v(400.0, 400.0)));
    assert!(!r.player(p(0)).unwrap().fog.contains_key(&MapLayerId::new("tarn")));
    env.run(&mut r, MapCommand::Discover { player: p(0), filter: PlaceFilter::Id(rid("p_script")) });
    assert!(r.is_discovered(p(0), &rid("p_script")) && !r.is_discovered(p(1), &rid("p_script")));
}

#[test]
fn shared_reveal_is_the_union_and_fires_per_player() {
    let env = Env::with(MapParams { shared_reveal: true, ..MapParams::default() });
    let mut r = MapReveal::default();
    env.run(&mut r, MapCommand::Explore { player: p(1), layer: ashfen(), at: v(50.0, 50.0) });
    env.explore(&mut r, 0, "ashfen", v(520.0, 500.0));
    // Both players have both stamps.
    for who in [0, 1] {
        assert!(grid(&r, who, "ashfen").is_revealed(v(50.0, 50.0)), "player {who}");
        assert!(grid(&r, who, "ashfen").is_revealed(v(520.0, 500.0)), "player {who}");
    }
    assert_eq!(grid(&r, 0, "ashfen"), grid(&r, 1, "ashfen"));
    assert!(r.is_discovered(p(0), &rid("p_near")) && r.is_discovered(p(1), &rid("p_near")));
    // A script discovery lands on both, one event each.
    let events = env.run(&mut r, MapCommand::Discover { player: p(0), filter: PlaceFilter::Id(rid("p_script")) });
    assert_eq!(events.iter().map(|e| e.player).collect::<Vec<_>>(), [p(0), p(1)]);
    // A latecomer starts from the party's knowledge, silently.
    let mut late = r.clone();
    let ctx = MapCtx { book: &env.book, params: &env.params, raster: &Halves };
    assert_eq!(late.join(p(2), &ctx), []);
    assert_eq!(grid(&late, 2, "ashfen"), grid(&r, 0, "ashfen"));
    assert!(late.is_discovered(p(2), &rid("p_script")));
}

#[test]
fn each_discover_rule_fires_once_per_player_and_place() {
    let env = Env::new();
    let mut r = MapReveal::default();
    // Always: at join, once.
    let ctx = MapCtx { book: &env.book, params: &env.params, raster: &Halves };
    let joined = r.join(p(0), &ctx);
    assert_eq!(joined, [PlaceDiscovered { player: p(0), place: rid("p_always"), cause: DiscoverCause::Always }]);
    assert_eq!(r.join(p(0), &ctx), [], "joining again changes nothing");
    // Near: within 50 m fires, outside does not; again later fires nothing.
    assert_eq!(env.explore(&mut r, 0, "ashfen", v(500.0, 560.0)), []);
    let near = env.explore(&mut r, 0, "ashfen", v(500.0, 545.0));
    assert_eq!(near, [PlaceDiscovered { player: p(0), place: rid("p_near"), cause: DiscoverCause::Near }]);
    assert_eq!(env.explore(&mut r, 0, "ashfen", v(500.0, 500.0)), []);
    // Near without a radius uses map.place.discover_radius_m (60).
    assert_eq!(env.explore(&mut r, 0, "ashfen", v(300.0, 835.0)), []);
    assert_eq!(ids(&env.explore(&mut r, 0, "ashfen", v(300.0, 850.0))), ["p_default"]);
    // Inside: the footprint, and the cairn kind reveals it.
    assert!(!r.player(p(0)).unwrap().is_revealed(&ashfen(), v(860.0, 860.0)));
    let inside = env.explore(&mut r, 0, "ashfen", v(710.0, 710.0));
    assert_eq!(inside, [PlaceDiscovered { player: p(0), place: rid("p_inside"), cause: DiscoverCause::Inside }]);
    assert!(r.player(p(0)).unwrap().is_revealed(&ashfen(), v(860.0, 860.0)), "the footprint cell is revealed");
    // Scripted: only by Discover.
    assert!(!r.is_discovered(p(0), &rid("p_script")));
    let s = env.run(&mut r, MapCommand::Discover { player: p(0), filter: PlaceFilter::Id(rid("p_script")) });
    assert_eq!(s, [PlaceDiscovered { player: p(0), place: rid("p_script"), cause: DiscoverCause::Script }]);
    assert_eq!(env.run(&mut r, MapCommand::Discover { player: p(0), filter: PlaceFilter::Id(rid("p_script")) }), []);
    // A second player discovers independently.
    assert_eq!(ids(&env.explore(&mut r, 1, "ashfen", v(500.0, 545.0))), ["p_always", "p_near"]);
}

#[test]
fn name_prefix_is_case_insensitive_and_all_discovers_every_place() {
    let env = Env::new();
    let mut r = MapReveal::default();
    let events = env.run(&mut r, MapCommand::Discover { player: p(0), filter: PlaceFilter::NamePrefix("GULL".into()) });
    let mut got = ids(&events).into_iter().filter(|i| *i != "p_always").collect::<Vec<_>>();
    got.sort_unstable();
    assert_eq!(got, ["p_near", "p_script"]);
    let rest = env.run(&mut r, MapCommand::Discover { player: p(0), filter: PlaceFilter::All });
    assert_eq!(rest.len(), 6 - 3, "everything not yet known (p_always came at join)");
    let layer = env.run(&mut r, MapCommand::Discover { player: p(1), filter: PlaceFilter::Layer(MapLayerId::new("tarn")) });
    assert!(ids(&layer).contains(&"p_tarn") && !ids(&layer).contains(&"p_script"));
}

fn busy(env: &Env) -> MapReveal {
    let mut r = MapReveal::default();
    env.explore(&mut r, 0, "ashfen", v(500.0, 545.0));
    env.explore(&mut r, 0, "ashfen", v(710.0, 710.0));
    env.explore(&mut r, 0, "tarn", v(100.0, 100.0));
    env.run(&mut r, MapCommand::Apply { player: p(0), record: rid("map_west") });
    env.explore(&mut r, 1, "ashfen", v(900.0, 900.0));
    r
}

fn busy_one(env: &Env) -> MapReveal {
    let mut r = MapReveal::default();
    env.explore(&mut r, 0, "ashfen", v(500.0, 545.0));
    r
}

#[test]
fn the_save_round_trips_bit_identical() {
    let env = Env::new();
    let r = busy(&env);
    let save = MapSave::capture(&r);
    let bytes = postcard::to_stdvec(&save).unwrap();
    let back: MapSave = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(back, save);
    let (loaded, report) = back.apply(&env.book).unwrap();
    assert_eq!(report, LoadReport::default());
    assert_eq!(loaded, r, "the last place on a map too");
    assert_eq!(postcard::to_stdvec(&MapSave::capture(&loaded)).unwrap(), bytes);
    // Runs are compact: a disc is a few runs per row, one byte each at this size.
    let one = busy_one(&env);
    assert!(MapSave::capture(&one).players[0].grids[0].runs.len() <= 2 * 16);
}

#[test]
fn a_newer_or_zero_version_is_refused() {
    let env = Env::new();
    let mut save = MapSave::capture(&MapReveal::default());
    save.version = SAVE_VERSION + 1;
    assert_eq!(save.clone().apply(&env.book).unwrap_err(), SaveError::Newer(SAVE_VERSION + 1));
    save.version = 0;
    assert_eq!(save.apply(&env.book).unwrap_err(), SaveError::Zero);
    let r = busy(&env);
    let mut bad = MapSave::capture(&r);
    bad.players[0].grids[0].runs = vec![1, 1];
    assert!(matches!(bad.apply(&env.book), Err(SaveError::CorruptGrid(_))));
}

#[test]
fn load_drops_removed_places_records_and_layers() {
    let env = Env::new();
    let r = busy(&env);
    let mut pm = r.player(p(0)).unwrap().clone();
    pm.pins = PinBook { pins: vec![pin(1, "ashfen"), pin(2, "tarn")], next_id: 3 };
    let mut r = r;
    r.insert_player(p(0), pm);
    let save = MapSave::capture(&r);
    // The data lost layer tarn, place p_near and record map_west.
    let kept: Vec<_> = places().into_iter().filter(|(i, pl)| i.as_str() != "p_near" && pl.layer == ashfen()).collect();
    let new_book = {
        let kinds = vec![(rid("mark"), kind(false, 1)), (rid("cairn"), kind(true, 5))];
        let only_disc: Vec<_> = reveals().into_iter().filter(|(i, _)| i.as_str() == "map_disc").collect();
        MapBook::build(vec![(rid("ashfen"), layer("ashfen", 1024.0, None))], kinds, kept, regions(), only_disc, &env.params).0
    };
    let (loaded, report) = save.apply(&new_book).unwrap();
    assert_eq!(report.dropped_layers, [MapLayerId::new("tarn")]);
    assert_eq!(report.dropped_places, [rid("p_near")]);
    assert_eq!(report.dropped_records, [rid("map_west")]);
    assert_eq!(report.dropped_pins, 1);
    let pm = loaded.player(p(0)).unwrap();
    assert!(!pm.places.contains(&rid("p_near")) && pm.places.contains(&rid("p_inside")));
    assert!(!pm.fog.contains_key(&MapLayerId::new("tarn")));
    assert_eq!(pm.pins.pins().len(), 1);
    assert_eq!(pm.pins.next_id(), 3, "ids are never reused");
}

fn pin(id: u32, layer: &str) -> MapPin {
    MapPin { id: PinId(id), layer: MapLayerId::new(layer), pos: v(5.0, 5.0), icon: rid("flag"), text: None, tracked: false }
}

#[test]
fn a_changed_grid_is_resampled_conservatively() {
    let env = Env::new();
    let mut r = MapReveal::default();
    env.explore(&mut r, 0, "ashfen", v(500.0, 500.0));
    let save = MapSave::capture(&r);
    let src = grid(&r, 0, "ashfen").clone();
    // Finer cells: every source cell becomes exactly 4 revealed target cells.
    let fine = book_with(vec![(rid("ashfen"), layer("ashfen", 1024.0, Some(32.0)))], places(), &env.params);
    let (loaded, report) = save.clone().apply(&fine).unwrap();
    assert_eq!(report.resampled, [ashfen()]);
    let g = grid(&loaded, 0, "ashfen");
    assert_eq!((g.width(), g.cell_m()), (32, 32.0));
    assert_eq!(g.count(), src.count() * 4);
    for j in 0..32 {
        for i in 0..32 {
            assert_eq!(g.is_set(i, j), src.is_set(i / 2, j / 2), "cell {i},{j}");
        }
    }
    // Coarser cells: a target cell is revealed when any of its source cells was.
    let coarse = book_with(vec![(rid("ashfen"), layer("ashfen", 1024.0, Some(128.0)))], places(), &env.params);
    let (loaded, _) = save.clone().apply(&coarse).unwrap();
    let g = grid(&loaded, 0, "ashfen");
    for j in 0..8 {
        for i in 0..8 {
            let any = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().any(|(a, b)| src.is_set(i * 2 + a, j * 2 + b));
            assert_eq!(g.is_set(i, j), any, "cell {i},{j}");
        }
    }
    // Shifted bounds: each source cell reveals every target cell it overlaps, never fewer.
    let mut shifted = layer("ashfen", 1024.0, None);
    shifted.bounds_m = Rect2::new(v(-32.0, -32.0), v(992.0, 992.0));
    let book = book_with(vec![(rid("ashfen"), shifted)], places(), &env.params);
    let (loaded, _) = save.apply(&book).unwrap();
    let g = grid(&loaded, 0, "ashfen");
    for j in 0..16 {
        for i in 0..16 {
            if src.is_set(i, j) {
                let lo = src.origin() + v(i as f32, j as f32) * 64.0;
                for probe in [lo + v(1.0, 1.0), lo + v(63.0, 1.0), lo + v(1.0, 63.0), lo + v(63.0, 63.0)] {
                    assert!(g.is_revealed(probe), "{probe}");
                }
            }
        }
    }
    assert!(g.count() > src.count());
}

#[test]
fn a_new_always_place_is_discovered_on_load() {
    let env = Env::new();
    let r = busy(&env);
    let save = MapSave::capture(&r);
    let mut more = places();
    more.push((rid("p_new"), place("ashfen", "mark", "New Pier", v(5.0, 5.0), DiscoverRule::Always)));
    let book = book_with(layers(), more, &env.params);
    let (loaded, report) = save.apply(&book).unwrap();
    assert!(report.discovered.iter().all(|e| e.place == rid("p_new")) && report.discovered.len() == 2);
    assert!(loaded.is_discovered(p(1), &rid("p_new")));
}

#[test]
fn a_tunable_override_changes_the_stamp_and_the_discovery() {
    let mut store = Tunables::default();
    MapParams::register(&mut store).unwrap();
    assert_eq!(MapParams::from_store(&store).unwrap(), MapParams::default());
    let count = |params: MapParams| {
        let env = Env::with(params);
        let mut r = MapReveal::default();
        env.explore(&mut r, 0, "ashfen", v(300.0, 835.0));
        (grid(&r, 0, "ashfen").count(), r.is_discovered(p(0), &rid("p_default")))
    };
    let (base_cells, base_found) = count(MapParams::default());
    let id = store.id_of(&REVEAL_RADIUS_M).unwrap();
    store.write(id, 300.0, SetBy::Mod).unwrap();
    let id = store.id_of(&DISCOVER_RADIUS_M).unwrap();
    store.write(id, 100.0, SetBy::Mod).unwrap();
    let id = store.id_of(&SHARED_REVEAL).unwrap();
    store.write(id, true, SetBy::Mod).unwrap();
    let params = MapParams::from_store(&store).unwrap();
    assert!(params.shared_reveal);
    let (cells, found) = count(params);
    assert!(cells > base_cells, "{cells} > {base_cells}");
    assert!(!base_found && found, "65 m away: outside 60, inside 100");
}

#[test]
fn a_record_override_under_a_made_up_name_changes_the_fog() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    register_kinds(&mut db).unwrap();
    let define = |kind: &str, id: &str, value: String| format!(r#"[define(kind: "{kind}", id: "{id}", value: {value})]"#);
    let base: Vec<String> = vec![
        define(LAYER_KIND, "ashfen", ron::to_string(&layer("ashfen", 1024.0, None)).unwrap()),
        define(PLACE_KIND_KIND, "cairn", ron::to_string(&kind(true, 5)).unwrap()),
        define(PLACE_KIND, "p_inside", ron::to_string(&places()[2].1).unwrap()),
    ];
    let src = db.add_source("base", &[]);
    for text in &base {
        assert_eq!(apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap().errors, []);
    }
    let fog_after_walk = |db: &RecordDb| {
        let params = MapParams::default();
        let (book, issues) = MapBook::from_records(db, &params);
        assert_eq!(issues, []);
        assert_eq!(book.place(&rid("p_inside")).unwrap().id, rid("p_inside"), "the record id names the place");
        let mut r = MapReveal::default();
        r.apply(
            MapCommand::Explore { player: p(0), layer: ashfen(), at: v(705.0, 705.0) },
            &MapCtx { book: &book, params: &params, raster: &NoRaster },
        )
        .unwrap();
        r.player(p(0)).unwrap().is_revealed(&ashfen(), v(860.0, 860.0))
    };
    assert!(fog_after_walk(&db), "the cairn kind reveals its footprint");
    // A later mod redefines the kind: no footprint reveal. One more kind or place is just one more record.
    let mod_src = db.add_source("mod", &[]);
    let text = define(PLACE_KIND_KIND, "cairn", ron::to_string(&kind(false, 5)).unwrap());
    assert_eq!(apply_record_file(&mut db, mod_src, &text, RecordFormat::Ron).unwrap().errors, []);
    assert!(!fog_after_walk(&db), "the mod's kind won");
}

#[test]
fn a_place_on_a_missing_layer_is_dropped_and_reported() {
    let mut bad = places();
    bad.push((rid("p_lost"), place("nowhere", "mark", "Lost", v(1.0, 1.0), DiscoverRule::Always)));
    let kinds = vec![(rid("mark"), kind(false, 1))];
    let (book, issues) = MapBook::build(layers(), kinds, bad, regions(), reveals(), &MapParams::default());
    assert!(issues.contains(&BuildIssue::PlaceUnknownLayer { place: rid("p_lost"), layer: MapLayerId::new("nowhere") }));
    assert!(issues.iter().any(|i| matches!(i, BuildIssue::PlaceUnknownKind { place, .. } if place.as_str() == "p_inside")));
    assert!(book.place(&rid("p_lost")).is_none());
}

#[test]
#[ignore = "measurement: map.md Budgets (Explore stamp <= 2 us, discovery <= 5 us per player); prints, never asserts"]
fn measure_stamp_and_discovery() {
    use std::time::Instant;
    let params = MapParams::default();
    let layers = vec![(rid("big"), layer("big", 50_000.0, None))];
    // 2000 places over 50 km, a mix of rules.
    let places: Vec<_> = (0..2000)
        .map(|i| {
            let (x, y) = ((i * 7919 % 50_000) as f32, (i * 104_729 % 50_000) as f32);
            let rule = if i % 3 == 0 { DiscoverRule::Near { radius_m: None } } else { DiscoverRule::Scripted };
            (rid(&format!("pl{i}")), place("big", "mark", &format!("n{i}"), v(x, y), rule))
        })
        .collect();
    let t = Instant::now();
    let (book, _) = MapBook::build(layers, vec![(rid("mark"), kind(false, 1))], places, vec![], vec![], &params);
    println!("book build (2000 places): {:?}", t.elapsed());
    let mut r = MapReveal::default();
    let ctx = MapCtx { book: &book, params: &params, raster: &NoRaster };
    let big = MapLayerId::new("big");
    r.apply(MapCommand::Explore { player: p(0), layer: big.clone(), at: v(10.0, 10.0) }, &ctx).unwrap();
    let n = 20_000;
    let t = Instant::now();
    for k in 0..n {
        // Walk on: each call is a fresh stamp (more than step_m from the last), mostly over fog.
        let at = v(10.0 + (k as f32) * 9.0 % 49_000.0, 10.0 + (k as f32 / 100.0).floor() * 9.0);
        r.apply(MapCommand::Explore { player: p(0), layer: big.clone(), at }, &ctx).unwrap();
    }
    println!("Explore (stamp r=120 m + discovery), per call: {:?}", t.elapsed() / n);
    let t = Instant::now();
    for _ in 0..n {
        r.apply(MapCommand::Explore { player: p(0), layer: big.clone(), at: v(10.0, 10.0) }, &ctx).unwrap();
    }
    println!("Explore under step_m (one distance check), per call: {:?}", t.elapsed() / n);
    let save = MapSave::capture(&r);
    let bytes = postcard::to_stdvec(&save).unwrap();
    println!("save: {} bytes, grid {} cells", bytes.len(), r.player(p(0)).unwrap().fog[&big].bits().len());
    let t = Instant::now();
    let _ = save.apply(&book).unwrap();
    println!("load: {:?}", t.elapsed());
}
