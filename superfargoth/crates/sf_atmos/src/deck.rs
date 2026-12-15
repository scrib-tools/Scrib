//! How a weather's deck meets the light (weather/clouds.md "Storm light"): the light on the clouds themselves and the mean
//! of the cloud shadow map, for a weather whose beam comes through its gaps (`sf_sky::Weather::sun_breaks`).

use crate::CloudSettings;

/// Coverage the fit of [`open_share`] is centred on, the sine of the sun's elevation there, the logit of the share there, and
/// its slopes by coverage and by that sine.
const OPEN_FIT: [f32; 5] = [0.55, 0.84, -1.607, -18.1, 2.28]; // tunables: const (a fit to the noise: mw_environment_bevy `print_sunlit_ground`)
/// Thickness of the deck [`OPEN_FIT`] was taken on, metres, and the logit's slope by the log of the thickness over it.
const OPEN_FIT_THICKNESS: [f32; 2] = [4_000.0, -0.86]; // tunables: const (the same fit, decks of 1.5 to 4 km)

/// What the weather adds to the clouds' light; the default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckLight {
    /// Multiplier on the key light the clouds and the far rain scatter, over what the sky gets of it.
    pub sun: f32,
    /// How far the beam is open, `[0, 1]`: the shadow map's mean goes from the old guess to the deck's own ([`open_share`]).
    pub breaks: f32,
}

impl Default for DeckLight {
    fn default() -> Self {
        Self { sun: 1.0, breaks: 0.0 }
    }
}

/// The share of the sun a deck of v2 clouds at `coverage`, `thickness` metres tall, lets through on average, the sun's
/// elevation of sine `sin_elevation`: more of the ground is in shade under a low sun, whose rays cross more of the deck. Fitted between
/// coverages 0.45 and 0.65, thicknesses 1.5 and 4 km, sun 27 to 68 degrees.
pub fn open_share(coverage: f32, thickness: f32, sin_elevation: f32) -> f32 {
    let [c, s, at, by_coverage, by_sine] = OPEN_FIT;
    let [tall, by_thickness] = OPEN_FIT_THICKNESS;
    let logit = at + by_coverage * (coverage - c) + by_thickness * (thickness.max(1.0) / tall).ln() + by_sine * (sin_elevation - s);
    1.0 / (1.0 + (-logit).exp())
}

impl CloudSettings {
    /// The cloud shadow map's mean, `[0, 1]` (1: all the sun): what the land past its edge gets. Without breaks the old
    /// guess from the cover, far from a thick deck's real mean (BG-304).
    pub fn mean_shadow(&self, sin_elevation: f32) -> f32 {
        let strength = self.look.shadow_strength.clamp(0.0, 1.0);
        let guess = (1.0 - self.weather.mean_cover() * strength * 0.6).clamp(0.0, 1.0);
        let open = 1.0 - strength * (1.0 - open_share(self.weather.coverage, self.weather.thickness, sin_elevation));
        guess + (open - guess) * self.deck.breaks.clamp(0.0, 1.0)
    }
}
