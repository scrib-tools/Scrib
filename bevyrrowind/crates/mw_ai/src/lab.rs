//! The AI side of a test level (`bevyrrowind/base/ai/labs/<level>.ron`: the AI lab's, the village's;
//! `bevyrrowind/docs/specs/test-levels.md` "AI lab", "Village"): which level actor runs which day pattern and sleeps in which placed bed, who lights which
//! placed lamps, where the lab's placed doors lead, which places there are, and the kit's hours and day speeds. Names only: the level module
//! (`mw_exterior_bevy::level::ai_lab_data`) resolves actor record ids and placed names against the level and feeds
//! the indexes through their insertion APIs ([`ScheduleIndex::insert_placed`](crate::ScheduleIndex),
//! [`LampRounds::insert_placed`](crate::LampRounds)). Unknown fields are parse errors, so a typo in the file never
//! passes silently.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The VFS path of the file of `level` (in the base folder; a mod's file at this path replaces it).
#[must_use]
pub fn vfs_path(level: &str) -> String {
    format!("ai/labs/{level}.ron")
}

/// One scheduled level actor.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabSchedule {
    /// The level actor's NPC record id (unique among the level's actors).
    pub actor: String,
    /// An `sf.ai.schedule` record id (`mw.shop`, `mw.commoner`); its post is the actor's spawn.
    pub pattern: String,
    /// The placed bed's name (`sf_level::Placed::name`), for the pattern's bed window.
    #[serde(default)]
    pub bed: Option<String>,
}

/// The lab's dusk lamp round.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabRound {
    /// The lamplighter's NPC record id (a level actor).
    pub lamplighter: String,
    /// The placed lamps' names, in round order.
    pub lamps: Vec<String>,
}

/// Where a placed door leads: an interior cell, arriving at `at` (metres, world frame, y up) facing `yaw` (degrees,
/// engine yaw: 0 faces -z), or without `at` at the cell's own entrance (the arrival of the first world door link
/// into it).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabDoorTarget {
    pub cell: String,
    #[serde(default)]
    pub at: Option<[f32; 3]>,
    #[serde(default)]
    pub yaw: f32,
}

/// One placed door's role.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabDoor {
    /// The placed door's name.
    pub placed: String,
    /// A one-way link out of the lab; none keeps it a plain swing door.
    #[serde(default)]
    pub to: Option<LabDoorTarget>,
    /// NPCs refuse it (the player can still open it: level placements carry no lock).
    #[serde(default)]
    pub locked: bool,
}

/// A placed object a level NPC owns (a test level has no CELL ref owners): the reactions' owner relation and
/// loitering (`AI28c`) read it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabOwner {
    /// The placed object's name.
    pub placed: String,
    /// The owning level actor's NPC record id.
    pub actor: String,
}

/// A place of the level (`sf_ai::place::Area`): what its kind offers (`sf.ai.place`) is done here.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabArea {
    /// Unique among the level's areas.
    pub name: String,
    /// The `sf.ai.place` record.
    pub kind: String,
    /// Its middle, metres (the level's frame).
    pub at: [f32; 3],
    pub reach_m: f32,
}

/// The day as the scene kit's `day.*` actions set it (`mw_exterior_bevy::level::day`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabDay {
    /// The clock speeds of the `day.speed` choice, in its options' order (game seconds a second).
    pub speeds: Vec<f32>,
    /// The hour the action `day.<name>` goes to, by name.
    pub hours: BTreeMap<String, u64>,
}

/// The whole file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiLabData {
    /// How many game minutes before an NPC's next schedule edge the lab's "next edge" key lands.
    pub edge_lead_min: u32,
    /// How far around the selected NPC the lab's "sit" key looks for a free seat, metres; none = the game's
    /// `mw.ai.use_radius_m` (a room). The lab's posts stand tens of metres from its seats.
    #[serde(default)]
    pub sit_radius_m: Option<f32>,
    #[serde(default)]
    pub schedules: Vec<LabSchedule>,
    #[serde(default)]
    pub lamp_round: Option<LabRound>,
    #[serde(default)]
    pub doors: Vec<LabDoor>,
    #[serde(default)]
    pub owners: Vec<LabOwner>,
    #[serde(default)]
    pub areas: Vec<LabArea>,
    #[serde(default)]
    pub day: LabDay,
}

/// The lab data does not read or parse.
#[derive(Debug, thiserror::Error)]
pub enum AiLabDataError {
    #[error("ai lab data: {0}")]
    Read(#[from] std::io::Error),
    #[error("ai lab data: {0}")]
    Parse(#[from] ron::error::SpannedError),
}

impl AiLabData {
    /// Parses `text` (unknown fields are errors).
    pub fn parse(text: &str) -> Result<Self, AiLabDataError> {
        Ok(ron::from_str(text)?)
    }

    /// The shipped data of `level` (no VFS: tests, viewers).
    pub fn builtin(level: &str) -> Result<Self, AiLabDataError> {
        Self::parse(&mw_base::GAME.read(&vfs_path(level))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_lab_data_parses_and_typos_are_errors() {
        let data = AiLabData::builtin("ai-lab").expect("builtin");
        assert_eq!(data.edge_lead_min, 2);
        assert_eq!(data.sit_radius_m, Some(70.0));
        let scheduled: Vec<_> = data.schedules.iter().map(|s| (s.actor.as_str(), s.pattern.as_str())).collect();
        assert_eq!(
            scheduled,
            [("clagius clanler", "mw.shop"), ("dralcea arethi", "mw.commoner"), ("dralosa athren", "mw.commoner")]
        );
        assert!(data.schedules.iter().all(|s| s.bed.is_some()));
        let round = data.lamp_round.as_ref().expect("round");
        assert_eq!((round.lamplighter.as_str(), round.lamps.len()), ("eldafire", 6));
        let doors: Vec<_> = data.doors.iter().map(|d| (d.placed.as_str(), d.to.as_ref().map(|t| t.cell.as_str()), d.locked)).collect();
        assert_eq!(doors, [("locked door", None, true), ("load door", Some("Balmora, Eight Plates"), false)]);
        let owners: Vec<_> = data.owners.iter().map(|o| (o.placed.as_str(), o.actor.as_str())).collect();
        assert_eq!(owners, [("bed house 1", "clagius clanler")]);

        let typo = "(edge_lead_min: 2, schedules: [(actor: \"a\", patern: \"mw.shop\")])";
        assert!(AiLabData::parse(typo).unwrap_err().to_string().contains("patern"));
        assert!(AiLabData::parse("(schedules: [])").is_err(), "edge_lead_min is required");
    }
}
