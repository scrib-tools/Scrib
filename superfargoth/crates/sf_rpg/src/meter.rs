//! Meters of items (rpg.md "Meters"): a named number that one piece of an item carries, such as fuel, an edge or a charge.
//! What it is called, how much fits, and what comes of it is data ([`MeterData`]); where a piece stands is an attribute of its
//! stack under the meter's name, so saves, trade and stacking know it already. A meter at its start is not written: pieces
//! nobody used stay one stack.
//!
//! What moves a meter is not decided here: `sf_effects::item` names the moments.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::equip::Loadout;
use crate::item::{AttrValue, Attrs, InventoryError, StackId};

/// A meter in file form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeterData {
    /// Its name for the player: a key of the words, or the words themselves.
    pub title: String,
    /// What it counts, likewise; empty: nothing worth a word.
    #[serde(default)]
    pub unit: String,
    pub max: f32,
    /// Where a new piece stands; not named: at `max`.
    #[serde(default)]
    pub starts: Option<f32>,
    /// The holder is told once it falls below this.
    #[serde(default)]
    pub warn_below: Option<f32>,
    #[serde(default)]
    pub at_zero: AtZero,
    /// Numbers of the host this meter moves, by their names: from the first (empty) to the second (full).
    #[serde(default)]
    pub gives: BTreeMap<String, Span>,
}

/// What becomes of a piece whose meter runs out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AtZero {
    /// It stays as it is.
    #[default]
    Stay,
    /// It is no longer worn or held.
    TakeOff,
    /// It is gone.
    UseUp,
}

/// A number at the empty and at the full meter; between them it follows the meter evenly.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span(pub f32, pub f32);

/// What [`change`] did to one piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterChange {
    /// The stack that holds the piece now; `None`: it was used up.
    pub stack: Option<StackId>,
    pub before: f32,
    pub after: f32,
    /// It fell below `warn_below` just now, and is not empty.
    pub warned: bool,
    /// It ran out just now.
    pub emptied: bool,
}

impl MeterData {
    /// # Errors
    /// The field that makes no sense, and why.
    pub fn check(&self) -> Result<(), String> {
        if !(self.max.is_finite() && self.max > 0.0) {
            return Err(format!("max: {} is no size", self.max));
        }
        for (field, value) in [("starts", self.starts), ("warn_below", self.warn_below)] {
            if let Some(v) = value.filter(|v| !(0.0..=self.max).contains(v)) {
                return Err(format!("{field}: {v} is not between 0 and `max` ({})", self.max));
            }
        }
        match self.gives.iter().find(|(_, s)| !(s.0.is_finite() && s.1.is_finite())) {
            Some((name, _)) => Err(format!("gives.{name}: not a number")),
            None => Ok(()),
        }
    }

    /// Where a new piece stands.
    #[must_use]
    pub fn start(&self) -> f32 {
        self.starts.unwrap_or(self.max)
    }

    /// Where a piece with `attrs` stands on this meter, called `name`. What is no number counts as never written.
    #[must_use]
    pub fn read(&self, attrs: &Attrs, name: &str) -> f32 {
        #[allow(clippy::cast_precision_loss, reason = "a meter's size, far below 2^24")]
        let written = match attrs.get(&RecordId::new(name)) {
            Some(AttrValue::Float(v)) if v.is_finite() => Some(*v),
            Some(AttrValue::Int(v)) => Some(*v as f32),
            _ => None,
        };
        written.map_or_else(|| self.start(), |v| v.clamp(0.0, self.max))
    }
}

/// The host's number `number` for a piece with `attrs`: what each of its meters gives, multiplied. `None`: none gives it.
#[must_use]
pub fn number(meters: &BTreeMap<String, MeterData>, attrs: &Attrs, number: &str) -> Option<f32> {
    let given = meters.iter().filter_map(|(name, m)| {
        let Span(empty, full) = m.gives.get(number)?;
        Some(empty + (full - empty) * (m.read(attrs, name) / m.max))
    });
    given.reduce(|a, b| a * b)
}

/// Moves the meter `name` of one piece of `stack` by `by`, never past empty or full. One piece leaves a larger stack for it;
/// one that is again as others are goes back to them, unless it is worn. `None`: it stands where it stood.
///
/// # Errors
/// There is no such stack, or no room for one more.
pub fn change(loadout: &mut Loadout, stack: StackId, name: &str, meter: &MeterData, by: f32) -> Result<Option<MeterChange>, InventoryError> {
    let there = loadout.inventory().get(stack).ok_or(InventoryError::NoStack(stack))?;
    let before = meter.read(&there.attrs, name);
    let to = before + by;
    let after = if to.is_nan() { before } else { to.clamp(0.0, meter.max) };
    if after.to_bits() == before.to_bits() {
        return Ok(None);
    }
    let piece = if there.count > 1 { loadout.split(stack, 1)? } else { stack };
    let written = (after.to_bits() != meter.start().to_bits()).then_some(AttrValue::Float(after));
    let piece = loadout.set_attr(piece, RecordId::new(name), written)?;
    let emptied = after <= 0.0;
    let warned = !emptied && meter.warn_below.is_some_and(|w| before >= w && after < w);
    let mut stack = Some(piece);
    if emptied {
        match meter.at_zero {
            AtZero::Stay => {}
            AtZero::TakeOff => {
                let slot = loadout.equipped().find(|(_, s)| *s == piece).map(|(slot, _)| slot);
                if let Some(slot) = slot {
                    let same = loadout.inventory().get(piece).cloned();
                    loadout.unequip(slot);
                    // Taken off, it may have gone back to others as empty as it is.
                    stack = same.and_then(|s| loadout.inventory().stacks().iter().find(|o| o.id == piece || o.is_same_kind(&s.item, &s.attrs))).map(|s| s.id);
                }
            }
            AtZero::UseUp => {
                loadout.take(piece, 1)?;
                stack = None;
            }
        }
    }
    Ok(Some(MeterChange { stack, before, after, warned, emptied }))
}
