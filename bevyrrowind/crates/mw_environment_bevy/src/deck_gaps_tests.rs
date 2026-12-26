//! Does a weather's cloud deck let sunlight through (BG-288)? The CPU twin of the cloud shadow map
//! (`sf_atmos_bevy` `cloud_shadow.wesl`, the v2 calm path: base shape at mip 2, no erosion) over the real
//! presets and the real noise: how much of the ground gets how much of the sun, and what the map's own
//! average past its edge says instead.

#![allow(clippy::many_single_char_names, reason = "the texture axes and the shader's own names")]

use glam::{Vec2, Vec3};
use mw_weather::WeatherType;
use sf_atmos_bevy::sf_atmos::density2::{cloud_base_profile, weather_v2_genus};
use sf_atmos_bevy::sf_atmos::noise2::{SHAPE2_SIZE, WEATHER2_SIZE, shape_volume2, weather_map2, with_mips};
use sf_atmos_bevy::sf_atmos::scroll::CloudScroll;
use sf_atmos_bevy::sf_atmos::{CloudLook, CloudWeather, Shape2};

use crate::light_budget_tests::{DAY, evening, frame, on_screen, shipped_book, sky};

/// The shadow map's shape mip (`cloud_shadow.wesl`).
const MIP: u32 = 2;

/// The two noise textures the shadow map reads.
struct Noise {
    shape: Vec<u8>,
    field: Vec<u8>,
}

fn unit(v: u8) -> f32 {
    f32::from(v) / 255.0
}

/// The two texels and the blend of a repeating, linearly filtered axis of `n` texels at `u`.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "small texel indices")]
fn axis(u: f32, n: usize) -> (usize, usize, f32) {
    let x = u.rem_euclid(1.0) * n as f32 - 0.5;
    let i = x.floor();
    let a = i.rem_euclid(n as f32) as usize % n;
    (a, (a + 1) % n, x - i)
}

impl Noise {
    fn new() -> Self {
        let mips = with_mips(shape_volume2(sf_atmos_bevy::CloudNoise2::default().shape), SHAPE2_SIZE);
        let start: usize = (0..MIP).map(|m| (SHAPE2_SIZE as usize >> m).pow(3) * 4).sum();
        let len = (SHAPE2_SIZE as usize >> MIP).pow(3) * 4;
        Self { shape: mips[start..start + len].to_vec(), field: weather_map2() }
    }

    fn shape(&self, p: Vec3) -> [f32; 4] {
        let n = SHAPE2_SIZE as usize >> MIP;
        let (x, y, z) = (axis(p.x, n), axis(p.y, n), axis(p.z, n));
        let mut out = [0.0; 4];
        for (iz, wz) in [(z.0, 1.0 - z.2), (z.1, z.2)] {
            for (iy, wy) in [(y.0, 1.0 - y.2), (y.1, y.2)] {
                for (ix, wx) in [(x.0, 1.0 - x.2), (x.1, x.2)] {
                    for (c, o) in out.iter_mut().enumerate() {
                        *o += wx * wy * wz * unit(self.shape[((iz * n + iy) * n + ix) * 4 + c]);
                    }
                }
            }
        }
        out
    }

    fn field(&self, p: Vec2) -> [f32; 2] {
        let n = WEATHER2_SIZE as usize;
        let (x, y) = (axis(p.x, n), axis(p.y, n));
        let mut out = [0.0; 2];
        for (iy, wy) in [(y.0, 1.0 - y.2), (y.1, y.2)] {
            for (ix, wx) in [(x.0, 1.0 - x.2), (x.1, x.2)] {
                for (c, o) in out.iter_mut().enumerate() {
                    *o += wx * wy * unit(self.field[(iy * n + ix) * 4 + c]);
                }
            }
        }
        out
    }
}

