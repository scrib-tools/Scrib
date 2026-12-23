//! Bursts through the projectile shell, headless: whom the end of a flight reaches besides the body it hits.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{ActionClass, CharacterId, Command};
use sf_action_bevy::{ActionCharacter, ActionSystems, ActionTick};
use sf_combat::HurtShape;
use sf_combat::area::{LOS, LOS_LIFT_M, MAX_CANDIDATES};
use sf_combat::projectile::{End, Impacts, Launch, ProjectileSpec};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery, SurfaceId};
use sf_coords::WorldPos;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::projectile::*;
use crate::tests::{app as fight_app, spawn};
use crate::{CombatSystems, Combatant};

const CASTER: CharacterId = CharacterId(9);
const STRUCK: CharacterId = CharacterId(5);
/// A third of a metre a tick.
const SPEED: f32 = 20.0;
const RADIUS: f32 = 0.1;

/// The world: boxes, `(min, max)`; a sphere meets them grown by its radius.
#[derive(Resource, Default)]
struct Boxes(Vec<(Vec3, Vec3)>);

impl GroundProbe for Boxes {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let from = WorldPos::ORIGIN.delta_f32(q.origin);
            let hit = |&(min, max): &(Vec3, Vec3)| {
                let (a, b) = ((min - q.radius - from) / q.dir, (max + q.radius - from) / q.dir);
                let (near, far) = (a.min(b), a.max(b));
                let enter = near.max_element();
                let axis = Vec3::select(near.cmpeq(Vec3::splat(enter)), Vec3::ONE, Vec3::ZERO);
                (enter >= 0.0 && enter <= far.min_element() && enter <= q.max).then_some((enter, axis * -q.dir.signum()))
            };
            *o = self.0.iter().filter_map(hit).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(d, n)| GroundHit::new(q.origin.offset(q.dir * d), n, d, SurfaceId::default()));
        }
    }
}

#[derive(Resource, Default)]
struct Ends(Vec<ProjectileEnded>);

/// Bodies outside the action layer, offered every tick.
#[derive(Resource, Default)]
struct Movers(Vec<BodyTarget>);

fn app() -> App {
    let mut app = fight_app();
    app.add_plugins((TunablesPlugin, SfProjectilePlugin::<Boxes>::default()))
        .init_resource::<Boxes>()
        .init_resource::<Ends>()
        .init_resource::<Movers>()
        .add_systems(FixedUpdate, (|m: Res<Movers>, mut t: ResMut<ProjectileTargets>| t.extra.extend(&m.0)).in_set(CombatSystems::Targets))
        .add_systems(FixedUpdate, (|mut e: MessageReader<ProjectileEnded>, mut ends: ResMut<Ends>| ends.0.extend(e.read().cloned())).in_set(CombatSystems::Apply));
    app.update();
    app
}

fn set(app: &mut App, id: &'static str, value: impl ToString) {
    app.world_mut().write_message(SetTunable::new(id, value.to_string(), SetBy::Console));
    app.update();
}

fn walker(app: &mut App, id: u64, feet: Vec3) -> Entity {
    let (entity, feet) = (app.world_mut().spawn_empty().id(), WorldPos::ORIGIN.offset(feet));
    let hurt = HurtShape::from_capsule(0.3, 1.8);
    app.world_mut().resource_mut::<Movers>().0.push(BodyTarget { entity, id: CharacterId(id), feet, prev_feet: feet, yaw: 0.0, hurt });
    entity
}

/// Along `dir` from 1.2 m up, for up to a second, with a burst of `burst_m`; how it ended.
fn shoot(app: &mut App, dir: Vec3, burst_m: f32) -> ProjectileEnded {
    let spec = ProjectileSpec { radius: RADIUS, speed: (SPEED, SPEED), gravity_scale: 0.0, drag: 0.0, life_s: 1.0, owner_grace_s: 0.2, impact: Impacts::default() };
    let from = WorldPos::ORIGIN.offset(Vec3::Y * 1.2);
    app.world_mut().write_message(LaunchProjectile(Launch { token: 1, owner: CASTER, spec, from, vel: dir.normalize() * SPEED, burst_m }));
    app.world_mut().resource_mut::<Ends>().0.clear();
    for _ in 0..90 {
        app.update();
    }
    let ends = &app.world().resource::<Ends>().0;
    assert_eq!(ends.len(), 1, "one end a launch");
    ends[0].clone()
}

