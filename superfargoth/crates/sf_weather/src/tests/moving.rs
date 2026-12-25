//! Weather that travels (weather/patches.md), on a made-up island: a wet west, a dry east and a
//! cold north, with sea around.

use std::time::Instant;

use glam::DVec2;

use super::*;
use crate::patch::add_patches;
use crate::picture::WeatherPicture;

const CELL_M: f64 = 250.0;
const DAY: f64 = 24.0;

fn island_climates() -> Vec<(RecordId, Climate)> {
    vec![
        (id("west"), climate(&[("clear", 30.0), ("cloudy", 30.0), ("rain", 30.0), ("thunder", 10.0)])),
        (id("east"), climate(&[("clear", 70.0), ("cloudy", 25.0), ("rain", 5.0)])),
        (id("north"), climate(&[("snow", 60.0), ("clear", 40.0)])),
    ]
}

/// The regimes' factors, weighted, add up to one for every preset: 0.5 x fair + 0.5 x damp.
fn records() -> MovingRecords {
    let main = MainWeather { change_interval_hours: (10.0, 20.0), ..MainWeather::default() };
    let fair = Regime { weight: 0.5, presets: vec![(id("clear"), 1.5), (id("rain"), 0.4), (id("thunder"), 0.0)] };
    let damp = Regime { weight: 0.5, presets: vec![(id("clear"), 0.5), (id("rain"), 1.6), (id("thunder"), 2.0)] };
    let shower = PatchKind { preset: id("rain"), under: Some(id("cloudy")), ..PatchKind::default() };
    let storm = PatchKind { preset: id("thunder"), under: Some(id("cloudy")), radius_m: [1200.0, 1800.0], ..PatchKind::default() };
    MovingRecords::new([(id("sky"), main)], [(id("fair"), fair), (id("damp"), damp)], [(id("shower"), shower), (id("storm"), storm)])
}

fn raster(b: &WeatherBook) -> ClimateRaster {
    let at = |n: &str| b.climate(&id(n)).unwrap();
    let (w, h) = (40_u32, 32_u32);
    let cells: Vec<_> = (0..w * h)
        .map(|i| match (i % w, i / w) {
            (4..36, 4..10) => Some(at("north")),
            (4..20, 10..28) => Some(at("west")),
            (20..36, 10..28) => Some(at("east")),
            _ => None,
        })
        .collect();
    ClimateRaster::new(DVec2::new(-5000.0, -4000.0), CELL_M, w, h, &cells, 256.0).unwrap()
}

fn island_with(records: MovingRecords) -> (WeatherBook, ClimateRaster) {
    let mut b = WeatherBook::new(presets(), island_climates(), precip());
    let r = raster(&b);
    b.set_moving_records(records);
    assert!(b.set_moving(Some(&r)), "the island has main weather");
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    (b, r)
}

fn island() -> (WeatherBook, ClimateRaster) {
    island_with(records())
}

fn map(b: &WeatherBook, r: &ClimateRaster, s: &WeatherState, hours: f64) -> WeatherMap {
    let mut m = WeatherMap::new(r.clone(), 32, 100.0);
    m.update_table(b, s, hours, 12.0);
    m
}

/// A time with a patch near its height, and the patch.
fn a_patch(b: &WeatherBook, s: &WeatherState) -> PatchEvent {
    s.patches_between(b, 0.0, 60.0 * DAY).swap_remove(3)
}

#[test]
fn the_same_seed_and_clock_give_the_same_patches() {
    let (b, _) = island();
    let mut turned = records();
    turned.patches.reverse();
    let (b2, _) = island_with(MovingRecords::new(turned.main, turned.regimes, turned.patches));
    let s = WeatherState::new(5);
    let all = s.patches_between(&b, 0.0, 30.0 * DAY);
    assert!(all.len() > 10, "{} patches in 30 days", all.len());
    // Asked at any single moment, in any order, the same patches live.
    for i in (0..300).rev() {
        let t = f64::from(i) * 2.4;
        let live: Vec<_> = all.iter().map(|e| e.at(t)).filter(|p| p.weight > 0.0).collect();
        assert_eq!(s.patches(&b, t), live, "at {t} h");
        assert_eq!(s.patches(&b2, t), live, "record order");
    }
    assert_ne!(WeatherState::new(6).patches_between(&b, 0.0, 30.0 * DAY), all, "the seed changes them");
}

