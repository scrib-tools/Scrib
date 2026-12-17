//! Pins: a player's own markers (map.md "Map screen": `PinBook`). The data is saved with the player;
//! system pins (travel stops, quest objectives, a party beacon) are views computed by their owners.

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::model::MapLayerId;
use crate::params::MapParams;

/// A pin's id: a counter that never reuses a number within a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PinId(pub u32);

/// One placed pin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapPin {
    pub id: PinId,
    pub layer: MapLayerId,
    pub pos: Vec2,
    /// A record naming the icon; opaque here.
    pub icon: RecordId,
    pub text: Option<String>,
    pub tracked: bool,
}

/// All pins of one player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PinBook {
    pub(crate) pins: Vec<MapPin>,
    pub(crate) next_id: u32,
}

impl PinBook {
    pub fn pins(&self) -> &[MapPin] {
        &self.pins
    }

    pub fn next_id(&self) -> u32 {
        self.next_id
    }
}

/// Most characters of a pin's note.
pub const PIN_TEXT_MAX: usize = 64; // tunables: const (a capacity of the saved format, map.md "Budgets and tunables")

/// The caps a pin op is checked against (`map.pins.max`, `map.pins.tracked_max`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinLimits {
    pub max: u32,
    pub tracked_max: u32,
}

impl From<&MapParams> for PinLimits {
    fn from(p: &MapParams) -> Self {
        Self { max: p.pins_max, tracked_max: p.pins_tracked_max }
    }
}

/// A pin to place.
#[derive(Clone, Debug, PartialEq)]
pub struct NewPin {
    pub layer: MapLayerId,
    pub pos: Vec2,
    pub icon: RecordId,
    pub text: Option<String>,
    pub tracked: bool,
}

/// One change to a player's pins.
#[derive(Clone, Debug, PartialEq)]
pub enum PinOp {
    Add(NewPin),
    /// Moves, re-icons or re-words a pin; a `None` field stays, `Some(None)` clears the text.
    Edit { id: PinId, pos: Option<Vec2>, icon: Option<RecordId>, text: Option<Option<String>> },
    Remove(PinId),
    SetTracked { id: PinId, tracked: bool },
}

/// Why a pin op was refused (nothing changed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PinError {
    #[error("no more pins may be placed")]
    PinsFull,
    #[error("no more pins may be tracked")]
    TrackedFull,
    #[error("no pin {0:?}")]
    NotFound(PinId),
}

fn clamp_text(text: Option<String>) -> Option<String> {
    text.map(|t| t.chars().take(PIN_TEXT_MAX).collect())
}

impl PinBook {
    pub fn get(&self, id: PinId) -> Option<&MapPin> {
        self.pins.iter().find(|p| p.id == id)
    }

    pub fn tracked_count(&self) -> usize {
        self.pins.iter().filter(|p| p.tracked).count()
    }

    /// Applies one op; `Add` returns the new pin's id. Ids come from a counter that never reuses a number.
    pub fn apply(&mut self, op: PinOp, limits: PinLimits) -> Result<Option<PinId>, PinError> {
        match op {
            PinOp::Add(new) => {
                if self.pins.len() >= limits.max as usize {
                    return Err(PinError::PinsFull);
                }
                if new.tracked && self.tracked_count() >= limits.tracked_max as usize {
                    return Err(PinError::TrackedFull);
                }
                let id = PinId(self.next_id);
                self.next_id += 1;
                self.pins.push(MapPin {
                    id,
                    layer: new.layer,
                    pos: new.pos,
                    icon: new.icon,
                    text: clamp_text(new.text),
                    tracked: new.tracked,
                });
                Ok(Some(id))
            }
            PinOp::Edit { id, pos, icon, text } => {
                let pin = self.pins.iter_mut().find(|p| p.id == id).ok_or(PinError::NotFound(id))?;
                if let Some(pos) = pos {
                    pin.pos = pos;
                }
                if let Some(icon) = icon {
                    pin.icon = icon;
                }
                if let Some(text) = text {
                    pin.text = clamp_text(text);
                }
                Ok(None)
            }
            PinOp::Remove(id) => {
                let at = self.pins.iter().position(|p| p.id == id).ok_or(PinError::NotFound(id))?;
                self.pins.remove(at);
                Ok(None)
            }
            PinOp::SetTracked { id, tracked } => {
                let was = self.get(id).ok_or(PinError::NotFound(id))?.tracked;
                if tracked && !was && self.tracked_count() >= limits.tracked_max as usize {
                    return Err(PinError::TrackedFull);
                }
                if let Some(p) = self.pins.iter_mut().find(|p| p.id == id) {
                    p.tracked = tracked;
                }
                Ok(None)
            }
        }
    }
}
