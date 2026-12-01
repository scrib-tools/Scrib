//! The AI lab (`view level:ai-lab`, scene `level-ai`; `docs/specs/test-levels.md` "AI lab"): six stations and five
//! NPCs from real records that the game's own AI drives. A test level has no cell references, so the game's AI
//! indexes built from the record db see nothing of it; [`wire`] adds the lab's share at app build, once every
//! index exists (after `mw_doors_bevy::add`):
//! - the lab data (`ai_lab_data::load`, `data/ai/labs/ai-lab.ron`) fed (`ai_lab_data::feed`) into the schedule
//!   index inside `ai_schedules::ScheduleSwitch` (read by `AiSchedules` when the switch syncs), the world's
//!   `DoorLinks` (the load door, one way; its arrival is the Eight Plates' own entrance, so the world's links
//!   come first) and `NpcRefusedDoors` (the locked door);
//! - free time (`ai_ambient::AmbientBuild`, rebuilt into `AiAmbient`): the lab round, and as shelterers every
//!   `ai` NPC that `mw_ai::shelter_veto` lets shelter (the same rule as the town index);
//! - the lab's worldspace counts as outdoors for shelter (`AmbientShelters::also_outdoors`).
//!
//! Every report line is a warning; the parts that resolve still land. Controls: the scene kit
//! (`levels/ai-lab.kit.ron`; the buttons' actions are AIL-2b2).

use std::sync::Arc;

use bevy::prelude::*;
use mw_ai::LampRounds;
use mw_ai::schedules::QuestSafety;
use mw_walkers_bevy::ambient::AmbientShelters;
use mw_walkers_bevy::door_pass::NpcRefusedDoors;
use sf_ai::ActorKey;
use sf_level::Level;
use sf_records::{RecordDb, RecordId};
use sf_world::WorldspaceId;
use sf_world_bevy::DoorLinks;
use tes3::esp::Npc;

use super::actors::ActorSetup;
use super::ai_lab_data::{LabCx, LabIndexes, feed, load};
use super::LevelSetup;
use crate::ai_ambient::AmbientBuild;
use crate::ai_schedules::ScheduleSwitch;

/// The level's name.
pub const LEVEL: &str = "ai-lab";

/// What [`wire`] needs of the level setup (taken before `level::add` consumes it).
#[derive(Clone)]
pub struct LabParts {
    pub level: Arc<Level>,
    pub worldspace: WorldspaceId,
    pub actors: Arc<[ActorSetup]>,
}

impl LabParts {
    /// The parts, when `setup` is the AI lab.
    #[must_use]
    pub fn of(setup: &LevelSetup) -> Option<Self> {
        (setup.level.name == LEVEL).then(|| Self {
            level: setup.level.clone(),
            worldspace: setup.worldspace.clone(),
            actors: setup.actors.clone(),
        })
    }
}

/// Adds the lab's schedules, round, shelterers, doors and outdoors to the game's AI (module docs); returns the
/// report lines (each also a warning). Without the AI (no schedule switch: `--off actors` or `walkers`) it adds
/// nothing and says so.
pub fn wire(world: &mut World, db: &RecordDb, vfs: &sf_vfs::Vfs, lab: &LabParts) -> Vec<String> {
    let Some(cal) = world.get_resource::<ScheduleSwitch>().map(|s| s.cal.clone()) else {
        let line = "no AI in this run (actors or walkers off): the lab's NPCs keep no hours".to_owned();
        warn!("ai lab: {line}");
        return vec![line];
    };
    let data = match load(vfs) {
        Ok(data) => data,
        Err(e) => {
            warn!("ai lab: {e}");
            return vec![e];
        }
    };
    let safety = QuestSafety::build(db);
    let mut schedules = std::mem::take(&mut world.resource_mut::<ScheduleSwitch>().rules.index);
    let mut rounds = LampRounds::default();
    let mut links = world.remove_resource::<DoorLinks>().unwrap_or_default();
    let mut refused = world.remove_resource::<NpcRefusedDoors>().unwrap_or_default();
    let cx = LabCx { level: &lab.level, worldspace: &lab.worldspace, actors: &lab.actors, db, cal: &cal, safety: &safety };
    let mut out = LabIndexes { schedules: &mut schedules, rounds: &mut rounds, links: &mut links.0, refused: &mut refused.0 };
    let report = feed(&data, &cx, &mut out);
    world.resource_mut::<ScheduleSwitch>().rules.index = schedules;
    world.insert_resource(links);
    world.insert_resource(refused);

    let shelterers: Vec<ActorKey> = lab
        .actors
        .iter()
        .filter(|a| a.def.ai)
        .filter(|a| db.get::<Npc>(&RecordId::new(&a.def.id)).is_some_and(|npc| mw_ai::shelter_veto(npc).is_none()))
        .map(|a| ActorKey(a.placement.0))
        .collect();
    if let Some(mut build) = world.get_resource::<AmbientBuild>().cloned() {
        build.shelterers.extend(shelterers.iter().copied());
        build.rounds.extend(rounds.rounds.into_iter().map(|r| (r.lamplighter, r.lamps)));
        world.insert_resource(build.ambient());
        world.insert_resource(build);
    }
    if let Some(mut shelters) = world.get_resource_mut::<AmbientShelters>() {
        shelters.also_outdoors.insert(lab.worldspace.clone());
    }
    info!("ai lab: {} scheduled, {} shelterers, {} report lines", data.schedules.len(), shelterers.len(), report.len());
    for line in &report {
        warn!("ai lab: {line}");
    }
    report
}

#[cfg(test)]
#[path = "ai_lab_tests.rs"]
mod tests;