/// Under the middle of a patch the weather has the patch's name, before and after it the land's own.
#[test]
fn the_weather_over_a_place_is_called_by_the_patch_that_covers_it() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let mut named = 0;
    for e in s.patches_between(&b, 0.0, 60.0 * DAY) {
        let site = r.site_at(e.target);
        let over = s.site_under_patches(&b, &site, e.target, e.mid);
        // One patch alone, whole and right over the place.
        if site.len() != 1 || over.len() != 2 || over[1].1 < 0.9 {
            continue;
        }
        named += 1;
        assert_eq!(s.prevailing(&b, &over, e.mid), s.current(&b, e.row, e.mid), "at {} h", e.mid);
        assert_ne!(s.prevailing(&b, &site, e.mid), s.current(&b, e.row, e.mid), "the land's own weather does not travel");
    }
    assert!(named > 3, "{named} patches looked at");
    assert_eq!(s.prevailing(&b, &[], 12.0), None);
}

/// The local weather and the map are one sample, under patches too.
#[test]
fn the_map_at_the_camera_is_the_current_weather_under_patches() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let mut under = 0;
    for i in 0..60 {
        let t = 7.3 * f64::from(i);
        let m = map(&b, &r, &s, t);
        for (x, z) in [(-3000.0, 0.0), (-40.0, 1000.0), (2500.0, 500.0), (900.0, -2000.0), (0.0, 0.0)] {
            let p = DVec2::new(x, z);
            let site = m.site_at(p);
            under += usize::from(site.iter().any(|e| b.patch_preset(e.0).is_some()));
            assert_eq!(s.site_under_patches(&b, &r.site_at(p), p, t), site, "the camera's own way to it");
            let frame = evaluate(&b, &s, &input(&site, t));
            let rain = b.preset(&id("rain")).unwrap();
            let wet = s.blend_at(&b, &site, t).iter().find(|e| e.0 == rain).map_or(0.0, |e| e.1[PRECIP]);
            let falls: f32 = frame.precip.iter().map(|e| e.intensity).sum();
            assert!(wet <= 1.0 + 1e-6 && (wet < 1e-3 || falls > 0.0), "rain counts {wet}, {falls} falls");
            let (want, got) = (ClimateRow::from_frame(&b, &frame), m.sample(p));
            for (k, (g, w)) in got.ch.iter().zip(&want.ch).enumerate() {
                assert!((g - w).abs() <= 1e-4 * w.abs().max(1.0), "channel {k} at {p}, {t} h: map {g}, evaluate {w}");
            }
            assert_eq!(got.look, want.look);
        }
    }
    assert!(under > 10, "only {under} places under a patch");
}

/// A patch is born, passes, dies and crosses borders without a step.
#[test]
fn patches_come_and_go_without_a_step() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let e = a_patch(&b, &s);
    let (mut last, mut most) = (None::<ClimateRow>, 0.0_f32);
    // Its rain takes about 0.1 h to arrive: steps of 0.001 h show a jump as a jump.
    let steps = 8000;
    for i in 0..=steps {
        let t = e.birth() - 0.5 + (e.life + 1.0) * f64::from(i) / f64::from(steps);
        let row = map(&b, &r, &s, t).sample(e.target);
        most = most.max(row.ch[row::COVERAGE]);
        if let Some(l) = last {
            let step = (row.ch[row::COVERAGE] - l.ch[row::COVERAGE]).abs().max((row.ch[row::PRECIP] - l.ch[row::PRECIP]).abs());
            assert!(step < 0.03, "a step of {step} at {t} h");
        }
        last = Some(row);
    }
    assert!(most > 0.9, "the patch brought its clouds: {most}");
    let m = map(&b, &r, &s, e.mid);
    let mut last = m.sample(e.target - DVec2::new(3000.0, 0.0)).ch[row::PRECIP];
    for i in 1..=1500 {
        let now = m.sample(e.target + DVec2::new(-3000.0 + 4.0 * f64::from(i), 0.0)).ch[row::PRECIP];
        assert!((now - last).abs() < 0.05, "a step of {} in space", now - last);
        last = now;
    }
}

