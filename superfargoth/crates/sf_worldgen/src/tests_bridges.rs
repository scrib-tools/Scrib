use super::*;
use crate::roads::{RibbonParams, ribbon};

const KINDS: &str = "format = 1\nabutment_m = 1.5\n[[kind]]\nname = \"zorp_planks\"\nclasses = [\"trail\"]\nmax_water_m = 5\nclear_m = 0.3\n\
    thickness_m = 0.1\nmargin_m = 0\nboard_m = 1.5\npost_every_m = 3\npost_m = 0.2\npost_foot_m = 0.4\nrail_from_m = 50\nrail_height_m = 1\ngrade_max = 0.4\n\
    deck_color = [0.4, 0.4, 0.3]\nwood_color = [0.3, 0.3, 0.2]\n[[kind]]\nname = \"zorp_timber\"\nclear_m = 0.7\nthickness_m = 0.2\nmargin_m = 0.3\n\
    board_m = 2\npost_every_m = 4\npost_m = 0.3\npost_foot_m = 0.6\nrail_from_m = 1\nrail_height_m = 1.1\ngrade_max = 0.3\n\
    deck_color = [0.4, 0.4, 0.3]\nwood_color = [0.3, 0.3, 0.2]\n";

/// A road west to east through (0, 0), its bridge crossing 60 m long; a river north to south, `width` wide, at `level`.
fn road(class: &str) -> RoadNetwork {
    let text = format!(
        r#"{{ "format": 1, "segments": [{{ "id": 7, "class": "{class}", "width_m": 3, "a": 0, "b": 1, "points": [[-100, 0], [0, 0], [100, 0]],
            "crossings": [{{ "kind": "bridge", "points": [[-30, 0], [30, 0]] }}] }}] }}"#
    );
    RoadNetwork::from_reader(text.as_bytes()).unwrap()
}

