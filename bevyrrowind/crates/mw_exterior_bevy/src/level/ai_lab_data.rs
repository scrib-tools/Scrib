//! A test level's AI data (the AI lab's, the village's) fed into the game's AI indexes (`docs/specs/test-levels.md` "AI lab", slice `AIL-2a2`).
//!
//! A test level has no cell references, so the indexes that anchor on them (schedule posts and owned beds, a
//! town's lamps, the cells' door links) see nothing of it. The lab's data (`mw_ai::lab`, the file
//! `base/ai/labs/<level>.ron`; a mod's copy at its path wins, [`load`]) names level actors by record id and
//! placed things by name; [`feed`] resolves both against the level and inserts through each index's own API:
//! - a schedule: `ScheduleIndex::insert_placed` with the actor's spawn as the post and the named bed;
//! - the lamp round: `LampRounds::insert_placed` with the named lamps' placement ids, town = the level's name;
//! - a door with `to`: `mw_doors_bevy::placed_door_link` (one way) into the door links, arriving at `at`, or
//!   without it at the cell's own entrance (the arrival of the first link already in the list that leads in);
//! - a `locked` door: its placement id into the NPCs' refused doors (`NpcRefusedDoors`);
//! - an area: a place of the level's worldspace ([`areas`], for `LifePlaces`);
//! - an owner: the placed object's id and the owning actor's key (the wiring puts them in `ChangeOwners`).
//!
//! Every name that resolves to nothing, and every insertion an index refuses, is one report line; the rest
//! still lands. Wiring it into the app (resources, when) is the lab module's (`AIL-2b`).

use std::collections::HashSet;

use bevy::math::DVec3;
use mw_ai::LampRounds;
use mw_ai::lab::{AiLabData, AiLabDataError, LabDoorTarget, vfs_path};
use mw_ai::schedules::{QuestSafety, ScheduleIndex};
use sf_ai::ActorKey;
use sf_ai::place::Area;
use sf_calendar::CalendarView;
use sf_coords::{WorldPos, WorldTransform};
use sf_level::Level;
use sf_records::{RecordDb, RecordId};
use sf_world::{DoorLink, Location, PlacementId, WorldspaceId};
use tes3::esp::Npc;

use super::actors::{ActorSetup, placed_id, placed_transform};

/// The lab data of `level`: a mod's file at its path if the VFS has one, else the shipped one; `None`: it has none.
pub fn load(vfs: &sf_vfs::Vfs, level: &str) -> Result<Option<AiLabData>, String> {
    use std::io::ErrorKind::NotFound;
    let file = vfs_path(level);
    let path = sf_vfs::VfsPath::new(&file).map_err(|e| format!("{file}: {e}"))?;
    match vfs.read(&path) {
        Ok(bytes) => {
            let text = String::from_utf8(bytes).map_err(|e| format!("{file}: {e}"))?;
            AiLabData::parse(&text).map(Some).map_err(|e| format!("{file}: {e}"))
        }
        Err(e) if e.kind() == NotFound => match AiLabData::builtin(level) {
            Ok(data) => Ok(Some(data)),
            Err(AiLabDataError::Read(e)) if e.kind() == NotFound => Ok(None),
            Err(e) => Err(format!("builtin {e}")),
        },
        Err(e) => Err(format!("{file}: {e}")),
    }
}

/// The places of `level` in `worldspace`.
pub fn areas<'a>(data: &'a AiLabData, level: &'a str, worldspace: &'a WorldspaceId) -> impl Iterator<Item = Area> + 'a {
    data.areas.iter().map(move |a| {
        let [x, y, z] = a.at.map(f64::from);
        Area {
            id: RecordId::new(&format!("level.{level}.{}", a.name)),
            kind: RecordId::new(&a.kind),
            at: Location::new(worldspace.clone(), WorldPos::from_f64(DVec3::new(x, y, z))),
            reach_m: a.reach_m,
        }
    })
}

/// What the feed reads.
pub struct LabCx<'a> {
    pub level: &'a Level,
    pub worldspace: &'a WorldspaceId,
    /// The level's actors (`actors::resolve`).
    pub actors: &'a [ActorSetup],
    pub db: &'a RecordDb,
    pub cal: &'a CalendarView,
    pub safety: &'a QuestSafety,
}

/// The indexes the feed inserts into.
pub struct LabIndexes<'a> {
    pub schedules: &'a mut ScheduleIndex,
    pub rounds: &'a mut LampRounds,
    /// `DoorLinks`' list.
    pub links: &'a mut Vec<DoorLink>,
    /// `NpcRefusedDoors`' set.
    pub refused: &'a mut HashSet<PlacementId>,
    /// Owned placed objects and their owners (for `ChangeOwners`).
    pub owned: &'a mut Vec<(PlacementId, ActorKey)>,
}

