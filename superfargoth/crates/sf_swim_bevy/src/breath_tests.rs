//! Made-up people under a made-up lake: who drowns is who the host marks, the harm is told in a message whether they have a sheet or not,
//! and on a sheet it lands wherever the body's sheet is. One second of breath ([`app`]), 3 health a second after it.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_action_bevy::ActionBody;
use sf_controller_bevy::{Locomotion, Mover, MoverMode, MoverParams};
use sf_coords::WorldPos;
use sf_effects_bevy::Effects;
use sf_effects_bevy::sf_effects::{EffectEntry, EffectOp, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, EffectTableRes, SfEffectsPlugin};
use sf_stats_bevy::sf_stats::{ActorKey, Rebase, Role, StatDef, StatKind, StatOp, StatOwner, StatTable};
use sf_stats_bevy::{StatTableRes, Stats};
use sf_tunables_bevy::TunablesPlugin;
use sf_world_bevy::ActiveWorldspace;

use super::crowd_tests::{Hurt, app, at, body, spawn};
use super::{Breath, BreathPlugin, Drowning, Drowns, harm};
use crate::testing::{Water, effect_table, gills, island, keys, lake, warm_socks};
use crate::{SheetElsewhere, SwimPlugin, counts};

/// Everybody's [`Drowning`] so far.
#[derive(Resource, Default)]
struct Told(Vec<Drowning>);

/// A game without sheets, stats or effects: the two plugins and its water, nothing else.
fn bare() -> App {
    let frame = std::time::Duration::from_secs_f64(1.0 / 64.0);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SwimPlugin::<Water>::default(), BreathPlugin::<Water>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .insert_resource(ActiveWorldspace(Some(island())))
        .insert_resource(lake())
        .init_resource::<Told>()
        .add_systems(FixedUpdate, (|mut told: ResMut<Told>, mut all: MessageReader<Drowning>| told.0.extend(all.read())).after(crate::SwimSystems::Breathe));
    app
}

fn stand(depth: f32) -> ActionBody {
    ActionBody::new(Locomotion::new(at(depth), 0.0), MoverParams::default(), WorldPos::ORIGIN)
}

fn step(app: &mut App, ticks: u32) {
    for _ in 0..ticks {
        app.update();
    }
}

/// Marked or not, on the body or a child: 25 s under water, 20 of them held. A message a tick from then on for the marked, no breath and no word of
/// the others.
#[test]
fn who_is_marked_drowns_through_the_message_without_a_sheet() {
    let mut app = bare();
    app.update();
    let marked = app.world_mut().spawn((stand(3.0), Drowns)).id();
    let dressed = app.world_mut().spawn(Mover::new(at(3.0), 0.0, MoverParams::default(), WorldPos::ORIGIN)).id();
    app.world_mut().spawn((Drowns, ChildOf(dressed)));
    let fish = app.world_mut().spawn(stand(3.0)).id();
    step(&mut app, 20 * 64 - 1);
    assert!(app.world().resource::<Told>().0.is_empty(), "holding it");
    assert!(app.world().get::<Breath>(marked).is_some_and(Breath::is_short));
    step(&mut app, 5 * 64 + 1);
    let lost = |e| app.world().resource::<Told>().0.iter().filter(|d| d.body == e).map(|d| d.damage).sum::<f32>();
    for e in [marked, dressed] {
        assert!((lost(e) - 15.0).abs() <= 3.0 / 64.0 + 1e-3, "3 a second for 5 s: {}", lost(e));
        assert_eq!(app.world().get::<Breath>(e).map(|b| b.left_s), Some(0.0));
    }
    assert!(lost(fish) < f32::EPSILON && app.world().get::<Breath>(fish).is_none(), "nobody marked it");
}

/// The mark taken off while they drown: no further harm.
#[test]
fn who_is_no_longer_marked_no_longer_drowns() {
    let mut app = bare();
    app.update();
    let e = app.world_mut().spawn((stand(3.0), Drowns)).id();
    step(&mut app, 21 * 64);
    app.world_mut().entity_mut(e).remove::<Drowns>();
    let told = app.world().resource::<Told>().0.len();
    assert!(told >= 64);
    step(&mut app, 64);
    assert_eq!(app.world().resource::<Told>().0.len(), told);
}

