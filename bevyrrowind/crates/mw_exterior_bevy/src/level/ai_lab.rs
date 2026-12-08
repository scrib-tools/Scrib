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
//! Every other level with a file `ai/labs/<level>.ron` is wired the same way (the village, `levels/village.ron`): its NPCs'
//! schedules, its places ([`LifePlaces`]) and its hours and day speeds (`level::day`). The kit below is the AI lab's own.
//!
//! Every report line is a warning; the parts that resolve still land.
//!
//! Controls: the scene kit (`levels/ai-lab.kit.ron`), whose actions [`add`] registers; each returns the
//! confirmation the kit's toast shows ("Controls" in the spec):
//! - `select` picks the cast member whose body projects nearest the screen centre (`sf_ai_bevy::labels::pick_actor`),
//!   `prev` / `next` cycle the cast; the pick is `AiSelected` (the labels' highlight, the verbs' actor);
//! - `dawn` / `noon` / `dusk` / `night` skip the clock forward to the next 06:00 / 12:00 / 19:00 / 23:00 and record
//!   the span in `AiTimeSkips` (the tier-0 fast-forward places the NPCs, `MA7b`), as the game's services do; `edge`
//!   skips to `edge_lead_min` (lab data) before the selected NPC's next schedule edge, else the cast's first;
//! - `storm` forces an Ashstorm on every climate (`weather::force_live`, the C key's path) or back to Clear;
//! - `door` sends the selected NPC through the load door (`send_to`), `sit` to a free seat (`use_near` within
//!   the lab data's `sit_radius_m`, else `mw.ai.use_radius_m`).

use std::sync::Arc;

use bevy::prelude::*;
use mw_ai::LampRounds;
use mw_ai::schedules::QuestSafety;
use mw_walkers_bevy::ambient::AmbientShelters;
use mw_walkers_bevy::doing::LifePlaces;
use mw_walkers_bevy::door_pass::NpcRefusedDoors;
use mw_weather::WeatherType;
use sf_ai::ActorKey;
use sf_ai_bevy::{AiActor, AiSchedules, AiSelected, AiTimeSkips};
use sf_interaction_bevy::sf_interaction::ChangeOwner;
use sf_interaction_bevy::{ChangeOwners, ChangeOwnership};
use sf_level::Level;
use sf_records::{RecordDb, RecordId};
use sf_scenekit_bevy::KitAppExt;
use sf_sky_bevy::sf_ids::GameInstant;
use sf_sky_bevy::sf_ids::clock::{MS_PER_HOUR, MS_PER_MINUTE};
use sf_sky_bevy::{GameClock, SkyConfig};
use sf_weather_bevy::{WeatherRecords, WorldWeather, WorldWeatherMap};
use sf_world::WorldspaceId;
use sf_world_bevy::DoorLinks;
use tes3::esp::Npc;

