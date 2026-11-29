//! The towns' dusk lamp rounds (`superfargoth/docs/specs/ai-freetime.md` section 5, slice
//! `AI27f`): which NPC lights which street lamps, as data (`bevyrrowind/data/ai/lamp_rounds.ron`),
//! resolved against the record content at load into what
//! [`MorrowindAmbientRules::with_round`](crate::MorrowindAmbientRules::with_round) takes.
//!
//! - **Town**: the exterior cells whose name is the entry's `town` (ASCII case-insensitive).
//! - **Lamps**: every non-deleted placement in those cells whose base is a `LIGH` record listed in
//!   `lamps`, by placement id (the interaction shell's light key). Whether a lamp can be relit is
//!   the shell's (only fire lights are registered); the round skips an unregistered one at dusk.
//! - **Lamplighter**: the lowest placement id of the `lamplighter` NPC record in those cells (its
//!   actor key, as [`AmbientIndex`](crate::AmbientIndex) keys shelterers). Refused when it would
//!   not walk the streets or must keep its post ([`shelter_veto`]: no wander, essential, scripted,
//!   guard, travel service) or offers any service (a shop or trainer stays at work).
//!
//! A refused or unresolved town gets no round ([`RoundSkip`] says why); the others are unaffected.

use std::collections::BTreeSet;

use serde::Deserialize;
use sf_ai::ActorKey;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::PlacementId;
use tes3::esp::{Cell, Light, Npc};

use crate::ambient::{NoShelter, shelter_veto};

/// The shipped `bevyrrowind/data/ai/lamp_rounds.ron`.
pub const BUILTIN: &str = include_str!("../../../data/ai/lamp_rounds.ron");

/// One town's entry (module docs).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TownRound {
    /// The exterior cells' name.
    pub town: String,
    /// The lamplighter's NPC record id.
    pub lamplighter: String,
    /// The street lamps' light record ids.
    pub lamps: Vec<String>,
}

/// The data file: one entry per town.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LampRoundsData {
    pub towns: Vec<TownRound>,
}

/// The data file does not parse.
#[derive(Debug, thiserror::Error)]
#[error("lamp rounds: {0}")]
pub struct LampRoundsError(#[from] ron::error::SpannedError);

/// Why a town gets no round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundSkip {
    /// No exterior cell has the town's name.
    NoTown,
    /// The lamplighter record is not an NPC placed in the town's exterior cells.
    NoLamplighter,
    /// The lamplighter keeps its post or routine ([`shelter_veto`]).
    Barred(NoShelter),
    /// The lamplighter offers a service.
    Services,
    /// No listed lamp is placed in the town.
    NoLamps,
}

/// A town's resolved round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedRound {
    pub town: String,
    pub lamplighter: ActorKey,
    /// Sorted by placement id (the round orders itself from where the lamplighter stands).
    pub lamps: Vec<PlacementId>,
}

/// Every town's outcome, in the file's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LampRounds {
    pub rounds: Vec<ResolvedRound>,
    pub skipped: Vec<(String, RoundSkip)>,
}

impl LampRoundsData {
    /// Parses `text` (unknown fields are errors).
    pub fn parse(text: &str) -> Result<Self, LampRoundsError> {
        Ok(ron::from_str(text)?)
    }

    /// The shipped data ([`BUILTIN`]).
    pub fn builtin() -> Result<Self, LampRoundsError> {
        Self::parse(BUILTIN)
    }

    /// Each town against `db` (module docs).
    pub fn resolve(&self, db: &RecordDb) -> LampRounds {
        let mut out = LampRounds::default();
        for town in &self.towns {
            match resolve_town(db, town) {
                Ok(round) => out.rounds.push(round),
                Err(why) => out.skipped.push((town.town.clone(), why)),
            }
        }
        out
    }
}

fn resolve_town(db: &RecordDb, town: &TownRound) -> Result<ResolvedRound, RoundSkip> {
    let mut cells = db.iter::<Cell>().filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case(&town.town)).peekable();
    if cells.peek().is_none() {
        return Err(RoundSkip::NoTown);
    }
    let listed = |id: &str| town.lamps.iter().any(|l| l.eq_ignore_ascii_case(id));
    let mut lamps = BTreeSet::new();
    let mut lighter: Option<(PlacementId, &Npc)> = None;
    for (_, cell) in cells {
        for (&(source, refr_index), reference) in &cell.references {
            if reference.deleted == Some(true) {
                continue;
            }
            let id = RecordId::new(&reference.id);
            let placement = || mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index);
            if listed(&reference.id) && db.get::<Light>(&id).is_some() {
                lamps.insert(placement());
            } else if reference.id.eq_ignore_ascii_case(&town.lamplighter)
                && let Some(npc) = db.get::<Npc>(&id)
            {
                let p = placement();
                if lighter.is_none_or(|(q, _)| p < q) {
                    lighter = Some((p, npc));
                }
            }
        }
    }
    let (placement, npc) = lighter.ok_or(RoundSkip::NoLamplighter)?;
    if let Some(why) = shelter_veto(npc) {
        return Err(RoundSkip::Barred(why));
    }
    if !npc.ai_data.services.is_empty() {
        return Err(RoundSkip::Services);
    }
    if lamps.is_empty() {
        return Err(RoundSkip::NoLamps);
    }
    Ok(ResolvedRound { town: town.town.clone(), lamplighter: ActorKey(placement.0), lamps: lamps.into_iter().collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_data_parses_and_typos_are_errors() {
        let data = LampRoundsData::builtin().expect("builtin");
        assert_eq!(data.towns.len(), 1);
        assert_eq!(data.towns[0].town, "Seyda Neen");
        assert!(LampRoundsData::parse("(towns: [(town: \"x\", lamplighter: \"y\", lamp: [])])").is_err());
    }
}