/// The shadow map's value (1: all the sun) for the ground at `ground` (x, z), sea level, the sun toward `l`.
#[expect(clippy::cast_precision_loss, reason = "a handful of steps")]
fn lit(noise: &Noise, s: &Shape2, (w, strength): (&CloudWeather, f32), ground: Vec2, l: Vec3) -> f32 {
    assert!(w.storm <= 0.0, "storm cells draw the v1 density, which this twin does not have");
    let off = CloudScroll::default().offsets2([0.0, 0.0], s);
    let look = CloudLook::default();
    let n = s.shadow_steps.max(1);
    let lean = w.wind.normalize_or(Vec2::X) * s.lean_m;
    let genus = s.genus.at(w.cloud_type);
    let (start, span) = (w.base / l.y, (w.thickness / l.y).min(w.thickness * 4.0));
    let ds = span / n as f32;
    let tau: f32 = (0..n)
        .map(|i| {
            let t = start + (i as f32 + 0.5) * ds;
            let (p, alt) = (ground + Vec2::new(l.x, l.z) * t, l.y * t);
            let h = (alt - w.base) / w.thickness;
            let (coverage, kind) = weather_v2_genus(w.coverage, w.cloud_type, noise.field(p / s.field_tile_m + off.field), genus.variety);
            let q = (p + lean * h.clamp(0.0, 1.0)) / s.shape_tile_m + off.shape;
            let g = s.genus.at(kind);
            cloud_base_profile(noise.shape(Vec3::new(q.x, alt / s.shape_tile_m, q.y)), h, g.profile, coverage, s.top_narrow * g.top_narrow, g.anvil) * w.density * ds
        })
        .sum();
    let od = tau * s.extinction(look.extinction, CloudLook::default().extinction) * s.shadow_softness;
    1.0 + ((-od).exp() - 1.0) * strength
}

/// Over 16 km squares (the shadow map's reach) at places 23 km apart: the mean of [`lit`], and the shares of the ground
/// over half the sun and over nine tenths of it.
fn shares(noise: &Noise, s: &Shape2, w: (&CloudWeather, f32), l: Vec3) -> [f32; 3] {
    const SIDE: u8 = 40;
    let mut sum = [0.0; 3];
    let mut count = 0.0_f32;
    for place in 0..6_u8 {
        let corner = Vec2::new(23_000.0, 9_700.0) * f32::from(place);
        for (x, z) in (0..SIDE).flat_map(|z| (0..SIDE).map(move |x| (x, z))) {
            let v = lit(noise, s, w, corner + Vec2::new(f32::from(x), f32::from(z)) * (16_384.0 / f32::from(SIDE)), l);
            sum[0] += v;
            sum[1] += if v > 0.5 { 1.0 } else { 0.0 };
            sum[2] += if v > 0.9 { 1.0 } else { 0.0 };
            count += 1.0;
        }
    }
    sum.map(|v| v / count)
}

/// The shipped storm's deck has gaps and is mostly closed (BG-288): some ground gets over half of the sun that reaches
/// the clouds, most gets less. What the ground gets in the game is this times `Weather::sun_light_factor`.
#[test]
fn the_storm_deck_has_gaps_and_stays_mostly_closed() {
    let (book, sky, noise) = (shipped_book(), sky(), Noise::new());
    let shape = Shape2 { genus: *book.genus_table(), ..sf_atmos_bevy::CloudShape2::default().0 }.snapped();
    let clock = sf_sky_bevy::sf_sky::SkyClock::at(DAY, 14.0, &sky.calendar);
    let f = frame(&book, WeatherType::Thunderstorm, clock);
    let [mean, half, _] = shares(&noise, &shape, (&f.clouds, f.sky.deck_shadow), sky.evaluate(&clock, &f.sky).sun.direction);
    assert!(half > 0.05 && half < 0.5 && mean < 0.5, "over half the sun on {half} of the ground, mean {mean}");
}

/// `ty` at `hour` as the game draws it: its frame, the sun, and the map's values over the land, sorted, with their mean.
struct Land {
    clock: sf_sky_bevy::sf_sky::SkyClock,
    f: sf_weather::WeatherFrame,
    sun: Vec3,
    values: Vec<f32>,
    mean: f32,
}

impl Land {
    fn new(noise: &Noise, ty: WeatherType, clock: sf_sky_bevy::sf_sky::SkyClock, coverage: Option<f32>, thickness: Option<f32>) -> Self {
        let (book, sky) = (shipped_book(), sky());
        let shape = Shape2 { genus: *book.genus_table(), ..sf_atmos_bevy::CloudShape2::default().0 }.snapped();
        let mut f = frame(&book, ty, clock);
        f.clouds.coverage = coverage.unwrap_or(f.clouds.coverage);
        f.clouds.thickness = thickness.unwrap_or(f.clouds.thickness);
        let state = sky.evaluate(&clock, &f.sky);
        let sun = state.sun.direction;
        let mut values: Vec<f32> =
            (0..4_900_u16).map(|i| lit(noise, &shape, (&f.clouds, state.deck.shadow), Vec2::new(f32::from(i % 70), f32::from(i / 70)) * 1_733.0, sun)).collect();
        values.sort_by(f32::total_cmp);
        let mean = values.iter().sum::<f32>() / 4_900.0;
        Self { clock, f, sun, values, mean }
    }

