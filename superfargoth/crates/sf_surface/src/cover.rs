//! Snow, ash and moss cover looks (surface-weather.md "Records", slice W5a; moss.md): the [`SurfaceLayer`]
//! record kind ([`LAYER_KIND`], [`register_kinds`]) and the adapter's pick of one active layer
//! per channel per worldspace ([`ActiveLayers`]).
//!
//! A layer names its textures by VFS path strings (as `sf_terrain::bake::TerrainLayer` does);
//! the host reads and decodes them, `sf_surface_bevy` packs them into the cover layer array.
//! Adapters generate the records, mods patch them field by field (everything is a mod).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::Worldspace;

/// Record kind of [`SurfaceLayer`].
pub const LAYER_KIND: &str = "surface.layer";

/// Registers the surface record kinds (serde, so record files and patches can write them).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<SurfaceLayer>(LAYER_KIND)
}

/// The cover channels a [`SurfaceLayer`] can dress.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverChannel {
    Snow,
    Ash,
    /// Grows where the place is damp (moss.md); it never comes and goes with the weather, so what means
    /// weather cover (raise, trails, kick-up) names snow and ash.
    Moss,
}

impl CoverChannel {
    /// In layer array order (slices `2 · index` and `2 · index + 1`).
    pub const ALL: [CoverChannel; 3] = [CoverChannel::Snow, CoverChannel::Ash, CoverChannel::Moss];
    /// How many there are.
    pub const COUNT: usize = Self::ALL.len();

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            CoverChannel::Snow => "snow",
            CoverChannel::Ash => "ash",
            CoverChannel::Moss => "moss",
        }
    }

    /// Visual depth of a full cover when the layer gives none (W6 trails): snow 0.15 m, ash 0.03 m,
    /// moss none (it moves no geometry).
    pub fn default_depth_m(self) -> f32 {
        match self {
            CoverChannel::Snow => 0.15,
            CoverChannel::Ash => 0.03,
            CoverChannel::Moss => 0.0,
        }
    }
}

/// A snow, ash or moss look (surface-weather.md "Records"). Paths are VFS path strings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceLayer {
    pub channel: CoverChannel,
    /// sRGB albedo with height in alpha (255 everywhere = flat; the height blend then reduces to
    /// a coverage threshold). Empty when the look is [`Self::drawn`].
    #[serde(default)]
    pub albedo_height: String,
    /// The picture made from noise instead of read from a file.
    #[serde(default)]
    pub drawn: Option<DrawnLook>,
    /// Tangent-space normal map, +Y up; flat when absent.
    #[serde(default)]
    pub normal: Option<String>,
    /// Ambient occlusion, roughness, metallic (metallic unused); `roughness` and AO 1 when absent.
    #[serde(default)]
    pub arm: Option<String>,
    /// Meters per texture repeat (world-aligned, top-down).
    #[serde(default = "default_tiling_m")]
    pub tiling_m: f32,
    /// Visual depth of a full cover in meters (W6); `None` = the channel's default.
    #[serde(default)]
    pub max_depth_m: Option<f32>,
    /// Perceptual roughness where no `arm` map gives one.
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Glint strength, 0..1 (fresh snow).
    #[serde(default)]
    pub sparkle: f32,
    /// Height-blend contrast against the base material (1 = the plain height compare; higher
    /// sharpens the edge).
    #[serde(default = "default_contrast")]
    pub contrast: f32,
    /// Moss: how much of what grows on a stone grows on the ground beside it, 0..1 (1: no step between them).
    #[serde(default = "default_ground_share")]
    pub ground_share: f32,
}

fn default_tiling_m() -> f32 {
    4.0
}

fn default_roughness() -> f32 {
    0.8
}

fn default_contrast() -> f32 {
    1.0
}

fn default_ground_share() -> f32 {
    1.0
}

