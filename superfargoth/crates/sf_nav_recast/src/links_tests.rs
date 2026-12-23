//! Generated links over synthetic ledges (nav.md "Links").

use glam::Vec3;
use sf_nav::{
    BuildConfig, Goal, LinkRefusal as No, LinkReport, LinkRules, NavBackend, PathQuery, PathResult,
    PathStatus, TraverseEnvelope, TraverseKind as Kind,
};
use sf_world::Location;

use crate::RecastBackend;

use super::tests::*;

fn linked() -> BuildConfig {
    let mut c = cfg(H);
    c.class.links = LinkRules {
        envelope: TraverseEnvelope {
            mantle: (0.54, 2.25),
            vault: (0.81, 1.26),
            vault_depth: 0.59,
            vault_room: 1.62,
            max_drop: 4.0,
            max_jump_gap: 2.0,
            jump_rise: 1.0,
        },
        spacing_m: 1.0,
        dedupe_m: 0.5,
        max_per_tile: 64,
        area: GROUND,
    };
    c
}

/// [`linked`], less the kinds a test is not about.
fn only(kind: Kind) -> BuildConfig {
    let mut c = linked();
    let e = &mut c.class.links.envelope;
    if kind != Kind::Mantle {
        e.mantle = (0.0, 0.0);
    }
    if kind != Kind::Vault {
        e.vault = (0.0, 0.0);
    }
    if kind != Kind::Drop {
        e.max_drop = 0.0;
    }
    if kind != Kind::Jump {
        e.max_jump_gap = 0.0;
    }
    c
}

/// Floor of one 8 m tile with a wall of height `h`, `depth` thick, across it at x 4.
fn wall(h: f32, depth: f32) -> Soup {
    let mut s = Soup::default();
    s.floor(-4.0, -4.0, 12.0, 12.0, 0.0);
    s.block(Vec3::new(4.0, 0.0, -4.0), Vec3::new(4.0 + depth, h, 12.0));
    s
}

/// Two floors `gap` apart from x 3, nothing below.
fn gap(gap: f32) -> Soup {
    let mut s = Soup::default();
    s.floor(-4.0, -4.0, 3.0, 12.0, 0.0);
    s.floor(3.0 + gap, -4.0, 12.0, 12.0, 0.0);
    s
}

/// Floor of one 8 m tile with a step of height `h` over `x >= 4`.
fn ledge(h: f32) -> Soup {
    let mut s = Soup::default();
    s.floor(0.0, 0.0, 8.0, 8.0, 0.0);
    s.block(Vec3::new(4.0, 0.0, -1.0), Vec3::new(9.0, h, 9.0));
    s
}

fn report(s: &Soup) -> LinkReport {
    report_of(s, &linked())
}

fn report_of(s: &Soup, c: &BuildConfig) -> LinkReport {
    backend().link_report(&s.input(0, 0), c, &table()).unwrap()
}

/// Bakes tiles `0..nx × 0` with the links of `c` and loads them.
fn load_row(s: &Soup, c: &BuildConfig, nx: i32) -> RecastBackend {
    let mut b = backend();
    for x in 0..nx {
        let blob = b.build_tile(&s.input(x, 0), c, &table()).unwrap();
        b.add_tile(key(x, 0), &blob).unwrap();
    }
    b
}

/// The kinds of link on the opted-in path, and the path.
fn route(b: &RecastBackend, from: Location, to: Location) -> (Vec<Kind>, PathResult) {
    let q = PathQuery::new(H, from, Goal::Point(to), filter().with_links());
    let r = b.find_path_now(q).unwrap();
    let links = r.polys.iter().filter_map(|&p| b.poly_link(p));
    (links.map(|l| l.kind).collect(), r)
}

fn kinds(r: &LinkReport, k: Kind) -> usize {
    r.links.iter().filter(|l| l.kind == k).count()
}

#[test]
fn mantle_and_drop_limits_hold_to_a_centimetre() {
    for (h, mantle, drop) in [
        (0.53, 0, 1),
        (0.55, 1, 1),
        (2.24, 1, 1),
        (2.26, 0, 1),
        (3.99, 0, 1),
        (4.01, 0, 0),
    ] {
        let r = report(&ledge(h));
        assert_eq!(
            kinds(&r, Kind::Mantle).min(1),
            mantle,
            "mantle {h}: {:?}",
            r.refused
        );
        assert_eq!(
            kinds(&r, Kind::Drop).min(1),
            drop,
            "drop {h}: {:?}",
            r.refused
        );
    }
    assert!(report(&ledge(0.53)).count(No::TooLow) > 0);
    assert!(report(&ledge(2.26)).count(No::TooHigh) > 0);
    assert!(report(&ledge(4.01)).count(No::TooDeep) > 0);
}