fn river(width: f64, level: f64) -> GuideWater {
    let text = format!(r#"{{ "format": 1, "sea_level_m": -100, "rivers": [{{ "points": [[0, 90, {width}, {level}], [0, -90, {width}, {level}]] }}] }}"#);
    GuideWater::from_reader(text.as_bytes()).unwrap()
}

/// A channel 2 m deep and `width` wide with 45 degree banks, in ground that climbs east by `slope`.
fn valley(width: f64, slope: f64) -> impl Fn(f64, f64) -> f64 {
    move |x, _| slope * x - (0.5 * width + 1.0 - x.abs()).clamp(0.0, 2.0)
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Height of a deck's top at both ends of every deck piece, along x.
fn tops(b: &Bridge) -> Vec<[[f64; 2]; 2]> {
    let end = |p: &Piece, s: f64| {
        let (along, tilt) = ((1.0 - p.up[2] * p.up[2]).sqrt(), p.up[2]);
        let climb = if p.up[0] < 0.0 { along } else { -along };
        [p.at[0] + p.up[0] * p.size_m[2] + s * p.size_m[0] * tilt, p.at[2] + p.up[2] * p.size_m[2] + s * p.size_m[0] * climb]
    };
    b.pieces.iter().filter(|p| p.part == Part::Deck).map(|p| [end(p, -0.5), end(p, 0.5)]).collect()
}

#[test]
fn a_deck_meets_both_banks_and_clears_the_water() {
    let kinds = BridgesFile::parse_toml(KINDS).unwrap();
    for slope in [0.0, 0.08] {
        let (mut net, ground) = (road("track"), valley(10.0, slope));
        let all = kinds.build(&mut net, &river(10.0, -0.4), &ground);
        let [b] = all.as_slice() else { panic!("{} bridges", all.len()) };
        assert!(b.kind == 1 && b.id == "7#0" && b.low_m == 0.0 && b.grade <= 0.3 + 1e-9, "{} {} {}", b.kind, b.low_m, b.grade);
        let t = tops(b);
        for w in t.windows(2) {
            assert!((w[0][1][0] - w[1][0][0]).hypot(w[0][1][1] - w[1][0][1]) < 1e-6, "no step between two boards: {w:?}");
        }
        for end in [t[0][0], t[t.len() - 1][1]] {
            // The highest ground across the deck's end is what it lies on; here it is level across.
            assert!((end[1] - ground(end[0], 0.0)).abs() < 1e-6, "{end:?}");
        }
        for [x, z] in t.iter().flatten().copied().filter(|p| p[0].abs() <= 5.0) {
            let clear = if x.abs() < 1.0 { 0.65 } else { -1e-6 };
            assert!(z - 0.2 >= -0.4 + clear, "clear at {x}: {z}");
        }
        // Every post stands in the ground, up to the beam under the deck.
        let posts: Vec<_> = b.pieces.iter().filter(|p| p.part == Part::Wood && same(p.size_m[0], 0.3) && same(p.size_m[1], 0.3)).collect();
        assert!(posts.len() >= 4);
        for p in posts {
            assert!((p.at[2] + 0.6 - ground(p.at[0], p.at[1])).abs() < 1e-9 && p.size_m[2] > 0.6);
        }
        assert!(b.pieces.iter().any(|p| same(p.size_m[2], 1.1)), "a fall of over a metre has a railing");
    }
}

#[test]
fn the_ribbon_runs_up_to_the_deck() {
    let (mut net, ground) = (road("track"), valley(10.0, 0.0));
    let b = &BridgesFile::parse_toml(KINDS).unwrap().build(&mut net, &river(10.0, -0.4), &ground)[0];
    let r = ribbon(&net.segments[0], &RibbonParams::default(), &ground);
    let [span] = r.spans.as_slice() else { panic!("{:?}", r.spans) };
    assert!((span.s1_m - span.s0_m - b.length_m).abs() < 1e-3 && b.length_m < 30.0, "{span:?} {}", b.length_m);
}

/// A street cut to the river's own banks: the deck runs on past its ends until it is high enough.
#[test]
fn a_street_that_is_all_bridge_still_gets_its_ramps() {
    let mut net = road("track");
    net.segments[0].points = vec![[-6.0, 0.0], [6.0, 0.0]];
    net.segments[0].crossings[0].points = vec![[-6.0, 0.0], [6.0, 0.0]];
    let b = &BridgesFile::parse_toml(KINDS).unwrap().build(&mut net, &river(10.0, 0.3), &valley(10.0, 0.0))[0];
    assert!(b.length_m > 12.0 && b.low_m == 0.0 && b.grade <= 0.3 + 1e-9, "{} {} {}", b.length_m, b.low_m, b.grade);
}

#[test]
fn a_kind_is_picked_by_road_and_water_and_no_water_needs_no_bridge() {
    let kinds = BridgesFile::parse_toml(KINDS).unwrap();
    for (class, width, kind) in [("trail", 3.0, 0), ("trail", 10.0, 1), ("main", 3.0, 1)] {
        assert_eq!(kinds.build(&mut road(class), &river(width, -0.4), &valley(width, 0.0))[0].kind, kind, "{class} {width}");
    }
    let mut net = road("track");
    assert!(kinds.build(&mut net, &GuideWater { sea_level_m: -100.0, ..GuideWater::default() }, &|_, _| 0.0).is_empty());
    assert!(net.segments[0].crossings.is_empty(), "the road lies on the ground there");
}

/// Two streets that cross on the brook: one deck where a walker loses nothing by it, two where the other's banks are far.
#[test]
fn of_two_decks_in_each_other_one_is_built() {
    let (water, ground) = (river(10.0, -0.4), valley(10.0, 0.0));
    let ids = |share: &str, class: &str, turn: f64| {
        let kinds = BridgesFile::parse_toml(&KINDS.replacen("abutment_m = 1.5", &format!("abutment_m = 1.5\nshare_m = {share}"), 1)).unwrap();
        let mut net = road("track");
        let mut other = net.segments[0].clone();
        (other.id, other.class) = (8, road(class).segments[0].class);
        other.points = vec![[-30.0, -30.0 * turn], [30.0, 30.0 * turn]];
        other.crossings[0].points.clone_from(&other.points);
        net.segments.push(other);
        let all = kinds.build(&mut net, &water, &ground);
        assert!(net.segments.iter().all(|s| s.crossings.len() == 1), "no ribbon runs into the water");
        all.into_iter().map(|b| b.id).collect::<Vec<_>>()
    };
    assert_eq!(ids("12", "track", 0.4), ["7#0"], "the shorter");
    assert_eq!(ids("12", "main", 0.4), ["8#0"], "the greater road's");
    assert_eq!(ids("0", "track", 0.4), ["7#0", "8#0"]);
    assert_eq!(ids("2", "track", 0.9), ["7#0", "8#0"], "its banks are too far off");
}

#[test]
fn what_does_not_hold_is_refused() {
    for (from, to) in [("format = 1", "format = 2"), ("post_m = 0.2", "post_m = 0"), ("grade_max = 0.4", "grade_max = nan"), ("[0.4, 0.4, 0.3]", "[4, 0.4, 0.3]")] {
        assert!(BridgesFile::parse_toml(&KINDS.replacen(from, to, 1)).is_err(), "{to}");
    }
}

/// The kinds the framework ships read, and end in one that takes every crossing.
#[test]
fn the_shipped_kinds_read() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../base/framework/worldgen");
    let f = BridgesFile::read(&dir).unwrap().unwrap();
    let last = f.kind.last().unwrap();
    assert!(last.classes.is_empty() && last.max_water_m.is_none());
}

/// `SCRIB_WORLD=<folder>`: how the bridges of a baked world came out.
#[test]
#[ignore = "measurement: needs a baked world folder"]
fn facts_of_a_baked_worlds_bridges() {
    let dir = std::path::PathBuf::from(std::env::var("SCRIB_WORLD").expect("SCRIB_WORLD=<folder>"));
    let tiles = crate::tiles::GuideTiles::open(&dir, sf_world::WorldspaceId::new("bridges")).unwrap();
    let mut roads = RoadNetwork::read(&dir).unwrap().unwrap();
    let water = GuideWater::read(&dir).unwrap().unwrap();
    let crossings = roads.segments.iter().flat_map(|s| &s.crossings).filter(|c| c.kind.is_deck()).count();
    let kinds = BridgesFile::read(&dir).unwrap().unwrap();
    let all = kinds.build(&mut roads, &water, &|x, y| f64::from(tiles.height(x, -y, 0)));
    println!("{crossings} crossings, {} bridges, {} pieces", all.len(), all.iter().map(|b| b.pieces.len()).sum::<usize>());
    for b in &all {
        let mid = &b.pieces[b.pieces.iter().filter(|p| p.part == Part::Deck).count() / 2].at;
        println!("{} {} {:.0} m, grade {:.2}, low {:.2}, at ({:.0}, {:.0}, {:.1})", b.id, kinds.kind[b.kind].name, b.length_m, b.grade, b.low_m, mid[0], mid[1], mid[2]);
    }
}

/// `KINDS` and before them one of stone, for big roads.
fn with_stone() -> BridgesFile {
    let stone = "[[kind]]\nname = \"zorp_stone\"\nclasses = [\"main\"]\nmin_water_m = 6\nclear_m = 1.2\nthickness_m = 0.3\nmargin_m = 0.5\nboard_m = 1.5\n\
        post_every_m = 3\npost_m = 0.3\npost_foot_m = 0.8\nrail_from_m = 3\nrail_height_m = 0.9\ngrade_max = 0.25\ndeck_color = [0.5, 0.5, 0.5]\n\
        wood_color = [0.4, 0.4, 0.4]\narch = { span_m = 8, ring_m = 0.4, pier_m = 1.4 }\n";
    BridgesFile::parse_toml(&KINDS.replacen("[[kind]]", &format!("{stone}[[kind]]"), 1)).unwrap()
}

/// Whether the box holds the point `(x, 0, z)`, for a road along x.
fn holds(p: &Piece, x: f64, z: f64) -> bool {
    let along = [p.up[2], -p.up[0]];
    let d = [x - p.at[0], z - p.at[2]];
    let (s, h) = (d[0] * along[0] + d[1] * along[1], d[0] * p.up[0] + d[1] * p.up[2]);
    s.abs() <= 0.5 * p.size_m[0] + 1e-6 && (-1e-6..=p.size_m[2] + 1e-6).contains(&h) && p.at[1].abs() <= 0.5 * p.size_m[1]
}

#[test]
fn stone_carries_a_big_road_over_wide_water_on_open_arches() {
    let kinds = with_stone();
    for (width, arches) in [(7.5, 1), (12.0, 2), (30.0, 4)] {
        let ground = valley(width, 0.0);
        let b = &kinds.build(&mut road("main"), &river(width, -0.4), &ground)[0];
        assert!(b.kind == 0 && b.low_m == 0.0 && b.grade <= 0.25 + 1e-9, "{width}: {} {} {}", b.kind, b.low_m, b.grade);
        let full = |x: f64, z: f64| b.pieces.iter().any(|p| holds(p, x, z));
        let deck = tops(b).iter().flatten().fold(f64::NEG_INFINITY, |m, p| m.max(p[1]));
        let (mut open, mut was, mut free) = (0, false, 0.0);
        for i in -500..=500 {
            let x = f64::from(i) * 0.01 * width / 10.0;
            // Just over the water: air under an arch, stone in a pier.
            let air = !full(x, -0.35);
            open += usize::from(air && !was);
            was = air;
            free += if air { 0.01 * width / 10.0 } else { 0.0 };
            // From the first stone up to the deck there is no hole.
            let mut z = ground(x, 0.0);
            while !full(x, z) {
                z += 0.02;
                assert!(z < deck, "{width}: nothing over {x}");
            }
            let first = z;
            while full(x, z) {
                z += 0.02;
            }
            let top = tops(b).iter().find(|t| (t[0][0]..=t[1][0]).contains(&x)).map(|t| t[0][1] + (t[1][1] - t[0][1]) * (x - t[0][0]) / (t[1][0] - t[0][0])).unwrap();
            assert!(z >= top - 1e-6, "{width}: a hole over {x} at {z}, stone from {first}, deck {top}");
        }
        assert_eq!(open, arches, "{width}");
        assert!(free > 0.7 * width, "{width}: the river has {free} m");
    }
    // The valley is shallower than a fall that hurts; a deep one has walls.
    let walls = |deep: f64| {
        let ground = |x: f64, _: f64| -(0.5 * 10.0 + 1.0 - x.abs()).clamp(0.0, 1.0) * deep;
        kinds.build(&mut road("main"), &river(10.0, -0.4), &ground)[0].pieces.iter().any(|p| same(p.size_m[2], 0.9))
    };
    assert!(!walls(1.0) && walls(4.0));
}

#[test]
fn a_kind_may_ask_for_the_width_of_the_road() {
    // The made-up road is 3 m wide.
    let pick = |row: &str| {
        let kinds = BridgesFile::parse_toml(&KINDS.replacen("classes = [\"trail\"]\nmax_water_m = 5", row, 1)).unwrap();
        kinds.build(&mut road("track"), &river(10.0, -0.4), &valley(10.0, 0.0))[0].kind
    };
    for (row, kind) in [("min_road_m = 2.9", 0), ("min_road_m = 3.1", 1), ("max_road_m = 3.1", 0), ("max_road_m = 2.9", 1)] {
        assert_eq!(pick(row), kind, "{row}");
    }
}

#[test]
fn a_track_and_a_brook_never_get_stone() {
    let kinds = with_stone();
    for (class, width, name) in [("trail", 3.0, "zorp_planks"), ("track", 20.0, "zorp_timber"), ("main", 5.0, "zorp_timber"), ("main", 9.0, "zorp_stone")] {
        assert_eq!(kinds.kind[kinds.build(&mut road(class), &river(width, -0.4), &valley(width, 0.0))[0].kind].name, name, "{class} {width}");
    }
}
