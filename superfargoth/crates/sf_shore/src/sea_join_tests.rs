//! Around the shore square (storm sea slice 5, BG-325): the drawn sea has no trough in its height where the square's swell hands
//! over to the open sea, and its waves break only where they are too high for the depth.

use std::sync::Arc;

use glam::{DVec2, DVec3, Vec2};
use sf_coords::WorldPos;
use sf_water::{Cascades, LocalSwell, SpectrumParams, WaterBody, WaterQuery, WaterWorld, WaveTwin, WindInput, WorldspaceWater};

use sf_world::WorldspaceId;

use crate::swell::{LongWaves, SeaDrive};

/// level-swash's: the square's side, the depth at its rim and far out, m.
const SIDE: f32 = 72.0; // tunables: const (test fixture)
const RIM: f32 = 2.2; // tunables: const (test fixture)
const FAR: f32 = 11.2; // tunables: const (test fixture)
/// Metres off the square's side.
const LINE: [f64; 9] = [2.0, 20.0, 40.0, 60.0, 80.0, 100.0, 120.0, 140.0, 170.0];

fn sea(speed: f32) -> SpectrumParams {
    SpectrumParams { wind: WindInput { speed, toward: Vec2::Y }, fetch: 50_000.0, ..SpectrumParams::default() }
}

fn waves(speed: f32) -> LongWaves {
    let cascades = Cascades::default();
    let sea = sea(speed);
    let drive = SeaDrive { sea: &sea, cascades: &cascades, direction: std::f64::consts::FRAC_PI_2, shelf: f64::from(RIM), far: f64::from(FAR), breaking: 0.68 };
    LongWaves::from_spectrum(crate::Swell::default(), &drive)
}

fn swell(waves: &LongWaves, t: f64, even: bool) -> LocalSwell {
    let s = waves.pack(t, 1.0);
    LocalSwell { at: Vec2::ZERO, ex: Vec2::X, ez: Vec2::Y, domain: SIDE, shelf: RIM, far: FAR, reach: s.reach, wave: s.wave, amp: s.amp, heading: s.heading, even }
}

/// Wave heights Hs (m) along a line off the square's side, from what the water query answers over 5 hours: with the square's
/// swell sharing the ramp by power, by height, and the open sea alone.
fn heights(speed: f32) -> [Vec<f64>; 3] {
    let id = WorldspaceId::from("ws");
    let mut space = sf_world::Worldspace::new("ws");
    space.has_terrain = true;
    space.sea_level = Some(0.0);
    let mut water = WorldspaceWater::new(WaterBody::from_worldspace(&id, &space).into_iter().collect());
    water.set_waves(Some(WaveTwin::new(&sea(speed), &Cascades::default(), 5, 1, 32)));
    let mut world = WaterWorld::new();
    world.insert(id.clone(), water);
    let waves = waves(speed);
    let steps = 4000;
    let mut sums = [(); 3].map(|()| vec![0.0; LINE.len()]);
    for k in 0..steps {
        let t = f64::from(k) * 5.0;
        // Another place of the open sea's repeating tile each time: at one place its waves partly stand.
        let at = Vec2::new((k * 97 % 256) as f32, (k * 41 % 256) as f32);
        for (sums, even) in sums.iter_mut().zip([Some(true), Some(false), None]) {
            world.get_mut(&id).expect("ws").set_local_swell(even.map(|even| Arc::new(LocalSwell { at, ..swell(&waves, t, even) })));
            world.step(t);
            for (sum, off) in sums.iter_mut().zip(LINE) {
                let h = world.sample(&id, WorldPos::from_f64(DVec3::new(f64::from(at.x) + f64::from(SIDE) * 0.5 + off, 0.0, f64::from(at.y)))).expect("sea").height;
                *sum += h * h;
            }
        }
    }
    sums.map(|s| s.into_iter().map(|v| 4.0 * (v / f64::from(steps)).sqrt()).collect())
}

#[test]
fn the_sea_keeps_its_height_from_the_square_to_the_open_water() {
    for speed in [12.0, 30.0] {
        let [even, by_height, open] = heights(speed);
        eprintln!("{speed} m/s, m off the square {LINE:?}\n  by power {even:.2?}\n  by height {by_height:.2?}\n  open sea {open:.2?}");
        // Never a trough: nowhere more than 10 % under the lower of its two neighbours, however far away these are.
        let dip = |hs: &[f64]| {
            (1..hs.len() - 1)
                .map(|i| {
                    let side = |s: &[f64]| s.iter().copied().fold(0.0, f64::max);
                    1.0 - hs[i] / side(&hs[..i]).min(side(&hs[i + 1..]))
                })
                .fold(0.0, f64::max)
        };
        eprintln!("  deepest trough: {:.0} % by power, {:.0} % by height", 100.0 * dip(&even), 100.0 * dip(&by_height));
        assert!(dip(&even) < 0.10, "{speed} m/s: a trough of {:.2}", dip(&even));
        // (In a storm the sea grows away from the square, which hides the old way's sag: compare the two half way.)
        assert!(even[4] > 1.2 * by_height[4], "{speed} m/s, 80 m off: {:.2} m by power, {:.2} m by height", even[4], by_height[4]);
    }
}

#[test]
fn waves_break_only_where_they_are_too_high_for_the_depth() {
    // The share of places and moments whose wave breaks (ratio over 0.7), at `off` metres before the square.
    let share = |speed: f32, off: f64| {
        let waves = waves(speed);
        let n = 2000;
        let broke = (0..n).filter(|k| swell(&waves, f64::from(*k) * 5.0, true).breaking(DVec2::new(0.0, -f64::from(SIDE) * 0.5 - off))[0] > 0.7).count();
        broke as f64 / f64::from(n)
    };
    for speed in [3.0, 12.0, 30.0] {
        let line = [1.0, 30.0, 60.0, 90.0, 150.0].map(|off| share(speed, off));
        eprintln!("{speed} m/s: share of breaking waves 1, 30, 60, 90, 150 m before the square {line:.3?}");
        assert!(line.windows(2).all(|w| w[1] <= w[0] + 0.02), "{speed} m/s: more of them in deeper water: {line:?}");
        assert!(line[4] < 0.05, "{speed} m/s: they break in {FAR} m of water: {line:?}");
    }
    assert!(share(3.0, 1.0) < 0.01, "a calm sea breaks");
    assert!(share(30.0, 1.0) > 0.5, "a storm's waves don't break before the square");
    assert!(share(30.0, 60.0) > share(12.0, 60.0), "a storm breaks no farther out than a breeze");
}
