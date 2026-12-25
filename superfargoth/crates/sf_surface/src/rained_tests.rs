//! The ground under weather that drifts: a made-up land with one shower, and one with the weather's own patches.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use std::time::Instant;

use glam::{DVec2, IVec2};
use sf_weather::{Climate, MainWeather, MovingRecords, PatchKind, WeatherBook, WeatherPreset, WeatherState};

use super::*;

const LAND: ClimateIx = ClimateIx(0);
const SHOWER: ClimateIx = ClimateIx(1);

/// A shower of 300 m that crosses a dry land from west to east at 400 m an hour, from hour 0 on.
struct Passing {
    land: SurfaceRates,
    shower: SurfaceRates,
}

fn shower_at(t_h: f64) -> LivePatch {
    LivePatch { row: SHOWER, centre: DVec2::new(400.0 * t_h, 1000.0), radius: 300.0, edge: 100.0, ragged: 0.0, weight: 1.0, phase: 0.0, seed: 1, ground: None }
}

impl RateSource for Passing {
    fn climate_count(&self) -> usize {
        1
    }

    fn rates(&self, c: ClimateIx, _t_h: f64) -> SurfaceRates {
        if c == LAND { self.land } else { self.shower }
    }

    fn patches(&self, t_h: f64) -> Vec<LivePatch> {
        if (0.0..5.0).contains(&t_h) { vec![shower_at(t_h)] } else { Vec::new() }
    }

    fn under_patches(&self, climates: &[(ClimateIx, f32)], live: &[LivePatch], at: DVec2, _t_h: f64) -> Site {
        let w: f32 = live.iter().map(|p| p.weight_at(at)).sum();
        climates.iter().map(|&(c, x)| (c, x * (1.0 - w))).chain([(SHOWER, w)]).collect()
    }
}

fn raster() -> ClimateRaster {
    ClimateRaster::new(DVec2::ZERO, 250.0, 8, 8, &[Some(LAND); 64], 100.0).unwrap()
}

fn ws() -> Worldspace {
    RecordId::new("made/up")
}

fn rain() -> SurfaceRates {
    SurfaceRates { wet: 3.0, puddle: 1.0, ..SurfaceRates::default() }
}

fn at(s: &SurfaceState, x: f64, z: f64) -> SurfaceSample {
    sample(s, &raster(), &ws(), DVec2::new(x, z))
}

#[test]
fn a_shower_leaves_a_wet_trail_that_dries() {
    let (g, t) = (CellGrid::new(ws(), &raster()), SurfaceTuning::default());
    let src = Passing { land: SurfaceRates::default(), shower: rain() };
    let mut s = SurfaceState { t_h: -1.0, ..SurfaceState::default() };
    advance(&mut s, 2.5, &src, &[&g], &t);
    let (under, beside) = (at(&s, 1000.0, 1000.0), at(&s, 1000.0, 1500.0));
    assert!(under.wet > 0.9 && under.puddle > 0.0, "under it {under:?}");
    assert_eq!(beside, SurfaceSample::default(), "beside its way the ground is dry");
    let behind = at(&s, 300.0, 1000.0);
    assert!(behind.wet > 0.0 && behind.wet < under.wet, "behind it dries: {behind:?}");
    // What the graphics card gets is the same ground.
    let cell = cell_of(DVec2::new(1000.0, 1000.0));
    let texel = view::cell_texel(&s, view::CellSites::Grid(&g), None, cell);
    assert!((f32::from(texel[0]) / 255.0 - under.wet).abs() < 0.01 && texel[1] > 0, "{texel:?}");
    // From cell to cell its edge is soft: no line on the ground.
    let row: Vec<f32> = (0..62).map(|z| at(&s, 1000.0, 16.0 + 32.0 * f64::from(z)).wet).collect();
    let step = row.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    println!("largest step between two cells {step:.2}");
    assert!(step < 0.75);
    advance(&mut s, 12.0, &src, &[&g], &t);
    assert!(s.rained.is_empty(), "all dry again: {} cells", s.rained.len());
}

/// The clock's steps do not matter, nor does a save in between: the rain of the last hours is found again.
#[test]
fn a_loaded_game_finds_the_ground_as_wet_as_it_left_it() {
    let (g, t) = (CellGrid::new(ws(), &raster()), SurfaceTuning::default());
    let src = Passing { land: SurfaceRates::default(), shower: rain() };
    let begin = SurfaceState { t_h: -1.0, ..SurfaceState::default() };
    let (mut whole, mut cut) = (begin.clone(), begin);
    advance(&mut whole, 4.0, &src, &[&g], &t);
    for i in 0..=40 {
        advance(&mut cut, 0.1 * f64::from(i), &src, &[&g], &t);
    }
    assert!((whole.rained.len(), whole.t_h) == (cut.rained.len(), cut.t_h) && whole.rained == cut.rained);

    let mut loaded = SurfaceState { rained: Rained::default(), ..whole.clone() };
    assert!(advance(&mut loaded, 4.0, &src, &[&g], &t) > 0, "the picture must follow");
    assert_eq!(loaded.rained, whole.rained);
    assert_eq!(advance(&mut loaded, 4.0, &src, &[&g], &t), 0, "once");
}