#[test]
fn a_low_ceiling_refuses_the_ledge() {
    let mut s = ledge(1.0);
    s.block(Vec3::new(4.0, 2.5, -1.0), Vec3::new(9.0, 2.7, 9.0));
    let r = report(&s);
    assert_eq!(kinds(&r, Kind::Mantle), 0);
    assert!(!r.refused.is_empty());
}

#[test]
fn only_a_query_that_opts_in_routes_over_a_link() {
    let mut b = backend();
    let input = ledge(1.0).input(0, 0);
    let blob = b.build_tile(&input, &linked(), &table()).unwrap();
    let mut turned = input.clone();
    turned.tris.reverse();
    turned.tri_areas.reverse();
    assert_eq!(
        blob,
        b.build_tile(&turned, &linked(), &table()).unwrap(),
        "triangle order"
    );
    b.add_tile(key(0, 0), &blob).unwrap();
    let (low, high) = (loc(1.0, 0.0, 4.0), loc(7.0, 1.0, 4.0));
    for (from, to, kind) in [(&low, &high, Kind::Mantle), (&high, &low, Kind::Drop)] {
        let q = |f| PathQuery::new(H, from.clone(), Goal::Point(to.clone()), f);
        let plain = b.find_path_now(q(filter())).unwrap();
        assert_eq!(plain.status, PathStatus::Partial);
        assert!(plain.polys.iter().all(|&p| b.poly_link(p).is_none()));
        let r = b.find_path_now(q(filter().with_links())).unwrap();
        assert_eq!(r.status, PathStatus::Complete);
        let used: Vec<_> = r.polys.iter().filter_map(|&p| b.poly_link(p)).collect();
        assert_eq!(used.iter().map(|l| l.kind).collect::<Vec<_>>(), [kind]);
    }
}

#[test]
fn a_query_pays_for_links_by_kind_and_for_single_ones() {
    let b = load_row(&ledge(1.0), &linked(), 1);
    let (low, high) = (loc(1.0, 0.0, 4.0), loc(7.0, 1.0, 4.0));
    let run = |costs: sf_nav::LinkCosts| {
        let mut f = filter().with_links();
        f.links = costs;
        let r = b.find_path_now(PathQuery::new(H, low.clone(), Goal::Point(high.clone()), f)).unwrap();
        let id = r.polys.iter().find_map(|&p| b.poly_link(p)).map(|l| l.id);
        (r.cost, id)
    };
    let free = sf_nav::LinkCosts::default();
    let (cost, first) = run(free.clone());
    let (dear, same) = run(free.clone().with_kind(Kind::Mantle, 7.0));
    assert!((dear - cost - 7.0).abs() < 1e-3 && same == first, "{cost} {dear}");
    assert_eq!(run(free.clone().with_kind(Kind::Drop, 7.0)), (cost, first), "another kind");
    assert_eq!(run(free.clone().with_kind(Kind::Mantle, f32::INFINITY)).1, None);
    let mut barred = free;
    barred.links.push((first.unwrap(), f32::INFINITY));
    let (_, other) = run(barred);
    assert!(other.is_some() && other != first, "the ledge has another link");
}