/// A script's weather is never covered: patches fade out where its climate begins.
#[test]
fn a_forced_climate_keeps_its_weather() {
    let (b, r) = island();
    let mut s = WeatherState::new(5);
    let e = a_patch(&b, &s);
    let own = b.climate_id(e.target_climate).clone();
    let centre = |s: &WeatherState, t: f64| map(&b, &r, s, t).site_at(e.target).iter().filter(|x| b.patch_preset(x.0).is_some()).map(|x| x.1).sum::<f32>();
    assert!(centre(&s, e.mid) > 0.5, "the patch is there");
    s.force(&own, &id("clear"), e.mid - 0.6, Some(0.4), Some(1.0e4));
    assert!(centre(&s, e.mid) < 1e-6, "forced weather is not covered");
    // It goes over the force's own transition, not at once.
    let (start, half) = (centre(&s, e.mid - 0.599), centre(&s, e.mid - 0.4));
    assert!(start > 0.3 && half > 0.0 && half < start, "{start} {half}");
    assert!((s.forced_share(&b, e.target_climate, e.mid - 0.4) - 0.5).abs() < 1e-3);
}

/// Changed chances count for patches born after the change; those under way stay as they are.
#[test]
fn scripted_chances_move_later_patches_only() {
    let (b, _) = island();
    let before = WeatherState::new(5);
    let from = 20.0 * DAY;
    let mut after = before.clone();
    for c in ["west", "east"] {
        after.set_weights(&id(c), from, vec![(id("clear"), 1.0)]);
    }
    let old: Vec<_> = before.patches_between(&b, 0.0, 60.0 * DAY).into_iter().filter(|e| e.birth() < from).collect();
    assert!(!old.is_empty());
    assert_eq!(after.patches_between(&b, 0.0, 60.0 * DAY), old, "no rain anywhere: nothing is born");
}

/// Over a long time a climate still gets about what its records say.
#[test]
#[allow(clippy::cast_precision_loss)]
fn the_chances_hold_over_a_long_time() {
    let mut even = records();
    even.patches.clear();
    // One climate with the mean chances: the regimes' factors cancel out.
    let mut b = WeatherBook::new(presets(), [(id("west"), climate(&[("clear", 60.0), ("rain", 40.0)]))], precip());
    let west = b.climate(&id("west")).unwrap();
    let r = ClimateRaster::new(DVec2::ZERO, CELL_M, 1, 1, &[Some(west)], 256.0).unwrap();
    b.set_moving_records(even);
    assert!(b.set_moving(Some(&r)));
    let s = WeatherState::new(11);
    let n = 8000;
    let clear = (0..n).filter(|&k| s.slot_preset(&b, west, k) == b.preset(&id("clear"))).count() as f64 / n as f64;
    assert!((clear - 0.6).abs() < 0.03, "clear {clear}");

    // Patches: more over the wet west than over the dry east, none for the cold north, near the chances.
    let (b, r) = island();
    let mut hours = [0.0_f64; 3];
    let samples = 6000;
    for i in 0..samples {
        let t = 3.1 * f64::from(i);
        let live = s.patches(&b, t);
        for (h, p) in hours.iter_mut().zip([DVec2::new(-3000.0, 1000.0), DVec2::new(3000.0, 1000.0), DVec2::new(0.0, -2800.0)]) {
            let mut site = r.site_at(p);
            add_patches(&mut site, &live, p, |_| 0.0);
            *h += f64::from(u8::from(site.iter().any(|e| b.patch_preset(e.0).is_some() && e.1 > 0.5))) / f64::from(samples);
        }
    }
    println!("under a patch: west {:.3} (chance 0.40), east {:.3} (0.05), north {:.3} (0)", hours[0], hours[1], hours[2]);
    assert!(hours[0] > hours[1] && hours[1] > hours[2], "{hours:?}");
    assert!((0.15..0.6).contains(&hours[0]), "{hours:?}");
}

