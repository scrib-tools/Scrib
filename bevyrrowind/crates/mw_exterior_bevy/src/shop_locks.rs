//! Scheduled shops lock at night in the game (slice `MA8f`, Modern, owner 2026-12-01 Q2;
//! `bevyrrowind/docs/specs/ai-adapter.md` "Night locks").
//!
//! - **At load** ([`add`], after `nav_links::add`, only with the schedules of [`crate::ai_schedules`]):
//!   `mw_ai::night_locks::ShopDoors` lists each interior's free entrances; each entrance whose link nothing
//!   refuses at load is lockable. The load-time `NavDoorStates` and `DoorOpeners` are kept as the base.
//! - **Each fixed tick, on a new game minute or a rules change** ([`apply_night_locks`]): the entrances of every
//!   shop none of whose keepers is at its post (on the running, staggered rules) read `DoorState::Locked`, and
//!   the shop's keepers pass them (`LockOpeners::keepers`), so a keeper walks home and back through its own
//!   locked door while everyone else's route is refused. Nothing locks when `mw.rules.ai.shops_lock_at_night`
//!   (`mw_ai::schedules::SHOPS_LOCK_AT_NIGHT`, on) is off, schedules are off (`AiSchedules` absent: Classic), or
//!   there is no clock. Derived from the clock: nothing is saved.
//! - **The player:** [`ShopNightLocks::locked`] (door, level, keepers) is the state a player's door gate reads.
//!   The game has no runtime lock gate yet (crime's lock host is not installed; `.ralph/QUESTIONS.md`, "For
//!   the crime lane"), so today only NPC routes see the locks.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use bevy::prelude::*;
use mw_ai::night_locks::{NightLock, ShopDoors};
use mw_ai::schedules::SHOPS_LOCK_AT_NIGHT;
use mw_walkers_bevy::door_openers::{DoorOpeners, LockOpeners};
use sf_ai_bevy::{AiLogicalSystems, AiSchedules};
use sf_nav::DoorState;
use sf_nav_bevy::NavDoorStates;
use sf_records::RecordDb;
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::{Id, Tunables, TunablesAppExt};
use sf_world::{DoorLink, LinkId, PlacementId};

use crate::ai_schedules::{ScheduleSwitch, sync_schedules};

/// Game milliseconds in a minute: the lock state is re-derived once per game minute.
const MINUTE_MS: u64 = 60_000; // tunables: const (unit)

/// The night locks' state (module docs).
#[derive(Resource, Clone, Debug)]
pub struct ShopNightLocks {
    /// `mw.rules.ai.shops_lock_at_night`.
    pub switch: Id<bool>,
    pub doors: ShopDoors,
    /// Each lockable entrance's link.
    pub links: HashMap<PlacementId, LinkId>,
    /// The load-time door states and openers the night locks go on top of.
    pub base_states: NavDoorStates,
    pub base_openers: DoorOpeners,
    /// The entrances locked now, with their level and keepers.
    pub locked: BTreeMap<PlacementId, NightLock>,
    /// (game minute, schedules on, switch on) of the last derivation.
    stamp: Option<(u64, bool, bool)>,
}

impl ShopNightLocks {
    /// Over `doors` and `links`, on top of the load-time `states` and `openers`; nothing locked yet.
    #[must_use]
    pub fn new(switch: Id<bool>, doors: ShopDoors, links: &[DoorLink], states: NavDoorStates, openers: DoorOpeners) -> Self {
        let entrance: HashSet<PlacementId> = doors.0.values().flatten().copied().collect();
        let links = links
            .iter()
            .filter(|l| !states.0.contains_key(&l.id()))
            .flat_map(|l| [l.a.door, l.b.door].into_iter().flatten().filter(|d| entrance.contains(d)).map(move |d| (d, l.id())))
            .collect();
        Self { switch, doors, links, base_states: states, base_openers: openers, locked: BTreeMap::new(), stamp: None }
    }
}

/// Re-derives the locked entrances and writes them into `NavDoorStates` and `DoorOpeners` (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn apply_night_locks(
    clock: Option<Res<GameClock>>,
    switch: Option<Res<ScheduleSwitch>>,
    schedules: Option<Res<AiSchedules>>,
    tunables: Res<Tunables>,
    mut locks: ResMut<ShopNightLocks>,
    mut states: ResMut<NavDoorStates>,
    mut openers: ResMut<DoorOpeners>,
) {
    let on = tunables.read(locks.switch);
    let rules_changed = switch.as_ref().is_some_and(Res::is_changed) || schedules.as_ref().is_some_and(Res::is_changed);
    let stamp = clock.as_ref().map(|c| (c.now.0 / MINUTE_MS, schedules.is_some(), on));
    if stamp == locks.stamp && !rules_changed {
        return;
    }
    locks.stamp = stamp;
    let want = match (clock, switch, schedules) {
        (Some(clock), Some(switch), Some(_)) if on => locks.doors.locked_at(switch.rules.index(), &switch.rules, &switch.cal, clock.now),
        _ => BTreeMap::new(),
    };
    if want == locks.locked {
        return;
    }
    let (mut s, mut o) = (locks.base_states.clone(), locks.base_openers.clone());
    for (door, lock) in &want {
        if let Some(link) = locks.links.get(door) {
            s.0.insert(*link, DoorState::Locked);
            o.0.insert(*link, vec![LockOpeners::keepers(&lock.keepers)]);
        }
    }
    debug!("ai shops: {} entrances night-locked", want.len());
    *states = s;
    *openers = o;
    locks.locked = want;
}

/// The lockable entrances over `db` and `links`, the switch and [`apply_night_locks`] (module docs). Call after
/// `nav_links::add`; does nothing without [`ScheduleSwitch`] (walkers off, no calendar).
pub fn add(app: &mut App, db: &RecordDb, links: &[DoorLink]) {
    let Some(index) = app.world().get_resource::<ScheduleSwitch>().map(|s| s.rules.index()) else { return };
    let keepers = index.keepers.len();
    let shops = index.keepers.values().map(|k| &k.shop).filter(|s| !index.always_open.contains(*s)).collect::<BTreeSet<_>>().len();
    let always_open = index.always_open.len();
    let switch = app.add_tunable(&SHOPS_LOCK_AT_NIGHT).id();
    let states = app.world().get_resource::<NavDoorStates>().cloned().unwrap_or_default();
    let openers = app.world().get_resource::<DoorOpeners>().cloned().unwrap_or_default();
    let locks = ShopNightLocks::new(switch, ShopDoors::build(db), links, states, openers);
    info!(
        "ai shops: {keepers} keepers keep {shops} shops that lock at night ({} entrances lockable; {always_open} interiors always open)",
        locks.links.len()
    );
    app.init_resource::<NavDoorStates>()
        .init_resource::<DoorOpeners>()
        .insert_resource(locks)
        .add_systems(FixedUpdate, apply_night_locks.after(sync_schedules).before(AiLogicalSystems::Step));
}

#[cfg(test)]
#[path = "shop_locks_tests.rs"]
mod tests;