/// Rain that drifts over snow washes it off, and snow that drifts by lies where it fell.
#[test]
fn a_shower_washes_snow_off_and_snow_that_drifts_settles() {
    let (g, t) = (CellGrid::new(ws(), &raster()), SurfaceTuning::default());
    let snowy = SurfaceRates { snow: 0.2, ..SurfaceRates::default() };
    let mut s = SurfaceState { t_h: -2.0, ..SurfaceState::default() };
    advance(&mut s, 2.5, &Passing { land: snowy, shower: rain() }, &[&g], &t);
    assert!(at(&s, 1000.0, 1000.0).snow < 0.8 * at(&s, 1000.0, 1700.0).snow, "{:?} {:?}", at(&s, 1000.0, 1000.0), at(&s, 1000.0, 1700.0));

    let mut s = SurfaceState { t_h: -2.0, ..SurfaceState::default() };
    advance(&mut s, 2.5, &Passing { land: SurfaceRates::default(), shower: snowy }, &[&g], &t);
    assert!(at(&s, 1000.0, 1000.0).snow > 0.1);
    assert!(at(&s, 1000.0, 1700.0).snow <= 0.0 && s.cell(&ws(), IVec2::new(31, 53)) == CellSurface::default());
}

/// The weather's own patches wet the ground they rain on.
fn rainy_island() -> (WeatherBook, ClimateRaster) {
    let id = RecordId::new;
    let wet = WeatherPreset { surface: rain(), ..WeatherPreset::default() };
    let climate = Climate { weights: vec![(id("clear"), 60.0), (id("rain"), 40.0)], ..Climate::default() };
    let mut book = WeatherBook::new([(id("clear"), WeatherPreset::default()), (id("rain"), wet)], [(id("land"), climate)], []);
    // 8 km of land in squares of 250 m.
    let raster = ClimateRaster::new(DVec2::ZERO, 250.0, 32, 32, &[Some(LAND); 1024], 100.0).unwrap();
    let shower = PatchKind { preset: id("rain"), ..PatchKind::default() };
    book.set_moving_records(MovingRecords::new([(id("sky"), MainWeather::default())], [], [(id("shower"), shower)]));
    assert!(book.set_moving(Some(&raster)));
    (book, raster)
}

#[test]
fn the_weathers_own_patches_wet_the_ground() {
    let (book, raster) = rainy_island();
    let (g, state) = (CellGrid::new(ws(), &raster), WeatherState::new(5));
    let e = state.patches_between(&book, 200.0, 400.0).swap_remove(0);
    let src = WeatherRates { book: &book, state: &state };
    let mut s = SurfaceState { t_h: e.birth() - 6.0, ..SurfaceState::default() };
    advance(&mut s, e.mid, &src, &[&g], &SurfaceTuning::default());
    let p = sample(&s, &raster, &ws(), e.target);
    assert!(p.wet > 0.8, "{p:?} at the middle of a shower");
    assert_eq!(s.climate(LAND), ClimateSurface::default(), "the climate itself has no rain");
}

#[test]
#[ignore = "measurement: what the ground under drifting rain costs per step, and after a night's rest"]
fn what_drifting_rain_costs() {
    let (book, raster) = rainy_island();
    let (g, state) = (CellGrid::new(ws(), &raster), WeatherState::new(5));
    let src = WeatherRates { book: &book, state: &state };
    let mut s = SurfaceState { t_h: 100.0, ..SurfaceState::default() };
    let (mut most, mut all, mut cells) = (0.0_f64, 0.0, 0);
    for i in 1..=600 {
        let t0 = Instant::now();
        advance(&mut s, 100.0 + f64::from(i) / 6.0, &src, &[&g], &SurfaceTuning::default());
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        most = most.max(ms);
        all += ms;
        cells = cells.max(s.rained.len());
    }
    println!("a step: {:.2} ms, at most {most:.2} ms, up to {cells} wet nodes, {} cells", all / 600.0, g.len());
    for (what, hours) in [("a night of 8 h", 8.0), ("three days", 72.0)] {
        let t0 = Instant::now();
        let to = s.t_h + hours;
        advance(&mut s, to, &src, &[&g], &SurfaceTuning::default());
        println!("{what}: {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    }
}
