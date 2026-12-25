//! The worked land on a made-up file: point queries with a hole, rows along the strips, one wall between two closes.

use super::*;

const TEXT: &str = r#"{ "format": 1, "producer": "test", "seed": "s", "inputs": {},
  "covers": {
    "field": { "clear": true, "trees": 1.0, "rows": { "look": { "shape": "tuft", "color": [0.7, 0.6, 0.3] }, "height_m": 1, "crown_m": 0.5, "row_m": 2, "step_m": 1, "jitter_m": 0 } },
    "pasture": { "trees": 0.1 } },
  "boundaries": { "fence": { "look": { "shape": "block", "color": [0.4, 0.3, 0.2] }, "height_m": 1, "thick_m": 0.2, "piece_m": 4, "gate_m": 4 } },
  "parishes": [{ "key": "a", "culture": "c", "stats": {}, "ways": [], "headlands": [], "areas": [
    { "id": "a:0", "kind": "field", "ring": [[0, 0], [40, 0], [40, 20], [0, 20]], "holes": [[[10, 5], [20, 5], [20, 15], [10, 15]]], "strip_angle_deg": 90, "enclosed": true, "enclosure": "fence" },
    { "id": "a:1", "kind": "pasture", "ring": [[40, 0], [80, 0], [80, 20], [40, 20]], "enclosed": true, "enclosure": "fence" } ] }] }"#;

#[test]
fn a_point_knows_its_land() {
    let l = LandUse::parse(TEXT).unwrap();
    assert!(l.cover_at(5.0, 5.0).unwrap().clear && l.cover_at(15.0, 10.0).is_none(), "a hole is wild");
    assert!((l.cover_at(60.0, 10.0).unwrap().trees - 0.1).abs() < 1e-12 && l.cover_at(100.0, 10.0).is_none() && l.cover_at(5.0, -5.0).is_none());
}

#[test]
fn crops_stand_in_rows_along_the_strips() {
    let l = LandUse::parse(TEXT).unwrap();
    let plants = l.rows(&l.areas[0], &|x, _| x > 30.0);
    assert!(!plants.is_empty() && l.rows(&l.areas[1], &|_, _| false).is_empty());
    let mut ids = std::collections::BTreeSet::new();
    for p in &plants {
        assert!(l.areas[0].contains(p.at) && p.at[0] <= 30.0 && ids.insert(p.id));
        // Strips run north, so rows lie 2 m apart in x and plants 1 m apart in y.
        assert!((p.at[0] / 2.0 - (p.at[0] / 2.0).round()).abs() < 1e-9 && (p.at[1] - p.at[1].round()).abs() < 1e-9, "{:?}", p.at);
    }
    assert_eq!(plants, l.rows(&l.areas[0], &|x, _| x > 30.0));
}

#[test]
fn two_closes_share_one_fence_and_each_has_a_gate() {
    let l = LandUse::parse(TEXT).unwrap();
    // A road along the south.
    let all = l.pieces(&[vec![[-50.0, -10.0], [130.0, -10.0]]], &|_, _| false);
    let shared = all.iter().filter(|(_, p)| (p.at[0] - 40.0).abs() < 0.1 && p.at[1] > 0.5 && p.at[1] < 19.5).count();
    assert_eq!(shared, 5, "20 m of 4 m pieces, once");
    let whole = (2.0 * (40.0 + 20.0) / 4.0) as usize;
    let field = all.iter().filter(|(_, p)| p.at[0] <= 40.1).count();
    assert!(field < whole && field >= whole - 3, "{field} of {whole}: an opening on the road's side");
    let south: Vec<f64> = all.iter().filter(|(_, p)| p.at[1].abs() < 0.1 && p.at[0] < 40.0).map(|(_, p)| p.at[0]).collect();
    assert!(south.len() < 10, "{south:?}");
}

#[test]
fn what_does_not_hold_is_refused() {
    for (from, to) in [("\"format\": 1", "\"format\": 3"), ("\"row_m\": 2", "\"row_m\": 0"), ("\"trees\": 0.1", "\"trees\": 2"), ("\"kind\": \"field\"", "\"kin\": \"field\"")] {
        assert!(LandUse::parse(&TEXT.replacen(from, to, 1)).is_err(), "{to}");
    }
}
