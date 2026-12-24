//! What walking on water and a faster swim cost who has neither, counted, and that a body gets the same floor and stroke as when every sheet is
//! looked up on every tick. The effects run through the real pipeline; they, the people and the lake are made up and
//! nothing steps the bodies.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use glam::Vec3;
use sf_action_bevy::{ActionBody, ActionSystems};
use sf_controller_bevy::{ControllerSystems, Dormant, Locomotion, Mover, MoverMode, MoverParams, SWIM_SPEED_SCALE};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{EffectEntry, EffectKey, EffectOp, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, EffectTableRes, Effects, SfEffectsPlugin};
use sf_stats_bevy::sf_stats::{ActorKey, Inputs, Settle, Sheet, StatDef, StatKind, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use super::{SwimPlugin, SwimSpeedSettings};
use crate::SheetElsewhere;
use crate::testing::{Water, effect_table, fins, island, keys, lake, pond_skater, warm_socks};

const HZ: f64 = 64.0;

/// How many bodies' sheets were looked up; `always`: look every body's up, as if every sheet might have such an effect.
#[derive(Resource, Default)]
pub(super) struct Looked {
    count: AtomicU32,
    always: bool,
}

/// Counts a body about to be looked up. Whether it is not.
pub(super) fn looks(looked: Option<&Looked>, nobody: bool) -> bool {
    let Some(looked) = looked else { return nobody };
    let nobody = nobody && !looked.always;
    if !nobody {
        looked.count.fetch_add(1, Ordering::Relaxed);
    }
    nobody
}

/// Stats, effects and the swim rule over the lake (its surface at 0, 100 m square), in the order of a game whose action bodies move first.
pub(super) fn app(always: bool) -> App {
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let def = |key: &str| StatDef { key: key.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() };
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfStatsPlugin, SfEffectsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .insert_resource(StatTableRes(Arc::new(StatTable::new(vec![def("fins"), def("pond_skater"), def("warm_socks")], &[]).expect("table builds"))))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(EffectTableRes(Arc::new(effect_table())))
        .insert_resource(ActiveWorldspace(Some(island())))
        .insert_resource(lake())
        .insert_resource(keys())
        .insert_resource(Looked { always, ..Looked::default() })
        .configure_sets(FixedUpdate, ControllerSystems::Drive.after(ActionSystems::Move));
    app.add_plugins(SwimPlugin::<Water>::default());
    app
}

pub(super) fn place(app: &mut App, ws: Option<WorldspaceId>) {
    app.insert_resource(ActiveWorldspace(ws));
}

fn owner(n: u32) -> StatOwner {
    StatOwner::Actor(ActorKey(u128::from(n)))
}

/// Sheet and effects of person `n`.
fn sheet(app: &App, n: u32) -> (Stats, Effects) {
    let (table, rules) = (&app.world().resource::<StatTableRes>().0, &app.world().resource::<StatRules>().0);
    let (inputs, mut sheet) = (Inputs::default(), Sheet::new(table));
    sheet.settle(table, rules, &inputs, Settle::NewCharacter);
    (Stats::new(owner(n), sheet, inputs), Effects::new(owner(n)))
}

/// Person `n` with their feet at `y`: by `n`, a mover, an action body, or a mover with the sheet on a child; the sheet of 0 is
/// apart. Their body and who has the sheet.
pub(super) fn spawn(app: &mut App, n: u32, y: f32) -> [Entity; 2] {
    let at = WorldPos::ORIGIN.offset(Vec3::Y * y);
    let (sheet, params) = (sheet(app, n), MoverParams::default());
    let action = || ActionBody::new(Locomotion::new(at, 0.0), params, WorldPos::ORIGIN);
    let mover = || Mover::new(at, 0.0, params, WorldPos::ORIGIN);
    let world = app.world_mut();
    match n {
        0 => {
            let sheet = world.spawn(sheet).id();
            [world.spawn((action(), SheetElsewhere(sheet))).id(), sheet]
        }
        _ if n % 4 == 1 => [world.spawn((action(), sheet)).id(); 2],
        _ if n % 4 == 2 => {
            let body = world.spawn(mover()).id();
            [body, world.spawn((sheet, ChildOf(body))).id()]
        }
        _ => [world.spawn((mover(), sheet)).id(); 2],
    }
}

/// A potion of `effect` for person `n`.
pub(super) fn drink(app: &mut App, n: u32, effect: EffectKey, magnitude: f32, duration: f32) {
    let entry = EffectEntry { effect, arg: None, range: Range::OnSelf, area: 0.0, duration, magnitude: (magnitude, magnitude) };
    let op = EffectOp::Inflict {
        source: SourceRef { record: "test_potion".into(), item: None },
        class: SourceClass::Consumable,
        caster: None,
        entries: std::iter::once(entry).collect(),
        flags: InstanceFlags::default(),
        rolls: RollSeed(7),
    };
    app.world_mut().write_message(EffectCommand::new(owner(n), vec![op]));
}

pub(super) fn looked(app: &mut App, updates: u32) -> u32 {
    app.world_mut().resource_mut::<Looked>().count = AtomicU32::new(0);
    for _ in 0..updates {
        app.update();
    }
    app.world().resource::<Looked>().count.load(Ordering::Relaxed)
}

pub(super) fn loco(app: &mut App, e: Entity, change: impl FnOnce(&mut Locomotion)) {
    if let Some(mut m) = app.world_mut().get_mut::<Mover>(e) {
        change(&mut m.loco);
    } else if let Some(mut b) = app.world_mut().get_mut::<ActionBody>(e) {
        change(&mut b.loco);
    }
}

/// The stroke share and the water floor of `e`, bit for bit.
pub(super) fn made(app: &App, e: Entity) -> Option<(u32, Option<u64>)> {
    let (l, p) = match (app.world().get::<Mover>(e), app.world().get::<ActionBody>(e)) {
        (Some(m), _) => (&m.loco, &m.params),
        (None, Some(b)) => (&b.loco, &b.params),
        _ => return None,
    };
    Some((p.swim_speed_scale.to_bits(), l.water_floor.map(|f| f.height.to_bits())))
}

/// Fifty people on land, one with the sheet apart among them, some with another effect on them: a hundred ticks, no sheet looked up. While a flying one is faster
/// every body is, once a tick, and it gets its stroke; after it ends, or who has it is gone, none again.
#[test]
fn a_crowd_without_such_a_spell_is_not_looked_up() {
    let mut app = app(false);
    let people: Vec<_> = (0..50).map(|n| spawn(&mut app, n, 0.5)).collect();
    app.update();
    for n in 0..10 {
        drink(&mut app, n, warm_socks(), 1.0, 1.0);
    }
    assert_eq!(looked(&mut app, 100), 0, "nobody has one");
    let (swift, base) = (fins(), SWIM_SPEED_SCALE.default_value());
    let share = |app: &App, e| f32::from_bits(made(app, e).expect("a body").0);
    for n in [0, 1, 2, 3] {
        let [body, sheet] = people[n as usize];
        loco(&mut app, body, |l| l.mode = MoverMode::Fly { hover: None });
        drink(&mut app, n, swift.clone(), 50.0, 1.0);
        app.update();
        app.update();
        assert!((share(&app, body) - 1.5 * base).abs() < 1e-6, "person {n} flies with it");
        assert_eq!(looked(&mut app, 10), 500, "one has it: every body once a tick");
        looked(&mut app, 60);
        assert_eq!(looked(&mut app, 100), 0, "it ended");
        assert_eq!(share(&app, body).to_bits(), base.to_bits());
        drink(&mut app, n, pond_skater(), 0.0, 100.0);
        app.update();
        app.update();
        assert!(looked(&mut app, 10) == 500, "walking on water for long");
        app.world_mut().entity_mut(sheet).remove::<Effects>();
        app.update();
        assert_eq!(looked(&mut app, 100), 0, "the sheet is gone");
    }
}

/// A place is parked while the player is indoors: who walks on its water for good still does when it is back.
#[test]
fn a_lasting_spell_outlives_its_place_being_parked() {
    let mut app = app(false);
    let people: Vec<_> = (1..4).map(|n| spawn(&mut app, n, 0.0)).collect();
    let walk = pond_skater();
    let park = |app: &mut App, away: bool| {
        for e in people.iter().flatten() {
            let mut e = app.world_mut().entity_mut(*e);
            if away { e.insert(Disabled) } else { e.remove::<Disabled>() };
        }
    };
    let floors = |app: &App| people.iter().filter(|p| made(app, p[0]).expect("a body").1.is_some()).count();
    app.update();
    for n in 1..4 {
        drink(&mut app, n, walk.clone(), 0.0, 1000.0);
    }
    app.update();
    app.update();
    assert_eq!(floors(&app), 3);
    park(&mut app, true);
    looked(&mut app, 100);
    park(&mut app, false);
    app.update();
    assert_eq!(floors(&app), 3, "back with their place");
}

/// Four thousand ticks of potions, people who fly, swim, sleep, are parked with their place, lose their sheet, come and go: the stroke and the water floor of everybody are on each
/// tick those of looking everybody up.
#[test]
fn floors_and_strokes_are_those_of_looking_everybody_up() {
    let (mut few, mut all) = (app(false), app(true));
    let mut people: Vec<[[Entity; 2]; 2]> = (0..12).map(|n| [spawn(&mut few, n, 0.0), spawn(&mut all, n, 0.0)]).collect();
    let mut seed = 7_u32;
    let mut roll = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % n
    };
    let (walk, swift) = (pond_skater(), fins());
    let (mut floors, mut strokes) = (0, 0);
    for tick in 0..4000 {
        let (n, what, y) = (roll(12), roll(60), [0.5, 0.0, -0.3, -1.4, -4.0][roll(5) as usize]);
        let (magnitude, duration) = ([0.0, 30.0, -20.0][roll(3) as usize], [0.1, 0.5][roll(2) as usize]);
        for (i, app) in [&mut few, &mut all].into_iter().enumerate() {
            let [body, sheet_on] = people[n as usize][i];
            match what {
                0..2 => drink(app, n, walk.clone(), 0.0, duration),
                2..4 => drink(app, n, swift.clone(), magnitude, duration),
                4 => drink(app, n, warm_socks(), 1.0, duration),
                5..9 => loco(app, body, |l| l.position = WorldPos::ORIGIN.offset(Vec3::Y * y)),
                9 => loco(app, body, |l| l.mode = MoverMode::Fly { hover: None }),
                10..12 => loco(app, body, |l| l.mode = MoverMode::Ground),
                12 => drop(app.world_mut().entity_mut(body).insert(Dormant)),
                13..15 => drop(app.world_mut().entity_mut(body).remove::<Dormant>()),
                15 => drop(app.world_mut().entity_mut(sheet_on).remove::<Effects>()),
                16..18 => {
                    let new = sheet(app, n);
                    app.world_mut().entity_mut(sheet_on).insert(new);
                }
                18 => {
                    app.world_mut().despawn(body);
                    app.world_mut().try_despawn(sheet_on).ok();
                    people[n as usize][i] = spawn(app, n, y);
                }
                19 => app.world_mut().resource_mut::<SwimSpeedSettings>().base = if y < 0.0 { 0.5 } else { 0.7 },
                20..22 => {
                    for e in [body, sheet_on] {
                        app.world_mut().entity_mut(e).insert(Disabled);
                    }
                }
                22..26 => {
                    for e in [body, sheet_on] {
                        app.world_mut().entity_mut(e).remove::<Disabled>();
                    }
                }
                _ => {}
            }
            app.update();
        }
        for (n, &[[a, _], [b, _]]) in people.iter().enumerate() {
            let have = made(&few, a).expect("a body");
            assert_eq!(Some(have), made(&all, b), "tick {tick}, person {n}");
            floors += usize::from(have.1.is_some());
            let base = few.world().resource::<SwimSpeedSettings>().base;
            strokes += usize::from(have.0 != base.to_bits());
        }
    }
    let count = |app: &App| app.world().resource::<Looked>().count.load(Ordering::Relaxed);
    println!("{floors} floors, {strokes} strokes, {} of {} looked up", count(&few), count(&all));
    assert!(floors > 100 && strokes > 100 && count(&few) < count(&all), "the scenario reaches the rule");
}