#[test]
fn a_mover_crosses_only_what_its_limits_reach() {
    use sf_nav::LinkLimits;
    let all = LinkLimits { mantle_m: 9.0, drop_m: 9.0, jump_m: 9.0, vault: true };
    let crosses = |s: &Soup, kind: Kind, (from, to): (Location, Location), limits: LinkLimits| {
        let b = load_row(s, &only(kind), 1);
        let mut f = filter().with_links();
        f.links.limits = Some(limits);
        assert!(!f.links.is_free());
        let r = b.find_path_now(PathQuery::new(H, from, Goal::Point(to), f)).unwrap();
        let link = r.polys.iter().find_map(|&p| b.poly_link(p));
        assert_eq!(link.is_some(), r.status == PathStatus::Complete);
        link
    };
    let (low, high) = (loc(1.0, 0.0, 4.0), loc(7.0, 1.0, 4.0));
    let (up, down) = ((low.clone(), high.clone()), (high, low));
    let over = (loc(1.0, 0.0, 4.0), loc(7.0, 0.0, 4.0));
    // A ledge 1 m up and down, a gap whose link is measured first.
    let leap = crosses(&gap(1.0), Kind::Jump, over.clone(), all).expect("a jump");
    let leap = (leap.b.x - leap.a.x).hypot(leap.b.z - leap.a.z);
    assert!(leap > 1.0, "{leap}");
    for (reach, ok) in [(-0.01, false), (0.01, true)] {
        let l = LinkLimits { mantle_m: 1.0 + reach, ..LinkLimits::NONE };
        assert_eq!(crosses(&ledge(1.0), Kind::Mantle, up.clone(), l).is_some(), ok, "mantle {reach}");
        let l = LinkLimits { drop_m: 1.0 + reach, ..LinkLimits::NONE };
        assert_eq!(crosses(&ledge(1.0), Kind::Drop, down.clone(), l).is_some(), ok, "drop {reach}");
        let l = LinkLimits { jump_m: leap + reach, ..LinkLimits::NONE };
        assert_eq!(crosses(&gap(1.0), Kind::Jump, over.clone(), l).is_some(), ok, "jump {reach}");
        let l = LinkLimits { vault: ok, ..LinkLimits::NONE };
        assert_eq!(crosses(&wall(1.0, 0.3), Kind::Vault, over.clone(), l).is_some(), ok, "vault {ok}");
    }
}

#[test]
fn vault_limits_hold_to_a_centimetre_or_two() {
    let c = only(Kind::Vault);
    for (h, depth, vaults) in [
        (0.80, 0.3, false),
        (0.82, 0.3, true),
        (1.25, 0.3, true),
        (1.27, 0.3, false),
        (1.0, 0.57, true),
        (1.0, 0.61, false),
    ] {
        let r = report_of(&wall(h, depth), &c);
        assert_eq!(
            kinds(&r, Kind::Vault) > 0,
            vaults,
            "vault {h} high {depth} deep: {:?}",
            r.refused
        );
        for l in &r.links {
            let landed = (l.b.x - l.a.x).abs();
            assert!(landed > depth + 0.4, "lands beyond the wall: {l:?}");
        }
    }
    // Too deep to vault: climbed onto, when it is wide enough to stand on.
    let r = report(&wall(1.0, 1.2));
    assert!(kinds(&r, Kind::Mantle) > 0 && kinds(&r, Kind::Vault) == 0);
}

#[test]
fn jump_gap_limit_holds_to_a_few_centimetres() {
    let c = only(Kind::Jump);
    for (g, jumps) in [(1.0, true), (1.97, true), (2.03, false), (3.0, false)] {
        let r = report_of(&gap(g), &c);
        assert_eq!(kinds(&r, Kind::Jump) > 0, jumps, "gap {g}: {:?}", r.refused);
        // Both ways, never along the gap.
        let east = r.links.iter().filter(|l| l.b.x > l.a.x).count();
        assert_eq!(east * 2, r.links.len());
        assert!(r.links.iter().all(|l| (l.b.x - l.a.x).abs() > g));
    }
}

#[test]
fn a_blocked_landing_refuses_the_link() {
    // A pillar row where a vault or a jump from the west would land; the way back is free.
    let mut s = wall(1.0, 0.3);
    s.block(Vec3::new(5.3, 0.0, -4.0), Vec3::new(5.6, 3.0, 12.0));
    let r = report_of(&s, &only(Kind::Vault));
    assert!(r.links.iter().all(|l| l.b.x < l.a.x), "{:?}", r.links);
    let mut s = gap(1.0);
    s.block(Vec3::new(4.3, 0.0, -4.0), Vec3::new(4.6, 3.0, 12.0));
    let r = report_of(&s, &only(Kind::Jump));
    assert_eq!(r.links, [], "{:?}", r.refused);
    // A drop into a trench too narrow for the body.
    let mut s = ledge(2.0);
    s.block(Vec3::new(3.0, 0.0, -1.0), Vec3::new(3.6, 6.0, 9.0));
    let r = report_of(&s, &only(Kind::Drop));
    assert_eq!(r.links, [], "{:?}", r.refused);
    assert!(r.count(No::NoLanding) + r.count(No::Blocked) > 0);
}

