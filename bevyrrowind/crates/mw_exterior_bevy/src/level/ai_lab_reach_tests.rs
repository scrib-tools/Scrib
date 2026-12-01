//! `AIL-2b3`: the AI lab's reachability over the real install (`docs/specs/test-levels.md` "AI lab"
//! "Reachability"): what the owner's lab checks ask is there to see. Each test builds the lab as the game
//! does (`wire` over the real records, the shipped level and lab data) and skips without an install (the
//! seats test also without a bake).
//! - a day at tier 0 from 12:00: the game's env chain (`WorldGraphEnv`, the schedules', the free time's) steps
//!   the cast every game minute; the shopkeeper keeps its counter by day and lies within 3 m of its bed after
//!   20:00, the commoners after 21:00, the lamplighter relights all six lamps after dusk and (`AI27g`) puts them
//!   out after dawn;
//! - the storm button: its forced Ashstorm reaches the lab's weather site (the real region raster) and turns
//!   the free time's storm key on, the second press turns it off;
//! - the load door: a `send_to` route from the lab's street into the Eight Plates takes that one door;
//! - the seats: every NPC body plays a pose slot of each lab chair and the bench.
//!
//! Not proven here: shelter under the storm shed. Tier 0 casts no rays (`TierZeroShelter`: no covered spot),
//! and the shed's cover is a tier 1-2 roof probe on the physics scene; the owner's check (AI-21) shows it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::*;
use mw_walkers_bevy::directives::{Renewing, seed_stack};
use mw_walkers_bevy::door_pass::NpcRefusedDoors;
use mw_walkers_bevy::logical::WorldGraphEnv;
use mw_walkers_bevy::schedule_edges::seed_schedule;
use sf_ai::{
    ActorKey, AmbientConfig, AmbientInput, DirectiveSource, GameTime, LampEnv, LogicalCtx, LogicalTransitions, ShelterEnv, WindowAct,
};
use sf_ai_bevy::{AiAmbient, AiAmbientSettings, AiDirectives, AiLogical, TierZeroShelter, step_logical};
use sf_nav::{DoorState, TraverseTimes};
use sf_nav_bevy::NavWorldGraph;
use sf_records::{RecordDb, RecordId};
use sf_sky_bevy::sf_ids::GameInstant;
use sf_sky_bevy::sf_ids::clock::{MS_PER_HOUR, MS_PER_MINUTE};
use sf_sky_bevy::GameClock;
use sf_vfs::Vfs;
use sf_world::{LinkId, Location, PlacementId};
use sf_world_bevy::DoorLinks;
use tes3::esp::Npc;

use super::tests::real_db;
use super::{AiLab, LEVEL, LabParts, toggle_storm, wire};
use crate::ai_schedules::ScheduleSwitch;
use crate::level::actors::{self, placed_id, placed_transform};

/// The cast's walk speed in the day test, m/s (a fixture: tier 0 walks the route at it).
// tunables: const (test fixture)
const WALK_MPS: f32 = 1.5;
/// The day starts at noon of day 1 (the calendar's days are 24 h).
// tunables: const (test fixture)
const START: GameInstant = GameInstant((24 + 12) * MS_PER_HOUR);
/// How close "at the bed" is: the bed window's own radius (`mw.shop` / `mw.commoner`: `Use` within 3 m).
// tunables: const (the schedule patterns' radius, asserted)
const BED_M: f64 = 3.0;

/// The lab as the game wires it: the level's cast resolved on `db`, schedules, free time, the world's door
/// links and the worldspace graph over them (`nav_links::add`), then `wire` (its report empty).
pub(super) fn wired(db: &RecordDb) -> (App, LabParts) {
    let (_, level) = crate::level::find(LEVEL).expect("the ai lab level");
    let setups = actors::resolve(&level, db);
    let ws = crate::level::worldspace(&level.name);
    let lab = LabParts { level: Arc::new(level), worldspace: ws, actors: setups.into() };
    let mut app = App::new();
    crate::ai_ambient::add(&mut app, db, None);
    crate::ai_schedules::add(&mut app, db);
    let links = mw_doors_bevy::WorldLinks::build(db).links;
    crate::nav_links::add(&mut app, Some(db), &links);
    app.insert_resource(DoorLinks(links)).init_resource::<NpcRefusedDoors>();
    let report = wire(app.world_mut(), db, &Vfs::builder().build(), &lab);
    assert!(report.is_empty(), "{report:?}");
    (app, lab)
}