/// The regions that ask for rain get most of it, and the land as a whole its share, though patches drift out to sea.
#[test]
#[allow(clippy::cast_precision_loss)]
fn the_land_gets_its_share_of_the_travelling_weather() {
    let (b, r) = island();
    let shares = chart::share_of_time(&b, &WeatherState::new(5), &r, 0.0, 400.0);
    let land = r.land();
    let of = |f: &dyn Fn(&chart::ShareOfTime) -> f64| {
        let all: f64 = land.iter().map(|l| l.1.len() as f64).sum();
        shares.iter().map(|s| f(s) * land.iter().find(|l| l.0 == s.climate).unwrap().1.len() as f64).sum::<f64>() / all
    };
    let travels: Vec<usize> = b.patch_rows().map(|row| b.patch_preset(row).unwrap().0 as usize).collect();
    let (asked, got) = (of(&|s| travels.iter().map(|p| s.asked[*p]).sum()), of(&|s| travels.iter().map(|p| s.got[*p]).sum()));
    println!("rain and storms over the land: {got:.3}, asked {asked:.3}");
    assert!((0.7..1.3).contains(&(got / asked)), "{got} of {asked}");
    for s in &shares {
        assert!((s.got.iter().sum::<f64>() - 1.0).abs() < 1e-6 && (s.asked.iter().sum::<f64>() - 1.0).abs() < 1e-6);
    }
}

/// A land much smaller than a patch gets its rain too, and no more than that.
#[test]
fn a_speck_of_land_gets_its_share() {
    let mut b = WeatherBook::new(presets(), island_climates(), precip());
    let west = b.climate(&id("west"));
    let mut cells = [None; 81];
    cells[40] = west;
    let r = ClimateRaster::new(DVec2::ZERO, 100.0, 9, 9, &cells, 256.0).unwrap();
    b.set_moving_records(records());
    assert!(b.set_moving(Some(&r)));
    let share = &chart::share_of_time(&b, &WeatherState::new(5), &r, 0.0, 400.0)[0];
    let travels: f64 = b.patch_rows().map(|row| share.got[b.patch_preset(row).unwrap().0 as usize]).sum();
    println!("a speck: {travels:.3}, asked 0.40");
    assert!((0.25..0.5).contains(&travels), "{travels}");
}

/// The page holds the world's own numbers: unpacking a picture gives what the map says there.
#[test]
fn the_page_draws_what_the_field_says() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let from = a_patch(&b, &s).mid;
    let places = [("</script><b>Port".to_owned(), DVec2::ZERO)];
    let input = chart::ChartInput {
        title: "Island", note: "", book: &b, state: &s, raster: &r, places: &places, name: &chart::plain_name,
        from, days: 0.25, step_hours: 1.0, table_days: 1.0,
    };
    let html = chart::page(&input);
    assert_eq!(html.matches("</script>").count(), 1, "a name can't end the script");
    let data = html.split("const D = ").nth(1).unwrap().split(";\n").next().unwrap();
    let page: serde_json::Value = serde_json::from_str(data).unwrap();
    let (w, h) = (page["points"][0].as_u64().unwrap(), page["points"][1].as_u64().unwrap());
    let clouds = page["layers"].as_array().unwrap().iter().find(|l| l["key"] == "cloud").unwrap()["data"].as_str().unwrap();
    // The page's own way to read it, for the last picture.
    let mut values = vec![0_u8; usize::try_from(w * h).unwrap()];
    let (mut i, mut rest) = (0, clouds);
    while let Some(c) = rest.chars().next() {
        let digits = rest[1..].find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len() - 1);
        for _ in 0..rest[1..=digits].parse().unwrap_or(1) {
            let n = values.len();
            values[i % n] = (values[i % n] + (c as u8 - b'A')) % 16;
            i += 1;
        }
        rest = &rest[1 + digits..];
    }
    assert_eq!(i, values.len() * 7, "seven pictures");
    let m = map(&b, &r, &s, from + 6.0);
    let (min, max) = r.bounds();
    for (k, v) in values.iter().enumerate() {
        let k = u32::try_from(k).unwrap();
        let w = u32::try_from(w).unwrap();
        let p = min + (max - min) * DVec2::new((f64::from(k % w) + 0.5) / f64::from(w), (f64::from(k / w) + 0.5) / f64::from(u32::try_from(h).unwrap()));
        let want = m.sample(p).ch[row::COVERAGE] * 15.0;
        assert!((f32::from(*v) - want).abs() < 0.51, "{v} at {p}, the map says {want}");
    }
}