use super::actors::ActorSetup;
use super::ai_lab_data::{LabCx, LabIndexes, areas, feed, feed_schedules, load};
use super::LevelSetup;
use crate::ai_ambient::AmbientBuild;
use crate::ai_schedules::{IndexExtender, ScheduleSwitch};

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
    /// The parts, when the game's AI drives somebody in `setup`.
    #[must_use]
    pub fn of(setup: &LevelSetup) -> Option<Self> {
        setup.level.actors.iter().any(|a| a.ai).then(|| Self {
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
    let data = match load(vfs, &lab.level.name) {
        Ok(Some(data)) => data,
        Ok(None) => return Vec::new(),
        Err(e) => {
            warn!("ai lab: {e}");
            return vec![e];
        }
    };
    let Some(cal) = world.get_resource::<ScheduleSwitch>().map(|s| s.cal.clone()) else {
        let line = "no AI in this run (actors or walkers off): the lab's NPCs keep no hours".to_owned();
        warn!("ai lab: {line}");
        return vec![line];
    };
    world.insert_resource(super::day::Day(data.day.clone()));
    {
        let mut state = world.get_resource_or_init::<AiLab>();
        state.edge_lead_min = data.edge_lead_min;
        state.sit_radius_m = data.sit_radius_m;
        state.load_cell = data.doors.iter().find_map(|d| d.to.as_ref()).map(|t| t.cell.clone());
    }
    let safety = QuestSafety::build(db);
    let mut schedules = world.resource_mut::<ScheduleSwitch>().take_index();
    let mut rounds = LampRounds::default();
    let mut links = world.remove_resource::<DoorLinks>().unwrap_or_default();
    let mut refused = world.remove_resource::<NpcRefusedDoors>().unwrap_or_default();
    let cx = LabCx { level: &lab.level, worldspace: &lab.worldspace, actors: &lab.actors, db, cal: &cal, safety: &safety };
    let mut owned = Vec::new();
    let mut out =
        LabIndexes { schedules: &mut schedules, rounds: &mut rounds, links: &mut links.0, refused: &mut refused.0, owned: &mut owned };
    let mut report = feed(&data, &cx, &mut out);
    {
        let mut owners = world.get_resource_or_init::<ChangeOwners>();
        for (placement, owner) in owned {
            owners.insert(placement, ChangeOwnership { owner: Some(ChangeOwner::Actor(owner)), home: None });
        }
    }
    world.resource_mut::<ScheduleSwitch>().set_index(schedules);
    // A live reload (AIX-3) rebuilds the index from the records: the lab's NPCs are fed again over it.
    let (again, parts) = (data.clone(), lab.clone());
    world.resource_mut::<ScheduleSwitch>().extenders.push(IndexExtender(Arc::new(move |db, cal, index| {
        let safety = QuestSafety::build(db);
        let cx = LabCx { level: &parts.level, worldspace: &parts.worldspace, actors: &parts.actors, db, cal, safety: &safety };
        feed_schedules(&again, &cx, index)
    })));
    world.insert_resource(links);
    world.insert_resource(refused);

    if !data.areas.is_empty() {
        match world.get_resource_mut::<LifePlaces>() {
            Some(mut places) => areas(&data, &lab.level.name, &lab.worldspace).for_each(|a| places.areas.insert(a)),
            None => report.push("no places in this run: the level's areas offer nothing".to_owned()),
        }
    }

    let shelterers: Vec<ActorKey> = lab
        .actors
        .iter()
        .filter(|a| a.def.ai)
        .filter(|a| db.get::<Npc>(&RecordId::new(&a.def.id)).is_some_and(|npc| mw_ai::shelter_veto(npc).is_none()))
        .map(|a| ActorKey(a.placement.0))
        .collect();
    if let Some(mut build) = world.get_resource::<AmbientBuild>().cloned() {
        build.shelterers.extend(shelterers.iter().copied());
        build.placed_rounds.extend(rounds.rounds.into_iter().map(|r| (r.lamplighter, r.lamps)));
        world.insert_resource(build.ambient());
        world.insert_resource(build);
    }
    if let Some(mut shelters) = world.get_resource_mut::<AmbientShelters>() {
        shelters.also_outdoors.insert(lab.worldspace.clone());
    }
    info!("ai lab {}: {} scheduled, {} places, {} shelterers, {} report lines", lab.level.name, data.schedules.len(), data.areas.len(), shelterers.len(), report.len());
    for line in &report {
        warn!("ai lab: {line}");
    }
    report
}

// --- The kit's actions --------------------------------------------------------------------------------------------

/// The lab's state the kit's actions read: the cast ([`add`]), the load door's cell and the edge lead ([`wire`],
/// from the lab data), whether the lab forced the storm.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiLab {
    /// The `ai` actors in level order: key and record id.
    pub cast: Vec<(ActorKey, String)>,
    /// Where the load door leads (the first lab door with a `to`).
    pub load_cell: Option<String>,
    /// Game minutes before a schedule edge that `edge` lands on.
    pub edge_lead_min: u32,
    /// How far `sit` looks for a seat (lab data); none = `mw.ai.use_radius_m`.
    pub sit_radius_m: Option<f32>,
    /// The lab's storm is forced on.
    pub storm: bool,
}

impl AiLab {
    fn name(&self, key: ActorKey) -> String {
        self.cast.iter().find(|(k, _)| *k == key).map_or_else(|| sf_ai_bevy::actor_hex(key), |(_, n)| n.clone())
    }
}

/// The hour buttons: action id and the hour of day it skips to (the kit's labels name them).
// tunables: const (the kit's button labels state these hours)
pub const HOURS: [(&str, u64); 4] = [("dawn", 6), ("noon", 12), ("dusk", 19), ("night", 23)];

/// The slot tag `sit` asks for (`mw_interaction`'s seat slots).
// tunables: const (a slot tag, a name not a value)
const SEAT_TAG: &str = "seat";

/// The kit's action ids other than the hours.
pub const ACTIONS: [&str; 7] = ["select", "prev", "next", "edge", "storm", "door", "sit"];

impl LabParts {
    /// The `ai` actors in level order: key and record id.
    #[must_use]
    pub fn cast(&self) -> Vec<(ActorKey, String)> {
        self.actors.iter().filter(|a| a.def.ai).map(|a| (ActorKey(a.placement.0), a.def.id.clone())).collect()
    }
}

/// Registers the lab's kit actions and its [`AiLab`] state with `cast` ([`LabParts::cast`]).
pub fn add(app: &mut App, cast: Vec<(ActorKey, String)>) {
    app.world_mut().get_resource_or_init::<AiLab>().cast = cast;
    app.kit_action("select", |world, _| select_centre(world));
    app.kit_action("prev", |world, _| cycle(world, false));
    app.kit_action("next", |world, _| cycle(world, true));
    for (id, hour) in HOURS {
        app.kit_action(id, move |world, _| skip_to_hour(world, hour));
    }
    app.kit_action("edge", |world, _| skip_to_edge(world));
    app.kit_action("storm", |world, _| toggle_storm(world));
    app.kit_action("door", |world, _| through_load_door(world));
    app.kit_action("sit", |world, _| sit(world));
}

fn selected(world: &World) -> Option<ActorKey> {
    world.get_resource::<AiSelected>().and_then(|s| s.0)
}

fn set_selected(world: &mut World, key: ActorKey) -> String {
    world.get_resource_or_init::<AiSelected>().0 = Some(key);
    format!("selected: {}", world.resource::<AiLab>().name(key))
}

/// `select`: the cast member on screen nearest the screen centre.
fn select_centre(world: &mut World) -> String {
    let cast: Vec<ActorKey> = world.resource::<AiLab>().cast.iter().map(|(k, _)| *k).collect();
    let mut cams = world.query::<(&Camera, &GlobalTransform)>();
    let Some((camera, cam)) = cams.iter(world).filter(|(c, _)| c.is_active).max_by_key(|(c, _)| c.order).map(|(c, t)| (c.clone(), *t)) else {
        return "no camera: no NPC on screen".to_owned();
    };
    let Some(size) = camera.logical_viewport_size() else {
        return "no viewport: no NPC on screen".to_owned();
    };
    let mut bodies = world.query::<(&AiActor, &GlobalTransform)>();
    let heads: Vec<(ActorKey, Vec2)> = bodies
        .iter(world)
        .filter(|(a, _)| cast.contains(&a.0))
        .filter_map(|(a, t)| camera.world_to_viewport(&cam, t.translation()).ok().map(|p| (a.0, p)))
        .filter(|(_, p)| p.cmpge(Vec2::ZERO).all() && p.cmple(size).all())
        .collect();
    match sf_ai_bevy::labels::pick_actor(size * 0.5, heads, f32::INFINITY) {
        Some(key) => set_selected(world, key),
        None => "no lab NPC on screen".to_owned(),
    }
}

/// The cast index after `current` (`None`: the first going forward, the last going back), wrapping.
#[must_use]
pub fn step(len: usize, current: Option<usize>, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match (current, forward) {
        (None, true) => 0,
        (None, false) => len - 1,
        (Some(i), true) => (i + 1) % len,
        (Some(i), false) => (i + len - 1) % len,
    })
}