pub(super) fn key_of(lab: &LabParts, id: &str) -> ActorKey {
    ActorKey(lab.actors.iter().find(|a| a.def.id == id).unwrap_or_else(|| panic!("{id} in the cast")).placement.0)
}

/// Where the lab's placed entries stand.
fn placed_at(lab: &LabParts) -> BTreeMap<PlacementId, Location> {
    lab.level
        .placed
        .iter()
        .enumerate()
        .map(|(i, p)| (placed_id(LEVEL, i), Location::new(lab.worldspace.clone(), placed_transform(p).pos)))
        .collect()
}

fn metres(a: &Location, b: &Location) -> f64 {
    if a.worldspace == b.worldspace { a.pos.delta(b.pos).length() } else { f64::INFINITY }
}

/// The lab's lamps, all out until relit (the lab snuffs them at load).
struct Lamps<'a> {
    at: &'a BTreeMap<PlacementId, Location>,
    relit: &'a RefCell<Vec<PlacementId>>,
}

impl LampEnv for Lamps<'_> {
    fn lamp_at(&self, id: PlacementId) -> Option<Location> {
        self.at.get(&id).cloned()
    }

    fn lamp_out(&self, id: PlacementId) -> bool {
        !self.relit.borrow().contains(&id)
    }
}

/// Clear weather: everywhere outdoors, no home or public interior (tier 0 never shelters here).
struct Open;

impl ShelterEnv for Open {
    fn outdoors(&self, _: ActorKey, _: &Location) -> bool {
        true
    }
}

/// No package target resolves in the lab (its cast has none worth resolving).
struct NoTargets;

impl mw_ai::packages::PackageResolver for NoTargets {
    fn actor(&self, _: &str) -> Option<ActorKey> {
        None
    }
    fn placement(&self, _: &str) -> Option<PlacementId> {
        None
    }
}

