//! What runs while nobody fights, locks on, shoots or is struck (`crate::rest`): counted by each system's last run.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate, PostUpdate};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::ScheduleLabel;
use bevy_input::gamepad::Gamepad;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use sf_action::{CharacterId, Command, LockRequest};
use sf_action_bevy::{ActionCharacter, ActionSystems, Operated, PlayerControls};
use sf_combat::GuardResult;
use sf_combat::projectile::Touch;
use sf_coords::WorldPos;

use crate::bars::{BossBar, EnemyBars, EnemyBarsPlugin};
use crate::lock::Lockable;
use crate::lodge::{LodgeJoint, LodgeProjectile, Lodged, ShotTaken};
use crate::npc::{NpcBrain, NpcEngage, NpcFightPlugin};
use crate::projectile::{ClearProjectiles, SfProjectilePlugin};
use crate::tests::{DUMMY, Flat, app, script, spawn};
use crate::*;

const PLAYER: CharacterId = CharacterId(7);

/// The systems by type: a system's name is not in a build without Bevy's `debug`.
macro_rules! known {
    ($($m:ident::$f:ident $(::<$g:ty>)?),* $(,)?) => {
        vec![$((stringify!($f), IntoSystem::into_system(crate::$m::$f$(::<$g>)?).system_type())),*]
    };
}

fn runs(app: &App, label: impl ScheduleLabel, known: Vec<(&'static str, core::any::TypeId)>) -> BTreeMap<&'static str, Tick> {
    let systems: Vec<_> = app.get_schedule(label).expect("a schedule").systems().expect("built").map(|(_, s)| (s.system_type(), s.get_last_run())).collect();
    known.into_iter().map(|(name, id)| (name, systems.iter().find(|(t, _)| *t == id).expect(name).1)).collect()
}

fn all(app: &App) -> BTreeMap<&'static str, Tick> {
    let mut out = runs(app, FixedUpdate, known![
        npc::let_go, npc::fight, npc::step_tokens, lock::update_locks::<Flat>, feel::hit_feel, feel::thuds, projectile::launch, lodge::take, lodge::lodge_things,
        shot_line::forget, shot_line::look::<Flat>, shot_line::drop_targets,
    ]);
    let core = [
        ("gate", IntoSystem::into_system(gate::<StandardCombat>).system_type()),
        ("step", IntoSystem::into_system(step::<StandardCombat>).system_type()),
        ("fly", IntoSystem::into_system(projectile::step::<Flat>).system_type()),
    ];
    out.extend(runs(app, FixedUpdate, core.to_vec()));
    out.extend(runs(app, PostUpdate, known![bars::update_enemy_bars, bar_nodes::draw_bars, marker::place_marker]));
    out
}

/// The systems that ran during `ticks` ticks.
fn ran(app: &mut App, ticks: usize) -> Vec<&'static str> {
    let before = all(app);
    (0..ticks).for_each(|_| app.update());
    let after = all(app);
    after.into_iter().filter(|(n, t)| before[n] != *t).map(|(n, _)| n).collect()
}

/// A press of the lock for the next tick.
#[derive(Resource, Default)]
struct Press(bool);

fn press(mut press: ResMut<Press>, mut chars: Query<&mut ActionCharacter>) {
    if std::mem::take(&mut press.0) {
        for mut c in chars.iter_mut().filter(|c| c.id == PLAYER) {
            c.command = Command { lock_request: LockRequest::Toggle, ..c.command };
        }
    }
}

/// Everything of the crate, a player and somebody 5 m ahead who does nothing, a while later.
fn quiet() -> (App, Entity, Entity) {
    let mut app = app();
    app.add_plugins((NpcFightPlugin, SfLockOnPlugin::<Flat>::default(), SfProjectilePlugin::<Flat>::default(), EnemyBarsPlugin, LockMarkerPlugin))
        .init_resource::<Press>()
        .add_systems(FixedUpdate, press.in_set(ActionSystems::Command).after(script));
    let player = spawn(&mut app, PLAYER, Vec3::ZERO, 0.0);
    app.world_mut().entity_mut(player).insert((PlayerControls, LockOwner::default()));
    let other = spawn(&mut app, DUMMY, Vec3::new(0.0, 0.0, 5.0), 0.0);
    app.world_mut().entity_mut(other).insert(Lockable::default());
    (0..10).for_each(|_| app.update());
    (app, player, other)
}

fn hit(attacker: Entity, defender: Entity) -> HitLanded {
    HitLanded {
        attacker,
        defender,
        hit: 0,
        point: WorldPos::ORIGIN,
        kind: TagId::of("slash"),
        tier: Tier::Small,
        side: Side::Front,
        guard: GuardResult::Unguarded,
        feel: TagId::of("sword"),
        credit: None,
        damage: Dealt::default(),
        buildup: Dealt::default(),
        push: 0.0,
        raw: 0.0,
        absorbed: 0.0,
        note: None,
        token: None,
    }
}