/// `prev` / `next`: the cast member before / after the selected one.
fn cycle(world: &mut World, forward: bool) -> String {
    let current = selected(world);
    let lab = world.resource::<AiLab>();
    let at = current.and_then(|s| lab.cast.iter().position(|(k, _)| *k == s));
    match step(lab.cast.len(), at, forward).map(|i| lab.cast[i].0) {
        Some(key) => set_selected(world, key),
        None => "the lab has no cast".to_owned(),
    }
}

/// Game ms in a day: the sky's calendar, else the schedules'.
fn day_ms(world: &World) -> Option<u64> {
    world
        .get_resource::<SkyConfig>()
        .map(SkyConfig::day_ms)
        .or_else(|| world.get_resource::<ScheduleSwitch>().map(|s| s.cal.day_ms()))
}

/// Game ms from `now` to the next `at_ms` into a day of `day_ms` (a whole day when `now` is on it).
#[must_use]
pub fn until_time_of_day(now: GameInstant, at_ms: u64, day_ms: u64) -> u64 {
    let day_ms = day_ms.max(1);
    match (at_ms % day_ms + day_ms - now.0 % day_ms) % day_ms {
        0 => day_ms,
        d => d,
    }
}

/// `hh:mm` of `t` in a day of `day_ms`.
#[must_use]
pub fn clock_text(t: GameInstant, day_ms: u64) -> String {
    let minutes = t.0 % day_ms.max(1) / MS_PER_MINUTE;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// A span of game ms as `h h m min`.
#[must_use]
pub fn span_text(ms: u64) -> String {
    let minutes = ms / MS_PER_MINUTE;
    format!("{} h {} min", minutes / 60, minutes % 60)
}

/// Skips the clock by `ms` and hands the span to the tier-0 fast-forward; the confirmation.
fn skip(world: &mut World, ms: u64, day_ms: u64) -> Option<String> {
    let mut clock = world.get_resource_mut::<GameClock>()?;
    let from = clock.now;
    clock.skip(ms);
    let now = clock.now;
    if let Some(mut skips) = world.get_resource_mut::<AiTimeSkips>() {
        skips.record(from, now);
    }
    Some(format!("skipped to {} ({})", clock_text(now, day_ms), span_text(ms)))
}

/// `dawn` .. `night`: forward to the next `hour`:00.
pub(super) fn skip_to_hour(world: &mut World, hour: u64) -> String {
    let (Some(day_ms), Some(now)) = (day_ms(world), world.get_resource::<GameClock>().map(|c| c.now)) else {
        return "no clock in this run".to_owned();
    };
    let ms = until_time_of_day(now, hour * MS_PER_HOUR, day_ms);
    skip(world, ms, day_ms).unwrap_or_else(|| "no clock in this run".to_owned())
}

/// `edge`: forward to `edge_lead_min` before the selected NPC's next schedule edge (else the cast's first).
fn skip_to_edge(world: &mut World) -> String {
    let (Some(day_ms), Some(now)) = (day_ms(world), world.get_resource::<GameClock>().map(|c| c.now)) else {
        return "no clock in this run".to_owned();
    };
    let Some(schedules) = world.get_resource::<AiSchedules>() else {
        return "schedules are off in this run".to_owned();
    };
    let lab = world.resource::<AiLab>();
    let lead = u64::from(lab.edge_lead_min) * MS_PER_MINUTE;
    let who: Vec<ActorKey> = match selected(world).filter(|s| schedules.rules().schedule_of(*s).is_some()) {
        Some(s) => vec![s],
        None => lab.cast.iter().map(|(k, _)| *k).collect(),
    };
    let next = who
        .iter()
        .filter_map(|k| schedules.rules().schedule_of(*k)?.next_edge(schedules.calendar(), now.plus(lead)).map(|e| (e, *k)))
        .min();
    let Some((edge, key)) = next else {
        return "no schedule edge to come in the lab".to_owned();
    };
    let name = lab.name(key);
    let ms = edge.0 - lead - now.0;
    match skip(world, ms, day_ms) {
        Some(text) => format!("{text}: {name}'s edge at {}", clock_text(edge, day_ms)),
        None => "no clock in this run".to_owned(),
    }
}

/// Forces `ty` on every climate from now over `transition_hours` (`None`: the climate's own; 0: at once).
pub(super) fn force_weather(world: &mut World, ty: WeatherType, transition_hours: Option<f32>) -> Result<(), &'static str> {
    let now = world.get_resource::<GameClock>().ok_or("no clock in this run")?.now.hours();
    let (Some(records), Some(climates)) = (
        world.get_resource::<WeatherRecords>().map(|r| r.0.clone()),
        world.get_resource::<WorldWeatherMap>().map(|m| m.climates().to_vec()),
    ) else {
        return Err("no weather in this run");
    };
    let mut weather = world.get_resource_mut::<WorldWeather>().ok_or("no weather in this run")?;
    mw_environment_bevy::weather::force_live(&records, &mut weather.0, &climates, Some(&ty.preset_id()), now, transition_hours);
    Ok(())
}

