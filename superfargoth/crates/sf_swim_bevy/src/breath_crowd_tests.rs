//! What the breath rule costs, counted: with a crowd on land it does not run, and what it does for those in the water is what
//! it does when everybody is asked. Made-up people in a made-up lake; nothing steps them, they stay where they are put.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, FixedUpdate, Last};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use glam::Vec3;
use sf_action_bevy::ActionBody;
use sf_controller_bevy::{Dormant, Locomotion, Mover, MoverMode, MoverParams};
use sf_coords::WorldPos;
use sf_stats_bevy::sf_stats::{ActorKey, ApplyCtx, Cause, CauseKind, Inputs, Rebase, Role, Settle, Sheet, StatDef, StatIdx, StatKind, StatOp, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatCommand, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_world_bevy::ActiveWorldspace;

use super::{Breath, BreathPlugin, BreathSettings, Drowns, breathe};
use crate::swim::InWater;
use crate::testing::{Water, cellar, island, lake};
use crate::{SwimPlugin, SwimSystems, counts};

const HZ: f64 = 64.0;
const HEALTH: StatIdx = StatIdx(0);

/// In how many of the next `updates` the breath rule ran; `each` goes before every one.
fn runs(app: &mut App, updates: u32, each: impl FnMut(&mut App, u32)) -> u32 {
    counts::runs(app, &[counts::of(breathe::<Water>)], updates, each)[0]
}

/// Every stat command so far, in order: whose, what.
#[derive(Resource, Default)]
pub(super) struct Hurt(pub Vec<(StatOwner, Vec<StatOp>)>);

/// The swim and the breath rule over the lake (its surface at 0, 100 m square) on 1/64 s ticks.
pub(super) fn app() -> App {
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let def = StatDef { key: "health".into(), kind: StatKind::Pool { depleted_below: 1.0, rebase: Rebase::KeepCurrent }, group: "test".into(), public: false, label: String::new() };
    let table = StatTable::new(vec![def], &[(Role::Health, "health".into())]).expect("table builds");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfStatsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .insert_resource(StatTableRes(Arc::new(table)))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(ActiveWorldspace(Some(island())))
        .insert_resource(lake())
        .init_resource::<Hurt>()
        .add_systems(Last, |mut commands: MessageReader<StatCommand>, mut hurt: ResMut<Hurt>| hurt.0.extend(commands.read().map(|c| (c.owner, c.ops.clone()))));
    app.add_plugins((SwimPlugin::<Water>::default(), BreathPlugin::<Water>::default()));
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let hold = tunables.id("swim.breath.hold_s").expect("registered");
    tunables.set_by(hold, 1.0_f32.into(), SetBy::Mod).expect("in range");
    app
}

pub(super) fn at(depth: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::Y * -depth)
}

/// Person `n` with 100 health, who `drowns` or not, their feet `depth` m under the surface: a mover, or an action body.
pub(super) fn spawn(app: &mut App, n: u32, drowns: bool, depth: f32, led: bool) -> Entity {
    let owner = StatOwner::Actor(ActorKey(u128::from(n)));
    let (table, rules) = (&app.world().resource::<StatTableRes>().0, &app.world().resource::<StatRules>().0);
    let (inputs, mut sheet) = (Inputs::default(), Sheet::new(table));
    let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs: &inputs };
    assert_eq!(sf_stats_bevy::sf_stats::apply(table, rules, &mut sheet, &[StatOp::SetBase { stat: HEALTH, value: 100.0 }], &ctx, &mut Vec::new()), 0);
    sheet.settle(table, rules, &inputs, Settle::NewCharacter);
    let e = app.world_mut().spawn(Stats::new(owner, sheet, inputs)).id();
    if drowns {
        app.world_mut().entity_mut(e).insert(Drowns);
    }
    let (loco, params) = (Locomotion::new(at(depth), 0.0), MoverParams::default());
    if led {
        app.world_mut().entity_mut(e).insert(ActionBody::new(loco, params, WorldPos::ORIGIN));
    } else {
        app.world_mut().entity_mut(e).insert(Mover::new(at(depth), 0.0, params, WorldPos::ORIGIN));
    }
    e
}

/// The body of `e`, mover or not.
pub(super) fn body(app: &mut App, e: Entity, change: impl FnOnce(&mut Locomotion)) {
    if let Some(mut m) = app.world_mut().get_mut::<Mover>(e) {
        change(&mut m.loco);
    } else if let Some(mut b) = app.world_mut().get_mut::<ActionBody>(e) {
        change(&mut b.loco);
    }
}