#[test]
fn every_ai_lab_station_is_reached_in_a_day() {
    let Some(db) = real_db() else { return };
    let (mut app, lab) = wired(&db);
    let world = app.world_mut();
    let schedules = world.resource::<ScheduleSwitch>().wanted(true).expect("schedules on");
    let mut ambient = world.remove_resource::<AiAmbient>().expect("free time");
    let cfg = AiAmbientSettings::default();
    let placed = placed_at(&lab);
    let relit = RefCell::new(Vec::new());
    let lamps = Lamps { at: &placed, relit: &relit };
    // AI27g: the act at a lamp this minute (the walkers read it from the clock, `sf_ai::lamp_act`).
    let act = std::cell::Cell::new(sf_ai::LampAct::Light);

    // Every `ai` actor at its spawn, its record packages and its schedule seeded as the walkers seed them.
    let policy = Renewing::default();
    let (mut store, mut directives, mut events) = (AiLogical::default(), AiDirectives::default(), Vec::new());
    let mut spawn = BTreeMap::new();
    for a in lab.actors.iter().filter(|a| a.def.ai) {
        let key = ActorKey(a.placement.0);
        let at = lab.level.spawn(&a.def.spawn).expect("spawn").at.as_dvec3();
        let home = Location::new(lab.worldspace.clone(), sf_coords::WorldPos::from_f64(at));
        let npc = db.get::<Npc>(&RecordId::new(&a.def.id)).expect("a real NPC");
        let ctx = mw_ai::packages::PackageCtx { actor: RecordId::new(&a.def.id), home: home.clone(), resolver: &NoTargets };
        let (mut stack, _) = seed_stack(key, GameTime::from(START), mw_ai::packages::directives(&npc.ai_packages, &ctx));
        seed_schedule(&mut stack, Some(&schedules), START, &policy, &mut events);
        directives.insert(stack);
        store.demote(key, home.clone(), START);
        spawn.insert(key, home);
    }

    // No door on the way: every lab station is in the lab's own worldspace (a straight walk).
    let graph = sf_nav::WorldGraph::default();
    let none = |_: LinkId| DoorState::Closed;
    let speed = |_: ActorKey| Some(WALK_MPS);
    let lamp_at = |id: PlacementId| placed.get(&id).cloned();
    let no_body = |_: ActorKey| None;
    let arrived = |_: ActorKey, id: PlacementId, source: DirectiveSource| {
        if source != DirectiveSource::Ambient {
            return false;
        }
        let mut on = relit.borrow_mut();
        match act.get() {
            sf_ai::LampAct::Light if placed.contains_key(&id) && !on.contains(&id) => on.push(id),
            sf_ai::LampAct::PutOut => on.retain(|l| *l != id),
            sf_ai::LampAct::Light => {}
        }
        true
    };
    let transitions = LogicalTransitions::new();
    let time_scale = f64::from(GameClock::default().time_scale);
    // The free time's hour on the schedules' calendar (the content's, as the game's reader).
    let cal = schedules.calendar().clone();
    // (minute of the run, key) -> where each stands; minute -> lamps relit so far.
    let mut seen: BTreeMap<u64, BTreeMap<ActorKey, Location>> = BTreeMap::new();
    let mut lit: BTreeMap<u64, usize> = BTreeMap::new();
    let day_minutes = 24 * 60;
    for minute in 0..=day_minutes {
        let now = START.plus(minute * MS_PER_MINUTE);
        let hour = crate::ai_ambient::hour_of(&cal, now);
        ambient.read(AmbientInput { storm: 0.0, rain: 0.0, hour }, &cfg.keys, now);
        act.set(sf_ai::lamp_act(ambient.rules(), &cal, now));
        let base = WorldGraphEnv::new(Some(&graph), &none, TraverseTimes::default(), &speed, &lamp_at, &no_body).with_use_arrived(&arrived);
        let timed = schedules.env(&base);
        let shelter = TierZeroShelter(&Open);
        let env = ambient.env(&timed, ambient.free(&shelter, &lamps, cfg.free));
        let ctx = LogicalCtx { env: &env, transitions: &transitions, policy: &policy, time_scale };
        step_logical(&mut store, &mut directives, now, &ctx, &mut events);
        policy.take();
        seen.insert(minute, spawn.keys().filter_map(|k| store.get(*k).map(|s| (*k, s.pos.clone()))).collect());
        lit.insert(minute, relit.borrow().len());
    }

    let at = |h: u64, m: u64, id: &str| -> Location {
        let minute = ((h + 24 - 12) % 24) * 60 + m;
        seen[&minute][&key_of(&lab, id)].clone()
    };
    let window = |id: &str, bed: bool| -> (Location, f32) {
        let sched = schedules.rules().schedule_of(key_of(&lab, id)).unwrap_or_else(|| panic!("{id} scheduled"));
        let w = sched.windows.iter().find(|w| matches!(w.act, WindowAct::Use { .. }) == bed).expect("the window");
        (w.place.clone(), w.act.radius_m())
    };
    let report = |id: &str| (0..=24).map(|h| (h, metres(&at((12 + h) % 24, 0, id), &window(id, true).0))).collect::<Vec<_>>();

    let shop = "clagius clanler";
    let (post, stay) = window(shop, false);
    for (h, m) in [(13, 0), (19, 30), (9, 0), (11, 59)] {
        let d = metres(&at(h, m, shop), &post);
        assert!(d <= f64::from(stay), "{shop} {h:02}:{m:02}: {d:.1} m from the counter (stay {stay} m)");
    }
    for (h, m) in [(21, 0), (23, 0), (3, 0), (7, 30)] {
        let d = metres(&at(h, m, shop), &window(shop, true).0);
        assert!(d <= BED_M, "{shop} {h:02}:{m:02}: {d:.1} m from its bed; bed distance by hour {:?}", report(shop));
    }
    for id in ["dralcea arethi", "dralosa athren"] {
        let d = metres(&at(13, 0, id), &window(id, false).0);
        assert!(d <= f64::from(window(id, false).1), "{id} 13:00: {d:.1} m from its post");
        for (h, m) in [(22, 0), (2, 0), (6, 30)] {
            let d = metres(&at(h, m, id), &window(id, true).0);
            assert!(d <= BED_M, "{id} {h:02}:{m:02}: {d:.1} m from its bed; bed distance by hour {:?}", report(id));
        }
    }
    let five_pm = 5 * 60;
    assert_eq!(lit[&five_pm], 0, "no lamp relit before dusk");
    let by_half_hour = || lit.iter().filter(|(m, _)| *m % 30 == 0).map(|(m, n)| (*m, *n)).collect::<Vec<_>>();
    assert_eq!(lit[&(11 * 60)], 6, "every lab lamp relit by 23:00 (lit by minute: {:?})", by_half_hour());
    // AI27g: lamps dark by day (the game's default): still lit just before dawn, all out by 08:00.
    assert_eq!(lit[&(17 * 60 + 59)], 6, "lit until dawn (lit by minute: {:?})", by_half_hour());
    assert_eq!(lit[&(20 * 60)], 0, "every lab lamp out by 08:00 (lit by minute: {:?})", by_half_hour());
}

