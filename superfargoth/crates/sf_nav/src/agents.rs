//! Which walking agents a game has, as records (nav.md "Data model"): one [`KIND`] record is one navmesh per worldspace.
//! The bake builds a tile set for each, the runtime streams each. A record's id is the agent's name; its `class` is the
//! number its tiles are stored under, so changing it (or any other field) re-bakes that agent and no other.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::{AgentClass, AgentClassId, BuildConfig, LinkRules, MAX_CLASSES};

/// `sf_records` kind of the walking agents ([`AgentDef`]).
pub const KIND: &str = "sf.nav.agent";

/// Registers [`KIND`]. Call before loading mods.
///
/// # Errors
/// The kind is already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<AgentDef>(KIND)
}

/// One walking agent as a file writes it, lengths in meters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentDef {
    /// The agent's number, `0..`[`MAX_CLASSES`], its own.
    pub class: u8,
    /// Walls are kept this far away.
    pub radius: f32,
    /// Clearance it needs.
    pub height: f32,
    /// Highest step it takes.
    pub max_climb: f32,
    /// Steepest slope it walks, degrees; without it, the game's mover's.
    #[serde(default)]
    pub max_slope_deg: Option<f32>,
    /// Whether it may cross water.
    #[serde(default)]
    pub can_swim: bool,
    /// Whether it has the moves for links (mantle, vault, drop, jump), so the bake looks for them.
    #[serde(default)]
    pub links: bool,
    /// Voxel size on XZ (about half the radius).
    pub cell_size: f32,
    /// Voxel size on Y.
    pub cell_height: f32,
    /// Voxels per tile side.
    pub tile_cells: u16,
    /// The walked surface's height is measured every so many meters, not under `cell_size`.
    pub detail_spacing: f32,
    /// How far that height may be off the ground there: more is a cheaper, coarser tile.
    pub detail_error: f32,
}

/// A usable agent.
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    /// The record's id.
    pub name: String,
    /// What its tiles are built with, no links yet.
    pub build: BuildConfig,
    /// [`AgentDef::links`].
    pub links: bool,
}

/// What [`agents`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agents {
    /// Sorted by class number.
    pub list: Vec<Agent>,
    /// Records left out, and why.
    pub refused: Vec<(RecordId, String)>,
}

/// The agents of the loaded records; `default_slope_deg` for those that name no slope. A record that can't be built with
/// is refused, and so is one whose class number an earlier record has; the rest stand.
pub fn agents(db: &RecordDb, default_slope_deg: f32) -> Agents {
    let mut out = Agents::default();
    for (id, def) in db.iter::<AgentDef>() {
        match agent(id, def, default_slope_deg, &out.list) {
            Ok(a) => out.list.push(a),
            Err(why) => out.refused.push((id.clone(), why)),
        }
    }
    out.list.sort_by_key(|a| a.build.class.id);
    out
}

fn agent(id: &RecordId, def: &AgentDef, default_slope_deg: f32, taken: &[Agent]) -> Result<Agent, String> {
    if usize::from(def.class) >= MAX_CLASSES {
        return Err(format!("class {} is outside 0..{MAX_CLASSES}", def.class));
    }
    let class = AgentClassId(def.class);
    let build = BuildConfig {
        class: AgentClass {
            id: class,
            radius: def.radius,
            height: def.height,
            max_climb: def.max_climb,
            max_slope_deg: def.max_slope_deg.unwrap_or(default_slope_deg),
            can_swim: def.can_swim,
            links: LinkRules::NONE,
        },
        cell_size: def.cell_size,
        cell_height: def.cell_height,
        tile_cells: def.tile_cells,
        detail_spacing: def.detail_spacing,
        detail_error: def.detail_error,
    };
    build.validate().map_err(|e| e.to_string())?;
    if let Some(first) = taken.iter().find(|a| a.build.class.id == class) {
        return Err(format!("class {} is already {:?}'s: give it a number of its own", def.class, first.name));
    }
    Ok(Agent { name: id.as_str().to_owned(), build, links: def.links })
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordFormat, apply_record_file};

    use super::*;

    fn db(text: &str) -> (RecordDb, Vec<String>) {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let source = db.add_source("made up", &[]);
        let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        (db, outcome.errors.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn a_record_is_an_agent_and_bad_ones_are_refused_by_name() {
        let (db, errors) = db(r#"[
            define(kind: "sf.nav.agent", id: "wide", value: (class: 3, radius: 1.0, height: 3.0, max_climb: 0.6, max_slope_deg: 30.0,
                cell_size: 0.5, cell_height: 0.2, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "endless", value: (class: 1, radius: inf, height: 1.0, max_climb: 0.2, cell_size: 0.2,
                cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "small", value: (class: 1, radius: 0.2, height: 0.5, max_climb: 0.2, can_swim: true,
                links: true, cell_size: 0.1, cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "late", value: (class: 3, radius: 0.2, height: 0.5, max_climb: 0.2, cell_size: 0.1,
                cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "many", value: (class: 8, radius: 0.2, height: 0.5, max_climb: 0.2, cell_size: 0.1,
                cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "fine", value: (class: 5, radius: 0.2, height: 0.5, max_climb: 0.2, cell_size: 0.1,
                cell_height: 0.1, tile_cells: 64, detail_spacing: 0.05, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "typo", value: (class: 4, radius: 0.2, hight: 0.5, max_climb: 0.2, cell_size: 0.1,
                cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
        ]"#);
        assert!(matches!(&errors[..], [e] if e.contains("typo") && e.contains("hight")), "{errors:?}");
        let found = agents(&db, 40.0);
        let list: Vec<_> = found
            .list
            .iter()
            .map(|a| (a.name.as_str(), a.build.class.id.0, a.build.class.max_slope_deg, a.build.class.can_swim, a.links))
            .collect();
        assert_eq!(list, [("small", 1, 40.0, true, true), ("wide", 3, 30.0, false, false)]);
        let refused: Vec<_> = found.refused.iter().map(|(id, why)| (id.as_str(), why.as_str())).collect();
        assert!(
            matches!(&refused[..], [("endless", a), ("late", b), ("many", c), ("fine", d)]
                if a.contains("radius") && b.contains("wide") && c.contains("0..8") && d.contains("every 0.05 m")),
            "{refused:?}"
        );
    }

    #[test]
    fn no_records_or_no_kind_is_no_agents() {
        assert_eq!(agents(&RecordDb::new(), 40.0), Agents::default());
        assert_eq!(agents(&db("[]").0, 40.0), Agents::default());
    }
}
