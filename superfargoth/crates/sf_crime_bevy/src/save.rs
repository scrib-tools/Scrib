//! The host side of `sf/crime` (`docs/specs/crime.md` "Saves"). Slice `LW7`; `LW9a` adds the
//! crime ledgers and open reports. The game wires `sf_save_bevy::sections::crime(crime_save,
//! crime_load)`.
//!
//! - [`crime_save`]: the objects' overlay ([`ObjectLaws::overlay`]) and, per player key, the
//!   stolen ledger, the crime ledgers, the open reports ([`CrimeLaw`]) and the unserved sentence
//!   ([`CrimeSentences`], `LW15a`) and who fights for the law's sake ([`CrimePursuits`]) of each player in [`CrimeView`], plus what [`HeldLaw`] keeps;
//!   `None` when all of it is empty (no section).
//! - [`crime_load`] (full replace): the overlay applies to each loaded base or waits for its cell;
//!   each player present in [`CrimeView`] gets its stolen ledger, crime ledgers, reports and
//!   sentence back (held again, resumed: the game begins its scene anew); everything else waits in
//!   [`HeldLaw`] (a player not joined yet), saved again as it is; the decay clock restarts at the
//!   loaded day, open arrests and guards' warnings are dropped. [`adopt_held_law`] hands a held player's law to it once it joins.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use sf_crime::{CrimeSave, PlayerLaw};
use sf_ids::{PlayerId, PlayerKey};
use sf_interaction_bevy::InteractionTick;

use crate::host::{CrimeView, ObjectLaws, StolenLedgers};
use crate::jail::CrimeSentences;
use crate::pursuit::CrimePursuits;
use crate::reports::CrimeLaw;
use crate::walk_report::CrimeReportWalks;

/// Saved player law no live host resource holds (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HeldLaw(pub BTreeMap<PlayerKey, PlayerLaw>);

/// The `sf/crime` value of the world (`None`: nothing to save).
#[must_use]
pub fn crime_save(world: &World) -> Option<CrimeSave> {
    let mut players = world.get_resource::<HeldLaw>().map(|h| h.0.clone()).unwrap_or_default();
    if let Some(view) = world.get_resource::<CrimeView>() {
        let key = |id: PlayerId| view.player(id).map(|p| p.key);
        if let Some(ledgers) = world.get_resource::<StolenLedgers>() {
            for (id, ledger) in &ledgers.0 {
                let Some(k) = key(*id) else { continue };
                players.entry(k).or_default().stolen = ledger.clone();
            }
        }
        if let Some(law) = world.get_resource::<CrimeLaw>() {
            for p in &view.players {
                let crime: Vec<_> = law.ledgers_of(p.id).map(|(j, l)| (j.clone(), l.clone())).collect();
                let reports: Vec<_> = law.reports().filter(|r| r.offender == p.id).cloned().collect();
                if crime.is_empty() && reports.is_empty() {
                    continue;
                }
                let saved = players.entry(p.key).or_default();
                saved.crime = crime;
                saved.reports = reports;
            }
        }
        if let Some(sentences) = world.get_resource::<CrimeSentences>() {
            for (id, serving) in sentences.iter() {
                let Some(k) = key(id) else { continue };
                players.entry(k).or_default().sentence = Some(serving.sentence.clone());
            }
        }
        if let Some(pursuits) = world.get_resource::<CrimePursuits>() {
            for p in &view.players {
                let fights: Vec<_> = pursuits.fighters(p.id).collect();
                if !fights.is_empty() {
                    players.entry(p.key).or_default().fights = fights;
                }
            }
        }
    }
    players.retain(|_, law| !law.is_empty());
    let objects = world.get_resource::<ObjectLaws>().map(ObjectLaws::overlay).unwrap_or_default();
    let save = CrimeSave { players, objects };
    (!save.is_empty()).then_some(save)
}

/// Applies a loaded `sf/crime` (full replace; module docs).
pub fn crime_load(world: &mut World, save: CrimeSave) {
    let keys: BTreeMap<PlayerKey, PlayerId> = world
        .get_resource::<CrimeView>()
        .map(|v| v.players.iter().map(|p| (p.key, p.id)).collect())
        .unwrap_or_default();
    let now = world.get_resource::<InteractionTick>().map_or(0, |t| t.0.0);
    let mut ledgers = BTreeMap::new();
    let mut law = CrimeLaw::default();
    let mut sentences = CrimeSentences::default();
    let mut held = BTreeMap::new();
    world.get_resource_or_init::<CrimePursuits>().loaded();
    for (key, mut saved) in save.players {
        if let Some(id) = keys.get(&key) {
            ledgers.insert(*id, std::mem::take(&mut saved.stolen));
            law.restore(*id, std::mem::take(&mut saved.crime), std::mem::take(&mut saved.reports), now);
            if let Some(sentence) = saved.sentence.take() {
                sentences.resume(*id, sentence);
            }
            world.resource_mut::<CrimePursuits>().restore(*id, std::mem::take(&mut saved.fights));
        }
        if !saved.is_empty() {
            held.insert(key, saved);
        }
    }
    world.insert_resource(StolenLedgers(ledgers));
    world.insert_resource(law);
    world.insert_resource(sentences);
    world.insert_resource(HeldLaw(held));
    // An arrest of the game before is over: its talk closes with the load, which must not read as a refusal here (BG-573).
    world.insert_resource(crate::arrest::CrimeArrests::default());
    world.insert_resource(CrimeReportWalks::loaded());
    // The loaded day is a new start: no decay for the days between the running game and the save.
    world.insert_resource(crate::decay::CrimeDecayClock::default());
    world.get_resource_or_init::<ObjectLaws>().restore(save.objects);
}

/// Hands a held player's stolen ledger, crime ledgers, reports, sentence and fights to it once it is in
/// [`CrimeView`] (a co-op player joining after the load).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn adopt_held_law(
    view: Res<CrimeView>,
    tick: Res<InteractionTick>,
    mut held: ResMut<HeldLaw>,
    mut ledgers: ResMut<StolenLedgers>,
    mut law: ResMut<CrimeLaw>,
    mut sentences: ResMut<CrimeSentences>,
    mut pursuits: ResMut<CrimePursuits>,
) {
    if held.0.is_empty() {
        return;
    }
    for p in &view.players {
        let Some(saved) = held.0.get_mut(&p.key) else { continue };
        if !saved.stolen.is_empty() && !ledgers.0.contains_key(&p.id) {
            ledgers.0.insert(p.id, std::mem::take(&mut saved.stolen));
        }
        let has_law = law.ledgers_of(p.id).next().is_some() || law.reports().any(|r| r.offender == p.id);
        if (!saved.crime.is_empty() || !saved.reports.is_empty()) && !has_law {
            law.restore(p.id, std::mem::take(&mut saved.crime), std::mem::take(&mut saved.reports), tick.0.0);
        }
        if !sentences.in_jail(p.id)
            && let Some(sentence) = saved.sentence.take()
        {
            sentences.resume(p.id, sentence);
        }
        if !saved.fights.is_empty() {
            pursuits.restore(p.id, std::mem::take(&mut saved.fights));
        }
        if saved.is_empty() {
            held.0.remove(&p.key);
        }
    }
}
