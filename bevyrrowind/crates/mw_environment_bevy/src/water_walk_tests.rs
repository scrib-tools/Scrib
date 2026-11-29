//! WW-2: Water Walking through the real effects pipeline and the game's effect table (EF-WW): a
//! body with the effect running stands on a flat pool's surface, one swimming under it is lifted
//! there, and once the effect ends it drops in and swims (swimming.md "Water Walking"). Ticks are
//! 1/60 s; the controller steps the movers over no ground, so only the water floor holds them.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use glam::{DVec3, Vec3};
use sf_controller_bevy::{LocomotionIntent, MoveIntent, Mover, MoverMode, MoverParams, SfControllerPlugin};
use sf_coords::{WorldPos, WorldTransform};
use sf_effects_bevy::sf_effects::{EffectEntry, EffectOp, EffectTable, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, EffectTableRes, Effects, SfEffectsPlugin};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_stats_bevy::sf_stats::{ActorKey, Inputs, Settle, Sheet, StatDef, StatKind, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use super::{WaterWalkEffect, add};
use crate::water::Water;

const HZ: f64 = 60.0;
/// The pool's level, world Y.
const LEVEL: f64 = 2.0;

/// The `waterwalking` value stat the game's def writes (`mw_stats::MAGNITUDE_STATS`).
fn stat_table() -> StatTable {
    let def = StatDef { key: "waterwalking".into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() };
    StatTable::new(vec![def], &[]).expect("table builds")
}

/// Stats, effects (`table`), the controller over no ground, a flooded interior at [`LEVEL`] as
/// the active worldspace, and the swim systems.
fn app_with(table: EffectTable) -> (App, WorldspaceId) {
    let frame = Duration::from_secs_f64(1.0 / HZ);
    #[allow(clippy::cast_possible_truncation)]
    let (room, world) = crate::water::flooded_interior("water walk pool", LEVEL as f32);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfStatsPlugin, SfEffectsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .add_plugins(SfControllerPlugin::<Physics>::default())
        .init_resource::<Physics>()
        .insert_resource(StatTableRes(Arc::new(stat_table())))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(EffectTableRes(Arc::new(table)))
        .insert_resource(ActiveWorldspace(Some(room.clone())))
        .insert_resource(Water { world, time: 0.0 });
    add(&mut app, None);
    (app, room)
}

/// The game's own effect table (EF-WW: Water Walking is a magnitude stat there).
fn app() -> App {
    app_with(mw_effects::MwEffects::from_records(std::iter::empty()).table().clone()).0
}

fn feet(y: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(3.0, y, -4.0))
}

