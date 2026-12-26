//! The live tunables reach the combat plugins' resources (`tuning`).

use bevy_app::App;
use sf_combat::sf_tunables::AnyDef;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

use crate::npc::NpcTuning;
use crate::settings::CombatDifficulty;
use crate::{BlowSounds, CombatData, EnemyBarsTuning, FlinchFeel, LockConfig, ThudFeel, tuning};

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
        .init_resource::<BlowSounds>()
        .init_resource::<EnemyBarsTuning>()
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
        ("combat.down.struck", "false"),
        ("combat.down.struck_player", "true"),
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
        ("combat.assist.windup_rate", "0.55"),
        ("combat.sound.enabled", "false"),
        ("combat.hud.target.hold_s", "1.5"),
        ("combat.hud.taken.enabled", "false"),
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
    assert_eq!(world.resource::<CombatData>().movesets.down, sf_combat::DownTuning { others: false, players: true });
    let read = |d: &sf_combat::sf_tunables::Def<f32>| match d.name() {
        "combat.flinch.strength" => 0.3,
        "combat.feel.thud.s" => 0.05,
        _ => d.default_value(),
    };
    assert_eq!(world.resource::<FlinchFeel>().0, sf_combat::FlinchTuning::from_values(true, read));
    assert_eq!(world.resource::<ThudFeel>().0, sf_combat::ThudTuning::from_values(false, read));
    let lock = world.resource::<LockConfig>();
    assert!(near(lock.params.view_back, 2.5) && near(lock.step_inset, 0.4) && near(lock.soft.cone, 45f32.to_radians()), "{lock:?}");
    let difficulty = world.resource::<CombatDifficulty>();
    assert!(difficulty.early_buffer && near(difficulty.assist.windup_rate, 0.55), "{difficulty:?}");
    assert!(!world.resource::<BlowSounds>().0.on);
    let bars = world.resource::<EnemyBarsTuning>();
    assert!(near(bars.target.hold_s, 1.5) && !bars.taken.enabled, "{bars:?}");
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

/// A resource that comes after the store was read has the live values too.
#[test]
fn a_resource_that_comes_later_gets_the_live_values() {
    let mut app = app(sf_combat::ALL_TUNABLES);
    set(&mut app, "combat.lean.enabled", "true");
    app.update();
    app.world_mut().remove_resource::<LockConfig>();
    app.world_mut().remove_resource::<CombatData>();
    app.update();
    app.insert_resource(CombatData::default());
    app.update();
    assert!(app.world().resource::<CombatData>().lean.to_target);
}