    fn at(noise: &Noise, ty: WeatherType, hour: f64) -> Self {
        Self::new(noise, ty, sf_sky_bevy::sf_sky::SkyClock::at(DAY, hour, &sky().calendar), None, None)
    }

    /// The map's value that `share` of the land is under.
    fn quantile(&self, share: f32) -> f32 {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a share of 4900")]
        self.values[(share * 4_899.0) as usize]
    }

    /// What the renderer takes as the map's mean.
    fn far(&self) -> f32 {
        let deck = sky().evaluate(&self.clock, &self.f.sky).deck;
        sf_atmos_bevy::sf_atmos::CloudSettings {
            weather: self.f.clouds,
            look: CloudLook { shadow_strength: deck.shadow, ..CloudLook::default() },
            deck: sf_atmos_bevy::sf_atmos::deck::DeckLight { sun: deck.sun, breaks: deck.breaks },
            ..Default::default()
        }
        .mean_shadow(self.sun.y)
    }

    /// On screen: land under the deck (the median) and in a gap (the brightest twentieth), and the EV100.
    fn screen(&self) -> [f32; 3] {
        let (shade, ev) = on_screen(&sky(), self.clock, &self.f, self.quantile(0.5), self.mean);
        [shade, on_screen(&sky(), self.clock, &self.f, self.quantile(0.95), self.mean).0, ev]
    }
}

/// BG-288: in a thunderstorm a gap gives the land nearly the whole sun, and the land under the deck (the median) is darker
/// on screen than under Overcast.
#[test]
fn a_storm_has_sunlit_gaps_and_land_darker_than_overcasts() {
    let noise = Noise::new();
    for hour in [14.0, 17.0] {
        let (storm, overcast) = (Land::at(&noise, WeatherType::Thunderstorm, hour), Land::at(&noise, WeatherType::Overcast, hour));
        let sun = sky().evaluate(&storm.clock, &storm.f.sky).sun;
        assert!(sun.illuminance > 0.99 * sky().sun_illuminance && storm.quantile(0.99) > 0.9, "{hour}: a gap gets {}", storm.quantile(0.99));
        let [shade, gap, _] = storm.screen();
        assert!(shade < 0.8 * overcast.screen()[0] && gap > 3.0 * shade, "{hour}: {:?} against {:?}", storm.screen(), overcast.screen());
    }
}

/// BG-304, the storm's part: the land past the shadow map gets the deck's own mean, at every hour and where the gaps and
/// height sliders go.
#[test]
fn a_storms_far_land_gets_the_decks_mean() {
    let noise = Noise::new();
    let check = |land: &Land, what: &str| assert!((land.far() - land.mean).abs() < 0.06, "{what}: {} for {}", land.far(), land.mean);
    for hour in [8.0, 12.0, 14.0, 17.0] {
        check(&Land::at(&noise, WeatherType::Thunderstorm, hour), &format!("{hour} h"));
    }
    let clock = sf_sky_bevy::sf_sky::SkyClock::at(DAY, 14.0, &sky().calendar);
    for coverage in [0.5, 0.6] {
        check(&Land::new(&noise, WeatherType::Thunderstorm, clock, Some(coverage), None), &format!("coverage {coverage}"));
    }
    for thickness in [1_500.0, 3_000.0, 4_000.0] {
        check(&Land::new(&noise, WeatherType::Thunderstorm, clock, None, Some(thickness)), &format!("{thickness} m tall"));
    }
}