#[test]
fn a_straight_ledge_gets_one_link_per_dedupe_length() {
    let mut c = only(Kind::Mantle);
    let run = |c: &BuildConfig| report_of(&wall(1.0, 9.0), c);
    // 8 m of ledge in one tile, a sample a metre.
    assert_eq!(run(&c).links.len(), 8);
    c.class.links.spacing_m = 0.25;
    let r = run(&c);
    assert!((8..=16).contains(&r.links.len()), "{}", r.links.len());
    assert!(r.count(No::Duplicate) >= 16);
    for (i, l) in r.links.iter().enumerate() {
        for m in &r.links[..i] {
            assert!(l.a.distance(m.a).max(l.b.distance(m.b)) >= c.class.links.dedupe_m);
        }
    }
    c.class.links.max_per_tile = 3;
    let r = run(&c);
    assert_eq!(r.links.len(), 3);
    assert!(r.count(No::TileFull) > 0);
}

#[test]
fn a_ledge_at_a_tile_border_links_into_the_next_tile() {
    // The foot in tile 0, the lip 10 cm into tile 1.
    let mut s = Soup::default();
    s.floor(-4.0, -4.0, 20.0, 12.0, 0.0);
    s.block(Vec3::new(8.1, 0.0, -4.0), Vec3::new(20.0, 1.0, 12.0));
    let c = linked();
    let up: Vec<_> = (0..2)
        .map(|x| {
            backend()
                .link_report(&s.input(x, 0), &c, &table())
                .unwrap()
                .links
        })
        .collect();
    assert!(up[0].iter().any(|l| l.kind == Kind::Mantle && l.b.x > 8.0));
    assert!(up[1].iter().any(|l| l.kind == Kind::Drop && l.b.x < 8.0));
    let b = load_row(&s, &c, 2);
    let (low, high) = (loc(2.0, 0.0, 4.0), loc(12.0, 1.0, 4.0));
    let (k, r) = route(&b, low.clone(), high.clone());
    assert_eq!((k, r.status), (vec![Kind::Mantle], PathStatus::Complete));
    let (k, r) = route(&b, high.clone(), low.clone());
    assert_eq!((k, r.status), (vec![Kind::Drop], PathStatus::Complete));

    // Tile 1 baked from another world, whose block starts 4 m on: nothing where tile 0's links
    // land, so no path takes one or ends on one, the same every time.
    let mut other = Soup::default();
    other.floor(-4.0, -4.0, 20.0, 12.0, 0.0);
    other.block(Vec3::new(12.0, 0.0, -4.0), Vec3::new(20.0, 1.0, 12.0));
    let bare = b.build_tile(&other.input(1, 0), &cfg(H), &table()).unwrap();
    let mut b = load_row(&s, &c, 1);
    b.add_tile(key(1, 0), &bare).unwrap();
    let high = loc(14.0, 1.0, 4.0);
    let first = route(&b, low.clone(), high.clone());
    assert_eq!((first.0.len(), first.1.status), (0, PathStatus::Partial));
    let end = xyz(first.1.waypoints.last().unwrap());
    assert!(end.y < 0.15, "{end}");
    assert_eq!(
        route(&b, low.clone(), high.clone()).1.waypoints,
        first.1.waypoints
    );
    // They connect when the right tile comes.
    assert!(b.remove_tile(&key(1, 0)));
    let blob = b.build_tile(&s.input(1, 0), &c, &table()).unwrap();
    b.add_tile(key(1, 0), &blob).unwrap();
    assert_eq!(route(&b, low, high).0, [Kind::Mantle]);
}

#[test]
fn a_path_never_stops_halfway_over_a_link() {
    let b = load_row(&ledge(1.0), &linked(), 1);
    let on_ground = |r: &PathResult| {
        let end = xyz(r.waypoints.last().unwrap());
        assert!(b.poly_link(*r.polys.last().unwrap()).is_none());
        assert!(end.y < 0.15 || end.y > 0.85, "{end}");
    };
    let q = |goal| PathQuery::new(H, loc(1.0, 0.0, 4.0), goal, filter().with_links());
    for i in 0..30_u8 {
        let radius = 0.2 + f32::from(i) * 0.2;
        let at = loc(7.0, 1.0, 4.0);
        on_ground(&b.find_path_now(q(Goal::Near { at, radius })).unwrap());
        let from = loc(1.0, 0.0, 4.0);
        let min_dist = radius;
        on_ground(&b.find_path_now(q(Goal::Away { from, min_dist })).unwrap());
    }
}