/// Off, the climates are what they are without any of these records.
#[test]
fn off_is_the_independent_climates_again() {
    let (mut b, r) = island();
    let plain = WeatherBook::new(presets(), island_climates(), precip());
    let s = WeatherState::new(5);
    let c = b.climate(&id("west")).unwrap();
    let (on, own) = (s.forecast(&b, c, 0.0, 20), s.forecast(&plain, c, 0.0, 20));
    assert_ne!(on, own);
    assert!(!b.set_moving(None));
    assert_eq!(s.forecast(&b, c, 0.0, 20), own);
    assert!(s.patches(&b, 100.0).is_empty() && b.patch_rows().len() == 0 && b.climate_count() == 3);
    // On again: the same weather as before.
    assert!(b.set_moving(Some(&r)));
    assert_eq!(s.forecast(&b, c, 0.0, 20), on);
}

/// A drifting patch has the map drawn anew only when that shows: never more than a step of an 8-bit colour behind.
#[test]
fn a_resolved_map_waits_until_its_patches_have_moved() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let e = a_patch(&b, &s);
    let mut m = WeatherMap::new(r, 64, 100.0);
    let (mut drawn, mut behind) = (0, 0.0_f32);
    let steps = 600;
    for i in 0..steps {
        // Frames of a sixtieth of a second, at thirty game seconds to the second.
        let t = e.mid + f64::from(i) * 30.0 / 3600.0 / 60.0;
        let up = m.update(&b, &s, t, 12.0, e.target);
        drawn += i32::from(up.texels > 0);
        for k in 0..12 {
            let at = m.texel_center(m.texel_of(e.target + DVec2::from_angle(f64::from(k) * 0.5) * e.radius));
            let (now, map) = (m.sample(at).ch[row::COVERAGE], m.texel_at(at).unwrap().a[0]);
            behind = behind.max((now - map).abs());
        }
    }
    println!("drawn {drawn} of {steps} frames, at most {behind:.4} behind");
    assert!(drawn > 1 && drawn < steps / 2, "drawn {drawn} of {steps}");
    // The clouds' own window makes the patch's weight steeper than it is.
    assert!(behind < 4.0 / 256.0, "{behind} behind");
}

/// Who stands in a storm that drifts is in a whole storm: its strikes come at its preset's rate, all inside it, and go
/// where it goes. The climates' own lightning does not add to it.
#[test]
#[allow(clippy::cast_precision_loss)]
fn a_storm_that_drifts_brings_its_own_lightning() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let storm = b.patch_rows().find(|row| b.patch_preset(*row) == b.preset(&id("thunder"))).unwrap();
    let per_hour = f64::from(b.preset_record(b.preset(&id("thunder")).unwrap()).lightning.as_ref().unwrap().per_hour);
    let run = |s: &WeatherState, from: f64, to: f64| {
        let mut out = Vec::new();
        world_strikes(&b, s, &r, &StrikeGround::default(), DVec2::ZERO, from, to, &mut out);
        out
    };
    let (mut struck, mut storm_hours) = (0_usize, 0.0);
    let storms: Vec<_> = s.patches_between(&b, 0.0, 400.0 * DAY).into_iter().filter(|e| e.row == storm).collect();
    assert!(storms.len() > 20, "{} storms", storms.len());
    for e in &storms {
        // Its height, in steps of a quarter hour, with no other storm out.
        let (from, to) = (e.mid - 0.5, e.mid + 0.5);
        if s.patches_between(&b, from, to).iter().filter(|e| e.row == storm).count() > 1 {
            continue;
        }
        for i in 0..4 {
            let t = from + 0.25 * f64::from(i);
            let some = run(&s, t, t + 0.25);
            for st in &some {
                let away = st.pos.unwrap().distance(e.at(st.time).centre);
                assert!(away <= f64::from(e.at(st.time).reach()), "{away} m from the storm's centre");
                assert!(st.thunder.is_some() && b.patch_preset(st.climate).is_none(), "it names the climate it falls in");
            }
            struck += some.len();
        }
        assert_eq!(run(&s, from, to).len(), (0..4).map(|i| run(&s, from + 0.25 * f64::from(i), from + 0.25 * f64::from(i + 1)).len()).sum::<usize>());
        storm_hours += 1.0;
    }
    let rate = struck as f64 / storm_hours;
    println!("{rate:.1} strikes an hour per storm, its preset says {per_hour}; {storm_hours} storms");
    assert!((0.6..1.2).contains(&(rate / per_hour)), "{rate} of {per_hour}");

    // A strike called under it comes from it, whatever the climate there has; the fair land beside it lends its own clouds.
    let e = storms[0].clone();
    let east = b.climate(&id("east")).unwrap();
    let called = |at: DVec2, t: f64| called_strike(&b, &s, &StrikeGround::default(), east, DVec2::ZERO, t, (at, Some(0.0)), 1);
    let site = s.site_under_patches(&b, &[(east, 1.0)], e.target, e.mid);
    let under = frame::cloud_base(&b, &s.blend_at(&b, &site, e.mid));
    let alone = frame::cloud_base(&b, &s.blend(&b, east, e.mid));
    println!("cloud base under the storm {under}, of the climate {alone}");
    assert!((called(e.target, e.mid).cloud_base_m - under).abs() < 1e-3);
    assert!(called(e.target, e.mid).thunder.is_some() && called(DVec2::splat(1.0e6), e.mid).thunder.is_none(), "the storm's own thunder");
    assert!((called(DVec2::splat(1.0e6), e.mid).cloud_base_m - alone).abs() < 1e-3);

    // Weather a script holds keeps the storm's lightning away with the storm.
    let mut held = s.clone();
    for c in ["west", "east", "north"] {
        held.force(&id(c), &id("clear"), e.birth() - 5.0, Some(0.1), Some(1.0e4));
    }
    assert!(run(&held, e.mid - 0.5, e.mid + 0.5).is_empty());
}

