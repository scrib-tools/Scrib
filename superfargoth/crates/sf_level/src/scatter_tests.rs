use glam::DVec2;

use crate::{Land, Level};

const WOODS: &str = "waves: [(up: 100, length: 4000, toward: 30, phase: 40), (up: 10, length: 500, toward: 110)],
    scatter: (seed: 3, per_ha: 200, scale: (0.7, 1.3), highest: 60, clearings: [(at: (500, 0), radius: 100)], species: [
        (name: \"round\", height: 17, crown: 9, albedo: (0.03, 0.07, 0.01), side_to_top: 1.2, share: 3),
        (name: \"tall\", height: 24, crown: 7, albedo: (0.02, 0.04, 0.02), side_to_top: 2.8, share: 1),
    ])";

fn land(fields: &str) -> Result<Land, crate::LevelError> {
    let text = format!("(name: \"w\", cameras: [(name: \"c\", eye: (0, 2, 5), target: (0, 0, 0))], land: (size: (32000, 32000), height: 5, cell: 8, {fields}))");
    Level::parse(&text).map(|l| l.land.expect("a land"))
}

#[test]
fn waves_roll_the_plain_and_shapes_cut_into_them() {
    let l = land(WOODS).expect("parses");
    // The crest of the first wave: a quarter turn past its phase.
    let along = DVec2::from_angle(30_f64.to_radians());
    let crest = along * (4000.0 * 50.0 / 360.0);
    assert!((l.height(crest) - 105.0).abs() <= 10.0 + 1e-9, "{}", l.height(crest));
    let heights: Vec<f64> = (0..4000).map(|i| l.height(along * f64::from(i))).collect();
    let (lo, hi) = heights.iter().fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
    assert!(lo < -80.0 && hi > 90.0 && lo >= -105.0 && hi <= 115.0, "{lo}..{hi}");
    let pond = land(&format!("{WOODS}, shapes: [Hollow(at: (0, 0), radius: 50, floor: -200, bank: 1)]")).expect("parses");
    assert!((pond.height(DVec2::ZERO) + 200.0).abs() < 1e-9, "a shape is applied to the rolling land");
}

/// What a coarse tile's bounds need: no straight line between samples leaves the land by more than `sag`.
#[test]
fn the_sag_bounds_what_coarse_samples_miss() {
    let l = land(WOODS).expect("parses");
    for step in [8.0, 64.0, 256.0, 1024.0] {
        let sag = l.sag(step);
        for k in 0..2000 {
            let p = DVec2::new(f64::from(k) * 7.3, f64::from(k) * -3.1);
            for d in [DVec2::new(step, 0.0), DVec2::new(step, step)] {
                let off = (l.height(p + d * 0.5) - f64::midpoint(l.height(p), l.height(p + d))).abs();
                assert!(off <= sag + 1e-9, "{off} m past {sag} m at spacing {step}");
            }
        }
    }
    assert!(land("rough: (0.1, 4)").expect("parses").sag(256.0).abs() < 1e-12, "a land without waves is as before");
}

#[test]
fn trees_grow_below_the_line_and_outside_clearings_by_share() {
    let s = land(WOODS).expect("parses").scatter.expect("a scatter");
    assert!(s.grows(DVec2::ZERO, 60.0) && !s.grows(DVec2::ZERO, 60.1));
    assert!(!s.grows(DVec2::new(599.0, 0.0), 0.0) && s.grows(DVec2::new(601.0, 0.0), 0.0));
    assert_eq!([0.0, 0.74, 0.76, 1.0].map(|d| s.pick(d)), [0, 0, 1, 1]);
}

#[test]
fn broken_waves_and_scatters_are_refused() {
    for (good, bad) in [
        ("length: 500", "length: 0"),
        ("per_ha: 200", "per_ha: 0"),
        ("per_ha: 200", "per_ha: 1e30"),
        ("(0.7, 1.3)", "(1.3, 0.7)"),
        ("radius: 100", "radius: -1"),
        ("name: \"tall\"", "name: \"Round\""),
        ("share: 1", "share: 0"),
        ("0.07", "7.0"),
        ("species:", "kinds:"),
    ] {
        assert!(WOODS.contains(good) && land(&WOODS.replace(good, bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_species_can_list_models() {
    let listed = WOODS.replace("share: 3)", "share: 3, fit_height: 12, models: [(model: \"woods/oak.mdl\", weight: 2, lift: -0.3), (model: \"beech\")])");
    let s = land(&listed).expect("parses").scatter.expect("a scatter");
    let models: Vec<_> = s.species[0].models.iter().map(|m| (m.model.as_str(), m.weight, m.lift)).collect();
    assert_eq!((models, s.species[0].fit_height), (vec![("woods/oak.mdl", 2.0, -0.3), ("beech", 1.0, 0.0)], Some(12.0)));
    assert!(s.species[1].models.is_empty() && s.species[1].fit_height.is_none());
    for (good, bad) in [("weight: 2", "weight: 0"), ("beech", " "), ("fit_height: 12", "fit_height: 0"), ("lift: -0.3", "lift: inf")] {
        assert!(listed.contains(good) && land(&listed.replace(good, bad)).is_err(), "{bad}");
    }
}