/// Only the thunderstorm: every other weather's deck, shadow and eye are the defaults, by day and night, and so is the
/// storm's night.
#[test]
fn every_other_weather_keeps_its_light() {
    let (book, sky) = (shipped_book(), sky());
    for ty in WeatherType::ALL {
        for hour in [0.0, 6.0, 9.0, 14.0, 20.0] {
            let clock = sf_sky_bevy::sf_sky::SkyClock::at(DAY, hour, &sky.calendar);
            let state = sky.evaluate(&clock, &frame(&book, ty, clock).sky);
            let day = ty == WeatherType::Thunderstorm && state.deck.breaks > 0.0;
            assert_eq!((state.deck == sf_sky_bevy::sf_sky::DeckTerms::default(), state.sun.deck_share >= 1.0), (!day, !day), "{ty:?} at {hour}");
        }
    }
}

/// BG-295 with the storm's light: from dusk to a high sun, the land under its deck is never darker on screen than in deep
/// night.
#[test]
fn a_storms_dark_land_is_no_darker_than_deep_night() {
    let noise = Noise::new();
    let shade = |deg: f32| Land::new(&noise, WeatherType::Thunderstorm, evening(&sky(), deg), None, None).screen()[0];
    let night = on_screen(&sky(), evening(&sky(), -14.0), &frame(&shipped_book(), WeatherType::Thunderstorm, evening(&sky(), -14.0)), 1.0, 1.0).0;
    for deg in [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 25.0, 35.0, 45.0, 60.0] {
        let v = shade(deg);
        println!("storm's dark land at {deg} deg: {:+.2} stops over deep night", (v / night).log2());
        assert!(v >= night, "{v} under the night's {night} at {deg} deg");
    }
}

#[test]
#[ignore = "measurement: the share of sunlit ground under each weather's deck, the storm's by coverage, and what is on screen"]
fn print_sunlit_ground() {
    let noise = Noise::new();
    let print = |name: &str, hour: f64, land: &Land| {
        let over = |v: f32| land.values.iter().map(|x| if *x > v { 1.0 } else { 0.0 }).sum::<f32>() / 49.0;
        println!(
            "gaps | {name} | {hour}h sun {:.0} deg | median {:.3} mean {:.3}, past the map {:.3} | over half the sun {:.0} %, over 0.9 {:.0} % | on screen shade, gap, EV {:.3?}",
            land.sun.y.asin().to_degrees(), land.quantile(0.5), land.mean, land.far(), over(0.5), over(0.9), land.screen()
        );
    };
    for hour in [8.0, 12.0, 14.0, 17.0] {
        for ty in [WeatherType::Cloudy, WeatherType::Overcast, WeatherType::Rain, WeatherType::Thunderstorm] {
            print(ty.name(), hour, &Land::at(&noise, ty, hour));
        }
    }
    for coverage in [0.65, 0.6, 0.5, 0.45] {
        print(&format!("storm, coverage {coverage}"), 14.0, &Land::new(&noise, WeatherType::Thunderstorm, sf_sky_bevy::sf_sky::SkyClock::at(DAY, 14.0, &sky().calendar), Some(coverage), None));
    }
}

/// What WE-24 asks is in `scene storm-light`'s view (camera 290, 760 toward 1490, 620; the land there shows out to kilometres:
/// `mw_exterior_bevy` `storm_light_tests`): sunlit and shaded land are both in view as the scene opens, and again for part of the next
/// five minutes as the clouds blow over it.
#[test]
fn the_storm_light_scene_shows_sun_and_shade() {
    let (noise, storm) = (Noise::new(), Land::at(&Noise::new(), WeatherType::Thunderstorm, 14.0));
    let shape = Shape2 { genus: *shipped_book().genus_table(), ..sf_atmos_bevy::CloudShape2::default().0 }.snapped();
    let heading = Vec2::new(1_200.0, -140.0).normalize();
    let mut both = 0_u8;
    for drift in 0..20_u8 {
        let eye = Vec2::new(290.0, 760.0) - storm.f.clouds.wind * 15.0 * f32::from(drift);
        let fan: Vec<f32> = (-6_i8..=6)
            .flat_map(|a| (1..=20_u8).map(move |d| (f32::from(a) * 5.0, f32::from(d) * 300.0)))
            .map(|(deg, m)| lit(&noise, &shape, (&storm.f.clouds, 0.99), eye + Vec2::from_angle(deg.to_radians()).rotate(heading) * m, storm.sun))
            .collect();
        let part = |hit: fn(f32) -> bool| f32::from(u16::try_from(fan.iter().filter(|v| hit(**v)).count()).expect("a few")) / 260.0;
        let (bright, shaded) = (part(|v| v > 0.5), part(|v| v < 0.1));
        println!("after {} s: {:.0} % sunlit, {:.0} % shaded", u16::from(drift) * 15, bright * 100.0, shaded * 100.0);
        let seen = bright > 0.03 && shaded > 0.3;
        assert!(drift > 0 || seen, "as the scene opens");
        both += u8::from(seen);
    }
    assert!(both >= 6, "sun and shade together in {both} of 20 skies");
}