#[test]
fn the_ai_lab_storm_key_turns_the_storm_on() {
    use crate::ai_ambient::{AmbientPresets, shares};
    use sf_weather_bevy::{WeatherRecords, WorldWeather, WorldWeatherMap};

    let Some(mut db) = real_db() else { return };
    // The weather records the base mod defines at boot (`mw_mods`: `MwWeather` from the regions).
    mw_weather::register_kinds(&mut db).unwrap();
    let source = db.add_source("weather", &[]);
    mw_weather::MwWeather::build(&db, None).define_in(&mut db, source).unwrap();
    let (_, level) = crate::level::find(LEVEL).expect("the ai lab level");
    let spawn = level.spawn(&level.actors[0].spawn).expect("spawn").at.as_dvec3();
    let setup = mw_environment_bevy::weather::WeatherSetup::build(&db, spawn, 12.0, None, 7);
    let map = WorldWeatherMap::new(setup.raster().expect("a region raster"));
    let site = map.site_at(bevy::math::DVec2::new(spawn.x, spawn.z));
    assert!(!site.is_empty(), "the lab's camera has a weather site");

    let mut app = App::new();
    app.insert_resource(GameClock::default())
        .insert_resource(WeatherRecords(setup.book.clone()))
        .insert_resource(WorldWeather(setup.state.clone()))
        .insert_resource(map)
        .init_resource::<AiLab>();
    let cfg = AmbientConfig::default();
    let presets = AmbientPresets::of(&setup.book);
    let now = GameClock::default().now.hours();
    let storm_at = |app: &App, hours: f64| shares(&setup.book, &app.world().resource::<WorldWeather>().0, &site[..], hours, &presets).0;
    assert!(storm_at(&app, now) < cfg.storm_on, "clear before the press");

    assert_eq!(toggle_storm(app.world_mut()), "storm on (Ashstorm)");
    let later = now + 12.0;
    let on = storm_at(&app, later);
    assert!(on >= cfg.storm_on, "the storm share at the lab's site 12 h later: {on} (on at {})", cfg.storm_on);

    assert_eq!(toggle_storm(app.world_mut()), "storm off (Clear)");
    let off = storm_at(&app, later + 12.0);
    assert!(off < cfg.storm_off, "after the second press: {off} (off below {})", cfg.storm_off);
}

