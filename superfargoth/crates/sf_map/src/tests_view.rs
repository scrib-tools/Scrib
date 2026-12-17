//! `MAP3a` tests (map.md "Tests"): the view-model, label declutter and pins; synthetic data only.

#![expect(clippy::float_cmp, reason = "the compared values are exact in binary")]

use std::collections::HashSet;

use glam::Vec2;
use sf_ids::PlayerId;
use sf_records::RecordId;

use crate::*;

fn rid(s: &str) -> RecordId {
    RecordId::new(s)
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// 4096 m, 4 m per pixel: a 1024 m tile at level 0, one tile at level 2.
fn layer() -> MapLayer {
    MapLayer {
        id: MapLayerId::new("ashfen"),
        bounds_m: Rect2::new(Vec2::ZERO, Vec2::splat(4096.0)),
        reveal_cell_m: None,
        m_per_px: 4.0,
        style: rid("quiet"),
    }
}

struct All;
impl TileSource for All {
    fn has_tile(&self, _: &MapLayerId, _: TileId) -> bool {
        true
    }
}

struct Only(HashSet<TileId>);
impl TileSource for Only {
    fn has_tile(&self, _: &MapLayerId, t: TileId) -> bool {
        self.0.contains(&t)
    }
}

fn t(level: u8, x: u32, y: u32) -> TileId {
    TileId { level, x, y }
}

const VP: Vec2 = Vec2::new(512.0, 512.0);

fn view_at(centre: Vec2, zoom: f32) -> MapView {
    MapView { layer: MapLayerId::new("ashfen"), centre, zoom }
}

#[test]
fn the_visible_tile_set_follows_viewport_and_zoom() {
    let l = layer();
    assert_eq!(MapView::top_level(&l), 2);
    // 0.25 px/m = one texel per 4 m: level 0; 512 px show 2048 m = 2 x 2 tiles with exact screen rects.
    let tiles = view_at(v(2048.0, 2048.0), 0.25).visible_tiles(&l, VP, &All);
    let ids: Vec<_> = tiles.iter().map(|t| t.tile).collect();
    assert_eq!(ids, [t(0, 1, 1), t(0, 2, 1), t(0, 1, 2), t(0, 2, 2)]);
    assert_eq!(tiles[0].rect, ScreenRect { min: v(0.0, 0.0), max: v(256.0, 256.0) });
    assert_eq!(tiles[3].rect, ScreenRect { min: v(256.0, 256.0), max: v(512.0, 512.0) });
    // The whole layer in 512 px (0.125 px/m): level 1 (8 m texels), 2 x 2 tiles of 2048 m.
    let tiles = view_at(v(2048.0, 2048.0), 0.125).visible_tiles(&l, VP, &All);
    assert_eq!(tiles.iter().map(|t| t.tile).collect::<Vec<_>>(), [t(1, 0, 0), t(1, 1, 0), t(1, 0, 1), t(1, 1, 1)]);
    // An unclamped view hanging off the corner: only the tiles that exist.
    let tiles = view_at(v(256.0, 256.0), 0.25).visible_tiles(&l, VP, &All);
    assert_eq!(tiles.iter().map(|t| t.tile).collect::<Vec<_>>(), [t(0, 0, 0), t(0, 1, 0), t(0, 0, 1), t(0, 1, 1)]);
    let tiles = view_at(v(-5000.0, 2048.0), 0.25).visible_tiles(&l, VP, &All);
    assert_eq!(tiles, [], "wholly outside the layer");
    // Magnified past the finest tile stays on level 0.
    let tiles = view_at(v(2048.0, 2048.0), 1.0).visible_tiles(&l, VP, &All);
    assert!(tiles.iter().all(|t| t.tile.level == 0) && tiles.len() == 4);
}

#[test]
fn a_missing_tile_shows_its_loaded_parent_once() {
    let l = layer();
    let v0 = view_at(v(2048.0, 2048.0), 0.25);
    // Level 0 tile (1,1) is missing; its level-1 parent (0,0) is loaded; the other three are there.
    let src = Only([t(0, 2, 1), t(0, 1, 2), t(0, 2, 2), t(1, 0, 0)].into_iter().collect());
    let tiles = v0.visible_tiles(&l, VP, &src);
    let fallback = tiles.iter().find(|x| x.tile == t(1, 0, 0)).expect("the parent stands in");
    assert_eq!(fallback.wanted, t(0, 1, 1));
    assert_eq!(fallback.rect, ScreenRect { min: v(-256.0, -256.0), max: v(256.0, 256.0) });
    assert_eq!(tiles.len(), 4);
    assert_eq!(tiles[0].tile, t(1, 0, 0), "coarse tiles draw first");
    // All four missing, one ancestor loaded: it is returned once.
    let src = Only([t(2, 0, 0)].into_iter().collect());
    let tiles = v0.visible_tiles(&l, VP, &src);
    assert_eq!(tiles.iter().map(|t| t.tile).collect::<Vec<_>>(), [t(2, 0, 0)]);
    // Nothing loaded at any level: nothing to draw.
    assert_eq!(v0.visible_tiles(&l, VP, &Only(HashSet::new())), []);
}

#[test]
fn zoom_and_pan_are_clamped() {
    let l = layer();
    let params = MapParams::default();
    // Zoom in range: 512 / 4096 = 0.125 .. max_magnify 4 / 4 m = 1.0
    assert_eq!(MapView::zoom_min(&l, VP, &params), 0.125);
    assert_eq!(MapView::zoom_max(&l, &params), 1.0);
    let mut view = view_at(v(-9999.0, 99999.0), 50.0);
    view.clamp(&l, VP, &params);
    assert_eq!(view.zoom, 1.0);
    assert_eq!(view.centre, v(256.0, 4096.0 - 256.0), "the view stays inside the layer");
    view.zoom = 0.001;
    view.clamp(&l, VP, &params);
    assert_eq!((view.zoom, view.centre), (0.125, v(2048.0, 2048.0)), "the whole layer fits: centred");
    // A viewport wider than the layer centres that axis.
    let mut wide = view_at(v(0.0, 0.0), 0.125);
    wide.clamp(&l, v(2048.0, 256.0), &params);
    assert_eq!(wide.centre.x, 2048.0);
    // Pan: a drag moves the map with the cursor, then clamps.
    let mut view = view_at(v(2048.0, 2048.0), 0.5);
    view.pan_px(v(100.0, -50.0), &l, VP, &params);
    assert_eq!(view.centre, v(2048.0 - 200.0, 2048.0 + 100.0));
    view.pan_px(v(1.0e6, 0.0), &l, VP, &params);
    assert_eq!(view.centre.x, 512.0, "half the viewport in metres from the edge");
}

#[test]
fn zoom_about_the_cursor_keeps_the_point_under_it() {
    let l = layer();
    let params = MapParams::default();
    let mut view = view_at(v(2048.0, 2048.0), 0.25);
    let cursor = v(400.0, 150.0);
    let before = view.screen_to_world(cursor, VP);
    view.zoom_about(cursor, 2.0, &l, VP, &params);
    assert_eq!(view.zoom, 0.5);
    assert!(view.screen_to_world(cursor, VP).distance(before) < 1e-2);
    // Past the limit the zoom stops, the view stays valid.
    view.zoom_about(cursor, 100.0, &l, VP, &params);
    assert_eq!(view.zoom, 1.0);
}

fn cand(id: &str, priority: u8, x: f32, y: f32) -> LabelCandidate {
    LabelCandidate {
        id: rid(id),
        priority,
        rect: ScreenRect { min: v(x, y), max: v(x + 80.0, y + 20.0) },
    }
}

#[test]
fn declutter_is_greedy_by_priority_then_id_and_independent_of_input_order() {
    let base = vec![
        cand("c_low", 1, 10.0, 10.0),
        cand("a_high", 9, 50.0, 10.0),
        cand("b_high", 9, 60.0, 14.0),
        cand("d_far", 1, 400.0, 400.0),
        cand("e_gap", 2, 140.0, 10.0), // 10 px right of a_high's edge: inside the 12 px gap
        cand("f_clear", 2, 170.0, 10.0), // 40 px clear
    ];
    let expect = ["a_high", "f_clear", "d_far"];
    let run = |labels: Vec<LabelCandidate>| declutter(labels, 12.0).into_iter().map(|l| l.id.to_string()).collect::<Vec<_>>();
    assert_eq!(run(base.clone()), expect);
    let mut rev = base.clone();
    rev.reverse();
    assert_eq!(run(rev), expect);
    let mut rot = base;
    rot.rotate_left(2);
    assert_eq!(run(rot), expect);
    // With no gap the near-miss survives.
    let ids: Vec<_> = declutter(vec![cand("a", 9, 50.0, 10.0), cand("e", 2, 140.0, 10.0)], 0.0).iter().map(|l| l.id.to_string()).collect();
    assert_eq!(ids, ["a", "e"]);
}

fn kinds() -> Vec<(RecordId, PlaceKind)> {
    let k = |priority, zoom_min| PlaceKind {
        icon: String::new(),
        label_class: String::new(),
        label_priority: priority,
        zoom_min,
        zoom_max: None,
        compass: CompassRule::Never,
        reveals_footprint: false,
    };
    vec![(rid("big"), k(9, None)), (rid("small"), k(1, Some(0.5)))]
}

fn place(kind: &str, pos: Vec2) -> MapPlace {
    MapPlace {
        id: rid(""),
        layer: MapLayerId::new("ashfen"),
        name: LocKey("n".into()),
        match_name: String::new(),
        kind: rid(kind),
        pos,
        footprint: None,
        region: None,
        discover: DiscoverRule::Scripted,
    }
}

#[test]
fn only_discovered_places_become_labels_and_kinds_gate_by_zoom() {
    let l = layer();
    let places = vec![
        (rid("seen_big"), place("big", v(2048.0, 2048.0))),
        (rid("seen_small"), place("small", v(2100.0, 2048.0))),
        (rid("unseen"), place("big", v(2000.0, 2000.0))),
        (rid("offscreen"), place("big", v(10.0, 10.0))),
    ];
    let params = MapParams::default();
    let (book, issues) = MapBook::build(vec![(rid("ashfen"), l.clone())], kinds(), places, vec![], vec![], &params);
    assert_eq!(issues, []);
    let ctx = MapCtx { book: &book, params: &params, raster: &NoRaster };
    let mut reveal = MapReveal::default();
    let me = PlayerId::HOST;
    for id in ["seen_big", "seen_small", "offscreen"] {
        reveal.apply(MapCommand::Discover { player: me, filter: PlaceFilter::Id(rid(id)) }, &ctx).unwrap();
    }
    let measure = |_: &MapPlace| v(60.0, 16.0);
    let ids = |view: &MapView| {
        let mut c = view.label_candidates(&book, &reveal, me, VP, &measure);
        c.sort_by(|a, b| a.id.cmp(&b.id));
        c.into_iter().map(|c| c.id.to_string()).collect::<Vec<_>>()
    };
    // Zoomed out under the small kind's zoom_min (0.5): only the big one; off-screen and unknown never.
    assert_eq!(ids(&view_at(v(2048.0, 2048.0), 0.25)), ["seen_big"]);
    assert_eq!(ids(&view_at(v(2048.0, 2048.0), 0.75)), ["seen_big", "seen_small"]);
    let kept = declutter(view_at(v(2048.0, 2048.0), 0.75).label_candidates(&book, &reveal, me, VP, &measure), 12.0);
    assert_eq!(kept.iter().map(|c| c.id.to_string()).collect::<Vec<_>>(), ["seen_big"], "the small one is 39 px away: it clashes");
    // Another player's discoveries are not mine.
    let other = PlayerId::new(1).unwrap();
    assert_eq!(view_at(v(2048.0, 2048.0), 0.75).label_candidates(&book, &reveal, other, VP, &measure), []);
}

fn pin(layer: &str, tracked: bool, text: Option<&str>) -> PinOp {
    PinOp::Add(NewPin { layer: MapLayerId::new(layer), pos: v(1.0, 2.0), icon: rid("flag"), text: text.map(Into::into), tracked })
}

const LIMITS: PinLimits = PinLimits { max: 3, tracked_max: 1 };

#[test]
fn pins_fill_to_max_then_refuse_and_ids_are_not_reused() {
    let mut book = PinBook::default();
    let a = book.apply(pin("ashfen", false, None), LIMITS).unwrap().unwrap();
    let b = book.apply(pin("ashfen", false, None), LIMITS).unwrap().unwrap();
    let c = book.apply(pin("ashfen", false, None), LIMITS).unwrap().unwrap();
    assert_eq!((a, b, c), (PinId(0), PinId(1), PinId(2)));
    assert_eq!(book.apply(pin("ashfen", false, None), LIMITS), Err(PinError::PinsFull));
    assert_eq!(book.pins().len(), 3);
    book.apply(PinOp::Remove(b), LIMITS).unwrap();
    let d = book.apply(pin("ashfen", false, None), LIMITS).unwrap().unwrap();
    assert_eq!(d, PinId(3), "the freed id 1 is not handed out again");
    assert_eq!(book.apply(PinOp::Remove(b), LIMITS), Err(PinError::NotFound(b)));
    // A cap of zero refuses everything.
    assert_eq!(PinBook::default().apply(pin("ashfen", false, None), PinLimits { max: 0, tracked_max: 0 }), Err(PinError::PinsFull));
}

#[test]
fn pin_text_is_clamped_and_edits_apply() {
    let mut book = PinBook::default();
    let long = "é".repeat(100);
    let id = book.apply(pin("ashfen", false, Some(&long)), LIMITS).unwrap().unwrap();
    assert_eq!(book.get(id).unwrap().text.as_ref().unwrap().chars().count(), PIN_TEXT_MAX);
    book.apply(PinOp::Edit { id, pos: Some(v(9.0, 9.0)), icon: Some(rid("skull")), text: Some(Some("x".repeat(70))) }, LIMITS).unwrap();
    let p = book.get(id).unwrap();
    assert_eq!((p.pos, p.icon.as_str(), p.text.as_ref().unwrap().len()), (v(9.0, 9.0), "skull", PIN_TEXT_MAX));
    book.apply(PinOp::Edit { id, pos: None, icon: None, text: Some(None) }, LIMITS).unwrap();
    assert_eq!(book.get(id).unwrap().text, None);
    assert_eq!(book.apply(PinOp::Edit { id: PinId(99), pos: None, icon: None, text: None }, LIMITS), Err(PinError::NotFound(PinId(99))));
}

#[test]
fn tracked_pins_obey_tracked_max() {
    let mut book = PinBook::default();
    let a = book.apply(pin("ashfen", true, None), LIMITS).unwrap().unwrap();
    assert_eq!(book.apply(pin("ashfen", true, None), LIMITS), Err(PinError::TrackedFull));
    assert_eq!(book.pins().len(), 1, "a refused add leaves nothing");
    let b = book.apply(pin("ashfen", false, None), LIMITS).unwrap().unwrap();
    assert_eq!(book.apply(PinOp::SetTracked { id: b, tracked: true }, LIMITS), Err(PinError::TrackedFull));
    book.apply(PinOp::SetTracked { id: a, tracked: false }, LIMITS).unwrap();
    book.apply(PinOp::SetTracked { id: b, tracked: true }, LIMITS).unwrap();
    assert_eq!(book.tracked_count(), 1);
    // Tracking the already tracked pin is fine.
    book.apply(PinOp::SetTracked { id: b, tracked: true }, LIMITS).unwrap();
}

#[test]
fn pins_round_trip_and_a_pin_on_a_removed_layer_is_dropped() {
    let params = MapParams { pins_max: 5, pins_tracked_max: 2, ..MapParams::default() };
    let layers = vec![(rid("ashfen"), layer()), (rid("tarn"), MapLayer { id: MapLayerId::new("tarn"), ..layer() })];
    let (book, _) = MapBook::build(layers, vec![], vec![], vec![], vec![], &params);
    let ctx = MapCtx { book: &book, params: &params, raster: &NoRaster };
    let me = PlayerId::HOST;
    let mut reveal = MapReveal::default();
    let mut ids = Vec::new();
    for (l, tracked) in [("ashfen", true), ("tarn", false), ("ashfen", false)] {
        ids.push(reveal.apply(MapCommand::Pin(me, pin(l, tracked, Some("note"))), &ctx).unwrap().pin);
    }
    // The outcome carries the id the pin got; other pin ops carry none.
    assert_eq!(ids, [Some(PinId(0)), Some(PinId(1)), Some(PinId(2))]);
    assert_eq!(reveal.apply(MapCommand::Pin(me, PinOp::SetTracked { id: PinId(0), tracked: true }), &ctx).unwrap().pin, None);
    // Unknown layer: refused; a full book: refused through the command too.
    assert_eq!(reveal.apply(MapCommand::Pin(me, pin("cellar", false, None)), &ctx), Err(MapError::UnknownLayer(MapLayerId::new("cellar"))));
    for _ in 0..2 {
        reveal.apply(MapCommand::Pin(me, pin("ashfen", false, None)), &ctx).unwrap();
    }
    assert_eq!(reveal.apply(MapCommand::Pin(me, pin("ashfen", false, None)), &ctx), Err(MapError::Pin(PinError::PinsFull)));
    let save = MapSave::capture(&reveal);
    let bytes = postcard::to_stdvec(&save).unwrap();
    let back: MapSave = postcard::from_bytes(&bytes).unwrap();
    let (loaded, report) = back.clone().apply(&book).unwrap();
    assert_eq!(report.dropped_pins, 0);
    assert_eq!(loaded.player(me).unwrap().pins, reveal.player(me).unwrap().pins);
    // The data lost layer tarn.
    let (small, _) = MapBook::build(vec![(rid("ashfen"), layer())], vec![], vec![], vec![], vec![], &params);
    let (loaded, report) = back.apply(&small).unwrap();
    assert_eq!(report.dropped_pins, 1);
    let pins = loaded.player(me).unwrap().pins.pins();
    assert_eq!(pins.len(), 4);
    assert!(pins.iter().all(|p| p.layer == MapLayerId::new("ashfen")));
    assert_eq!(loaded.player(me).unwrap().pins.next_id(), 5);
}

#[test]
#[ignore = "measurement: map.md Budgets (view-model CPU for the map screen); prints, never asserts"]
fn measure_view_model() {
    use std::time::Instant;
    let l = layer();
    let vp = v(2560.0, 1440.0);
    let view = view_at(v(2048.0, 2048.0), 0.5);
    let n = 2000u32;
    let t0 = Instant::now();
    let mut tiles = 0;
    for _ in 0..n {
        tiles += view.visible_tiles(&l, vp, &All).len();
    }
    println!("visible_tiles ({} tiles), per call: {:?}", tiles / n as usize, t0.elapsed() / n);
    let labels: Vec<_> = (0..200).map(|i| cand(&format!("p{i:03}"), (i % 7) as u8, (i * 37 % 2400) as f32, (i * 91 % 1400) as f32)).collect();
    let t0 = Instant::now();
    let mut kept = 0;
    for _ in 0..n {
        kept += declutter(labels.clone(), 12.0).len();
    }
    println!("declutter (200 candidates, {} kept), per call: {:?}", kept / n as usize, t0.elapsed() / n);
}