fn who(end: &ProjectileEnded) -> Vec<(u64, Entity)> {
    end.reached.iter().map(|r| (r.id.0, r.entity)).collect()
}

/// Fighters and walkers alike, the caster included, the body hit left out: by id, not by the order they came in.
#[test]
fn a_burst_names_everyone_around_the_body_it_hits() {
    let mut app = app();
    let caster = spawn(&mut app, CASTER, Vec3::ZERO, 0.0);
    let struck = spawn(&mut app, STRUCK, Vec3::Z * 3.0, 0.0);
    let w20 = walker(&mut app, 20, Vec3::new(1.5, 0.0, 3.0));
    let near = spawn(&mut app, CharacterId(2), Vec3::new(-1.5, 0.0, 3.0), 0.0);
    let w11 = walker(&mut app, 11, Vec3::new(0.0, 0.0, 5.0));
    walker(&mut app, 12, Vec3::new(0.0, 0.0, 8.0));
    let end = shoot(&mut app, Vec3::Z, 3.0);
    assert_eq!((end.ended.end, end.hit), (End::Character(STRUCK), Some(struck)));
    assert_eq!(who(&end), [(2, near), (9, caster), (11, w11), (20, w20)]);
    // The bolt stopped 0.34 m before the struck body's axis; the walker's own body is 0.24 m thick.
    let w = end.reached.iter().find(|r| r.entity == w11).unwrap();
    assert!((w.distance - (2.34 - 0.24)).abs() < 1e-3, "{}", w.distance);
    assert_eq!(shoot(&mut app, Vec3::Z, 0.0).reached, [], "no burst asked for");
}

#[test]
fn the_dead_and_the_skipped_are_not_reached() {
    let mut app = app();
    let dead = spawn(&mut app, CharacterId(2), Vec3::new(1.0, 0.0, 3.0), 0.0);
    app.world_mut().get_mut::<Combatant>(dead).unwrap().fighter.vitals.health.cur = 0.0;
    let elsewhere = spawn(&mut app, CharacterId(3), Vec3::new(-1.0, 0.0, 3.0), 0.0);
    app.add_systems(FixedUpdate, (move |mut t: ResMut<ProjectileTargets>| t.skip.push(elsewhere)).in_set(CombatSystems::Targets));
    let alive = spawn(&mut app, CharacterId(4), Vec3::new(1.5, 0.0, 3.5), 0.0);
    spawn(&mut app, STRUCK, Vec3::Z * 3.0, 0.0);
    assert_eq!(who(&shoot(&mut app, Vec3::Z, 4.0)), [(4, alive)]);
}

/// Two bystanders side by side, one of them in its roll's i-frames when the bolt strikes.
#[test]
fn a_dodge_goes_through_a_burst() {
    let run = |dodges: bool| {
        let mut app = app();
        let press = move |tick: Res<ActionTick>, mut chars: Query<&mut ActionCharacter>, mut done: Local<bool>| {
            for mut c in chars.iter_mut().filter(|c| c.id == CharacterId(2)) {
                let mut cmd = Command::empty(tick.0);
                if dodges && !std::mem::replace(&mut *done, true) {
                    cmd.buttons.pressed.insert(ActionClass::Dodge);
                }
                c.command = cmd;
            }
        };
        app.add_systems(FixedUpdate, press.after(ActionSystems::Command).before(ActionSystems::Step));
        spawn(&mut app, STRUCK, Vec3::Z * 2.0, 0.0);
        spawn(&mut app, CharacterId(2), Vec3::new(1.5, 0.0, 2.0), 0.0);
        spawn(&mut app, CharacterId(3), Vec3::new(-1.5, 0.0, 2.0), 0.0);
        who(&shoot(&mut app, Vec3::Z, 6.0)).iter().map(|w| w.0).collect::<Vec<_>>()
    };
    assert_eq!((run(false), run(true)), (vec![2, 3], vec![3]));
}