#[test]
fn the_ai_lab_load_door_links_to_the_eight_plates() {
    let Some(db) = real_db() else { return };
    let (mut app, lab) = wired(&db);
    app.update();
    let graph = &app.world().get_resource::<NavWorldGraph>().expect("the worldspace graph").0;
    assert!(lab.level.placed_named("load door").is_some(), "the load door");
    // From the shopkeeper's spawn on the street.
    let spawn = lab.level.spawn(&lab.actors[0].def.spawn).expect("spawn").at.as_dvec3();
    let from = Location::new(lab.worldspace.clone(), sf_coords::WorldPos::from_f64(spawn));
    let closed = |_: LinkId| DoorState::Closed;
    let plan = mw_walkers_bevy::send_to::plan(graph, &closed, TraverseTimes::default(), &from, "Balmora, Eight Plates", WALK_MPS)
        .expect("a route into the tavern");
    assert_eq!(plan.links, 1, "one door: {plan:?}");
    assert_eq!(plan.first.depart.worldspace, lab.worldspace, "it leaves from the lab");
    assert_eq!(plan.goal.worldspace, mw_world::ids::interior("Balmora, Eight Plates"));
}

#[test]
fn the_ai_lab_seats_offer_slots_every_cast_body_can_play() {
    use sf_interaction_bevy::sf_interaction::SlotKind;

    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let Some(store) = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok()) else {
        eprintln!("no bake cache; skipping");
        return;
    };
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake manifest for this install (run `bevyrrowind bake`); skipping");
        return;
    };
    let defs = mw_interaction_bevy::load_defs(&store, &manifest);
    let bodies = crate::npc_slots_reach_tests::bodies(&store, &manifest);
    assert_eq!(bodies.len(), 3, "a humanoid graph per NPC body (male, female, beast)");
    let (_, level) = crate::level::find(LEVEL).expect("the ai lab level");
    let seats: Vec<&sf_level::Placed> = level.placed.iter().filter(|p| p.id.contains("chair") || p.id.contains("bench")).collect();
    assert_eq!(seats.len(), 3, "two chairs and a bench");
    for seat in seats {
        let def = defs.get(&RecordId::new(&seat.id)).unwrap_or_else(|| panic!("{}: no baked def", seat.id));
        let poses: Vec<(&str, u16)> = def
            .slots
            .iter()
            .filter(|s| matches!(s.kind, SlotKind::Pose { .. }))
            .map(|s| (s.clips.0.as_str(), crate::npc_slots_reach_tests::band_cm(s.band)))
            .collect();
        assert!(!poses.is_empty(), "{}: no pose slot", seat.id);
        for body in &bodies {
            assert!(poses.iter().any(|(family, band)| body.plays(family, *band)), "{}: body {} plays none of {poses:?}", seat.id, body.name);
        }
    }
}

#[test]
fn the_ai_lab_sit_key_reaches_every_seat_from_every_post() {
    let Some(db) = real_db() else { return };
    let (app, lab) = wired(&db);
    let radius = app.world().resource::<AiLab>().sit_radius_m.expect("the lab data's sit radius");
    let room = mw_walkers_bevy::use_verb::USE_RADIUS_M.default_value();
    let seats: Vec<bevy::math::DVec3> =
        lab.level.placed.iter().filter(|p| p.id.contains("chair") || p.id.contains("bench")).map(|p| p.at.as_dvec3()).collect();
    assert_eq!(seats.len(), 3, "two chairs and a bench");
    let mut nearest_room = f64::INFINITY;
    for a in lab.actors.iter().filter(|a| a.def.ai) {
        let post = lab.level.spawn(&a.def.spawn).expect("spawn").at.as_dvec3();
        for seat in &seats {
            let d = post.distance(*seat);
            assert!(d <= f64::from(radius), "{}: a seat {d:.1} m away, beyond the lab's {radius} m", a.def.id);
            nearest_room = nearest_room.min(d);
        }
    }
    // Why the lab carries its own radius: the game's room radius reaches no seat from any post.
    assert!(nearest_room > f64::from(room), "a post {nearest_room:.1} m from a seat, within the room's {room} m");
}
