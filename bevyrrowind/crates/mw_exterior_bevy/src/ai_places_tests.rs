//! What the shipped places offer Balmora's scheduled NPCs, over the real content.

use mw_ai::schedules::{ScheduleIndex, register_schedule_kinds, town_of};
use mw_walkers_bevy::doing::ActorFacts;
use sf_ai::place::{Area, Crowd, GroupSwitches, Here, No, OfferWorld, Want, survey};
use sf_ai::{ActorKey, WindowAct};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::life::{FactKey, FactValue, Find, LifeTable};
use sf_interaction_bevy::{ObjectUseChanged, ObjectUseData, rebuild_object_use_data};
use sf_records::{RecordFormat, SourceId, apply_record_file};
use sf_sky_bevy::GameInstant;
use sf_vfs::Vfs;
use sf_world::Location;
use tes3::esp::{Cell, Npc};

use super::*;

/// A body with every clip, in a world without furniture and things: only what needs neither, and what is done at a fire.
struct Bare<'a> {
    kinds: &'a PlaceKinds,
    facts: ActorFacts,
    hour: f32,
    life: &'a LifeTable,
    /// The landmarks: what, and where.
    marks: &'a [(String, Location)],
}

impl Bare<'_> {
    fn has(&self, area: &Area, is: &str) -> bool {
        self.marks.iter().any(|(what, at)| what == is && at.worldspace == area.at.worldspace && at.pos.delta_f32(area.at.pos).length() <= area.reach_m)
    }
}

impl OfferWorld for Bare<'_> {
    fn fact(&mut self, _: &Area, key: FactKey) -> FactValue {
        self.facts.get(self.kinds.facts.text(key), self.hour)
    }

    fn can(&mut self, area: &Area, activity: &RecordId) -> Result<(), No> {
        let roles = &self.life.activities.get(activity).ok_or(No::NotPlayable)?.roles;
        let there = roles.iter().all(|r| matches!(&r.find, Find::Landmark { is, .. } if self.has(area, is)));
        there.then_some(()).ok_or(No::NotFillable)
    }
}

