#![allow(clippy::float_cmp)] // exact heights

use glam::DVec2;

use crate::{Land, Level};

fn land(points: &str) -> Result<Land, crate::LevelError> {
    let text = format!(
        "(name: \"wet\", cameras: [(name: \"c\", eye: (0, 2, 5), target: (0, 0, 0))], land: (size: (100, 40), height: 12, cell: 0.5, shapes: [Course(bank: 0.5, points: [{points}])]))"
    );
    Level::parse(&text).map(|l| l.land.expect("a land"))
}

fn bed(land: &Land, x: f64) -> f64 {
    land.height(DVec2::new(x, 0.0))
}

#[test]
fn a_fall_drops_at_its_edge_and_keeps_both_points() {
    let land = land("(at: (-40, 0), bed: 10, half: 3, down: Fall(at: 0.5, drop: 6, face: 0.5, pool: 2)), (at: (40, 0), bed: 2, half: 3)").expect("parses");
    assert_eq!((bed(&land, -40.0), bed(&land, 40.0)), (10.0, 2.0), "the points hold");
    // 2 m of the 8 are spread over 80 m, 6 go at the middle.
    assert!((bed(&land, 0.0) - 9.0).abs() < 1e-9, "the lip: {}", bed(&land, 0.0));
    assert!((bed(&land, 0.5) - (3.0 - 0.0125)).abs() < 1e-9, "the foot: {}", bed(&land, 0.5));
    let deepest = (0..200).map(|i| bed(&land, 0.5 + f64::from(i) * 0.05) - (3.0 - f64::from(i) * 0.00125)).fold(0.0, f64::min);
    assert!((-2.05..-1.95).contains(&deepest), "the pool: {deepest}");
    assert!((bed(&land, 20.0) - 2.5).abs() < 1e-9, "past the pool the bed is even again");
}

#[test]
fn a_fall_with_only_its_name_takes_the_whole_way_down() {
    let land = land("(at: (-40, 0), bed: 10, half: 3, down: Fall()), (at: (40, 0), bed: 2, half: 3)").expect("parses");
    assert_eq!((bed(&land, -20.0), bed(&land, 0.0), bed(&land, 0.5), bed(&land, 20.0)), (10.0, 10.0, 2.0, 2.0));
}

#[test]
fn rapids_are_a_stair_with_pools_and_stones() {
    let points = |stones: &str| format!("(at: (-40, 0), bed: 6, half: 3, down: Rapids(steps: 4, pool: 0.4{stones})), (at: (40, 0), bed: 2, half: 3)");
    let bare = land(&points("")).expect("parses");
    assert_eq!((bed(&bare, -40.0), bed(&bare, 40.0)), (6.0, 2.0));
    // Each step is 20 m: flat, then down 1 m.
    assert_eq!(bed(&bare, -30.0), 6.0);
    assert!(bed(&bare, -19.5) < 5.0 && (bed(&bare, -8.0) - 5.0).abs() < 1e-9, "a pool under the ramp, then flat");
    let steepest = (0..799).map(|i| (bed(&bare, -40.0 + f64::from(i) * 0.1) - bed(&bare, -39.9 + f64::from(i) * 0.1)) / 0.1).fold(0.0, f64::max);
    assert!((0.2..0.8).contains(&steepest), "{steepest}");

    let strewn = land(&points(", stones: (share: 0.2, half: (0.3, 1.2), seed: 7)")).expect("parses");
    println!("{} stones", strewn.rocks.len());
    assert!(strewn.rocks.len() > 20);
    assert!(strewn.rocks.iter().all(|r| r.at.x.abs() <= 40.0 && r.at.y.abs() <= 3.0 && r.half.x >= 0.3 && r.half.x <= 1.2 && r.up > 0.0));
    let again = land(&points(", stones: (share: 0.2, half: (0.3, 1.2), seed: 7)")).expect("parses");
    assert_eq!(strewn.rocks, again.rocks, "the same file, the same stones");
    let other = land(&points(", stones: (share: 0.2, half: (0.3, 1.2), seed: 8)")).expect("parses");
    assert_ne!(strewn.rocks, other.rocks);
}

/// A level written out and read back has its stones once.
#[test]
fn stones_are_strewn_once() {
    let text = "(name: \"wet\", cameras: [(name: \"c\", eye: (0, 2, 5), target: (0, 0, 0))], land: (size: (100, 40), height: 12, cell: 0.5, shapes: [Course(bank: 0.5, points: [
        (at: (-40, 0), bed: 6, half: 3, down: Rapids(steps: 4, stones: (share: 0.2, half: (0.3, 1.2)))), (at: (40, 0), bed: 2, half: 3)])]))";
    let level = Level::parse(text).expect("parses");
    let again = Level::parse(&level.to_text().expect("writes")).expect("reads back");
    assert_eq!(level.land, again.land);
}

#[test]
fn a_way_down_that_cannot_be_is_refused() {
    let next = "(at: (40, 0), bed: 2, half: 3)";
    for bad in [
        "Fall(at: 1)",
        "Fall(drop: 9)",
        "Fall(face: 0)",
        "Fall(pool: -1)",
        "Rapids(steps: 0)",
        "Rapids(steps: 3, stones: (share: 1, half: (1, 2)))",
        "Rapids(steps: 3, stones: (share: 0.5, half: (0.01, 0.01)))",
        "Rapids(steps: 3, stones: (share: 0.5, half: (2, 1)))",
    ] {
        assert!(land(&format!("(at: (-40, 0), bed: 10, half: 3, down: {bad}), {next}")).is_err(), "{bad}");
    }
    assert!(land("(at: (-40, 0), bed: 1, half: 3, down: Fall()), (at: (40, 0), bed: 2, half: 3)").is_err(), "uphill");
    assert!(land("(at: (-40, 0), bed: 9, half: 3), (at: (40, 0), bed: 2, half: 3, down: Fall())").is_err(), "the last point");
}