/// Feeds `data` into `out` (module docs); returns the report lines.
pub fn feed(data: &AiLabData, cx: &LabCx, out: &mut LabIndexes) -> Vec<String> {
    let mut report = feed_schedules(data, cx, out.schedules);
    if let Some(round) = &data.lamp_round {
        match actor(cx, &round.lamplighter) {
            Ok((setup, npc)) => {
                let mut lamps = Vec::new();
                for name in &round.lamps {
                    match placed(cx, name) {
                        Ok((id, _)) => lamps.push(id),
                        Err(line) => report.push(format!("lamp round: {line}")),
                    }
                }
                if let Err(why) = out.rounds.insert_placed(&cx.level.name, npc, key(setup), lamps) {
                    report.push(format!("lamp round of {}: {why:?}", round.lamplighter));
                }
            }
            Err(line) => report.push(format!("lamp round: {line}")),
        }
    }
    for d in &data.doors {
        let (id, pose) = match placed(cx, &d.placed) {
            Ok(found) => found,
            Err(line) => {
                report.push(format!("door: {line}"));
                continue;
            }
        };
        if d.locked {
            out.refused.insert(id);
        }
        if let Some(to) = &d.to {
            match door_link(cx.worldspace, id, pose, to, out.links) {
                Some(link) => out.links.push(link),
                None => report.push(format!("door {}: no door leads into {:?}; give `at`", d.placed, to.cell)),
            }
        }
    }
    for o in &data.owners {
        match (placed(cx, &o.placed), actor(cx, &o.actor)) {
            (Ok((id, _)), Ok((setup, _))) => out.owned.push((id, key(setup))),
            (Err(line), _) | (_, Err(line)) => report.push(format!("owner: {line}")),
        }
    }
    report
}

/// The schedules part of [`feed`] alone: what a live reload re-runs over a rebuilt index (AIX-3).
pub fn feed_schedules(data: &AiLabData, cx: &LabCx, schedules: &mut ScheduleIndex) -> Vec<String> {
    let mut report = Vec::new();
    for s in &data.schedules {
        if let Err(line) = schedule(cx, schedules, &s.actor, &s.pattern, s.bed.as_deref()) {
            report.push(format!("schedule {} on {}: {line}", s.actor, s.pattern));
        }
    }
    report
}

fn key(setup: &ActorSetup) -> ActorKey {
    ActorKey(setup.placement.0)
}

/// The one level NPC whose record is `id`, and its record.
fn actor<'a>(cx: &LabCx<'a>, id: &str) -> Result<(&'a ActorSetup, &'a Npc), String> {
    let mut found = cx.actors.iter().filter(|a| a.def.id.eq_ignore_ascii_case(id));
    let setup = found.next().ok_or_else(|| format!("no level actor {id:?}"))?;
    if found.next().is_some() {
        return Err(format!("two level actors are {id:?}: give each a record of its own"));
    }
    let npc = cx.db.get::<Npc>(&RecordId::new(&setup.def.id)).ok_or_else(|| format!("{id:?} is no NPC"))?;
    Ok((setup, npc))
}

/// A named `placed` entry's placement id and pose.
fn placed(cx: &LabCx, name: &str) -> Result<(PlacementId, WorldTransform), String> {
    let (i, def) = cx.level.placed_named(name).ok_or_else(|| format!("no placed {name:?}"))?;
    Ok((placed_id(&cx.level.name, i), placed_transform(def)))
}

fn schedule(cx: &LabCx, index: &mut ScheduleIndex, id: &str, pattern: &str, bed: Option<&str>) -> Result<(), String> {
    let (setup, npc) = actor(cx, id)?;
    let spawn = cx.level.spawn(&setup.def.spawn).ok_or_else(|| format!("no spawn {:?}", setup.def.spawn))?;
    let post = Location::new(cx.worldspace.clone(), WorldPos::from_f64(spawn.at.as_dvec3()));
    let bed = bed.map(|name| placed(cx, name).map(|(_, pose)| Location::new(cx.worldspace.clone(), pose.pos))).transpose()?;
    index
        .insert_placed(cx.db, cx.cal, cx.safety, key(setup), npc, &RecordId::new(pattern), &post, bed.as_ref())
        .map_err(|why| format!("{why:?}"))
}

/// The one-way link from the door at `pose` into `to`'s cell; `None` when `to` gives no `at` and no link in
/// `links` leads into that cell.
fn door_link(
    lab: &WorldspaceId,
    door: PlacementId,
    pose: WorldTransform,
    to: &LabDoorTarget,
    links: &[DoorLink],
) -> Option<DoorLink> {
    let into = mw_world::ids::interior(&to.cell);
    if let Some([x, y, z]) = to.at {
        let at = Location::new(into, WorldPos::from_f64(DVec3::new(f64::from(x), f64::from(y), f64::from(z))));
        return Some(mw_doors_bevy::placed_door_link(lab.clone(), door, pose, &at, to.yaw));
    }
    let arrival = entrance(links, &into)?;
    let mut link = mw_doors_bevy::placed_door_link(lab.clone(), door, pose, &Location::new(into, arrival.pos), 0.0);
    link.b.frame = arrival;
    link.b.arrival = arrival;
    Some(link)
}

/// Where the first link in `links` that leads into `into` from elsewhere lands.
fn entrance(links: &[DoorLink], into: &WorldspaceId) -> Option<WorldTransform> {
    links.iter().find_map(|l| {
        if l.b.worldspace == *into && l.a.worldspace != *into {
            Some(l.b.arrival)
        } else if l.two_way && l.a.worldspace == *into && l.b.worldspace != *into {
            Some(l.a.arrival)
        } else {
            None
        }
    })
}

#[cfg(test)]
#[path = "ai_lab_data_tests.rs"]
mod tests;