#[test]
fn a_hundred_quiet_ticks_run_only_the_gate_and_the_step() {
    let (mut app, ..) = quiet();
    let written = |app: &App| app.world().get_resource_ref::<CombatData>().unwrap().last_changed();
    let before = written(&app);
    println!("sf_combat_bevy: {} systems counted", all(&app).len());
    assert_eq!(ran(&mut app, 100), ["gate", "step"]);
    assert_eq!(written(&app), before, "a step with nothing to tell leaves the data alone");
}

#[test]
fn each_first_cause_after_a_rest_is_handled_on_its_tick() {
    let woke = |cause: &dyn Fn(&mut App, Entity, Entity), names: &[&str]| {
        let (mut app, player, other) = quiet();
        (0..100).for_each(|_| app.update());
        cause(&mut app, player, other);
        let r = ran(&mut app, 1);
        assert!(names.iter().all(|n| r.contains(n)), "{names:?} in {r:?}");
        (app, player, other)
    };
    // A press locks on that tick and shows the marker's system its target; released, everything rests again.
    let (mut app, player, _) = woke(&|a, _, _| a.world_mut().resource_mut::<Press>().0 = true, &["update_locks", "update_enemy_bars", "draw_bars", "place_marker"]);
    let locked = |a: &App| a.world().get::<ActionCharacter>(player).unwrap().state.lock.is_some();
    assert!(locked(&app));
    assert!(app.world().resource::<EnemyBars>().target.is_some());
    app.world_mut().resource_mut::<Press>().0 = true;
    (0..600).for_each(|_| app.update());
    assert!(!locked(&app) && app.world().resource::<EnemyBars>().target.is_none());
    assert_eq!(ran(&mut app, 100), ["gate", "step"]);

    let (app, ..) = woke(&|a, p, o| { a.world_mut().write_message(hit(p, o)); }, &["hit_feel", "fight", "update_enemy_bars", "draw_bars"]);
    assert!(app.world().resource::<EnemyBars>().target.is_some());
    let _ = woke(&|a, _, o| { a.world_mut().entity_mut(o).insert(NpcEngage { target: Some(PLAYER) }); }, &["let_go", "fight", "step_tokens"]);
    let _ = woke(&|a, _, o| { a.world_mut().entity_mut(o).insert((NpcBrain::default(), npc::FighterIntent::default(), Operated)); }, &["let_go"]);
    let _ = woke(&|a, _, _| { a.world_mut().write_message(ClearProjectiles); }, &["launch"]);
    let _ = woke(&|a, _, _| { a.world_mut().spawn(Gamepad::default()); }, &["thuds"]);
    let (app, ..) = woke(&|a, _, o| { a.world_mut().entity_mut(o).insert(BossBar { name: "Boss".into(), engaged: true }); }, &["update_enemy_bars", "draw_bars"]);
    assert!(app.world().resource::<EnemyBars>().boss.is_some());
}

/// A swing after a rest is the first tick's: the chain lands as it does without one.
#[test]
fn a_swing_after_a_rest_lands_and_leaves_nothing_awake() {
    let (mut app, _, _) = quiet();
    (0..100).for_each(|_| app.update());
    let attacker = spawn(&mut app, tests::ATTACKER, Vec3::new(0.0, 0.0, 4.0), 0.0);
    app.world_mut().entity_mut(attacker).insert(LockOwner::default());
    (0..240).for_each(|_| app.update());
    assert_eq!(app.world().resource::<tests::Log>().0.len(), 4);
    (0..600).for_each(|_| app.update());
    assert_eq!(ran(&mut app, 100), ["gate", "step"]);
}

/// Things that stay in a body cost nothing while none comes or goes.
#[test]
fn what_is_lodged_wakes_nothing() {
    let (mut app, player, other) = quiet();
    let joints: Vec<_> = (0..3_u8).map(|i| {
        let entity = app.world_mut().spawn((Transform::from_xyz(0.0, f32::from(i) * 0.5, 0.0), ChildOf(other))).id();
        LodgeJoint { entity, parent: i.checked_sub(1).map(usize::from), flesh: true }
    }).collect();
    app.update();
    let thing = app.world_mut().spawn_empty().id();
    let taken = ShotTaken { token: 5, who: other, by: player, touch: Touch { at: Vec3::Y, dir: Vec3::Z, depth_m: 0.02 } };
    app.world_mut().write_message(LodgeProjectile { taken, thing, fit: Transform::IDENTITY, joints, turn: 0.0 });
    assert_eq!(ran(&mut app, 1), ["gate", "lodge_things", "step"]);
    assert!(app.world().get::<Lodged>(thing).is_some());
    assert_eq!(ran(&mut app, 100), ["gate", "step"]);
    // A blow no flight waits for is none of its business.
    app.world_mut().write_message(hit(player, other));
    let woke = ran(&mut app, 3);
    assert!(woke.contains(&"hit_feel") && !woke.contains(&"take") && !woke.contains(&"lodge_things"), "{woke:?}");
}
