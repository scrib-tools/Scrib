//! Generated links over synthetic ledges (nav.md "Links").

use glam::Vec3;
use sf_nav::{
    BuildConfig, Goal, LinkRefusal as No, LinkReport, LinkRules, NavBackend, PathQuery, PathStatus,
    TraverseEnvelope, TraverseKind as Kind,
};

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

/// Floor of one 8 m tile with a step of height `h` over `x >= 4`.
fn ledge(h: f32) -> Soup {
    let mut s = Soup::default();
    s.floor(0.0, 0.0, 8.0, 8.0, 0.0);
    s.block(Vec3::new(4.0, 0.0, -1.0), Vec3::new(9.0, h, 9.0));
    s
}

fn report(s: &Soup) -> LinkReport {
    backend()
        .link_report(&s.input(0, 0), &linked(), &table())
        .unwrap()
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
#[ignore = "measurement: bake ms per tile with and without links on a synthetic town"]
fn measure_link_cost() {
    let mut s = Soup::default();
    s.floor(-4.0, -4.0, 44.0, 44.0, 0.0);
    for i in 0..36_u8 {
        let (x, z) = (f32::from(i % 6) * 7.0, f32::from(i / 6) * 7.0);
        let h = 0.8 + f32::from(i % 5) * 0.7;
        s.block(Vec3::new(x, 0.0, z), Vec3::new(x + 4.0, h, z + 4.0));
        s.block(
            Vec3::new(x + 4.0, 0.0, z),
            Vec3::new(x + 5.0, 0.5 * h, z + 2.0),
        );
    }
    let b = backend();
    for (name, c) in [("without", cfg(H)), ("with", linked())] {
        let t = std::time::Instant::now();
        let blobs: Vec<_> = (0..25)
            .map(|i| b.build_tile(&s.input(i % 5, i / 5), &c, &table()).unwrap())
            .collect();
        let ms = t.elapsed().as_secs_f64() * 1e3 / 25.0;
        let links: usize = blobs
            .iter()
            .map(|b2| b.read_tile_blob(b2).unwrap().links.len())
            .sum();
        let bytes: usize = blobs.iter().map(Vec::len).sum();
        println!(
            "{name} links: {ms:.2} ms, {} links, {} bytes per tile",
            links / 25,
            bytes / 25
        );
    }
}
