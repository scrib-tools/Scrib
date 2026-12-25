//! The places of the world and what they offer, in the game (LF-3, ai-schedules.md "Doing something at a place"): fills
//! [`LifePlaces`] from the records at load ([`add`], with the walkers, beside `ai_schedules::add`) and again when they
//! reload (dev builds, [`reload_places`]): a saved place or offer applies to the next choice. Records with errors keep what
//! was there. The areas and their kinds are `mw_ai::places`'; one another part of the game named (a test level's) stays
//! through a reload.

use std::collections::BTreeMap;

use bevy::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use mw_walkers_bevy::doing::FACTS;
use sf_people_bevy::doing::LifePlaces;
use sf_ai::place::{PlaceKindData, PlaceKinds};
use sf_records::{RecordDb, RecordId};

/// The kinds of place of `db`, what is wrong with them logged.
fn kinds(db: &RecordDb) -> PlaceKinds {
    let (kinds, issues) = PlaceKinds::from_db(db);
    for i in &issues {
        warn!("life: {i} (left out)");
    }
    for (id, name, fact) in unknown_facts(db) {
        warn!("life: place {}, offer {name:?}: nobody knows {fact:?} (known: {FACTS:?})", id.as_str());
    }
    let offers: usize = kinds.iter().map(|(_, o)| o.len()).sum();
    info!("life: {} kinds of place with {offers} offers", kinds.iter().count());
    kinds
}

/// What the offers of `db` ask that the game does not answer: place, offer, fact.
pub fn unknown_facts(db: &RecordDb) -> Vec<(RecordId, String, String)> {
    let offers = db.iter::<PlaceKindData>().flat_map(|(id, p)| p.offers.iter().map(move |(name, o)| (id, name, o)));
    let words = offers.flat_map(|(id, name, o)| o.when.iter().flat_map(|w| w.split([' ', '(', ')', '@'])).map(move |w| (id, name, w)));
    words.filter(|(_, _, w)| w.contains('.') && w.parse::<f32>().is_err() && !FACTS.contains(w)).map(|(i, n, w)| (i.clone(), n.clone(), w.to_owned())).collect()
}

/// The areas the rules of the records named.
#[derive(Resource, Clone, Debug, Default)]
pub struct RuleAreas(Vec<RecordId>);

/// Fills `places` from `db`, in place of what `named` says came from the records before.
pub fn fill(places: &mut LifePlaces, named: &mut RuleAreas, db: &RecordDb) {
    places.kinds = kinds(db);
    for id in named.0.drain(..) {
        places.areas.remove(&id);
    }
    let (areas, bad) = mw_ai::places::areas(db);
    for (rule, why) in &bad {
        warn!("life: place rule {rule} left out ({why})");
    }
    let mut of: BTreeMap<RecordId, usize> = BTreeMap::new();
    for area in areas {
        *of.entry(area.kind.clone()).or_default() += 1;
        named.0.push(area.id.clone());
        places.areas.insert(area);
    }
    let of: Vec<String> = of.iter().map(|(kind, n)| format!("{n} {kind}")).collect();
    info!("life: {} areas ({})", named.0.len(), of.join(", "));
}

/// The places after a records reload (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn reload_places(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut places: ResMut<LifePlaces>, mut named: ResMut<RuleAreas>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        fill(&mut places, &mut named, &live.0);
    }
}

/// The places of `db` and [`reload_places`] (module docs).
pub fn add(app: &mut App, db: &RecordDb) {
    let (mut places, mut named) = (LifePlaces::default(), RuleAreas::default());
    fill(&mut places, &mut named, db);
    app.add_message::<RecordsChanged>()
        .insert_resource(places)
        .insert_resource(named)
        .add_systems(FixedUpdate, reload_places.run_if(on_message::<RecordsChanged>));
}

#[cfg(test)]
#[path = "ai_places_tests.rs"]
mod tests;