/// The harm lands on the sheet the body names, on its own, or on its child's; the system that brings it there runs in no tick nobody drowns in.
#[test]
fn the_harm_finds_the_sheet_and_rests_otherwise() {
    let mut app = app();
    let people: Vec<Entity> = (0..3).map(|n| spawn(&mut app, n, true, -0.5, n == 1)).collect();
    // Person 0's sheet is somewhere else, person 2's on a child.
    let sheet = app.world_mut().entity_mut(people[0]).take::<Stats>().expect("a sheet");
    let apart = app.world_mut().spawn(sheet).id();
    app.world_mut().entity_mut(people[0]).insert(SheetElsewhere(apart));
    let sheet = app.world_mut().entity_mut(people[2]).take::<Stats>().expect("a sheet");
    app.world_mut().spawn((sheet, ChildOf(people[2])));
    app.update();
    app.update();
    let runs = |app: &mut App, updates| counts::runs(app, &[counts::of(harm)], updates, |_, _| {})[0];
    assert_eq!(runs(&mut app, 100), 0, "on land");
    for (n, &e) in people.iter().enumerate() {
        body(&mut app, e, |l| l.position = at(3.0));
        assert_eq!(runs(&mut app, 63), 0, "person {n} holds it");
        assert_eq!(runs(&mut app, 10), 10, "person {n} drowns");
        let hurt = std::mem::take(&mut app.world_mut().resource_mut::<Hurt>().0);
        assert_eq!(hurt.len(), 10);
        assert!(hurt.iter().all(|(who, _)| *who == StatOwner::Actor(ActorKey(n as u128))));
        body(&mut app, e, |l| l.position = at(-0.5));
        assert_eq!(runs(&mut app, 200), 0, "person {n} is out");
    }
}

/// The effect the game names lets who has it breathe under water; another one does not, nor does it in a game that names none.
#[test]
fn the_named_effect_breathes_water() {
    for (named, effect, drowns) in [(true, gills(), false), (true, warm_socks(), true), (false, gills(), true)] {
        let mut app = app();
        let value = |key: &str| StatDef { key: key.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() };
        let health = StatDef { kind: StatKind::Pool { depleted_below: 1.0, rebase: Rebase::KeepCurrent }, ..value("health") };
        let stats = [health, value("fins"), value("pond_skater"), value("warm_socks"), value("gills")];
        let table = StatTable::new(stats.into(), &[(Role::Health, "health".into())]).expect("table builds");
        app.add_plugins(SfEffectsPlugin).insert_resource(EffectTableRes(Arc::new(effect_table()))).insert_resource(StatTableRes(Arc::new(table)));
        if named {
            app.insert_resource(keys());
        }
        let e = spawn(&mut app, 1, true, 3.0, true);
        let owner = StatOwner::Actor(ActorKey(1));
        app.world_mut().entity_mut(e).insert(Effects::new(owner));
        let entry = EffectEntry { effect: effect.clone(), arg: None, range: Range::OnSelf, area: 0.0, duration: 60.0, magnitude: (1.0, 1.0) };
        let op = EffectOp::Inflict {
            source: SourceRef { record: "test_potion".into(), item: None },
            class: SourceClass::Consumable,
            caster: None,
            entries: std::iter::once(entry).collect(),
            flags: InstanceFlags::default(),
            rolls: RollSeed(7),
        };
        app.world_mut().write_message(EffectCommand::new(owner, vec![op]));
        step(&mut app, 128);
        assert!(app.world().get::<Effects>(e).expect("effects").active.magnitude(&effect, None) > 0.0, "it runs");
        // The effect itself is a change of the sheet too, of no pool.
        let hurt = app.world().resource::<Hurt>().0.iter().flat_map(|(_, ops)| ops).any(|op| matches!(op, StatOp::PoolAdjust { .. }));
        assert_eq!(hurt, drowns, "named {named}, {effect:?}");
        body(&mut app, e, |l| assert!(!matches!(l.mode, MoverMode::Ground), "it swims"));
    }
}