impl SurfaceLayer {
    /// A layer with the defaults for everything but its channel and albedo.
    pub fn new(channel: CoverChannel, albedo_height: impl Into<String>) -> Self {
        Self {
            channel,
            albedo_height: albedo_height.into(),
            drawn: None,
            normal: None,
            arm: None,
            tiling_m: default_tiling_m(),
            max_depth_m: None,
            roughness: default_roughness(),
            sparkle: 0.0,
            contrast: default_contrast(),
            ground_share: default_ground_share(),
        }
    }

    /// [`Self::max_depth_m`] or the channel's default.
    pub fn depth_m(&self) -> f32 {
        self.max_depth_m.unwrap_or_else(|| self.channel.default_depth_m())
    }
}

/// A look drawn from tiling noise: soft tufts, from the colour of their gaps to the colour of their tips, with the
/// tufts' height in alpha. For a game that has no picture of its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnLook {
    /// sRGB of the gaps, 0..255.
    pub low: [u8; 3],
    /// sRGB of the tips, 0..255.
    pub high: [u8; 3],
    /// Tufts across one repeat of the picture.
    pub tufts: u32,
    /// Another number, another pattern.
    #[serde(default)]
    pub seed: u32,
}

impl DrawnLook {
    /// The picture, `size` x `size` RGBA8, rows top to bottom; its edges meet.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn picture(&self, size: u32) -> Vec<u8> {
        let cells = self.tufts.max(1);
        let mut out = Vec::with_capacity((size * size * 4) as usize);
        for y in 0..size {
            for x in 0..size {
                let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
                // Round tufts of two sizes on wide swells, a little grain on top.
                let tufts = 0.6 * tuft(u, v, cells, self.seed) + 0.4 * tuft(u, v, cells * 3, self.seed ^ 0x51);
                let swell = crate::view::tiling_noise(u, v, (cells / 4).max(1), self.seed ^ 0xA7);
                let grain = crate::view::tiling_noise(u, v, cells * 8, self.seed ^ 0x3C);
                let h = (0.65 * tufts + 0.25 * swell + 0.1 * grain).clamp(0.0, 1.0);
                for (lo, hi) in self.low.iter().zip(self.high) {
                    out.push((f32::from(*lo) + (f32::from(hi) - f32::from(*lo)) * h).round() as u8);
                }
                // Under 255: an all opaque picture would count as one without heights.
                out.push((h * 254.0).round() as u8);
            }
        }
        out
    }
}

/// One tuft in each of `cells` x `cells` tiling cells, somewhere in it: 1 at the nearest tuft's middle, 0 from a cell away.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::many_single_char_names)]
fn tuft(u: f32, v: f32, cells: u32, seed: u32) -> f32 {
    let n = cells as i32;
    let (x, y) = (u * cells as f32, v * cells as f32);
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let mut near = f32::MAX;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = [cx + dx, cy + dy];
            let j = crate::layer::hash(crate::layer::wrap_cell(c, n), seed);
            near = near.min((c[0] as f32 + j[0] - x).hypot(c[1] as f32 + j[1] - y));
        }
    }
    (1.0 - near * near).max(0.0)
}

/// The adapter's pick: one [`SurfaceLayer`] record per channel per worldspace, `default` for
/// worldspaces it doesn't name. A pick whose record is missing, or dresses the other channel,
/// resolves to none (no cover drawn on that channel).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveLayers {
    pub default: [Option<RecordId>; CoverChannel::COUNT],
    pub worldspaces: HashMap<Worldspace, [Option<RecordId>; CoverChannel::COUNT]>,
}

impl ActiveLayers {
    /// The picked record id for `channel` in `ws`.
    pub fn pick(&self, ws: &Worldspace, channel: CoverChannel) -> Option<&RecordId> {
        self.worldspaces.get(ws).unwrap_or(&self.default)[channel.index()].as_ref()
    }

    /// The picked layer records of `ws`, in [`CoverChannel::ALL`] order.
    pub fn resolve<'a>(&self, db: &'a RecordDb, ws: &Worldspace) -> [Option<&'a SurfaceLayer>; CoverChannel::COUNT] {
        CoverChannel::ALL.map(|channel| {
            let layer = db.get::<SurfaceLayer>(self.pick(ws, channel)?)?;
            (layer.channel == channel).then_some(layer)
        })
    }
}
