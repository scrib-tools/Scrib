//! The live `combat.*` tunables reach the combat plugins' own resources here, for every game: the NPC fighters' numbers, the
//! lean of a swing, who can be struck while down, the flinch, a gamepad's thuds, the blows' sounds, the lock and the soft aim, the assists, the enemy bars. On a
//! change of the store, and when one of the resources comes later than it. (One put in over another counts as set by hand: it stays
//! until the store changes.)
//!
//! A game registers the tunables it obeys; of a resource with some of them registered, the others have their defaults. A resource none
//! of whose tunables is registered stays as its game has set it.

use std::cell::Cell;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use sf_combat::sf_tunables::Def;
use sf_combat::{DownTuning, FlinchTuning, LeanRules, ThudTuning, aim, difficulty, down, feel, flinch, lean, lock, sounds};
use sf_tunables_bevy::{TunableSystems, Tunables};

use crate::npc::NpcTuning;
use crate::settings::CombatDifficulty;
use crate::{BlowSounds, CombatData, EnemyBarsTuning, FlinchFeel, LockConfig, ThudFeel};

struct CombatTuningPlugin;

impl Plugin for CombatTuningPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, follow.after(TunableSystems::Bind));
    }
}

/// Called by each combat plugin that has a tuned resource.
pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<CombatTuningPlugin>() {
        app.add_plugins(CombatTuningPlugin);
    }
}

/// The store's values; an unregistered tunable has its default, and `known` says whether any was registered.
struct Live<'a> {
    store: &'a Tunables,
    known: Cell<bool>,
}

macro_rules! read {
    ($name:ident, $kind:ty) => {
        fn $name(&self, def: &Def<$kind>) -> $kind {
            self.store.id_of(def).map_or_else(
                |_| def.default_value(),
                |id| {
                    self.known.set(true);
                    self.store.read(id)
                },
            )
        }
    };
}

impl Live<'_> {
    read!(float, f32);
    read!(count, u32);
    read!(switch, bool);
}

/// The store, and whether a value in it changed since the last look.
struct Changes<'a> {
    store: &'a Tunables,
    changed: bool,
}

impl Changes<'_> {
    /// Writes `next` into the resource's `value`, if one of the tunables `next` reads is registered and it differs.
    fn tune<R: Resource<Mutability = Mutable>, V: PartialEq>(&self, resource: &mut Option<ResMut<R>>, value: impl Fn(&mut R) -> &mut V, next: impl FnOnce(&R, &Live) -> V) {
        let Some(resource) = resource.as_mut().filter(|r| self.changed || r.is_added()) else { return };
        let live = Live { store: self.store, known: Cell::new(false) };
        let to = next(resource, &live);
        if live.known.get() && *value(resource.bypass_change_detection()) != to {
            *value(resource) = to;
        }
    }
}

type Tuned<'w> = (
    Option<ResMut<'w, NpcTuning>>,
    Option<ResMut<'w, CombatData>>,
    Option<ResMut<'w, FlinchFeel>>,
    Option<ResMut<'w, ThudFeel>>,
    Option<ResMut<'w, BlowSounds>>,
    Option<ResMut<'w, LockConfig>>,
    Option<ResMut<'w, CombatDifficulty>>,
    Option<ResMut<'w, EnemyBarsTuning>>,
);

fn follow(store: Option<Res<Tunables>>, (mut npc, mut data, mut flinch_feel, mut thuds, mut blows, mut locks, mut assists, mut bars): Tuned, mut seen: Local<Option<u64>>) {
    let Some(store) = store else { return };
    let changed = seen.replace(store.revision()) != Some(store.revision());
    let store = Changes { store: &store, changed };
    store.tune(&mut npc, |r| r, |r, live| NpcTuning { seed: r.seed, ..NpcTuning::from_values(|d| live.float(d), |d| live.count(d)) });
    store.tune(&mut data, |r| &mut r.lean, |_, live| LeanRules {
        rate: live.float(&lean::RATE).to_radians(),
        to_target: live.switch(&lean::ENABLED),
        by_view: live.switch(&lean::VIEW_PITCH),
    });
    store.tune(&mut data, |r| &mut r.movesets.down, |_, live| DownTuning { others: live.switch(&down::STRUCK), players: live.switch(&down::STRUCK_PLAYER) });
    store.tune(&mut flinch_feel, |r| &mut r.0, |_, live| FlinchTuning::from_values(live.switch(&flinch::ENABLED), |d| live.float(d)));
    store.tune(&mut thuds, |r| &mut r.0, |_, live| ThudTuning::from_values(live.switch(&feel::RUMBLE_ON), |d| live.float(d)));
    store.tune(&mut blows, |r| &mut r.0, |_, live| sounds::SoundTuning::from_values(|d| live.switch(d), |d| live.float(d)));
    store.tune(&mut locks, |r| r, |r, live| {
        let mut to = *r;
        to.params.view_back = live.float(&lock::VIEW_BACK);
        to.step_inset = live.float(&lock::STEP_INSET_M);
        to.soft.reach = live.float(&aim::REACH_M);
        to.soft.cone = live.float(&aim::CONE_DEG).to_radians();
        to.soft.window = live.float(&aim::WINDOW_S);
        to
    });
    store.tune(&mut assists, |r| &mut r.early_buffer, |_, live| live.switch(&difficulty::EARLY_BUFFER));
    store.tune(&mut assists, |r| &mut r.assist, |_, live| difficulty::AssistTuning::from_values(|d| live.float(d)));
    store.tune(&mut bars, |r| r, |_, live| EnemyBarsTuning::from_values(|d| live.switch(d), |d| live.float(d)));
}