/// How much of the sea in view from `eye` toward `heading` lies in the sun and under the deck: 60 degrees wide, 100 m to 3 km out.
fn sea_in_view(noise: &Noise, storm: &Land, eye: Vec2, heading: Vec2) -> (f32, f32) {
    let shape = Shape2 { genus: *shipped_book().genus_table(), ..sf_atmos_bevy::CloudShape2::default().0 }.snapped();
    let fan: Vec<f32> = (-6_i8..=6)
        .flat_map(|a| (0..12_u8).map(move |d| (f32::from(a) * 5.0, 100.0 * 1.36_f32.powi(i32::from(d)))))
        .map(|(deg, m)| lit(noise, &shape, (&storm.f.clouds, 0.99), eye + Vec2::from_angle(deg.to_radians()).rotate(heading) * m, storm.sun))
        .collect();
    let part = |hit: fn(f32) -> bool| f32::from(u16::try_from(fan.iter().filter(|v| hit(**v)).count()).expect("a few")) / 156.0;
    (part(|v| v > 0.5), part(|v| v < 0.1))
}

/// Where on the open sea (within its 4 km bed) the storm's view opens dark with one patch of sun, and stays so longest.
#[test]
#[ignore = "measurement: places for the camera of `level-open-sea-storm`"]
fn print_places_for_the_storm_seas_camera() {
    let noise = Noise::new();
    let storm = Land::at(&noise, WeatherType::Thunderstorm, 15.0);
    let heading = Vec2::new(-60.0, 35.0).normalize();
    let mut places: Vec<_> = (0..225_u8)
        .map(|i| {
            let eye = Vec2::new(f32::from(i % 15) - 7.0, f32::from(i / 15) - 7.0) * 250.0;
            let skies: Vec<_> = (0..10_u8).map(|d| sea_in_view(&noise, &storm, eye - storm.f.clouds.wind * 15.0 * f32::from(d), heading)).collect();
            let good = skies.iter().take_while(|(bright, dark)| *bright > 0.05 && *bright < 0.35 && *dark > 0.5).count();
            (u8::try_from(good).expect("ten at most"), eye, skies)
        })
        .collect();
    places.sort_by_key(|p| std::cmp::Reverse(p.0));
    for (good, eye, skies) in places.iter().take(5) {
        println!("place {eye}: {good} skies, {skies:.2?}");
    }
}

/// WA-54: `scene level-open-sea-storm` (camera `storm`, 15:00) opens on a dark sea with a patch of sun, and it holds for a while.
#[test]
fn the_storm_sea_scene_shows_sun_and_shade() {
    let level = mw_base::GAME.text("levels/open-sea.ron");
    let at = level.split("name: \"storm\", eye: (").nth(1).expect("the camera");
    let eye: Vec<f32> = at[..at.find(')').expect("its end")].split(',').map(|v| v.trim().parse().expect("a number")).collect();
    let to = at.split("target: (").nth(1).expect("its target");
    let to: Vec<f32> = to[..to.find(')').expect("its end")].split(',').map(|v| v.trim().parse().expect("a number")).collect();
    let (eye, to) = (Vec2::new(eye[0], eye[2]), Vec2::new(to[0], to[2]));
    let noise = Noise::new();
    let storm = Land::at(&noise, WeatherType::Thunderstorm, 15.0);
    for drift in 0..3_u8 {
        let (bright, dark) = sea_in_view(&noise, &storm, eye - storm.f.clouds.wind * 15.0 * f32::from(drift), (to - eye).normalize());
        println!("after {} s: {:.0} % sunlit, {:.0} % shaded", u16::from(drift) * 15, bright * 100.0, dark * 100.0);
        assert!(bright > 0.05 && bright < 0.35 && dark > 0.5, "a dark sea with a patch of sun");
    }
}
