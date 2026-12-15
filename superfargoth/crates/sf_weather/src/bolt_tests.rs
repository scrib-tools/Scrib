use super::*;

const FOOT: Vec3 = Vec3::new(100.0, 12.0, -50.0);

#[test]
fn a_bolt_runs_from_its_target_to_the_cloud_and_is_the_same_for_one_seed() {
    let shape = BoltShape::default();
    for seed in 0..300 {
        for top in [60.0, 250.0, 1500.0] {
            let bolt = generate(&shape, seed, FOOT, top);
            assert_eq!(bolt, generate(&shape, seed, FOOT, top));
            let main = &bolt.channels[0].points;
            assert_eq!(main[0], FOOT);
            assert!((main[main.len() - 1].y - top).abs() < 1e-3);
            assert!(main.len() > 30, "{} nodes to {top} m", main.len());
            for c in &bolt.channels {
                assert!(c.points.iter().all(|p| p.is_finite() && p.y >= FOOT.y - 1e-3 && p.y <= top + 1e-3));
            }
        }
        assert_ne!(generate(&shape, seed, FOOT, 1500.0), generate(&shape, seed + 1000, FOOT, 1500.0));
    }
    assert!(generate(&shape, 1, FOOT, FOOT.y - 1.0).channels.is_empty(), "the foot is in the cloud");
}

/// Reed and Wyvill's shape as the source measures it, on a 1500 m channel; branches run toward the ground.
#[test]
#[allow(clippy::cast_precision_loss)]
fn the_shape_follows_the_source() {
    let bolts: Vec<_> = (0..300).map(|s| generate(&BoltShape::default(), s, Vec3::ZERO, 1500.0)).collect();
    let mean = |v: Vec<f32>| v.iter().sum::<f32>() / v.len() as f32;
    let segments = mean(bolts.iter().map(|b| b.channels[0].points.len() as f32 - 1.0).collect());
    assert!((segments - 158.0).abs() < 3.0, "{segments}");
    let branches = mean(bolts.iter().map(|b| b.channels.iter().filter(|c| c.level == 1).count() as f32).collect());
    assert!((branches - 23.7).abs() < 1.5, "{branches}");
    let down = bolts.iter().flat_map(|b| &b.channels[1..]).filter(|c| c.points[c.points.len() - 1].y < c.points[0].y).count();
    let all: usize = bolts.iter().map(|b| b.channels.len() - 1).sum();
    assert!(down * 100 > all * 99, "{down} of {all} run down");
}

/// At 30 fps, wherever the frames fall, the light drawn over a flash is the whole of it and every stroke shows.
#[test]
fn no_stroke_is_skipped_at_30_fps() {
    let shape = StrokeShape::default();
    for seed in 0..200_u32 {
        let s = Strokes::new(&shape, u64::from(seed), 0.25);
        assert_eq!(s.strokes[0], (0.0, 1.0));
        let dt = 1.0 / 30.0;
        let frames: Vec<f64> = (0..120).map(|i| f64::from(i) * dt - dt * f64::from(seed) / 200.0).collect();
        let drawn: f64 = frames.iter().map(|t| s.channel(*t, t + dt) * dt).sum();
        let whole: f64 = s.strokes.iter().map(|(_, level)| level * s.decay_s).sum();
        assert!((drawn / whole - 1.0).abs() < 1e-6, "{drawn} of {whole}");
        for (at, level) in &s.strokes {
            let t = frames.iter().find(|t| **t + dt > *at).expect("its frame");
            assert!(s.channel(*t, t + dt) > 0.0 && *level > 0.0);
        }
        assert!(s.flash(-1.0, -0.5).abs() < 1e-12 && s.flash(0.0, 0.0) <= 1.0 + 1e-9 && s.flash(3.0, 3.1) < 1e-3);
        assert!(s.branches(0.2, 0.21) < s.channel(0.2, 0.21), "later strokes run down the main channel only");
    }
}

/// No second holds more flashes than the limit, however the strikes crowd.
#[test]
fn the_cap_on_flashes_holds() {
    for limit in 0..=3 {
        let (mut budget, mut shown) = (FlashBudget::default(), Vec::new());
        let mut born = 0.0;
        for seed in 0..500 {
            born += 1.3 * hash::unit(hash::mix(seed)).powi(2);
            let mut s = Strokes::new(&StrokeShape::default(), seed, 0.25);
            let shows = budget.limit(&mut s, born, limit);
            assert_eq!(shows, !s.strokes.is_empty());
            assert!(shows || s.flash(0.0, 0.1).abs() < 1e-12, "a flash over the limit gives no light");
            shown.extend(s.strokes.iter().map(|(t, _)| born + t));
        }
        shown.sort_by(f64::total_cmp);
        assert!(shown.windows(limit + 1).all(|w| w[limit] - w[0] >= WINDOW_S));
        assert_eq!(shown.is_empty(), limit == 0);
    }
}