/// Fifty people on land and one asleep on the lake's bed: a hundred ticks, no run. One goes in to the waist: every tick, and
/// again none once they are out. One goes under: every tick, and after they came up until the breath is full.
#[test]
fn a_crowd_on_land_does_not_breathe() {
    let mut app = app();
    let people: Vec<Entity> = (0..50).map(|n| spawn(&mut app, n, true, -0.5, n % 10 == 0)).collect();
    let asleep = spawn(&mut app, 50, true, 3.0, false);
    app.world_mut().entity_mut(asleep).insert((Dormant, Breath { left_s: 0.5, hold_s: 1.0 }));
    app.update();
    app.update();
    assert_eq!(runs(&mut app, 100, |_, _| {}), 0, "a crowd on land");
    for e in [people[0], people[1]] {
        body(&mut app, e, |l| l.position = at(1.0));
        assert_eq!(runs(&mut app, 100, |_, _| {}), 100, "one wades");
        assert!(app.world().get::<Breath>(e).is_none(), "the head is out");
        body(&mut app, e, |l| l.position = at(-0.5));
        assert_eq!(runs(&mut app, 100, |_, _| {}), 0, "out again");
        body(&mut app, e, |l| l.position = at(3.0));
        assert_eq!(runs(&mut app, 32, |_, _| {}), 32, "under water, from the first tick");
        assert_eq!(app.world().get::<Breath>(e).map(|b| b.left_s), Some(0.5), "32 ticks of 1/64 s");
        body(&mut app, e, |l| l.position = at(-0.5));
        assert_eq!(runs(&mut app, 100, |_, _| {}), 64, "half a breath of two seconds comes back");
        assert!(app.world().get::<Breath>(e).is_none());
    }
    assert_eq!(app.world().get::<Breath>(asleep).map(|b| b.left_s), Some(0.5), "asleep: untouched");
}

type Alone = (With<Mover>, Without<Dormant>, Without<ActionBody>);

/// Three thousand ticks in which people are put in and out of the water, fall asleep, fly, die, come and change the place: the breath of
/// everybody and every loss of health, in order, are those of the rule that asks everybody.
#[test]
fn who_is_in_the_water_breathes_as_if_everybody_were_asked() {
    let mut few = app();
    let mut all = app();
    // The rule of old: everybody is in the list.
    let everybody = |mut list: ResMut<InWater>, movers: Query<Entity, Alone>, bodies: Query<Entity, With<ActionBody>>| {
        list.0.clear();
        list.0.extend(movers.iter().chain(bodies.iter()));
    };
    all.add_systems(FixedUpdate, everybody.after(SwimSystems::Swim).before(breathe::<Water>));
    let flooded = |level| {
        let (room, water) = cellar(level);
        (ActiveWorldspace(Some(room)), water)
    };
    let mut people: Vec<[Entity; 2]> = Vec::new();
    let mut seed = 7_u32;
    let mut roll = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % n
    };
    let (mut breaths, mut ran) = (0, [0, 0]);
    for tick in 0..3000 {
        let (what, who) = (roll(40), roll(3) as usize);
        #[allow(clippy::cast_precision_loss)]
        let depth = [-1.0, -1.0, -1.0, -0.001, 0.0, 0.91, 1.99, 2.8, 4.0][roll(9) as usize];
        let (drowns, led, level) = (roll(5) != 0, roll(3) == 0, [0.0, 2.0][roll(2) as usize]);
        let new = people.len() < 3;
        let mut ids = [Entity::PLACEHOLDER; 2];
        for (i, app) in [&mut few, &mut all].into_iter().enumerate() {
            if new {
                ids[i] = spawn(app, tick, drowns, depth, led);
            } else {
                let e = people[who][i];
                match what {
                    0..5 => body(app, e, |l| l.position = at(depth)),
                    10 => drop(app.world_mut().entity_mut(e).insert(Dormant)),
                    11..13 => drop(app.world_mut().entity_mut(e).remove::<Dormant>()),
                    13 => body(app, e, |l| l.mode = MoverMode::Fly { hover: None }),
                    14 => body(app, e, |l| l.mode = MoverMode::Ground),
                    15 => drop(app.world_mut().despawn(e)),
                    16 => {
                        let (ws, water) = flooded(level);
                        app.insert_resource(ws).insert_resource(water);
                    }
                    17 => drop(app.insert_resource(ActiveWorldspace(Some(island()))).insert_resource(lake())),
                    18 => app.world_mut().resource_mut::<BreathSettings>().params.submerged_fraction = if led { 0.5 } else { 1.1 },
                    _ => {}
                }
            }
            ran[i] += if tick < 2 { app.update(); 1 } else { runs(app, 1, |_, _| {}) };
        }
        if new {
            people.push(ids);
        } else if what == 15 {
            people.remove(who);
        }
        for (n, &[a, b]) in people.iter().enumerate() {
            let breath = |app: &App, e| app.world().get::<Breath>(e).map(|b| (b.left_s.to_bits(), b.hold_s.to_bits()));
            assert_eq!(breath(&few, a), breath(&all, b), "tick {tick}, person {n}");
            breaths += usize::from(breath(&few, a).is_some());
        }
        assert_eq!(few.world().resource::<Hurt>().0, all.world().resource::<Hurt>().0, "tick {tick}");
    }
    let hurt = few.world().resource::<Hurt>().0.len();
    println!("{breaths} breaths held, {hurt} losses of health, ran {ran:?} of 3000");
    assert!(breaths > 1000 && hurt > 50 && ran[0] + 50 < ran[1], "the scenario reaches the rule: {breaths} {hurt} {ran:?}");
}
