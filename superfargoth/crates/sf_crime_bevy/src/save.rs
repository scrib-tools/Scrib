//! The host side of `sf/crime` (`docs/specs/crime.md` "Saves"). Slice `LW7`. The game wires
//! `sf_save_bevy::sections::crime(crime_save, crime_load)`.
//!
//! - [`crime_save`]: the objects' overlay ([`ObjectLaws::overlay`]) and, per player key, the
//!   stolen ledger of each player in [`CrimeView`] plus what [`HeldLaw`] keeps; `None` when all
//!   of it is empty (no section).
//! - [`crime_load`] (full replace): the overlay applies to each loaded base or waits for its cell;
//!   each player present in [`CrimeView`] gets its ledger back; everything else waits in
//!   [`HeldLaw`] (a player not joined yet, and the parts no host resource holds until `LW9a` and
//!   `LW15`: crime ledgers, reports, sentence), saved again as it is. [`adopt_held_law`] hands a
//!   held ledger to its player once it joins.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use sf_crime::{CrimeSave, PlayerLaw};
use sf_ids::PlayerKey;

use crate::host::{CrimeView, ObjectLaws, StolenLedgers};

/// Saved player law no live host resource holds (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HeldLaw(pub BTreeMap<PlayerKey, PlayerLaw>);

/// The `sf/crime` value of the world (`None`: nothing to save).
#[must_use]
pub fn crime_save(world: &World) -> Option<CrimeSave> {
    let mut players = world.get_resource::<HeldLaw>().map(|h| h.0.clone()).unwrap_or_default();
    if let (Some(ledgers), Some(view)) = (world.get_resource::<StolenLedgers>(), world.get_resource::<CrimeView>()) {
        for (id, ledger) in &ledgers.0 {
            let Some(p) = view.player(*id) else { continue };
            players.entry(p.key).or_default().stolen = ledger.clone();
        }
    }
    players.retain(|_, law| !law.is_empty());
    let objects = world.get_resource::<ObjectLaws>().map(ObjectLaws::overlay).unwrap_or_default();
    let save = CrimeSave { players, objects };
    (!save.is_empty()).then_some(save)
}

/// Applies a loaded `sf/crime` (full replace; module docs).
pub fn crime_load(world: &mut World, save: CrimeSave) {
    let keys: BTreeMap<PlayerKey, sf_ids::PlayerId> = world
        .get_resource::<CrimeView>()
        .map(|v| v.players.iter().map(|p| (p.key, p.id)).collect())
        .unwrap_or_default();
    let mut ledgers = BTreeMap::new();
    let mut held = BTreeMap::new();
    for (key, mut law) in save.players {
        if let Some(id) = keys.get(&key) {
            ledgers.insert(*id, std::mem::take(&mut law.stolen));
        }
        if !law.is_empty() {
            held.insert(key, law);
        }
    }
    world.insert_resource(StolenLedgers(ledgers));
    world.insert_resource(HeldLaw(held));
    world.get_resource_or_init::<ObjectLaws>().restore(save.objects);
}

/// Hands a held stolen ledger to its player once it is in [`CrimeView`] (a co-op player joining
/// after the load).
pub fn adopt_held_law(view: Res<CrimeView>, mut held: ResMut<HeldLaw>, mut ledgers: ResMut<StolenLedgers>) {
    if held.0.is_empty() {
        return;
    }
    for p in &view.players {
        let Some(law) = held.0.get_mut(&p.key) else { continue };
        if law.stolen.is_empty() || ledgers.0.contains_key(&p.id) {
            continue;
        }
        ledgers.0.insert(p.id, std::mem::take(&mut law.stolen));
        if law.is_empty() {
            held.0.remove(&p.key);
        }
    }
}
