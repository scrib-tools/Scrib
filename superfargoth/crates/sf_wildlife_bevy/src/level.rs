//! A test level's animals: the ground is the level's `land`, wet where its still `water` stands over it, the herds are those its
//! wildlife file puts down by hand.

use std::sync::Arc;

use bevy_math::DVec2;
pub use sf_ids::clock::day_ms;
use sf_level::Level;
use sf_wildlife::herd::Land;
use sf_wildlife::kinds::WildlifeFile;
use sf_wildlife::mind::Minds;
use sf_world::WorldspaceId;

use crate::Wildlife;

/// The land of a level.
#[derive(Clone, Debug)]
pub struct LevelLand {
    land: sf_level::Land,
    water: Option<f64>,
}

impl LevelLand {
    /// `None`: the level has no `land`.
    #[must_use]
    pub fn of(level: &Level) -> Option<Self> {
        Some(Self { land: level.land.clone()?, water: level.water.map(|w| w.level.into()) })
    }
}

impl Land for LevelLand {
    fn height(&self, at: DVec2) -> Option<f64> {
        self.land.ground(at)
    }

    fn wet(&self, at: DVec2) -> bool {
        self.water.is_some_and(|w| self.land.ground(at).is_some_and(|h| h < w))
    }
}

/// The animals of `level` from the `text` of its wildlife file.
pub fn wildlife(level: &Level, worldspace: &WorldspaceId, text: &str, day_ms: u64) -> Result<Wildlife, String> {
    let file = WildlifeFile::parse(text).map_err(|e| e.to_string())?;
    let minds = Minds::shipped()?;
    minds.check(&file).map_err(|e| e.to_string())?;
    let land = LevelLand::of(level).ok_or("animals need the level's `land` under them")?;
    if let Some(h) = file.herds.iter().find(|h| land.height(h.at.into()).is_none() || land.wet(h.at.into())) {
        return Err(format!("the herd of \"{}\" at {:?} is in the water or off the land", h.kind, h.at));
    }
    Ok(Wildlife { worldspace: worldspace.clone(), file: Arc::new(file), minds: Arc::new(minds), land: Arc::new(land), wild: None, day_ms })
}
