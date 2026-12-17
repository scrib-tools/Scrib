//! The mirror plane down a river, and how much of its image a place keeps.

use super::*;

const SLIP: f32 = 0.02;
const EYE: f32 = 1.7;

/// A river along +X, 10 m wide, 400 m long, dropping 17 m: evenly, or 12 of them over one fall at 200 m.
fn river(fall: f32) -> (WaterLevels, impl Fn(f32) -> f32) {
    let level = move |x: f32| 117.0 - (17.0 - fall) * x / 400.0 - if x > 200.0 { fall } else { 0.0 };
    let cells = (0..800).flat_map(move |i| (-10..10_i16).map(move |k| { let x = 0.25 + 0.5 * f32::from(i16::try_from(i).expect("small")); LevelPoint { at: Vec3::new(x, level(x), 0.25 + 0.5 * f32::from(k)), area: 0.25 } }));
    (WaterLevels::gather(cells, 4.0), level)
}

fn plane(w: &WaterLevels, x: f32, level: f32, forward: Vec3) -> f32 {
    mirror_plane(Vec3::new(x, level + EYE, 0.0), forward.normalize(), &[(w, Vec3::ZERO)]).expect("water below").level
}

#[test]
fn the_plane_follows_the_water_down_the_river_without_a_jump() {
    for (fall, way) in [(0.0, 1.0), (12.0, 1.0), (12.0, -1.0)] {
        let (water, level) = river(fall);
        // The eye's height over a fall goes down a bank of 45 degrees beside it.
        let ground = |x: f32| if fall > 0.0 && (200.0..200.0 + fall).contains(&x) { level(200.0) - (x - 200.0) } else { level(x) };
        let walk: Vec<(f32, f32)> = (0..19_000).map(|i| 5.0 + 0.02 * f32::from(i16::try_from(i).expect("small"))).map(|x| (x, plane(&water, x, ground(x), Vec3::new(way, -0.2, 0.0)))).collect();
        let most = |apart: usize| walk.windows(apart + 1).map(|w| (w[0].0, (w[apart].1 - w[0].1).abs())).fold((0.0, 0.0), |m, s| if s.1 > m.1 { s } else { m });
        let ((at, step), (_, metre)) = (most(1), most(50));
        // Against the water 5 m ahead.
        let off = walk.iter().filter(|(x, _)| (20.0..380.0).contains(x) && (fall == 0.0 || (x - 200.0).abs() > 30.0)).map(|(x, p)| (p - level(x + 5.0 * way)).abs()).fold(0.0, f32::max);
        println!("fall {fall} m, looking {way}: {} squares, largest step {step:.4} m in 2 cm at x {at:.1}, {metre:.3} m in a metre; off the water 5 m ahead by {off:.3} m", water.points());
        assert!(off < 0.25, "{off}");
        // Even: at most twice the river's own slope. A fall: over 2 m of way at least.
        let steepest = if fall > 0.0 { fall / 2.0 } else { 2.0 * 17.0 / 400.0 };
        assert!(step < 0.02 * steepest + 1e-4 && metre < steepest, "{step} {metre}");
    }
}

/// On the lip, turning round: the plane slides, it does not flip.
#[test]
fn a_turn_of_the_head_slides_the_plane() {
    let (water, level) = river(12.0);
    for x in [150.0_f32, 198.0, 200.0, 202.0, 206.0] {
        let eye = if x > 200.0 { level(200.0) - (x - 200.0) } else { level(x) };
        let turn: Vec<f32> = (0..=720_u16).map(|i| { let a = (0.5 * f32::from(i)).to_radians(); plane(&water, x, eye, Vec3::new(a.cos(), -0.2, a.sin())) }).collect();
        let step = turn.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let (lo, hi) = turn.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(*p), m.1.max(*p)));
        println!("at x {x}: from {lo:.2} to {hi:.2} over a turn, {step:.3} m at most in half a degree");
        assert!(step < 0.2, "{step}");
    }
}

#[test]
fn level_water_keeps_its_own_plane_and_the_weight_fades() {
    let lake = WaterLevels::gather((0..100_u8).flat_map(|x| (0..100_u8).map(move |z| LevelPoint { at: Vec3::new(f32::from(x), 40.0, f32::from(z)), area: 1.0 })), 4.0);
    for (x, forward) in [(-30.0, Vec3::X), (50.0, Vec3::NEG_X), (50.0, Vec3::Y), (50.0, Vec3::NEG_Y)] {
        assert!((plane(&lake, x, 40.0, forward) - 40.0).abs() < 1e-4);
    }
    let beside = mirror_plane(Vec3::new(-30.0, 45.0, 50.0), Vec3::X, &[(&lake, Vec3::ZERO)]).expect("below");
    assert!((beside.distance - 30.0_f32.hypot(5.0)).abs() < 0.6, "{beside:?}");
    assert!(mirror_plane(Vec3::new(0.0, 39.0, 0.0), Vec3::X, &[(&lake, Vec3::ZERO)]).is_none(), "under it");
    let shares = [0.0, 0.1, 0.15, 0.2, 0.25, 0.3, 8.5].map(|off| mirror_share(off, 10.0, SLIP));
    println!("share of the image 10 m away, 0 0.1 0.15 0.2 0.25 0.3 8.5 m off the plane: {shares:?}");
    assert!(shares[..2].iter().all(|s| *s > 0.9999) && (shares[3] - 0.5).abs() < 1e-4 && shares[5] < 1e-6 && shares[6] == 0.0);
}
