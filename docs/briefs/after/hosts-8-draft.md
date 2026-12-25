# Draft of hosts 8, first step: never compiled, never tested

Not part of the build. Goes away when the slice is in.

## Read for it on the 25th (nothing of it built)

- **More than the draft follows:** `BlowSounds` (`SoundTuning::from_values(switch, read)`), `EnemyBarsTuning::from_values(switch, read)`, `CombatDifficulty::assist` (`AssistTuning::from_values(read)`): one
  `store.tune` each. `tune` takes the resource by value, so `CombatDifficulty` (assist, early buffer) needs a reborrow for its second call. `EnemyBarsPlugin` is the fifth plugin that calls `tuning::add`.
- **Leaves `read_tunables`** (`mw_player_bevy/src/combat.rs:352`): thud, npc, data (lean), flinch, sounds, bars, difficulty, lock. **Stays:** all of `CombatTuning` (`hit_feel` and the five switches too) and
  `ModernRules`. The game registers every `combat.*` itself (`register_tunables`), so "a resource without a registered tunable stays" changes nothing there.
- **Tests that add `read_tunables` by hand:** `mw_player_bevy/src/tests_files.rs:136` reads `CombatDifficulty::assist`: it needs `CombatSettingsPlugin` in place of the `init_resource`. `encumbrance.rs:82` and
  `mw_exterior_bevy/src/level/sparring_lab.rs:226` read `CombatTuning` only, as far as read.
- **Time:** values arrive in `PreUpdate` (after `Bind`), before the fixed loop; today in `Update`, after it.
- **The sample** (`sf_sample/src/foes.rs:39`, `tune` `:50`): thuds are obeyed (`feel::thuds`, and `combat.feel.rumble.enabled` also gates the rumble of a hit). The lean works only for a sheet with a `lean` line, and
  none of the sample's has one: a mod's could. `HudPlugin` adds `EnemyBarsPlugin`, so `combat.hud.*` looks obeyed too: check that a bar shows, then register it. Not obeyed: lock, soft aim, assists, flinch, sounds.
  Registration must come before `apply_mod_values` in `SamplePlugin::build`. The comment on top of `base/assets/records/tunables.ron` names what can be set.

## `superfargoth/crates/sf_combat_bevy/src/tuning.rs`

```rust
//! The live `combat.*` tunables reach the combat plugins' own resources here, for every game: the NPC fighters' numbers, the
//! lean of a swing, the flinch, a gamepad's thuds, the lock and the soft aim, the early buffer. On a change of the store, and
//! when one of the resources is put in anew.
//!
//! A game registers the tunables it obeys. A resource none of whose tunables is registered stays as its game has set it.

use std::cell::Cell;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::*;
use sf_combat::sf_tunables::Def;
use sf_combat::{FlinchTuning, LeanRules, ThudTuning, aim, difficulty, feel, flinch, lean, lock};
use sf_tunables_bevy::{TunableSystems, Tunables};

use crate::npc::NpcTuning;
use crate::settings::CombatDifficulty;
use crate::{CombatData, FlinchFeel, LockConfig, ThudFeel};

/// Copies the store's values into the resources ([module docs](self)); after it, this frame's `Update` sees them.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CombatTuningSystems;

/// Added by each combat plugin that has a tuned resource.
pub(crate) struct CombatTuningPlugin;

impl Plugin for CombatTuningPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, follow.in_set(CombatTuningSystems).after(TunableSystems::Bind));
    }
}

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
    fn tune<R: Resource, V: PartialEq>(&self, resource: Option<ResMut<R>>, value: impl Fn(&mut R) -> &mut V, next: impl FnOnce(&R, &Live) -> V) {
        let Some(mut resource) = resource.filter(|r| self.changed || r.is_added()) else { return };
        let live = Live { store: self.store, known: Cell::new(false) };
        let to = next(&resource, &live);
        if live.known.get() && *value(resource.bypass_change_detection()) != to {
            *value(&mut resource) = to;
        }
    }
}

type Tuned<'w> = (
    Option<ResMut<'w, NpcTuning>>,
    Option<ResMut<'w, CombatData>>,
    Option<ResMut<'w, FlinchFeel>>,
    Option<ResMut<'w, ThudFeel>>,
    Option<ResMut<'w, LockConfig>>,
    Option<ResMut<'w, CombatDifficulty>>,
);

fn follow(store: Option<Res<Tunables>>, (npc, data, flinch_feel, thuds, locks, assists): Tuned, mut seen: Local<Option<u64>>) {
    let Some(store) = store else { return };
    let changed = seen.replace(store.revision()) != Some(store.revision());
    let store = Changes { store: &store, changed };
    store.tune(npc, |r| r, |r, live| NpcTuning { seed: r.seed, ..NpcTuning::from_values(|d| live.float(d), |d| live.count(d)) });
    store.tune(data, |r| &mut r.lean, |_, live| LeanRules {
        rate: live.float(&lean::RATE).to_radians(),
        to_target: live.switch(&lean::ENABLED),
        by_view: live.switch(&lean::VIEW_PITCH),
    });
    store.tune(flinch_feel, |r| &mut r.0, |_, live| FlinchTuning::from_values(live.switch(&flinch::ENABLED), |d| live.float(d)));
    store.tune(thuds, |r| &mut r.0, |_, live| ThudTuning::from_values(live.switch(&feel::RUMBLE_ON), |d| live.float(d)));
    store.tune(locks, |r| r, |r, live| {
        let mut to = *r;
        to.params.view_back = live.float(&lock::VIEW_BACK);
        to.step_inset = live.float(&lock::STEP_INSET_M);
        to.soft.reach = live.float(&aim::REACH_M);
        to.soft.cone = live.float(&aim::CONE_DEG).to_radians();
        to.soft.window = live.float(&aim::WINDOW_S);
        to
    });
    store.tune(assists, |r| &mut r.early_buffer, |_, live| live.switch(&difficulty::EARLY_BUFFER));
}
```

