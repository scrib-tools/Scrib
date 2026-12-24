//! What an eye sees of a lamp's shadow beside the sun and the sky (spec `docs/specs/local-shadows.md` 3.8): the shadow
//! takes away the lamp's own light and nothing else, so it shows by the lamp's share of all the light at the place it
//! falls. Bevy-free; `sf_sky_bevy`'s shadow budget asks it which lamps are worth a shadow map outdoors.

use crate::SkyState;
use crate::sun_gate::level_direct;

/// A lamp as an eye takes it: how much light, and how far its engine range lets it go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampLight {
    /// Luminous power as seen: the light's lumens times its colour's luminance (an engine that multiplies a light's
    /// power by its colour gives an orange lamp of 1000 lm about half of a white one's light).
    pub lumens: f32,
    /// The range its light ends at, metres.
    pub range: f32,
}

impl LampLight {
    /// Illuminance on a surface facing the lamp `distance` metres away, lux: `Φ / (4π d²)` times the range window
    /// `(1 - (d/R)⁴)²` (Bevy's, UE's and glTF's), 0 from the range on.
    #[must_use]
    pub fn lux_at(&self, distance: f32) -> f32 {
        let d = distance.max(1e-2);
        let window = (1.0 - (d / self.range.max(1e-3)).powi(4)).max(0.0).powi(2);
        self.lumens.max(0.0) / (4.0 * std::f32::consts::PI * d * d) * window
    }

    /// The lamp's share of the light on a surface `distance` metres away that gets `around_lux` from everything else:
    /// what its shadow darkens there, 0..=1. In the dark 1 inside the range.
    #[must_use]
    pub fn share_at(&self, distance: f32, around_lux: f32) -> f32 {
        let lamp = self.lux_at(distance);
        if lamp <= 0.0 { 0.0 } else { lamp / (lamp + around_lux.max(0.0)) }
    }

    /// How far from the lamp its shadows are seen, metres: where [`Self::share_at`] has fallen to `least_share`, never
    /// past the range. At night that is nearly the range, under a noon sun a metre or two. The range window is left
    /// out, so it errs far.
    #[must_use]
    pub fn seen_to(&self, around_lux: f32, least_share: f32) -> f32 {
        let share = least_share.clamp(0.0, 0.999);
        let least_lux = around_lux.max(0.0) * share / (1.0 - share);
        if least_lux <= 0.0 {
            return self.range;
        }
        (self.lumens.max(0.0) / (4.0 * std::f32::consts::PI * least_lux)).sqrt().min(self.range)
    }
}

/// All the light level ground gets outdoors without lamps, lux: the sun and moon through what a cloud deck leaves of
/// them, the sky they light ([`crate::SkyLight::sky_fill`]), and the flat ambient of `ambient_nits` (`π L`; it carries
/// the light of a cloud deck).
#[must_use]
pub fn around_lux(sky: &SkyState, ambient_nits: f32) -> f32 {
    let light = |l: &crate::SkyLight| level_direct(l, 1.0) * l.deck_share + l.sky_fill.max(0.0);
    light(&sky.sun) + light(&sky.moon) + std::f32::consts::PI * ambient_nits.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SkyClock, SkySettings, Weather};

    fn sky(hour: f64, weather: &Weather) -> SkyState {
        let s = SkySettings::default();
        s.evaluate(&SkyClock::at(80.0, hour, &s.calendar), weather)
    }

    #[test]
    fn a_shadow_is_seen_where_the_lamps_share_is_large_enough() {
        let lamp = LampLight { lumens: 50_000.0, range: 15.0 };
        for around in [20.0, 2_000.0, 70_000.0] {
            let seen = lamp.seen_to(around, 0.1);
            assert!(seen <= lamp.range);
            // Errs far by the range window only.
            assert!(lamp.share_at(seen, around) <= 0.1 + 1e-4, "{around}: {seen}");
            if seen < 0.3 * lamp.range {
                assert!((lamp.share_at(seen, around) - 0.1).abs() < 2e-3, "{around}: {seen}");
            }
        }
        assert!(lamp.seen_to(70_000.0, 0.1) < lamp.seen_to(2_000.0, 0.1));
        assert!((lamp.seen_to(0.0, 0.1) - lamp.range).abs() < 1e-6, "in the dark, all of its range");
        assert!((lamp.share_at(1.0, 0.0) - 1.0).abs() < 1e-6 && lamp.share_at(15.0, 0.0).abs() < 1e-6);
    }

    #[test]
    fn an_overcast_noon_still_has_the_sky_around_a_lamp() {
        let clear = sky(12.0, &Weather::default());
        let overcast = sky(12.0, &Weather { cloud_cover: 1.0, ..Weather::default() });
        let direct_only = |s: &SkyState| level_direct(&s.sun, 1.0) * s.sun.deck_share;
        for s in [&clear, &overcast] {
            assert!(around_lux(s, s.flat_ambient()) > direct_only(s) + 0.9 * s.sun.sky_fill);
        }
        let night = sky(0.0, &Weather::default());
        assert!(around_lux(&night, night.flat_ambient()) < 0.01 * around_lux(&overcast, overcast.flat_ambient()));
    }

    #[test]
    #[ignore = "measurement: a lamp's share of the light 2 m away over a day, with and without its colour and the sky"]
    fn print_a_lamps_share_over_a_day() {
        println!("lamp of r m radius (8000 lm/m2, range 4r), colour luminance 0.5; share at 2 m: white lamp and direct sun only -> as seen");
        for (name, weather) in [("clear", Weather::default()), ("cover 0.9", Weather { cloud_cover: 0.9, ..Weather::default() }), ("overcast", Weather { cloud_cover: 1.0, ..Weather::default() })] {
            for hour in [8.0, 10.0, 12.0, 16.0, 18.0, 0.0] {
                let s = sky(hour, &weather);
                let old = level_direct(&s.sun, 1.0) * s.sun.deck_share + std::f32::consts::PI * s.ambient;
                let new = around_lux(&s, s.flat_ambient());
                print!("{name:9} {hour:4.1} h  around {old:8.0} -> {new:8.0} lx |");
                for r in [1.8_f32, 3.66, 5.5, 7.3] {
                    let white = LampLight { lumens: 8000.0 * r * r, range: 4.0 * r };
                    let seen = LampLight { lumens: 0.5 * white.lumens, ..white };
                    print!("  r{r}: {:.3} -> {:.3} ({:.1} m)", white.share_at(2.0, old), seen.share_at(2.0, new), seen.seen_to(new, 0.05));
                }
                println!();
            }
        }
    }
}