/// The next shower over a place is found before it is there, and it comes; a climate drawing is the same land as a raster made by hand.
#[test]
fn the_next_shower_over_a_place_is_known() {
    let (b, _) = island();
    let (s, p) = (WeatherState::new(3), DVec2::new(-2000.0, 0.0));
    let shower = b.patch_rows().find(|r| b.climate_id(*r) == &id("shower")).unwrap();
    let over = |t: f64| s.patches(&b, t).iter().filter(|e| e.row == shower).map(|e| e.weight_at(p)).fold(0.0, f32::max);
    let mut from = 0.0;
    for _ in 0..5 {
        let t = s.next_over(&b, shower, p, from, 60.0 * DAY).expect("a wet place has showers");
        assert!(t > from && over(t) > 0.0);
        assert!((0..200).any(|i| over(t + f64::from(i) * 0.05) >= 0.6), "the shower at {t} covers the place");
        from = t;
    }
    assert_eq!(s.next_over(&b, shower, DVec2::new(1.0e6, 0.0), 0.0, 60.0 * DAY), None, "none far out at sea");
}

#[test]
fn climates_are_drawn_as_letters() {
    let b = WeatherBook::new(presets(), island_climates(), precip());
    let drawn = |letters: [(char, &str); 2], rows: [&str; 2]| ClimateDrawing {
        cell_m: 100.0,
        corner: (-150.0, -100.0),
        legend: letters.into_iter().map(|(l, c)| (l, id(c).as_str().to_owned())).collect(),
        squares: rows.map(str::to_owned).to_vec(),
        border_m: 40.0,
        relief: None,
    };
    let r = drawn([('w', "west"), ('e', "east")], ["wwe", " w"]).raster(&b).unwrap();
    assert_eq!((r.squares(), r.bounds().0), ((3, 2), DVec2::new(-150.0, -100.0)));
    assert_eq!((r.climate(0, 0), r.climate(2, 0)), (b.climate(&id("west")), b.climate(&id("east"))));
    assert_eq!((r.site_at(DVec2::new(21.0, -50.0)).len(), r.site_at(DVec2::new(35.0, -50.0)).len()), (1, 2), "one climate goes over into the next in the drawing's own band");
    assert!(r.is_land(DVec2::new(0.0, 50.0)) && !r.is_land(DVec2::new(-100.0, 50.0)) && !r.is_land(DVec2::new(100.0, 50.0)));
    assert!(drawn([('w', "west"), ('e', "east")], ["wx", "w"]).raster(&b).is_err_and(|e| e.contains("'x'")), "a letter nobody explains");
    assert!(drawn([('w', "west"), ('e', "nowhere")], ["w", "w"]).raster(&b).is_err_and(|e| e.contains("nowhere")), "a climate nobody has");
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn pixel(picture: &WeatherPicture, out: &[u8], p: DVec2) -> [f32; 3] {
    let [w, h] = picture.size();
    let at = picture.place(p).expect("inside");
    let i = 4 * ((at.x * w as f32) as usize + (at.y * h as f32) as usize * w as usize);
    [out[i], out[i + 1], out[i + 2]].map(f32::from)
}

/// The picture for a panel: every pixel opaque, rain blue where a shower lies and not where none does, the mark where it was asked.
#[test]
#[allow(clippy::cast_precision_loss)]
fn the_picture_shows_a_shower_where_it_lies() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let mut picture = WeatherPicture::new(&r, 320);
    assert_eq!(picture.size(), [320, 256], "the raster is 40 by 32 squares");
    assert!(picture.shows(&r) && !picture.shows(&raster(&b)));
    let shower = b.patch_rows().find(|c| b.patch_preset(*c) == b.preset(&id("rain"))).unwrap();
    let inside = |p: DVec2| picture.place(p).is_some_and(|a| a.min_element() > 0.05 && a.max_element() < 0.95);
    let e = s.patches_between(&b, 0.0, 200.0 * DAY).into_iter().find(|e| e.row == shower && inside(e.target)).unwrap();
    let mut out = Vec::new();
    picture.paint(&b, &s, e.mid, 12.0, None, &mut out);
    assert_eq!(out.len(), 320 * 256 * 4);
    assert!(out.chunks(4).all(|c| c[3] == 255));
    let m = map(&b, &r, &s, e.mid);
    // Mean over many places, as arrows lie over some: how much bluer than red.
    let (mut wet, mut dry) = ((0.0, 0), (0.0, 0));
    for i in 0..1200 {
        let p = r.square_min(i) + DVec2::splat(0.5 * CELL_M);
        let rain = m.sample(p).ch[row::PRECIP];
        let of = if !r.is_land(p) { continue } else if rain > 0.5 { &mut wet } else if rain == 0.0 { &mut dry } else { continue };
        let [red, _, blue] = pixel(&picture, &out, p);
        *of = (of.0 + blue - red, of.1 + 1);
    }
    assert!(wet.1 > 5 && dry.1 > 5, "{wet:?} {dry:?}");
    let (wet, dry) = (wet.0 / wet.1 as f32, dry.0 / dry.1 as f32);
    assert!(wet > dry + 40.0, "rain is blue: {wet} against {dry}");

    let plain = out.clone();
    picture.paint(&b, &s, e.mid, 12.0, Some(e.target), &mut out);
    assert_eq!(pixel(&picture, &out, e.target), [255.0; 3], "the mark");
    let changed = out.chunks(4).zip(plain.chunks(4)).filter(|(a, b)| a != b).count();
    assert!((20..=81).contains(&changed), "only the mark changed: {changed} pixels");
    picture.paint(&b, &s, e.mid, 12.0, Some(DVec2::splat(1e6)), &mut out);
    assert_eq!(out, plain, "a mark outside the picture is not drawn, and the same moment is the same picture");
}