/// A mover of actor 1 with its sheet and effects, feet at `y`, in `mode`.
fn spawn(app: &mut App, y: f64, mode: MoverMode) -> Entity {
    let owner = StatOwner::Actor(ActorKey(1));
    let table = &app.world().resource::<StatTableRes>().0;
    let rules = &app.world().resource::<StatRules>().0;
    let inputs = Inputs::default();
    let mut sheet = Sheet::new(table);
    sheet.settle(table, rules, &inputs, Settle::NewCharacter);
    let stats = Stats::new(owner, sheet, inputs);
    let mut mover = Mover::new(feet(y), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    mover.loco.mode = mode;
    app.world_mut().spawn((mover, MoveIntent(LocomotionIntent::IDLE), stats, Effects::new(owner))).id()
}

/// Lands `entry` on actor 1 as a potion would.
fn inflict(app: &mut App, entry: EffectEntry, class: SourceClass) {
    let op = EffectOp::Inflict {
        source: SourceRef { record: "test_potion".into(), item: None },
        class,
        caster: None,
        entries: std::iter::once(entry).collect(),
        flags: InstanceFlags::default(),
        rolls: RollSeed(7),
    };
    app.world_mut().write_message(EffectCommand::new(StatOwner::Actor(ActorKey(1)), vec![op]));
}

/// Water Walking for `duration` s, no magnitude (the no-magnitude effect: the rule reads that it
/// runs, not a sum).
fn cast(app: &mut App, duration: f32) {
    let effect = WaterWalkEffect::default().0;
    inflict(app, EffectEntry { effect, arg: None, range: Range::OnSelf, area: 0.0, duration, magnitude: (0.0, 0.0) }, SourceClass::Consumable);
}

fn mover(app: &App, e: Entity) -> &Mover {
    app.world().get::<Mover>(e).expect("the mover")
}

fn runs(app: &App, e: Entity) -> bool {
    let key = WaterWalkEffect::default().0;
    app.world().get::<Effects>(e).expect("effects").active.sources().iter().flat_map(|s| &s.effects).any(|a| a.effect == key)
}

/// Updates until the effect is on the sheet (at most 10 ticks).
fn until_running(app: &mut App, e: Entity) {
    for _ in 0..10 {
        app.update();
        if runs(app, e) {
            return;
        }
    }
    panic!("the effect never landed");
}

/// The feet's height over the pool's level.
fn over_level(app: &App, e: Entity) -> f64 {
    mover(app, e).loco.position.to_f64().y - LEVEL
}

#[test]
fn water_walking_keeps_a_walker_on_the_surface() {
    let mut app = app();
    let e = spawn(&mut app, LEVEL, MoverMode::Ground);
    cast(&mut app, 30.0);
    until_running(&mut app, e);
    // The first tick may fall a hair before the floor is set: let the cast pull it back.
    app.update();
    for tick in 0..120 {
        app.update();
        let m = mover(&app, e);
        assert_eq!(m.loco.mode, MoverMode::Ground, "tick {tick}");
        assert!(m.loco.water_floor.is_some(), "tick {tick}: the floor is set");
        assert!(over_level(&app, e).abs() <= 1e-3, "tick {tick}: feet at the surface, {:+.4} m", over_level(&app, e));
    }
}

#[test]
fn water_walking_lifts_a_swimmer() {
    let mut app = app();
    let e = spawn(&mut app, LEVEL - 2.0, MoverMode::Swim { surface: 2.0 });
    app.update();
    assert!(matches!(mover(&app, e).loco.mode, MoverMode::Swim { .. }), "swimming before the effect");
    cast(&mut app, 30.0);
    until_running(&mut app, e);
    for _ in 0..3 {
        app.update();
    }
    let m = mover(&app, e);
    assert_eq!(m.loco.mode, MoverMode::Ground, "lifted onto the surface within 3 ticks");
    assert!(over_level(&app, e).abs() <= 1e-3, "feet at the surface, {:+.4} m", over_level(&app, e));
}

#[test]
fn water_walking_ends_in_the_water() {
    let mut app = app();
    let e = spawn(&mut app, LEVEL, MoverMode::Ground);
    cast(&mut app, 0.5);
    until_running(&mut app, e);
    app.update();
    assert!(mover(&app, e).loco.water_floor.is_some(), "walking on the water");
    let mut ended = None;
    for tick in 0..120 {
        app.update();
        if !runs(&app, e) {
            ended = Some(tick);
            break;
        }
    }
    assert!(ended.is_some(), "the effect ends after 0.5 s");
    for _ in 0..60 {
        app.update();
        if matches!(mover(&app, e).loco.mode, MoverMode::Swim { .. }) {
            break;
        }
    }
    let m = mover(&app, e);
    assert!(m.loco.water_floor.is_none(), "the floor went with the effect");
    assert!(matches!(m.loco.mode, MoverMode::Swim { .. }), "dropped in and swims within 60 ticks: {:?}", m.loco.mode);
}

/// A floored `Ground` body 2 m under the surface with a ceiling 0.5 m over its head (its lift
/// blocked) follows the swim rule: it swims the next tick and stays under the ceiling, instead of
/// walking the bottom of deep water in `Ground` mode.
#[test]
fn a_blocked_wader_swims() {
    let (mut app, room) = app_with(mw_effects::MwEffects::from_records(std::iter::empty()).table().clone());
    let y = LEVEL - 2.0;
    let height = f64::from(MoverParams::default().height);
    // A slab 0.2 m thick, its underside 0.5 m over the head.
    let slab = WorldTransform::from_pos(feet(y + height + 0.6));
    {
        let mut physics = app.world_mut().resource_mut::<Physics>();
        physics.insert(&room, &BodyDesc::fixed(slab, ShapeRef::Box(Vec3::new(5.0, 0.1, 5.0)), Layer::STATIC));
        physics.worlds.set_active(Some(room.clone()));
        // No physics plugin steps here: refresh the queries so the casts see the slab.
        physics.world_mut(&room).expect("the room's world").refresh_queries();
    }
    let e = spawn(&mut app, y, MoverMode::Swim { surface: 2.0 });
    cast(&mut app, 30.0);
    until_running(&mut app, e);
    // Put it back on its feet, deep and floored: the next tick decides its mode.
    {
        let mut m = app.world_mut().get_mut::<Mover>(e).expect("the mover");
        m.loco.mode = MoverMode::Ground;
        m.loco.position = feet(y);
    }
    app.update();
    assert!(mover(&app, e).loco.water_floor.is_some(), "the floor is set");
    assert!(matches!(mover(&app, e).loco.mode, MoverMode::Swim { .. }), "deep and floored: it swims, {:?}", mover(&app, e).loco.mode);
    for _ in 0..30 {
        app.update();
    }
    let top = over_level(&app, e) + LEVEL + height;
    assert!(top <= y + height + 0.5 + 1e-3, "the ceiling holds it under: head at {top:.3}");
    assert!(matches!(mover(&app, e).loco.mode, MoverMode::Swim { .. }), "still swimming under the ceiling");
}

/// The installed game files (last version of each ID, load order): their MGEF and ALCH records.
fn installed() -> Option<(Vec<tes3::esp::MagicEffect>, Vec<tes3::esp::Alchemy>)> {
    use std::collections::BTreeMap;
    use tes3::esp::{ObjectFlags, Plugin, TES3Object};
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let mut mgefs = BTreeMap::new();
    let mut potions = BTreeMap::new();
    for file in install.game_files() {
        let bytes = std::fs::read(install.data_files.join(&file)).expect("a game file reads");
        let mut plugin = Plugin::new();
        plugin.load_bytes_filtered(&bytes, |tag| matches!(&tag, b"TES3" | b"MGEF" | b"ALCH")).expect("a game file parses");
        for object in plugin.objects {
            match object {
                TES3Object::MagicEffect(r) => {
                    mgefs.insert(r.effect_id as i32, r);
                }
                TES3Object::Alchemy(r) if r.flags.contains(ObjectFlags::DELETED) => {
                    potions.remove(&r.id.to_ascii_lowercase());
                }
                TES3Object::Alchemy(r) => {
                    potions.insert(r.id.to_ascii_lowercase(), r);
                }
                _ => {}
            }
        }
    }
    Some((mgefs.into_values().collect(), potions.into_values().collect()))
}

/// Over the real install: some potion carries `WaterWalking` (found by its effect, not an ID),
/// and drinking it (its mapped entry through the installed effect table) sets the floor on a
/// body standing on the pool.
#[test]
#[ignore = "real install: a Water Walking potion exists and sets the water floor"]
fn water_walking_is_reachable() {
    let Some((mgefs, potions)) = installed() else { return };
    let fx = mw_effects::MwEffects::from_records(&mgefs);
    let key = WaterWalkEffect::default().0;
    let carrying: Vec<(String, EffectEntry, SourceClass)> = potions
        .iter()
        .filter_map(|p| {
            let (src, _) = mw_effects::map_potion(&fx, p);
            src.effects.iter().find(|e| e.effect == key).map(|e| (p.id.clone(), e.clone(), src.class))
        })
        .collect();
    eprintln!("{} potions carry WaterWalking: {:?}", carrying.len(), carrying.iter().map(|(id, e, _)| (id, e.magnitude, e.duration)).collect::<Vec<_>>());
    let (id, entry, class) = carrying.first().cloned().expect("an installed potion carries WaterWalking");
    let (mut app, _) = app_with(fx.table().clone());
    let e = spawn(&mut app, LEVEL, MoverMode::Ground);
    inflict(&mut app, entry, class);
    until_running(&mut app, e);
    app.update();
    let m = mover(&app, e);
    assert!(m.loco.water_floor.is_some(), "{id}: the floor is set");
    assert_eq!(m.loco.mode, MoverMode::Ground, "{id}: standing on the water");
}
