//! SW-12: a Swift Swim effect of magnitude 50 raises a body's swim stroke share to 1.5 x the base
//! (`OpenMW` `actor.hpp:28-34`); once the effect ends the share is the base again; the base follows
//! `move.swim.speed_scale` live. Ticks are 1/64 s; the effect runs through the real effects pipeline.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_action_bevy::ActionBody;
use sf_controller_bevy::{Locomotion, MoverParams, SWIM_SPEED_SCALE};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{EffectEntry, EffectOp, EffectTable, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, EffectTableRes, Effects, SfEffectsPlugin};
use sf_stats_bevy::sf_stats::{ActorKey, Inputs, Settle, Sheet, StatDef, StatKind, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_water::WaterWorld;
use sf_world_bevy::ActiveWorldspace;

use super::{SwimSpeedSettings, add};
use crate::water::Water;

const HZ: f64 = 64.0;

/// A `swiftswim` value stat: the magnitude stat the game's Swift Swim def writes
/// (`mw_stats::MAGNITUDE_STATS`; the rest of the game's stat table is irrelevant here).
fn stat_table() -> StatTable {
    let def = StatDef { key: "swiftswim".into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() };
    StatTable::new(vec![def], &[]).expect("table builds")
}

/// The game's own effect table (EF-W: Swift Swim is a magnitude stat there), so the test runs
/// the in-game def, not a stand-in.
fn effect_table() -> EffectTable {
    mw_effects::MwEffects::from_records(std::iter::empty()).table().clone()
}

/// Stats, effects, no water and the swim systems on 1/64 s ticks.
fn app() -> App {
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfStatsPlugin, SfEffectsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .insert_resource(StatTableRes(Arc::new(stat_table())))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(EffectTableRes(Arc::new(effect_table())))
        .insert_resource(ActiveWorldspace::default())
        .insert_resource(Water { world: WaterWorld::new(), time: 0.0 });
    add(&mut app, None);
    app
}

/// An action body with its sheet and effects (owner actor 1).
fn spawn(app: &mut App) -> bevy_ecs::entity::Entity {
    let owner = StatOwner::Actor(ActorKey(1));
    let table = &app.world().resource::<StatTableRes>().0;
    let rules = &app.world().resource::<StatRules>().0;
    let inputs = Inputs::default();
    let mut sheet = Sheet::new(table);
    sheet.settle(table, rules, &inputs, Settle::NewCharacter);
    let stats = Stats::new(owner, sheet, inputs);
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((body, stats, Effects::new(owner))).id()
}

/// Casts Swift Swim `magnitude` for `duration` s on actor 1.
fn cast(app: &mut App, magnitude: f32, duration: f32) {
    let key = SwimSpeedSettings::default().swift_swim;
    let entry = EffectEntry { effect: key, arg: None, range: Range::OnSelf, area: 0.0, duration, magnitude: (magnitude, magnitude) };
    let op = EffectOp::Inflict {
        source: SourceRef { record: "test_potion".into(), item: None },
        class: SourceClass::Consumable,
        caster: None,
        entries: std::iter::once(entry).collect(),
        flags: InstanceFlags::default(),
        rolls: RollSeed(7),
    };
    app.world_mut().write_message(EffectCommand::new(StatOwner::Actor(ActorKey(1)), vec![op]));
}

fn updates(app: &mut App, n: u32) {
    for _ in 0..n {
        app.update();
    }
}

fn share(app: &App, e: bevy_ecs::entity::Entity) -> f32 {
    app.world().get::<ActionBody>(e).expect("the body").params.swim_speed_scale
}

#[test]
fn swift_swim_raises_the_stroke_and_ends_with_the_effect() {
    let mut app = app();
    let e = spawn(&mut app);
    updates(&mut app, 4);
    let base = SWIM_SPEED_SCALE.default_value();
    assert!((share(&app, e) - base).abs() < 1e-6, "no effect: the base share");
    cast(&mut app, 50.0, 1.0);
    updates(&mut app, 8);
    let key = SwimSpeedSettings::default().swift_swim;
    assert!(app.world().get::<Effects>(e).expect("effects").active.magnitude(&key, None) > 0.0, "the effect runs");
    assert!((share(&app, e) - 1.5 * base).abs() < 1e-6, "magnitude 50: 1.5 x the base, got {}", share(&app, e));
    updates(&mut app, 2 * 64);
    assert!(app.world().get::<Effects>(e).expect("effects").active.magnitude(&key, None) <= 0.0, "the effect ended");
    assert!((share(&app, e) - base).abs() < 1e-6, "effect gone: the base again, got {}", share(&app, e));
}

#[test]
fn the_base_share_follows_its_tunable() {
    let mut app = app();
    let e = spawn(&mut app);
    {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        crate::shadow_tunables::set_layer(&mut tunables, &SWIM_SPEED_SCALE, 0.75, SetBy::User, "test");
    }
    updates(&mut app, 4);
    assert!((share(&app, e) - 0.75).abs() < 1e-6, "the live base, got {}", share(&app, e));
}

/// TUN-W: `move.swim.vertical_ratio` and `move.swim.pitch_below_m` (`sf_action`, SW-5) reach every
/// character's `CharacterParams` live: defaults first, then a User-layer set.
#[test]
fn the_stroke_tunables_reach_every_character_live() {
    use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
    use sf_action_bevy::{ActionCharacter, SWIM_PITCH_BELOW_M, SWIM_VERTICAL_RATIO};
    let mut app = app();
    let params = CharacterParams { swim_vertical_ratio: 0.0, swim_pitch_below: 0.0, ..CharacterParams::default() };
    let e = app.world_mut().spawn(ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), params)).id();
    let read = |app: &App| {
        let p = app.world().get::<ActionCharacter>(e).expect("the character").params;
        (p.swim_vertical_ratio, p.swim_pitch_below)
    };
    updates(&mut app, 4);
    assert_eq!(read(&app), (SWIM_VERTICAL_RATIO.default_value(), SWIM_PITCH_BELOW_M.default_value()), "the defaults");
    {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        crate::shadow_tunables::set_layer(&mut tunables, &SWIM_VERTICAL_RATIO, 0.9, SetBy::User, "test");
        crate::shadow_tunables::set_layer(&mut tunables, &SWIM_PITCH_BELOW_M, 1.25, SetBy::User, "test");
    }
    updates(&mut app, 4);
    assert_eq!(read(&app), (0.9, 1.25), "the live values");
}
