//! How a terrain layer is shaded at run time (`terrain.md` "Layer shading"): record kind [`KIND`], one record per
//! layer, its id the layer's record id (`LayerInfo::record`, case ignored). Nothing here is baked: the shader reads it
//! from the per-frame parameter buffer, so editing the file changes the ground on the next frame.
//!
//! Canonical technique: anti-tiling chosen per terrain layer, as Unity's terrain layers do (Hex, Rotation, Procedural
//! or Simple sampling per layer; research `terrain-relief-industry-2026-12-14.md`). [`AntiTiling::Hex`] is Mikkelsen
//! 2022's hex-tiling (up to 3 taps per projection), [`AntiTiling::None`] one plain periodic tap. A layer without a
//! record keeps [`AntiTiling::Hex`]. No game's layer names live here.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of a layer's shading; the record id is the layer's record id.
pub const KIND: &str = "sf.terrain.layer_shading";

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<LayerShading>(KIND)
}

/// How a layer hides its texture's repeat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntiTiling {
    /// Mikkelsen 2022 hex-tiling: randomly rotated and offset cells, blended (live switch `terrain.hex_tiling`).
    #[default]
    Hex,
    /// One plain tap of the periodic texture.
    None,
}

/// The special look a layer's surface type asks for (`shore-sim.md` C4). Adapters fill it from the layer's
/// `TerrainLayer::surface`; a record may set it too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceLook {
    /// The layer's own textures and the terrain material shade it.
    #[default]
    Default,
    /// Swash's sand shading (`render/materials/sand.wgsl` maths; `shore-sim.md` C4).
    Sand,
}

/// One layer's shading (record [`KIND`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerShading {
    #[serde(default)]
    pub anti_tiling: AntiTiling,
    /// Detail displacement amplitude of the layer, meters (`terrain.md` "Detail displacement": the layer's
    /// height channel, around its mean, times this). `None`: the adapter's baked amplitude when it declares one,
    /// else the `terrain.detail.displacement_m` tunable.
    #[serde(default)]
    pub displacement_m: Option<f32>,
    /// The layer's surface look, filled by the adapter from `TerrainLayer::surface` (`sand` → [`SurfaceLook::Sand`]).
    #[serde(default)]
    pub surface: Option<SurfaceLook>,
}

/// Every layer's shading by layer record id (lowercase); a layer without a record gets the default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerShadings(HashMap<String, LayerShading>);

impl LayerShadings {
    /// The [`KIND`] records of `db`.
    pub fn from_db(db: &RecordDb) -> Self {
        Self::new(db.iter::<LayerShading>().map(|(id, s)| (id.as_str().to_owned(), *s)))
    }

    /// From a list (tests, apps without records).
    pub fn new(list: impl IntoIterator<Item = (String, LayerShading)>) -> Self {
        Self(list.into_iter().map(|(id, s)| (id.to_ascii_lowercase(), s)).collect())
    }

    /// The shading of layer `record` (case ignored).
    pub fn of(&self, record: &str) -> LayerShading {
        self.0.get(&record.to_ascii_lowercase()).copied().unwrap_or_default()
    }

    /// Fills each named layer's `surface` look from its `TerrainLayer.surface` when its record did not set one
    /// (adapters call this; names are case-insensitive).
    pub fn with_surfaces(&mut self, surfaces: impl IntoIterator<Item = (String, SurfaceLook)>) {
        for (record, look) in surfaces {
            let entry = self.0.entry(record.to_ascii_lowercase()).or_default();
            if entry.surface.is_none() {
                entry.surface = Some(look);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordFormat, apply_record_file};

    use super::*;

    #[test]
    fn records_choose_the_anti_tiling_per_layer_and_unlisted_layers_keep_hex() {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let text = r#"[
            define(kind: "sf.terrain.layer_shading", id: "Made_Up_Gravel", value: (anti_tiling: none)),
            define(kind: "sf.terrain.layer_shading", id: "made_up_moss", value: (anti_tiling: hex)),
            define(kind: "sf.terrain.layer_shading", id: "made_up_sand", value: ()),
            define(kind: "sf.terrain.layer_shading", id: "made_up_cobbles", value: (displacement_m: Some(0.06))),
        ]"#;
        let out = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let s = LayerShadings::from_db(&db);
        assert_eq!(s.len(), 4);
        assert_eq!(s.of("made_up_cobbles").displacement_m, Some(0.06));
        assert_eq!(s.of("made_up_sand").displacement_m, None, "no value: the default");
        assert_eq!(s.of("made_up_gravel").anti_tiling, AntiTiling::None, "case ignored");
        assert_eq!(s.of("MADE_UP_MOSS").anti_tiling, AntiTiling::Hex);
        assert_eq!(s.of("made_up_sand").anti_tiling, AntiTiling::Hex, "an empty record keeps the default");
        assert_eq!(s.of("never_listed").anti_tiling, AntiTiling::Hex, "no record: hex");

        let bad = r#"[ define(kind: "sf.terrain.layer_shading", id: "x", value: (anti_tiling: hexagons)) ]"#;
        let refused = apply_record_file(&mut db, src, bad, RecordFormat::Ron).map_or(true, |o| !o.errors.is_empty());
        assert!(refused, "an unknown kind of anti-tiling is refused");
    }
}