/// What one picture costs the frame that paints it.
#[test]
#[ignore = "measurement: milliseconds per picture"]
fn the_cost_of_a_picture() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let mut picture = WeatherPicture::new(&r, 320);
    let (mut out, t0) = (Vec::new(), Instant::now());
    for i in 0..50 {
        picture.paint(&b, &s, f64::from(i) * 3.0, 12.0, None, &mut out);
    }
    println!("{:.2} ms a picture of {:?}", t0.elapsed().as_secs_f64() * 1000.0 / 50.0, picture.size());
}

/// The factors on every kind: larger patches are fewer and it is wet as often, a double amount are twice as many, the speed is their own.
#[test]
fn the_patches_follow_their_scale() {
    let (b, r) = island();
    let s = WeatherState::new(5);
    let scaled = |scale: PatchScale| {
        let mut b = b.clone();
        b.set_patch_scale(scale);
        assert_eq!(b.moves_over(&r, scale), scale == PatchScale::default(), "asks for a new resolve only when the scale is another");
        assert!(b.set_moving(Some(&r)) && b.moves_over(&r, scale));
        b
    };
    let row = b.patch_rows().next().unwrap();
    let per_day = |b: &WeatherBook| b.patches_per_day(row);
    assert_eq!(s.patches_between(&scaled(PatchScale::default()), 0.0, 30.0 * DAY), s.patches_between(&b, 0.0, 30.0 * DAY), "all 1: the records");

    let twice = scaled(PatchScale { amount: 2.0, ..Default::default() });
    assert!((per_day(&twice) / per_day(&b) - 2.0).abs() < 1e-6);
    let none = scaled(PatchScale { amount: 0.0, ..Default::default() });
    assert!(s.patches_between(&none, 0.0, 30.0 * DAY).is_empty());

    let large = scaled(PatchScale { size: 2.0, ..Default::default() });
    let ratio = per_day(&b) / per_day(&large);
    assert!((2.0..=5.0).contains(&ratio), "double radius, about a quarter as many: {ratio}");
    let radii = b.moving_records().patches[0].1.radius_m.map(|r| f64::from(r) * 2.0);
    assert!(s.patches_between(&large, 0.0, 60.0 * DAY).iter().filter(|e| e.row == row).all(|e| (radii[0]..=radii[1]).contains(&e.radius)));

    let still = scaled(PatchScale { speed: 0.0, ..Default::default() });
    let stand = s.patches_between(&still, 0.0, 60.0 * DAY);
    assert!(!stand.is_empty() && stand.iter().all(|e| e.velocity.length() < 1e-9));
}

