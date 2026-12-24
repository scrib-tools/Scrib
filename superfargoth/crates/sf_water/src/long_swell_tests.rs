//! A sea that stops growing (`SpectrumParams::developed`) on tiles with room for its long waves (`Cascades::long`; storm sea slice 4).
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // small grids

use glam::Vec2;

use crate::whitecaps::{fold_deviation, FOLD_CASCADES};
use crate::{CascadeTwin, Cascades, SpectrumParams, WindInput, GRAVITY, H0, TWIN_RESOLUTION};

const WINDS: [f32; 8] = [2.6, 4.5, 7.0, 12.0, 16.0, 22.0, 26.0, 30.0];

fn sea(wind: f32, fetch: f32, developed: bool) -> SpectrumParams {
    SpectrumParams { wind: WindInput { speed: wind, toward: Vec2::X }, fetch, developed, ..SpectrumParams::default() }
}

/// `4 √m0` of all waves, whatever a tile holds.
fn height(p: &SpectrumParams) -> f32 {
    (4.0 * p.band_variance(1e-4, 50.0).sqrt()) as f32
}

#[test]
fn a_developed_sea_stops_growing() {
    for wind in WINDS {
        let most = 0.21 * wind * wind / GRAVITY;
        // Fully developed on an ocean without end, and no higher on a longer one.
        let endless = height(&sea(wind, 5e7, true));
        assert!((endless / most - 1.0).abs() < 0.01, "{wind} m/s: {endless} m, the wind holds {most} m");
        assert!(height(&sea(wind, 5e7, false)) > 1.5 * most, "{wind} m/s: the bare JONSWAP goes on growing");
        let mut last = 0.0;
        for fetch in [1e3, 1e4, 5e4, 1.5e5, 3e5, 1e6] {
            let (h, bare) = (height(&sea(wind, fetch, true)), height(&sea(wind, fetch, false)));
            assert!(h >= last && h <= most * 1.01 && h <= bare * 1.0001, "{wind} m/s over {fetch} m: {h} m after {last}, bare {bare}");
            last = h;
        }
        // Where the wind has not blown far enough, nothing changes.
        assert_eq!(sea(wind, 1e3, true).omega_peak().to_bits(), sea(wind, 1e3, false).omega_peak().to_bits());
    }
}

/// The height the grids hold is near the spectrum's own in a storm, and no worse than before in a breeze, on the smallest grid the GPU uses.
#[test]
fn the_long_tiles_hold_a_storms_height() {
    let tiles = Cascades::long();
    let grid = |p: &SpectrumParams, tiles: &Cascades| {
        let layers: Vec<H0> = (0..4).map(|c| H0::generate(p, tiles, c, 128, 7)).collect();
        (4.0 * layers.iter().map(|l| l.variance).sum::<f64>().sqrt() as f32, 4.0 * layers.iter().map(H0::realized_variance).sum::<f64>().sqrt() as f32)
    };
    for wind in WINDS {
        let p = sea(wind, 300_000.0, true);
        let (all, (hs, seed)) = (height(&p), grid(&p, &tiles));
        let (short, _) = grid(&p, &Cascades::default());
        println!("{wind:4} m/s over 300 km: Hs {all:.2} m, peak {:.0} m long; 512 m tiles {hs:.2} (this seed {seed:.2}), 256 m tiles {short:.2}", std::f64::consts::TAU * f64::from(GRAVITY) / p.omega_peak().powi(2));
        // A narrow peak on few bins is held too high: at 7 m/s by an eighth (its 30 m waves are the first bins of the 64 m tile, an old
        // fault of both sets), at 26 m/s by 6 %, where the 256 m tile holds a third too much. The goal, 5 %, needs the density averaged
        // over each bin (docs/ledger/water.md 2026-12-25).
        let most = if wind >= 12.0 { 0.1 } else { (short / all - 1.0).abs() + 0.02 };
        assert!((hs / all - 1.0).abs() < most, "{wind} m/s: the tiles hold {hs} of {all} m, the default ones {short}");
        assert!((p.expected_height(&tiles) / all - 1.0).abs() < 0.05, "{wind} m/s: expected {}", p.expected_height(&tiles));
    }
}

/// Changing the first tile moves none of the shorter waves: the other cascades keep every coefficient.
#[test]
fn the_shorter_waves_stay_as_they_are() {
    let p = sea(16.0, 50_000.0, false);
    for c in 1..4 {
        assert_eq!(H0::generate(&p, &Cascades::default(), c, 64, 7).h0, H0::generate(&p, &Cascades::long(), c, 64, 7).h0, "cascade {c}");
    }
}

/// What floats rides the waves that are drawn: the twin's own grid against the largest of the GPU, between the grid's points.
#[test]
fn the_twin_keeps_its_detail_on_the_long_tiles() {
    assert_eq!((Cascades::default().twin_resolution(), Cascades::long().twin_resolution()), (TWIN_RESOLUTION, 2 * TWIN_RESOLUTION));
    let p = sea(16.0, 300_000.0, true);
    let error = |tiles: &Cascades, n: usize| {
        let mut twins = [n, 256].map(|n| CascadeTwin::new(&H0::generate(&p, tiles, 0, n, 7), &p));
        for t in &mut twins {
            t.evaluate(17.25);
        }
        let size = tiles.size(0) as f32;
        let at = |i: usize| Vec2::new((i as f32 * 0.618_034).fract(), (i as f32 * 0.414_214).fract()) * size;
        let square: f32 = (0..2000).map(|i| (twins[0].lagrangian(at(i)).0.y - twins[1].lagrangian(at(i)).0.y).powi(2)).sum();
        (square / 2000.0).sqrt()
    };
    let (before, now, coarse) = (error(&Cascades::default(), 64), error(&Cascades::long(), 128), error(&Cascades::long(), 64));
    println!("twin against the 256² grid, rms: 256 m tiles {before:.3} m, 512 m tiles {now:.3} m, 512 m tiles on 64² {coarse:.3} m");
    assert!(now < 1.5 * before && now < 0.5 * coarse, "{before} {now} {coarse}");
}

/// The whitecaps' threshold was set on a 50 km sea; the long swell adds height, hardly any fold.
#[test]
fn the_whitecaps_law_still_holds() {
    for wind in [12.0, 16.0, 20.0, 30.0] {
        let was = fold_deviation(&sea(wind, 50_000.0, false), &Cascades::default(), FOLD_CASCADES);
        let now = fold_deviation(&sea(wind, 300_000.0, true), &Cascades::long(), FOLD_CASCADES);
        println!("{wind} m/s: the fold strays {was:.3} at 50 km, {now:.3} on the long swell");
        assert!((now / was - 1.0).abs() < 0.25, "{wind} m/s: {was} -> {now}");
    }
}