/// The chance that a choice of a Balmora NPC outdoors is each activity, through its `Do` windows, hour by hour (the most
/// `life.about` can be: no furniture and no things count), with the weights as [`sf_ai::place::choose`] has them and, as
/// before 2026-12-08, added up over the overlapping areas.
#[test]
#[ignore = "measurement: what Balmora's street offers, real install"]
fn balmora_street_shares() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    register_schedule_kinds(&mut db).unwrap();
    register_kinds(&mut db).unwrap();
    let builtin = db.add_source("mw", &[]);
    for file in ["schedules", "places", "object_use", "interaction", "activities", "mannerisms"] {
        let outcome = apply_record_file(&mut db, builtin, &mw_base::GAME.text(&format!("records/{file}.ron")), RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{file}: {:?}", outcome.errors);
    }
    let mut world = World::new();
    world.init_resource::<Messages<ObjectUseChanged>>();
    rebuild_object_use_data(&mut world, &db, &Vocabulary::default());
    let data = world.resource::<ObjectUseData>();
    let (mut places, mut named) = (LifePlaces::default(), RuleAreas::default());
    fill(&mut places, &mut named, &db);
    let cells = || db.iter::<Cell>().filter(|(_, c)| town_of(c).eq_ignore_ascii_case("Balmora")).map(|(_, c)| c);
    let at = |c: &Cell, r: &tes3::esp::Reference| Location::new(mw_world::ids::worldspace_of(c), mw_world::convert::world_pos(r.translation));
    let refs = cells().flat_map(|c| c.references.values().map(move |r| (c, r)));
    let marks: Vec<(String, Location)> = refs.filter_map(|(c, r)| Some((data.mannerisms().landmark(&RecordId::new(&r.id))?.to_owned(), at(c, r)))).collect();
    let mut towns: BTreeMap<(&str, bool), usize> = BTreeMap::new();
    for (_, c) in db.iter::<Cell>() {
        *towns.entry((town_of(c), c.is_exterior())).or_default() += c.references.values().filter(|r| data.mannerisms().landmark(&RecordId::new(&r.id)).is_some()).count();
    }
    towns.retain(|(town, _), n| *n > 0 && !town.is_empty());
    eprintln!("landmarks by town (true: outdoors): {towns:?}");
    let mut with: BTreeMap<(&RecordId, &str), usize> = BTreeMap::new();
    for a in named.0.iter().filter_map(|id| places.areas.get(id)) {
        let in_it = |(_, m): &&(String, Location)| m.worldspace == a.at.worldspace && m.pos.delta_f32(a.at.pos).length() <= a.reach_m;
        for what in marks.iter().filter(in_it).map(|(w, _)| w.as_str()).collect::<std::collections::BTreeSet<_>>() {
            *with.entry((&a.kind, what)).or_default() += 1;
        }
    }
    eprintln!("{} landmarks in Balmora; the areas with one: {with:?}", marks.len());
    let cal = sf_calendar::CalendarView::new(&sf_calendar::Calendar::default()).unwrap();
    let index = ScheduleIndex::build(&db, &cal);
    let here = Here { kinds: &places.kinds, areas: &places.areas, switches: &GroupSwitches::default(), cal: &cal };
    let mut shares: BTreeMap<(String, RecordId), [f64; 2]> = BTreeMap::new();
    let mut asked: BTreeMap<String, f64> = BTreeMap::new();
    for c in cells().filter(|c| c.is_exterior()) {
        for (&(source, refr_index), r) in &c.references {
            let key = ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index).0);
            let (Some(sched), Some(npc)) = (index.schedules.get(&key), db.get::<Npc>(&RecordId::new(&r.id))) else { continue };
            for hour in 0..24u8 {
                let now = GameInstant::from_minutes(u64::from(hour) * 60 + 30);
                let Some(w) = sched.active_window(&cal, now).map(|s| &sched.windows[s.index]) else { continue };
                let (WindowAct::Do { radius_m, .. }, Some(occasion)) = (&w.act, &w.occasion) else { continue };
                let want = Want { actor: key, place: &w.place, radius_m: *radius_m, occasion, what: None, now, resting: &[] };
                let mut bare = Bare { kinds: &places.kinds, facts: ActorFacts::of_npc(npc), hour: f32::from(hour) + 0.5, life: data.life(), marks: &marks };
                let open: Vec<_> = survey(here, &Crowd::default(), &want, &mut bare).into_iter().filter(|s| s.open.is_ok()).collect();
                // Per activity: its weight in the area where it weighs most, and over all areas.
                let mut of: BTreeMap<&RecordId, [f64; 2]> = BTreeMap::new();
                for s in &open {
                    let w = f64::from(s.offer.weight);
                    let e = of.entry(&s.offer.activity).or_default();
                    *e = [e[0].max(w), e[1] + w];
                }
                for (activity, weight) in &of {
                    let e = shares.entry((occasion.clone(), (*activity).clone())).or_default();
                    for i in 0..2 {
                        e[i] += weight[i] / of.values().map(|w| w[i]).sum::<f64>();
                    }
                }
                *asked.entry(occasion.clone()).or_default() += 1.0;
            }
        }
    }
    assert!(!asked.is_empty());
    for ((occasion, activity), s) in &shares {
        let n = asked[occasion];
        eprintln!("{occasion}: {activity}: {:.0} % (added up over the areas: {:.0} %)", 100.0 * s[0] / n, 100.0 * s[1] / n);
    }
    let all: f64 = asked.values().sum();
    let about = |i: usize| 100.0 * shares.iter().filter(|((_, a), _)| a.as_str() == "life.about").map(|(_, s)| s[i]).sum::<f64>() / all;
    eprintln!("life.about: {:.0} % of the choices outdoors (added up over the areas: {:.0} %), {asked:?} NPC hours", about(0), about(1));
}
