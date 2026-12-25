//! What lies on a level from the start: snow or ash (spec `docs/specs/test-levels.md`, "Part 2", `cover`). The host lays it
//! down; this crate only carries the numbers.

use serde::{Deserialize, Serialize};

/// Snow and ash that lie on the whole level, held fast: they neither melt nor grow, whatever the weather does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCover {
    /// 0: none, 1: as deep as the host's snow gets.
    #[serde(default)]
    pub snow: f32,
    /// 0: none, 1: as deep as the host's ash gets.
    #[serde(default)]
    pub ash: f32,
}

impl LevelCover {
    pub(crate) fn problem(self, climates: bool) -> Option<&'static str> {
        if ![self.snow, self.ash].iter().all(|v| (0.0..=1.0).contains(v)) {
            Some("cover: snow and ash go from 0 to 1")
        } else if self.snow == 0.0 && self.ash == 0.0 {
            Some("cover: neither snow nor ash")
        } else if !climates {
            Some("cover: needs `climates`, the ground it lies on")
        } else {
            None
        }
    }
}
