//! Rain on the screen (`screen-rain.md`): the rule, the roof check and the drops' motion.
#![allow(clippy::float_cmp)] // exact: zeros, clamps

use glam::Vec3;

use crate::lens::{LensSettings, LensWetness};
use crate::lens_rain::{LensRainSettings, LensSky, SKY_POINTS, SkyCheck, edge, film, goal, run};

const DT: f32 = 1.0 / 64.0;

fn on() -> LensRainSettings {
    LensRainSettings { enabled: true, ..LensRainSettings::default() }
}

fn storm() -> LensSky {
    LensSky { intensity: 1.0, ..LensSky::default() }
}

#[test]
fn only_heavy_rain_under_the_open_sky_wets_the_lens() {
    let s = on();
    let level = Vec3::NEG_Z;
    assert!(goal(&storm(), level, &s) > 0.0);
    assert_eq!(goal(&LensSky { intensity: 0.4, ..storm() }, level, &s), 0.0, "a drizzle");
    assert_eq!(goal(&LensSky { open: 0.0, ..storm() }, level, &s), 0.0, "a roof");
    assert_eq!(goal(&LensSky { busy: true, ..storm() }, level, &s), 0.0, "aiming or fighting");
    assert_eq!(goal(&LensSky { intensity: f32::NAN, ..storm() }, level, &s), 0.0);
    assert_eq!(goal(&storm(), level, &LensRainSettings::default()), 0.0, "off by default");
}

#[test]
fn looking_up_or_into_the_wind_is_wetter_than_down_or_away() {
    let s = on();
    let of = |sky: &LensSky, to: Vec3| goal(sky, to, &s);
    let (up, level, down) = (of(&storm(), Vec3::Y), of(&storm(), Vec3::NEG_Z), of(&storm(), Vec3::NEG_Y));
    assert!(up > level && level > down && down == 0.0, "{up} {level} {down}");
    let blown = LensSky { fall: Vec3::new(0.0, -7.0, 7.0), ..storm() };
    assert!(of(&blown, Vec3::NEG_Z) > level && level > of(&blown, Vec3::Z));
}

#[test]
fn it_fills_dries_and_goes_faster_in_a_fight() {
    let (lens_s, s) = (LensSettings::default(), on());
    let mut lens = LensWetness::default();
    let seconds = |lens: &mut LensWetness, sky: LensSky, until: &dyn Fn(f32) -> bool| {
        (1..10_000_u16).find(|_| until(lens.step_rain(&sky, Vec3::Y, DT, &lens_s, &s))).map(|n| f32::from(n) * DT).expect("gets there")
    };
    let fill = seconds(&mut lens, storm(), &|w| w >= 1.0);
    assert!((fill - s.fill_s).abs() < 0.1, "{fill}");
    assert_eq!(lens.wet, 0.0, "the dive's own value is not touched");
    let dry = seconds(&mut lens, LensSky { open: 0.0, ..storm() }, &|w| w <= 0.0);
    assert!((dry - lens_s.duration_s).abs() < 0.1, "{dry}");
    seconds(&mut lens, storm(), &|w| w >= 1.0);
    let fight = seconds(&mut lens, LensSky { busy: true, ..storm() }, &|w| w <= 0.0);
    assert!((fight - s.busy_fade_s).abs() < 0.1, "{fight}");
}

#[test]
fn under_water_and_switched_off_there_is_no_rain_on_it() {
    let (lens_s, s) = (LensSettings::default(), on());
    let mut lens = LensWetness { rain: 0.7, ..LensWetness::default() };
    lens.update(Some(true), DT, &lens_s);
    assert_eq!(lens.step_rain(&storm(), Vec3::Y, DT, &lens_s, &s), 0.0);
    for (lens_s, s) in [(LensSettings { enabled: false, ..lens_s }, s), (lens_s, LensRainSettings::default())] {
        let mut lens = LensWetness { rain: 0.7, ..LensWetness::default() };
        assert_eq!(lens.step_rain(&storm(), Vec3::Y, DT, &lens_s, &s), 0.0);
    }
}

#[test]
fn the_roof_is_looked_for_only_in_the_rain_and_an_eave_fades() {
    let mut check = SkyCheck::default();
    let mut asked = 0;
    let mut ask = |check: &mut SkyCheck, wanted: bool, roof: &dyn Fn(Vec3) -> bool| {
        check.open(wanted, DT, |p| {
            asked += 1;
            roof(p)
        })
    };
    for _ in 0..640 {
        assert_eq!(ask(&mut check, false, &|_| true), 1.0);
    }
    assert_eq!(ask(&mut check, true, &|p| p.x > 0.1), 0.8, "one of five covered, seen at once");
    for _ in 0..64 {
        ask(&mut check, true, &|_| true);
    }
    assert_eq!(ask(&mut check, true, &|_| true), 0.0);
    // Dry: none. Then the first look and about five in the second after it.
    assert!((5 * SKY_POINTS.len()..=7 * SKY_POINTS.len()).contains(&asked), "{asked}");
}

/// Every drop of many columns over a minute: within one event it only moves down and its film only thins.
#[test]
fn a_drop_holds_lets_go_and_runs_down_and_its_film_thins() {
    let rows = 7.0;
    let (mut held, mut ran) = (0, 0);
    for column in 0..60_u8 {
        let mut last: Option<(crate::lens_rain::Run, f32)> = None;
        for k in 0..3840_u16 {
            let now = run(f32::from(column), f32::from(k) * DT, rows, 1.0, 0.3);
            let Some(r) = now else {
                last = None;
                continue;
            };
            assert!(r.radius.is_finite() && (0.0..=0.2).contains(&r.radius) && r.start >= 0.0);
            let y = r.start + 0.5;
            let thick = film(&r, y, 1.2);
            assert!((0.0..=1.0).contains(&thick));
            if let Some((was, was_thick)) = last.filter(|(was, _)| was.start == r.start && was.running <= r.running) {
                assert!(r.head >= was.head, "column {column}: only down");
                if was_thick > 0.0 {
                    assert!(thick <= was_thick + 1e-4, "column {column}: only thins, {was_thick} {thick}");
                }
                if r.running > 0.0 { ran += 1 } else { held += 1 }
            }
            last = Some((r, thick));
        }
    }
    assert!(held > 0 && ran > held, "{held} {ran}");
}

#[test]
fn more_rain_is_more_drops_and_the_middle_stays_clear() {
    let count = |wet: f32| (0..200_u8).filter(|c| run(f32::from(*c), 3.0, 7.0, wet, 0.3).is_some()).count();
    assert_eq!(count(0.0), 0);
    assert!(count(0.3) < count(0.7) && count(0.7) < count(1.0));
    let clear = LensRainSettings::default().centre_clear;
    assert_eq!((edge(0.0, clear), edge(0.4, clear), edge(1.0, clear)), (0.0, 0.0, 1.0));
    assert_eq!(edge(0.0, 0.0), 1.0, "0: all over");
}

#[test]
fn the_defaults_are_the_tunables() {
    let s = LensRainSettings::default();
    assert!(!s.enabled, "off until the owner has seen it");
    assert!(s.from < s.full && s.busy_fade_s < LensSettings::default().duration_s);
    assert!(crate::lens_rain::TUNABLES.iter().all(|d| d.name().starts_with("water.lens.rain.")));
}