#[test]
fn a_house_is_linked_outside_and_at_its_roof_never_from_inside() {
    // Sheet walls with a floor inside, taller than the body and in mantle reach.
    let house = |h: f32| {
        let mut s = Soup::default();
        s.floor(-4.0, -4.0, 12.0, 12.0, 0.0);
        s.block(Vec3::new(2.0, 0.0, 2.0), Vec3::new(6.0, h, 6.0));
        report(&s)
    };
    let inside = |p: Vec3| p.x > 2.0 && p.x < 6.0 && p.z > 2.0 && p.z < 6.0;
    let r = house(2.2);
    assert!(kinds(&r, Kind::Mantle) > 0 && kinds(&r, Kind::Drop) > 0);
    // Too high to climb: only down from the open roof edge.
    let tall = house(3.5);
    assert!(kinds(&tall, Kind::Drop) >= 8);
    assert_eq!(tall.links.len(), kinds(&tall, Kind::Drop));
    for l in r.links.iter().chain(&tall.links) {
        for p in [l.a, l.b] {
            assert!(!inside(p) || p.y > 2.0, "an end inside the house: {l:?}");
        }
        assert_ne!(inside(l.a), inside(l.b), "{l:?}");
    }
}

#[test]
fn triangle_order_never_changes_the_links() {
    let mut s = Soup::default();
    s.floor(-4.0, -4.0, 12.0, 12.0, 0.0);
    s.block(Vec3::new(1.0, 0.0, 1.0), Vec3::new(3.0, 1.0, 3.0));
    s.block(Vec3::new(3.0, 0.0, 1.5), Vec3::new(5.0, 2.0, 3.0));
    s.block(Vec3::new(1.0, 0.0, 5.0), Vec3::new(7.0, 1.0, 5.3));
    let one = s.input(0, 0);
    let b = backend();
    let bake = |i: &sf_nav::TileInput| b.build_tile(i, &linked(), &table()).unwrap();
    let blob = bake(&one);
    assert!(b.read_tile_blob(&blob).unwrap().links.len() > 8);
    let n = one.tris.len();
    // Strides prime to the count visit every triangle once; corners turn too.
    for stride in (1..n).filter(|&k| (2..=k).all(|d| n % d != 0 || k % d != 0)) {
        let mut turned = one.clone();
        for i in 0..n {
            let j = i * stride % n;
            turned.tris[i] = one.tris[j];
            turned.tris[i].rotate_left(stride % 3);
            turned.tri_areas[i] = one.tri_areas[j];
        }
        assert!(blob == bake(&turned), "stride {stride}");
    }
}

/// A block of houses, yards and low walls: 6 heights from a step to a storey, `side` meters square.
fn town(side: f32) -> Soup {
    let mut s = Soup::default();
    s.floor(-4.0, -4.0, side + 4.0, side + 4.0, 0.0);
    let n = (1..=u8::MAX)
        .take_while(|&n| f32::from(n) * 7.0 <= side)
        .count();
    let n = u8::try_from(n).unwrap();
    for i in 0..n * n {
        let (x, z) = (f32::from(i % n) * 7.0, f32::from(i / n) * 7.0);
        let h = 0.8 + f32::from(i % 6) * 0.7;
        s.block(Vec3::new(x, 0.0, z), Vec3::new(x + 4.0, h, z + 4.0));
        s.block(
            Vec3::new(x + 4.0, 0.0, z),
            Vec3::new(x + 5.0, 0.5 * h, z + 2.0),
        );
    }
    s
}

#[test]
#[ignore = "measurement: bake ms per tile with and without links on a synthetic town"]
fn measure_link_cost() {
    let real = |mut c: BuildConfig| {
        (c.cell_size, c.cell_height, c.tile_cells) = (0.15, 0.1, 128);
        c.class.links.max_per_tile *= 4;
        c
    };
    for (what, off, on) in [
        ("8 m tiles", cfg(H), linked()),
        ("19.2 m tiles", real(cfg(H)), real(linked())),
    ] {
        let s = town(off.tile_size() * 5.0);
        let b = backend();
        for (name, c) in [("without", off), ("with", on)] {
            let t = std::time::Instant::now();
            let blobs: Vec<_> = (0..25)
                .map(|i| b.build_tile(&s.input(i % 5, i / 5), &c, &table()).unwrap())
                .collect();
            let ms = t.elapsed().as_secs_f64() * 1e3 / 25.0;
            let links: Vec<_> = blobs
                .iter()
                .map(|b2| b.read_tile_blob(b2).unwrap().links.len())
                .collect();
            let bytes: usize = blobs.iter().map(Vec::len).sum();
            println!(
                "{what} {name} links: {ms:.2} ms, {} links (most {}), {} bytes per tile",
                links.iter().sum::<usize>() / 25,
                links.iter().max().unwrap(),
                bytes / 25
            );
        }
    }
}
