//! What a weather map shows of the weather, and in which colours: the page ([`crate::chart`]) and the
//! picture in the game ([`crate::picture`]) draw the same layers over the same land.

use sf_atmos::fog::KOSCHMIEDER;

use crate::book::{PresetIx, WeatherBook};
use crate::map::{ClimateRow, row};
use crate::records::PrecipLook;

/// A visibility from here on shows no fog, and one down to here the thickest, meters.
const FOG_SEEN_M: [f32; 2] = [10_000.0, 500.0]; // tunables: const (the picture's scale)
/// The wind of the longest arrow, m/s.
pub(crate) const WIND_FULL: f32 = 20.0; // tunables: const (the picture's scale)
/// The sea.
pub(crate) const SEA: [u8; 3] = [29, 43, 54]; // tunables: const (the picture's colours)

/// A picture that can be switched on.
pub(crate) struct Layer {
    pub key: &'static str,
    pub name: &'static str,
    /// How much of it there is, 0..1.
    pub at: fn(&ClimateRow, &Scale) -> f32,
    /// Its colour (sRGB), and how much of what lies under it the most of it covers.
    pub colour: [u8; 3],
    pub most: f32,
}

/// What counts as the most of a layer among the records.
pub(crate) struct Scale {
    /// Strikes per game hour of the preset with the most.
    strikes: f32,
    /// The thickest dust of a preset.
    dust: f32,
}

impl Scale {
    #[allow(clippy::cast_possible_truncation)]
    pub fn of(book: &WeatherBook) -> Self {
        let most = |f: &dyn Fn(PresetIx) -> f32| (0..book.presets.len()).map(|p| f(PresetIx(p as u32))).fold(1e-6, f32::max);
        Self {
            strikes: most(&|p| book.preset_record(p).lightning.as_ref().map_or(0.0, |l| l.per_hour)),
            dust: most(&|p| book.preset_record(p).sky.dust),
        }
    }
}

fn falling(r: &ClimateRow, look: PrecipLook) -> f32 {
    if r.look == Some(look) { r.ch[row::PRECIP] } else { 0.0 }
}

fn fog(r: &ClimateRow, _: &Scale) -> f32 {
    let seen = KOSCHMIEDER / (r.ch[row::FOG_DENSITY] + r.ch[row::BANK_DENSITY] * r.ch[row::BANK_COVERAGE] + r.ch[row::VALLEY_DENSITY]).max(1e-9);
    (FOG_SEEN_M[0] / seen).ln() / (FOG_SEEN_M[0] / FOG_SEEN_M[1]).ln()
}

// tunables: const (the picture's colours)
pub(crate) const LAYERS: [Layer; 6] = [
    Layer { key: "cloud", name: "Clouds", at: |r, _| r.ch[row::COVERAGE], colour: [236, 239, 242], most: 0.5 },
    Layer { key: "fog", name: "Fog", at: fog, colour: [190, 200, 196], most: 0.75 },
    Layer {
        key: "dust",
        name: "Ash and dust",
        at: |r, s| (r.ch[row::DUST] / s.dust).max(falling(r, PrecipLook::Dust)),
        colour: [214, 128, 62],
        most: 0.85,
    },
    Layer { key: "rain", name: "Rain", at: |r, _| falling(r, PrecipLook::Streak), colour: [51, 126, 226], most: 0.85 },
    Layer { key: "snow", name: "Snow", at: |r, _| falling(r, PrecipLook::Flake), colour: [255, 255, 255], most: 0.95 },
    Layer { key: "storm", name: "Lightning", at: |r, s| r.ch[row::LIGHTNING] / s.strikes, colour: [152, 120, 240], most: 0.95 },
];

/// The ground colour of the `i`-th climate that has land: muted greens and browns, neighbours a little apart.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::many_single_char_names)]
pub(crate) fn ground(i: usize) -> [u8; 3] {
    let r = i % 25 + 1;
    let hue = (70 + r * 37 % 50) as f32;
    let (s, l) = ((12 + r * 7 % 12) as f32 / 100.0, (27 + r * 5 % 9) as f32 / 100.0);
    // CSS Color 4, "Converting HSL colors to sRGB".
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue / 30.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}