/// `storm`: a forced Ashstorm on every climate, or back to Clear.
fn toggle_storm(world: &mut World) -> String {
    let on = !world.resource::<AiLab>().storm;
    if let Err(why) = force_weather(world, if on { WeatherType::Ashstorm } else { WeatherType::Clear }, None) {
        return why.to_owned();
    }
    world.resource_mut::<AiLab>().storm = on;
    if on { "storm on (Ashstorm)".to_owned() } else { "storm off (Clear)".to_owned() }
}

/// `door`: the selected NPC walks through the load door.
fn through_load_door(world: &mut World) -> String {
    let Some(key) = selected(world) else {
        return "no NPC selected".to_owned();
    };
    let lab = world.resource::<AiLab>();
    let name = lab.name(key);
    let Some(cell) = lab.load_cell.clone() else {
        return "the lab has no load door".to_owned();
    };
    match mw_walkers_bevy::send_to::send_to(world, key, &cell) {
        Ok(_) => format!("{name} -> {cell}"),
        Err(e) => format!("{name}: {e}"),
    }
}

/// `sit`: the selected NPC sits on a free seat within the lab data's `sit_radius_m` (else `mw.ai.use_radius_m`).
fn sit(world: &mut World) -> String {
    let Some(key) = selected(world) else {
        return "no NPC selected".to_owned();
    };
    let lab = world.resource::<AiLab>();
    let (name, lab_radius) = (lab.name(key), lab.sit_radius_m);
    let radius = lab_radius.unwrap_or_else(|| mw_walkers_bevy::use_verb::default_radius(world));
    match mw_walkers_bevy::use_verb::use_near(world, key, SEAT_TAG, radius) {
        Ok((_, count, _)) => format!("{name} -> a seat ({} within {radius} m)", count.playable),
        Err(e) => format!("{name}: {e}"),
    }
}

#[cfg(test)]
#[path = "ai_lab_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ai_lab_reach_tests.rs"]
mod reach_tests;

#[cfg(test)]
#[path = "ai_lab_react_tests.rs"]
mod react_tests;
