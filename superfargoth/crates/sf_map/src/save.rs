//! Save section `sf/map` v1 (map.md "Co-op and saves"): per player the fog as run lengths, the place and
//! record ids, the pins, the last place on a map. The map camera is presentation and is not saved.
//!
//! Serde types only; the provider wiring lives with the plugin. A section written by a newer version is
//! refused. On load a removed layer, place or record is dropped (reported) and a grid of other geometry
//! is resampled conservatively.

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_ids::PlayerId;
use sf_records::RecordId;

use crate::book::MapBook;
use crate::grid::RevealGrid;
use crate::model::MapLayerId;
use crate::pins::{MapPin, PinBook};
use crate::reveal::{DiscoverCause, MapReveal, PlaceDiscovered, PlayerMap};

/// The section's name.
pub const SECTION: &str = "sf/map";
/// Its version.
pub const SAVE_VERSION: u32 = 1;

/// One layer's fog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedGrid {
    pub layer: MapLayerId,
    pub origin: Vec2,
    pub cell_m: f32,
    pub w: u32,
    pub h: u32,
    /// Alternating run lengths over the row-major cells, fog first, each a LEB128 varint.
    pub runs: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPlayer {
    pub player: PlayerId,
    pub grids: Vec<SavedGrid>,
    /// Sorted.
    pub places: Vec<RecordId>,
    /// Sorted.
    pub applied: Vec<RecordId>,
    pub pins: Vec<MapPin>,
    pub next_pin_id: u32,
    /// Where the player was last on a map (indoors: near where they went in).
    pub last_stamp: Option<(MapLayerId, Vec2)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapSave {
    pub version: u32,
    pub players: Vec<SavedPlayer>,
}

impl Default for MapSave {
    /// The empty section at the current version (what a save without `sf/map` loads as).
    fn default() -> Self {
        Self { version: SAVE_VERSION, players: Vec::new() }
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SaveError {
    #[error("sf/map version {0} is newer than this build's {SAVE_VERSION}")]
    Newer(u32),
    #[error("sf/map version 0 does not exist")]
    Zero,
    #[error("sf/map fog of layer {0:?} is corrupt")]
    CorruptGrid(MapLayerId),
}

/// What a load did, for the host to log (one line each).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadReport {
    /// Layers the data no longer has: their fog and pins were dropped.
    pub dropped_layers: Vec<MapLayerId>,
    pub dropped_places: Vec<RecordId>,
    pub dropped_records: Vec<RecordId>,
    /// Pins on a layer that no longer exists.
    pub dropped_pins: u32,
    /// Layers whose saved grid had other geometry and was resampled.
    pub resampled: Vec<MapLayerId>,
    /// `Always` places the save did not know yet (added by a mod since): discovered now.
    pub discovered: Vec<PlaceDiscovered>,
}

fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn encode_runs(runs: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(runs.len() * 2);
    for r in runs {
        put_varint(&mut out, *r);
    }
    out
}

fn decode_runs(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut runs = Vec::new();
    let (mut v, mut shift) = (0u32, 0u32);
    for b in bytes {
        v |= u32::from(b & 0x7f).checked_shl(shift)?;
        if b & 0x80 == 0 {
            runs.push(v);
            (v, shift) = (0, 0);
        } else {
            shift += 7;
            if shift > 28 {
                return None;
            }
        }
    }
    (shift == 0).then_some(runs)
}

impl SavedGrid {
    fn of(layer: &MapLayerId, g: &RevealGrid) -> Self {
        Self {
            layer: layer.clone(),
            origin: g.origin(),
            cell_m: g.cell_m(),
            w: g.width(),
            h: g.height(),
            runs: encode_runs(&g.runs()),
        }
    }

    /// The grid as saved.
    fn decode(&self) -> Option<RevealGrid> {
        let mut g = RevealGrid::with_dims(self.origin, self.cell_m, self.w, self.h);
        g.set_runs(&decode_runs(&self.runs)?).then_some(g)
    }
}

impl MapSave {
    /// The section as it stands.
    pub fn capture(reveal: &MapReveal) -> Self {
        let players = reveal
            .players()
            .map(|(player, pm)| SavedPlayer {
                player,
                grids: pm.fog.iter().map(|(l, g)| SavedGrid::of(l, g)).collect(),
                places: pm.places.iter().cloned().collect(),
                applied: pm.applied.iter().cloned().collect(),
                pins: pm.pins.pins().to_vec(),
                next_pin_id: pm.pins.next_id(),
                last_stamp: pm.last_stamp.clone(),
            })
            .collect();
        Self { version: SAVE_VERSION, players }
    }

    pub fn check_version(&self) -> Result<(), SaveError> {
        match self.version {
            0 => Err(SaveError::Zero),
            v if v > SAVE_VERSION => Err(SaveError::Newer(v)),
            _ => Ok(()),
        }
    }

    /// Rebuilds the host state against the loaded data.
    pub fn apply(self, book: &MapBook) -> Result<(MapReveal, LoadReport), SaveError> {
        self.check_version()?;
        let mut report = LoadReport::default();
        let mut reveal = MapReveal::default();
        for sp in self.players {
            let mut pm = PlayerMap::default();
            for sg in sp.grids {
                let Some(mut target) = book.new_grid(&sg.layer) else {
                    note(&mut report.dropped_layers, sg.layer);
                    continue;
                };
                let src = sg.decode().ok_or_else(|| SaveError::CorruptGrid(sg.layer.clone()))?;
                if (src.origin(), src.cell_m(), src.width(), src.height())
                    == (target.origin(), target.cell_m(), target.width(), target.height())
                {
                    target = src;
                } else {
                    target.resample_from(&src);
                    note(&mut report.resampled, sg.layer.clone());
                }
                pm.fog.insert(sg.layer, target);
            }
            for id in sp.places {
                if book.place(&id).is_some() {
                    pm.places.insert(id);
                } else {
                    note(&mut report.dropped_places, id);
                }
            }
            for id in sp.applied {
                if book.reveal_record(&id).is_some() {
                    pm.applied.insert(id);
                } else {
                    note(&mut report.dropped_records, id);
                }
            }
            let mut pins = Vec::new();
            for pin in sp.pins {
                if book.layer(&pin.layer).is_some() {
                    pins.push(pin);
                } else {
                    report.dropped_pins += 1;
                }
            }
            pm.pins = PinBook { pins, next_id: sp.next_pin_id };
            pm.last_stamp = sp.last_stamp.filter(|(layer, _)| book.layer(layer).is_some());
            for place in book.always() {
                if pm.places.insert(place.id.clone()) {
                    report.discovered.push(PlaceDiscovered {
                        player: sp.player,
                        place: place.id.clone(),
                        cause: DiscoverCause::Always,
                    });
                }
            }
            reveal.insert_player(sp.player, pm);
        }
        Ok((reveal, report))
    }
}

/// Pushes once (a dropped layer or id is one log line however many players had it).
fn note<T: PartialEq>(list: &mut Vec<T>, v: T) {
    if !list.contains(&v) {
        list.push(v);
    }
}
