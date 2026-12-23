//! SW-8: an NPC body held 3 m under a flat lake drowns on the breath rule's clock; water breathing
//! and creatures never drown; lifted out its breath refills and the component goes; the game
//! settings land on the `Mod` layer. Ticks are 1/64 s (binary-exact), so tick counts are exact.
//!
//! Nothing steps the bodies (no action or controller plugin): they stay where they are put.
#![allow(clippy::float_cmp)] // exact: tunable values copied through

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use glam::{DVec2, Vec3};
use mw_actors::{CREATURE_KIND, NPC_KIND};
use sf_action_bevy::ActionBody;
use sf_character_bevy::Character;
use sf_controller_bevy::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{EffectEntry, EffectOp, EffectTable, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, EffectTableRes, Effects, SfEffectsPlugin};
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::{ActorKey, ApplyCtx, Cause, CauseKind, Inputs, Rebase, Role, Settle, Sheet, StatDef, StatIdx, StatKind, StatOp, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_water::{WaterBody, WaterKind, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world_bevy::ActiveWorldspace;

use super::{Breath, BreathGmsts, BreathSettings, add};
use crate::water::Water;

const HZ: f64 = 64.0;
const HEALTH: StatIdx = StatIdx(0);
/// Ticks in `s` seconds.
const fn ticks(s: u32) -> u32 {
    s * 64
}

/// Fixed ticks run so far.
#[derive(Resource, Default)]
struct Ticks(u32);

fn count(mut ticks: ResMut<Ticks>) {
    ticks.0 += 1;
}

/// A flat lake at y 0, 100 m square around the origin, in the exterior.
fn lake() -> WaterWorld {
    let c = |x: f64, z: f64| DVec2::new(x, z);
    let ws = mw_world::ids::exterior();
    let body = WaterBody {
        id: RecordId::new("test_lake"),
        worldspace: ws.clone(),
        kind: WaterKind::Lake,
        shape: WaterShape::Polygon { outline: vec![c(-50.0, -50.0), c(50.0, -50.0), c(50.0, 50.0), c(-50.0, 50.0)], holes: vec![] },
        level: 0.0,
        priority: 0,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    };
    let mut world = WaterWorld::new();
    world.insert(ws, WorldspaceWater::new(vec![body]));
    world
}

/// Health and a `waterbreathing` value stat (the magnitude stat the game's Water Breathing def
/// writes, `mw_stats::MAGNITUDE_STATS`).
fn stat_table() -> StatTable {
    let def = |key: &str, kind| StatDef { key: key.into(), kind, group: "test".into(), public: false, label: String::new() };
    let defs = vec![
        def("health", StatKind::Pool { depleted_below: 1.0, rebase: Rebase::KeepCurrent }),
        def("waterbreathing", StatKind::Value { min: 0.0, cap: None }),
    ];
    StatTable::new(defs, &[(Role::Health, "health".into())]).expect("table builds")
}

/// The game's own effect table (EF-W: Water Breathing is a magnitude stat there), so the test
/// runs the in-game def, not a stand-in.
fn effect_table() -> EffectTable {
    mw_effects::MwEffects::from_records(std::iter::empty()).table().clone()
}

/// Stats, effects, the lake and the breath system (`gmsts` its game settings) on 1/64 s ticks.
fn app(gmsts: BreathGmsts) -> App {
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfStatsPlugin, SfEffectsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .insert_resource(StatTableRes(Arc::new(stat_table())))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(EffectTableRes(Arc::new(effect_table())))
        .insert_resource(ActiveWorldspace::default())
        .insert_resource(Water { world: lake(), time: 0.0 })
        .init_resource::<Ticks>()
        .add_systems(FixedUpdate, count);
    add(&mut app, gmsts);
    app
}

/// A full sheet with 100 health.
fn sheet(app: &App, owner: StatOwner) -> Stats {
    let table = &app.world().resource::<StatTableRes>().0;
    let rules = &app.world().resource::<StatRules>().0;
    let inputs = Inputs::default();
    let mut s = Sheet::new(table);
    let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs: &inputs };
    let ops = [StatOp::SetBase { stat: HEALTH, value: 100.0 }];
    assert_eq!(sf_stats_bevy::sf_stats::apply(table, rules, &mut s, &ops, &ctx, &mut Vec::new()), 0);
    s.settle(table, rules, &inputs, Settle::NewCharacter);
    Stats::new(owner, s, inputs)
}

/// An action body of record `kind` with its sheet and effects, its feet `depth` m under the surface.
fn spawn(app: &mut App, n: u128, kind: &str, depth: f32) -> Entity {
    let owner = StatOwner::Actor(ActorKey(n));
    let stats = sheet(app, owner);
    let at = WorldPos::ORIGIN.offset(Vec3::Y * -depth);
    let body = ActionBody::new(Locomotion::new(at, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((body, stats, Effects::new(owner), Character::record(kind, RecordId::new("test_actor")))).id()
}

/// Updates until `n` more fixed ticks ran.
fn run_ticks(app: &mut App, n: u32) {
    let until = app.world().resource::<Ticks>().0 + n;
    while app.world().resource::<Ticks>().0 < until {
        app.update();
    }
    assert_eq!(app.world().resource::<Ticks>().0, until, "one tick per update");
}

fn health(app: &App, e: Entity) -> f32 {
    let table = &app.world().resource::<StatTableRes>().0;
    app.world().get::<Stats>(e).expect("a sheet").view(table).current(HEALTH)
}

fn breath(app: &App, e: Entity) -> Option<f32> {
    app.world().get::<Breath>(e).map(|b| b.left_s)
}

/// 20 s of breath, then 3 health per second: nothing for the first 1279 ticks, 85 (+- one tick's
/// 3/64) at 25 s.
#[test]
fn an_npc_held_under_water_drowns_after_its_breath() {
    let mut app = app(BreathGmsts::default());
    let e = spawn(&mut app, 1, NPC_KIND, 3.0);
    run_ticks(&mut app, ticks(20) - 1);
    assert_eq!(health(&app, e), 100.0, "no damage before 20 s");
    assert!(breath(&app, e).is_some_and(|left| left > 0.0), "holding its breath: {:?}", breath(&app, e));
    run_ticks(&mut app, ticks(5) + 1);
    let h = health(&app, e);
    assert!((h - 85.0).abs() <= 3.0 / 64.0 + 1e-4, "3 x (25 - 20) lost by 25 s: health {h}");
    assert_eq!(breath(&app, e), Some(0.0));
}

/// IP-2: in a flooded interior (its pool at 2 m, IP-1) an NPC with its head under holds its breath
/// and it drains at the game's rate; one standing above the level has no breath to hold.
#[test]
fn breath_drains_under_a_flooded_interior() {
    let mut app = app(BreathGmsts::default());
    let (room, world) = crate::water::flooded_interior("flooded cave", 2.0);
    app.insert_resource(ActiveWorldspace(Some(room))).insert_resource(Water { world, time: 0.0 });
    // `spawn` puts the feet `depth` under y 0: -1 m is 3 m under the interior's level, 2.5 m above it.
    let under = spawn(&mut app, 1, NPC_KIND, 1.0);
    let above = spawn(&mut app, 2, NPC_KIND, -2.5);
    run_ticks(&mut app, ticks(5));
    let left = breath(&app, under).expect("holding its breath");
    assert!((left - 15.0).abs() <= 2.0 / 64.0, "20 s of breath, 5 s gone (two ticks' slack): {left}");
    assert_eq!(breath(&app, above), None);
    assert_eq!(health(&app, under), 100.0);
}

#[test]
fn water_breathing_never_drowns() {
    let mut app = app(BreathGmsts::default());
    let e = spawn(&mut app, 1, NPC_KIND, 3.0);
    let key = BreathSettings::default().water_breathing;
    let entry = EffectEntry { effect: key.clone(), arg: None, range: Range::OnSelf, area: 0.0, duration: 60.0, magnitude: (1.0, 1.0) };
    let cast = EffectOp::Inflict {
        source: SourceRef { record: "test_potion".into(), item: None },
        class: SourceClass::Consumable,
        caster: None,
        entries: std::iter::once(entry).collect(),
        flags: InstanceFlags::default(),
        rolls: RollSeed(7),
    };
    app.world_mut().write_message(EffectCommand::new(StatOwner::Actor(ActorKey(1)), vec![cast]));
    run_ticks(&mut app, ticks(25));
    let fx = app.world().get::<Effects>(e).expect("effects");
    assert!(fx.active.magnitude(&key, None) > 0.0, "the effect runs");
    assert_eq!(health(&app, e), 100.0);
}

#[test]
fn a_creature_never_drowns() {
    let mut app = app(BreathGmsts::default());
    let e = spawn(&mut app, 1, CREATURE_KIND, 3.0);
    run_ticks(&mut app, ticks(25));
    assert_eq!(breath(&app, e), None, "no breath on a creature");
    assert_eq!(health(&app, e), 100.0);
}

/// Out of breath, lifted 1 m out: the 2 s refill is half way after 64 ticks, and the component
/// is gone once full (removed by command: by the next tick).
#[test]
fn out_of_the_water_the_breath_refills_and_goes() {
    let mut app = app(BreathGmsts::default());
    let e = spawn(&mut app, 1, NPC_KIND, 3.0);
    run_ticks(&mut app, ticks(21));
    assert_eq!(breath(&app, e), Some(0.0));
    app.world_mut().get_mut::<ActionBody>(e).expect("the body").loco.position = WorldPos::ORIGIN.offset(Vec3::Y);
    let dry = health(&app, e);
    run_ticks(&mut app, 64);
    let left = breath(&app, e).expect("still refilling");
    assert!((left - 10.0).abs() <= 1e-3, "half of 20 s after 1 s: {left}");
    run_ticks(&mut app, 65);
    assert_eq!(breath(&app, e), None, "full and dry: removed");
    assert_eq!(health(&app, e), dry, "no damage out of the water");
}

#[test]
fn game_settings_land_on_the_content_layer() {
    let gmsts = BreathGmsts { hold_s: Some(30.0), damage_per_s: Some(5.0), swim_height_scale: Some(0.8) };
    let mut a = app(gmsts);
    a.update();
    let p = a.world().resource::<BreathSettings>().params;
    assert_eq!((p.hold_s, p.damage_per_s, p.submerged_fraction), (30.0, 5.0, 1.25));
    let tunables = a.world().resource::<Tunables>();
    for name in ["swim.breath.hold_s", "swim.breath.damage_per_s", "swim.breath.submerged_fraction"] {
        let id = tunables.id(name).expect("registered");
        assert_eq!(tunables.var(id).set_by(), SetBy::Content, "{name}");
    }
    let mut none = app(BreathGmsts::default());
    none.update();
    assert_eq!(none.world().resource::<BreathSettings>().params, sf_water::BreathParams::default());
}