#[test]
fn what_runs_out_in_the_air_or_is_cleared_reaches_nobody() {
    let mut app = app();
    walker(&mut app, 11, Vec3::new(1.0, 0.0, 20.0));
    let end = shoot(&mut app, Vec3::Z, 9.0);
    assert_eq!((end.ended.end, end.reached.len()), (End::Expired, 0));
    let clear = |tick: Res<ActionTick>, mut from: Local<Option<u32>>, mut out: MessageWriter<ClearProjectiles>| {
        if tick.0.0 == *from.get_or_insert(tick.0.0) + 55 {
            out.write_default();
        }
    };
    app.add_systems(FixedUpdate, clear.before(CombatSystems::Launch));
    let end = shoot(&mut app, Vec3::Z, 9.0);
    assert_eq!((end.ended.end, end.reached.len()), (End::Cleared, 0));
}

const FLOOR: (Vec3, Vec3) = (Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0));

/// On a wall it reaches this side of it, on the floor whoever stands on it; walls shield until the override says otherwise.
#[test]
fn walls_shield_and_an_override_lets_it_through() {
    let mut app = app();
    app.insert_resource(Boxes(vec![FLOOR, (Vec3::new(-9.0, 0.0, 4.0), Vec3::new(9.0, 3.0, 4.2))]));
    let here = walker(&mut app, 11, Vec3::new(1.0, 0.0, 3.0));
    let behind = walker(&mut app, 12, Vec3::new(1.0, 0.0, 5.0));
    let on_floor = Vec3::new(0.0, -1.2, 2.5);
    for dir in [Vec3::Z, on_floor] {
        let end = shoot(&mut app, dir, 4.0);
        assert_eq!((end.ended.end, who(&end)), (End::World, vec![(11, here)]), "{dir}");
    }
    set(&mut app, LOS.name(), false);
    for dir in [Vec3::Z, on_floor] {
        assert_eq!(who(&shoot(&mut app, dir, 4.0)), [(11, here), (12, behind)], "{dir}");
    }
}

/// A kerb by the point it struck shields nobody, unless the burst is told to look from the floor.
#[test]
fn an_override_of_the_lift_looks_from_lower_down() {
    let mut app = app();
    app.insert_resource(Boxes(vec![FLOOR, (Vec3::new(0.3, 0.0, -9.0), Vec3::new(0.4, 0.25, 9.0))]));
    let far = walker(&mut app, 11, Vec3::new(3.0, 0.0, 1.0));
    let down = Vec3::new(0.0, -1.2, 1.0);
    assert_eq!(who(&shoot(&mut app, down, 4.0)), [(11, far)]);
    set(&mut app, LOS_LIFT_M.name(), 0.0);
    assert!(shoot(&mut app, down, 4.0).reached.is_empty());
}

#[test]
fn an_override_of_the_cap_keeps_the_nearest() {
    let mut app = app();
    spawn(&mut app, STRUCK, Vec3::Z * 3.0, 0.0);
    // The higher the id, the nearer.
    for id in 11..21_u8 {
        walker(&mut app, u64::from(id), Vec3::new(6.0 - 0.25 * f32::from(id - 11), 0.0, 3.0));
    }
    let ids = |end: &ProjectileEnded| who(end).iter().map(|w| w.0).collect::<Vec<_>>();
    assert_eq!(ids(&shoot(&mut app, Vec3::Z, 9.0)), (11..21).collect::<Vec<_>>());
    set(&mut app, MAX_CANDIDATES.name(), 8);
    assert_eq!(ids(&shoot(&mut app, Vec3::Z, 9.0)), (13..21).collect::<Vec<_>>());
}