## `superfargoth/crates/sf_combat_bevy/src/tests_tuning.rs`

```rust
//! The live tunables reach the combat plugins' resources (`tuning`).

use bevy_app::App;
use sf_combat::sf_tunables::AnyDef;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

use crate::npc::NpcTuning;
use crate::settings::CombatDifficulty;
use crate::{CombatData, FlinchFeel, LockConfig, ThudFeel, tuning};

/// Every tuned resource beside the store; the game obeys `registered`.
fn app(registered: &'static [&'static dyn AnyDef]) -> App {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin)
        .init_resource::<NpcTuning>()
        .init_resource::<CombatData>()
        .init_resource::<FlinchFeel>()
        .init_resource::<ThudFeel>()
        .init_resource::<LockConfig>()
        .init_resource::<CombatDifficulty>()
        .register_tunables(registered);
    tuning::add(&mut app);
    tuning::add(&mut app);
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name.to_owned(), value.to_owned(), SetBy::Console));
}

#[test]
fn each_tuned_resource_follows_the_store_in_the_same_frame() {
    let mut app = app(sf_combat::ALL_TUNABLES);
    app.world_mut().resource_mut::<NpcTuning>().seed = 7;
    app.update();
    for (name, value) in [
        ("combat.npc.duelist.strafe", "0.9"),
        ("combat.lean.enabled", "true"),
        ("combat.lean.rate_deg_s", "90"),
        ("combat.flinch.enabled", "true"),
        ("combat.flinch.strength", "0.3"),
        ("combat.feel.rumble.enabled", "false"),
        ("combat.feel.thud.s", "0.05"),
        ("combat.lock.view_back", "2.5"),
        ("combat.step.reach_inset_m", "0.4"),
        ("combat.soft_aim.cone_deg", "45"),
        ("combat.assist.early_buffer.enabled", "true"),
    ] {
        set(&mut app, name, value);
    }
    app.update();
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    let world = app.world();
    let npc = world.resource::<NpcTuning>();
    assert!(near(npc.strafe, 0.9) && npc.seed == 7, "the world's seed is no tunable: {npc:?}");
    let lean = world.resource::<CombatData>().lean;
    assert!(lean.to_target && near(lean.rate, 90f32.to_radians()), "{lean:?}");
    let read = |d: &sf_combat::sf_tunables::Def<f32>| match d.name() {
        "combat.flinch.strength" => 0.3,
        "combat.feel.thud.s" => 0.05,
        _ => d.default_value(),
    };
    assert_eq!(world.resource::<FlinchFeel>().0, sf_combat::FlinchTuning::from_values(true, read));
    assert_eq!(world.resource::<ThudFeel>().0, sf_combat::ThudTuning::from_values(false, read));
    let lock = world.resource::<LockConfig>();
    assert!(near(lock.params.view_back, 2.5) && near(lock.step_inset, 0.4) && near(lock.soft.cone, 45f32.to_radians()), "{lock:?}");
    assert!(world.resource::<CombatDifficulty>().early_buffer);
}

/// A game that registers the lean alone keeps its own fighters' numbers; what it changes by hand stays until the store changes.
#[test]
fn a_resource_without_a_registered_tunable_stays_the_games() {
    let mut app = app(&[&sf_combat::lean::ENABLED]);
    app.world_mut().resource_mut::<NpcTuning>().strafe = 0.123;
    app.update();
    set(&mut app, "combat.lean.enabled", "true");
    app.update();
    assert!((app.world().resource::<NpcTuning>().strafe - 0.123).abs() < 1e-6);
    assert!(app.world().resource::<CombatData>().lean.to_target);
    app.world_mut().resource_mut::<CombatData>().lean.to_target = false;
    app.update();
    assert!(!app.world().resource::<CombatData>().lean.to_target, "the store did not change");
}

/// New sheets put in anew (a reload) do not lose the live values.
#[test]
fn a_resource_put_in_anew_gets_the_live_values() {
    let mut app = app(sf_combat::ALL_TUNABLES);
    set(&mut app, "combat.lean.enabled", "true");
    app.update();
    app.insert_resource(CombatData::default());
    app.world_mut().remove_resource::<LockConfig>();
    app.update();
    assert!(app.world().resource::<CombatData>().lean.to_target);
}
```