/// A storm a quest puts over a town: it comes and goes there without a step, stays while it lasts, rains near as on the map, is
/// the same after a save, goes early when it is let go, and gives way to a forced climate.
#[test]
fn a_parked_patch_stands_over_its_place() {
    let (b, r) = island();
    let clean = WeatherState::new(5);
    let (at, start) = (DVec2::new(2500.0, 500.0), 100.0);
    let storm = ParkedPatch { kind: id("storm"), at: at.to_array(), radius_m: 1500.0, start, until: start + 10.0, grow_hours: 1.0 };
    let mut s = clean.clone();
    s.park(storm.clone());
    let row = b.patch_rows().find(|row| b.patch_preset(*row) == b.preset(&id("thunder"))).unwrap();
    let own = |s: &WeatherState, t: f64| s.patches(&b, t).into_iter().find(|p| p.centre == at && p.radius == 1500.0).map_or(0.0, |p| p.weight_at(at));

    assert_eq!(s.patches_between(&b, 0.0, 99.0), clean.patches_between(&b, 0.0, 99.0), "nothing else changes");
    assert_eq!((own(&s, start - 0.1), own(&s, start + 10.1)), (0.0, 0.0));
    for i in 0..=16 {
        assert!(own(&s, start + 1.0 + 0.5 * f64::from(i)) > 0.99, "it stands there");
    }
    let mut last = 0.0;
    for i in 0..=660 {
        let w = own(&s, start - 0.5 + f64::from(i) / 60.0);
        assert!((w - last).abs() < 0.03, "a step of {}", w - last);
        last = w;
    }
    let m = map(&b, &r, &s, start + 5.0);
    let site = m.site_at(at);
    assert!(site.iter().any(|e| e.0 == row && e.1 > 0.99));
    assert_eq!(s.site_under_patches(&b, &r.site_at(at), at, start + 5.0), site);
    let saved: WeatherState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(saved.patches(&b, start + 5.0), s.patches(&b, start + 5.0));

    // Let go in the middle, and while it still comes: it leaves from where it is.
    for (now, gone) in [(start + 4.0, start + 5.0), (start + 0.3, start + 0.6)] {
        let mut let_go = s.clone();
        let_go.unpark(&id("storm"), now);
        assert!((own(&let_go, now) - own(&s, now)).abs() < 0.02, "no step: {} and {}", own(&let_go, now), own(&s, now));
        assert_eq!(own(&let_go, gone + 0.01), 0.0);
    }
    let mut never = s.clone();
    never.unpark(&id("storm"), start - 1.0);
    assert_eq!(never, clean);

    let mut held = s.clone();
    held.force(&id("east"), &id("clear"), start - 5.0, Some(0.1), Some(100.0));
    assert!(held.site_under_patches(&b, &[(b.climate(&id("east")).unwrap(), 1.0)], at, start + 5.0).iter().all(|e| e.0 != row));
    let mut other = clean.clone();
    other.park(ParkedPatch { kind: id("no such kind"), ..storm });
    assert_eq!(other.patches_between(&b, 0.0, 200.0), clean.patches_between(&b, 0.0, 200.0), "a kind this world lacks");
}
