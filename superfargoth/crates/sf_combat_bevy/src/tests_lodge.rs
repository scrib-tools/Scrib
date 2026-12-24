//! What stays in a body: from the flight over the accepted hit to a thing on a joint, and when it goes.

use bevy_app::{App, FixedUpdate};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_transform::TransformPlugin;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_combat::lodge::{FLESH_M, MAX_LODGED, MAX_LODGED_PER_BODY, OFF_AXIS};
use sf_combat::projectile::{InBody, Impacts, Launch, ProjectileSpec, Touch};
use sf_combat::{GuardResult, HurtLimb, HurtSet, Shot, ShotPower, closest_on_segment};
use sf_coords::WorldPos;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::lodge::*;
use crate::projectile::*;
use crate::tests::{ATTACKER, DUMMY, Flat, SHEET, Sheet, app_with, spawn};
use crate::tests_npc_shot::DRAW;
use crate::{CombatData, CombatSystems, Combatant, HitLanded, LandShot};

/// From the made-up thing's origin to its tip.
const FRONT: f32 = 0.4;
const DEPTH: f32 = 0.04;

/// The host: lands what struck, spawns a thing for every shot taken and hangs it on the rig of the body.
#[derive(Resource, Default)]
struct Host {
    /// What the hit meets; `None`: the combat step says.
    guard: Option<GuardResult>,
    joints: Vec<(Entity, Vec<LodgeJoint>)>,
    ended: Vec<ProjectileEnded>,
    taken: Vec<ShotTaken>,
    things: Vec<Entity>,
    /// Tokens of the [`Lodged`] that went.
    gone: Vec<u64>,
}

fn land(mut host: ResMut<Host>, mut ended: MessageReader<ProjectileEnded>, sheet: Res<Sheet>, data: Res<CombatData>, fighters: Query<(Entity, &Combatant)>, mut shots: MessageWriter<LandShot>) {
    for e in ended.read() {
        host.ended.push(e.clone());
        let Some(defender) = e.hit else { continue };
        let (by, archer) = fighters.iter().find(|(_, k)| k.fighter.id == ATTACKER).expect("the shooter");
        let mut shot = Shot::of(&data.movesets, &archer.fighter, false, (sheet.0.rule_key("loose"), 0), 1.0, ShotPower::new(1.0)).expect("a shot row");
        shot.token = Some(e.ended.token);
        shots.write(LandShot { shot, by, defender, at: e.ended.at, direction: e.ended.dir });
    }
}

/// A guard for the hits of this tick, if the test wants one.
fn guard(host: Res<Host>, mut hits: ResMut<Messages<HitLanded>>) {
    if let Some(guard) = host.guard {
        let met: Vec<_> = hits.drain().map(|h| HitLanded { guard, ..h }).collect();
        hits.write_batch(met);
    }
}

fn hang(mut commands: Commands, mut host: ResMut<Host>, mut taken: MessageReader<ShotTaken>, mut lodge: MessageWriter<LodgeProjectile>) {
    for t in taken.read() {
        let thing = commands.spawn_empty().id();
        host.taken.push(*t);
        host.things.push(thing);
        let joints = host.joints.iter().find(|(who, _)| *who == t.who).map(|(_, j)| j.clone()).unwrap_or_default();
        lodge.write(LodgeProjectile { taken: *t, thing, fit: Transform::from_translation(Vec3::Z * FRONT), joints, turn: 0.0 });
    }
}

fn app() -> App {
    let mut app = app_with(&SHEET.replace("moves: {", DRAW));
    app.add_plugins((TunablesPlugin, TransformPlugin, SfProjectilePlugin::<Flat>::default()))
        .init_resource::<Host>()
        .add_systems(FixedUpdate, land.after(CombatSystems::Delivery).before(CombatSystems::Apply))
        .add_systems(FixedUpdate, guard.after(CombatSystems::Step).before(CombatSystems::Apply))
        .add_systems(FixedUpdate, hang.after(CombatSystems::Taken).before(CombatSystems::Lodge))
        .add_observer(|gone: On<Remove<Lodged>>, lodged: Query<&Lodged>, mut host: ResMut<Host>| host.gone.push(lodged.get(gone.entity).expect("still there").token));
    spawn(&mut app, ATTACKER, Vec3::NEG_Z * 30.0, 0.0);
    app.update();
    app
}

/// Gives `who` a made-up rig: a scaled body, on it a root, hips, a helper, chest, hand, and a scarf on the chest.
fn rig(app: &mut App, who: Entity, scale: Vec3) -> Vec<Entity> {
    let world = app.world_mut();
    let body = world.spawn((Transform::from_scale(scale), Visibility::Inherited, ChildOf(who))).id();
    let mut joints: Vec<LodgeJoint> = Vec::new();
    for (parent, at, flesh) in [
        (None, Vec3::ZERO, true),
        (Some(0), Vec3::Y * 0.8, true),
        (Some(1), Vec3::Y * 0.1, false),
        (Some(2), Vec3::Y * 0.5, true),
        (Some(3), Vec3::X * 0.7, true),
        (Some(3), Vec3::Z * 0.2, false),
    ] {
        let under = parent.map_or(body, |p: usize| joints[p].entity);
        let entity = world.spawn((Transform::from_translation(at), ChildOf(under))).id();
        joints.push(LodgeJoint { entity, parent, flesh });
    }
    let out = joints.iter().map(|j| j.entity).collect();
    world.resource_mut::<Host>().joints.push((who, joints));
    app.update();
    out
}

fn dummy(app: &mut App, yaw: f32) -> (Entity, Vec<Entity>) {
    let who = spawn(app, DUMMY, Vec3::Z * 3.0, yaw);
    let joints = rig(app, who, Vec3::ONE);
    (who, joints)
}

/// Shoots along +Z at `height`, `aside` of the dummy's middle, and waits until all is over.
fn shoot(app: &mut App, token: u64, depth_m: f32, height: f32, aside: f32) {
    let impact = Impacts { body: InBody { depth_m }, ..Impacts::default() };
    let spec = ProjectileSpec { radius: 0.03, speed: (30.0, 30.0), gravity_scale: 0.0, drag: 0.0, life_s: 1.0, owner_grace_s: 0.0, impact };
    let from = WorldPos::ORIGIN.offset(Vec3::new(aside, height, 0.5));
    app.world_mut().write_message(LaunchProjectile(Launch { token, owner: ATTACKER, spec, from, vel: Vec3::Z * 30.0, burst_m: 0.0 }));
    (0..20).for_each(|_| app.update());
}

fn set(app: &mut App, id: &'static str, value: impl ToString) {
    app.world_mut().write_message(SetTunable::new(id, value.to_string(), SetBy::Console));
    app.update();
}

fn place(app: &App, e: Entity) -> GlobalTransform {
    *app.world().get::<GlobalTransform>(e).expect("placed")
}

fn tip(app: &App, thing: Entity) -> Vec3 {
    place(app, thing).transform_point(Vec3::NEG_Z * FRONT)
}

/// Tokens of what is still lodged.
fn left(app: &mut App) -> Vec<u64> {
    let mut left: Vec<_> = app.world_mut().query::<&Lodged>().iter(app.world()).map(|l| l.token).collect();
    left.sort_unstable();
    left
}

fn host(app: &App) -> &Host {
    app.world().resource::<Host>()
}

#[test]
fn a_shot_a_body_took_hangs_on_its_joint_and_goes_with_the_body() {
    let mut app = app();
    let (who, joints) = dummy(&mut app, 0.7);
    shoot(&mut app, 41, DEPTH, 1.1, 0.02);
    assert_eq!(host(&app).taken.iter().map(|t| (t.token, t.who)).collect::<Vec<_>>(), [(41, who)]);
    let thing = host(&app).things[0];
    let lodged = *app.world().get::<Lodged>(thing).expect("it stays");
    assert_eq!((lodged.who, lodged.joint, lodged.token), (who, joints[1], 41));
    // Inside the flesh between hips and chest, still at the angle it came.
    let (a, b) = (place(&app, joints[1]).translation(), place(&app, joints[3]).translation());
    let at = tip(&app, thing);
    assert!(closest_on_segment(a, b, at).distance(at) < FLESH_M.default_value(), "{at} beside {a} {b}");
    let touch = host(&app).taken[0].touch;
    let came = place(&app, who).rotation() * touch.dir;
    assert!((place(&app, thing).rotation() * Vec3::NEG_Z).distance(came) < 1e-4);
    // Hidden with its body: every joint above it passes that on, no other has to.
    let shows = |e: Entity| app.world().get::<Visibility>(e).is_some();
    assert_eq!(joints.iter().map(|&j| shows(j)).collect::<Vec<_>>(), [true, true, false, false, false, false]);

    // The joint falls and turns (a pose, a ragdoll): the thing is where it was in it.
    let was = place(&app, joints[1]).affine().inverse() * place(&app, thing).affine();
    *app.world_mut().get_mut::<Transform>(joints[1]).unwrap() = Transform::from_xyz(0.3, -0.7, 0.1).with_rotation(Quat::from_rotation_x(1.4));
    app.update();
    let is = place(&app, joints[1]).affine().inverse() * place(&app, thing).affine();
    assert!(tip(&app, thing).distance(at) > 0.5 && is.abs_diff_eq(was, 1e-4));

    app.world_mut().entity_mut(who).despawn();
    app.update();
    assert!(app.world().get_entity(thing).is_err() && left(&mut app).is_empty());
    assert_eq!(host(&app).gone, [41]);
}

/// The hit is accepted later, the body has moved on, turned, stands turned off its facing and is of uneven size.
#[test]
fn the_touch_is_found_again_on_a_body_that_moved_and_turned() {
    let mut app = app();
    for (yaw, turn, scale) in [(0.0, 0.0, Vec3::ONE), (2.1, 0.0, Vec3::splat(1.3)), (-1.0, 0.8, Vec3::new(0.9, 1.2, 0.9))] {
        let root = Transform::from_xyz(7.0, 0.5, -3.0).with_rotation(Quat::from_rotation_y(yaw + turn));
        let who = app.world_mut().spawn((root, Visibility::Inherited)).id();
        rig(&mut app, who, scale);
        let joints = host(&app).joints.last().unwrap().1.clone();
        let hand = joints[3].entity;
        // A lean, so that the uneven size shears the joint.
        app.world_mut().get_mut::<Transform>(hand).unwrap().rotation = Quat::from_rotation_z(0.6);
        app.update();
        // Straight at the middle of the arm, slightly down.
        let facing = Quat::from_rotation_y(yaw);
        let (a, b) = (place(&app, hand).translation(), place(&app, joints[4].entity).translation());
        let aim = facing.inverse() * (a.midpoint(b) - root.translation);
        let dir = Vec3::new(0.0, -0.3, -1.0).normalize();
        let thing = app.world_mut().spawn_empty().id();
        let taken = ShotTaken { token: 1, who, by: who, touch: Touch { at: aim - dir * 0.6, dir, depth_m: 9.0 } };
        app.world_mut().write_message(LodgeProjectile { taken, thing, fit: Transform::from_translation(Vec3::Z * FRONT), joints, turn });
        app.update();
        assert_eq!(app.world().get::<Lodged>(thing).map(|l| l.joint), Some(hand));
        // As deep as it gets: in the middle of the arm, pointing the way it flew, as long as it is.
        assert!(tip(&app, thing).distance(a.midpoint(b)) < 1e-4, "{yaw} {turn} {scale}: {}", tip(&app, thing));
        let along = tip(&app, thing) - place(&app, thing).translation();
        assert!(along.distance(facing * dir * FRONT) < 1e-4, "{yaw} {turn} {scale}: {along}");
    }
}

#[test]
fn the_rigs_own_hurt_shapes_are_used() {
    let mut app = app();
    let (_, joints) = dummy(&mut app, 0.0);
    let key = app.world().resource::<Sheet>().0.key;
    // One limb, on the hand, 0.3 m thick: the only place there is.
    let limb = HurtLimb { joint: 0, a: Vec3::ZERO, b: Vec3::Y * 0.1, radius: 0.3, region: 0 };
    app.world_mut().resource_mut::<CombatData>().sockets.set_limbs(key, HurtSet { joints: vec![4], limbs: vec![limb], ..HurtSet::default() });
    shoot(&mut app, 1, DEPTH, 1.1, 0.0);
    let thing = host(&app).things[0];
    assert_eq!(app.world().get::<Lodged>(thing).map(|l| l.joint), Some(joints[4]));
}

#[test]
fn guarded_or_without_the_word_nothing_stays() {
    let mut app = app();
    dummy(&mut app, 0.0);
    shoot(&mut app, 1, 0.0, 1.1, 0.0);
    for (token, guard) in [(2, GuardResult::Held), (3, GuardResult::Broken)] {
        app.world_mut().resource_mut::<Host>().guard = Some(guard);
        shoot(&mut app, token, DEPTH, 1.1, 0.0);
    }
    assert_eq!(host(&app).ended.iter().filter(|e| e.hit.is_some()).count(), 3);
    assert!(host(&app).taken.is_empty() && left(&mut app).is_empty());
    app.world_mut().resource_mut::<Host>().guard = Some(GuardResult::Unguarded);
    shoot(&mut app, 4, DEPTH, 1.1, 0.0);
    assert_eq!(left(&mut app), [4]);
}

#[test]
fn a_hit_on_somebody_else_leaves_the_flight_to_the_body_it_struck() {
    let mut app = app();
    let (who, _) = dummy(&mut app, 0.0);
    let bystander = app.world_mut().spawn_empty().id();
    shoot(&mut app, 1, DEPTH, 1.1, 0.0);
    let hit = *app.world().resource::<crate::tests::Log>().0.last().expect("the shot's hit");
    assert_eq!((hit.token, hit.defender), (Some(1), who));
    // The burst of another flight reaches a bystander first.
    let mut struck = Struck::default();
    let mut ended = host(&app).ended[0].clone();
    ended.ended.token = 2;
    struck.keep(&ended.ended, Some(who), 8);
    app.insert_resource(struck);
    app.world_mut().write_message(HitLanded { token: Some(2), defender: bystander, ..hit });
    app.update();
    assert_eq!(left(&mut app), [1]);
    app.world_mut().write_message(HitLanded { token: Some(2), ..hit });
    app.update();
    assert_eq!(left(&mut app), [1, 2]);
}

/// A thing on each of `bodies`, in turn.
fn fill(app: &mut App, bodies: &[Entity], tokens: std::ops::Range<u64>) {
    for token in tokens {
        #[allow(clippy::cast_possible_truncation)]
        let who = bodies[token as usize % bodies.len()];
        let joints = host(app).joints.iter().find(|(w, _)| *w == who).unwrap().1.clone();
        let thing = app.world_mut().spawn_empty().id();
        let taken = ShotTaken { token, who, by: who, touch: Touch { at: Vec3::new(0.0, 1.0, 0.3), dir: Vec3::NEG_Z, depth_m: DEPTH } };
        app.world_mut().write_message(LodgeProjectile { taken, thing, fit: Transform::IDENTITY, joints, turn: 0.0 });
    }
    app.update();
}

#[test]
fn the_oldest_go_over_a_cap_and_an_override_changes_it() {
    let mut app = app();
    let bodies: Vec<_> = (0..3)
        .map(|_| {
            let who = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
            rig(&mut app, who, Vec3::ONE);
            who
        })
        .collect();
    let per_body = u64::from(MAX_LODGED_PER_BODY.default_value());
    // All in one tick, on one body.
    fill(&mut app, &bodies[..1], 0..per_body + 3);
    assert_eq!(left(&mut app), (3..per_body + 3).collect::<Vec<_>>());
    assert_eq!(host(&app).gone.len(), 3);
    // Fewer at once: also those that are there already.
    set(&mut app, MAX_LODGED_PER_BODY.name(), 2);
    app.update();
    assert_eq!(left(&mut app), [per_body + 1, per_body + 2]);
    fill(&mut app, &bodies, 100..109);
    assert_eq!(left(&mut app), (103..109).collect::<Vec<_>>());
    set(&mut app, MAX_LODGED.name(), 4);
    app.update();
    assert_eq!(left(&mut app), (105..109).collect::<Vec<_>>());
    fill(&mut app, &bodies[1..2], 200..201);
    assert_eq!(left(&mut app), [106, 107, 108, 200]);
}

#[test]
fn an_override_of_the_look_values_moves_the_tip() {
    let mut app = app();
    let who = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
    rig(&mut app, who, Vec3::ONE);
    let side = |app: &mut App| {
        let joints = host(app).joints[0].1.clone();
        let thing = app.world_mut().spawn_empty().id();
        let taken = ShotTaken { token: 0, who, by: who, touch: Touch { at: Vec3::new(-0.3, 1.0, 0.3), dir: Vec3::NEG_Z, depth_m: DEPTH } };
        app.world_mut().write_message(LodgeProjectile { taken, thing, fit: Transform::IDENTITY, joints, turn: 0.0 });
        app.update();
        app.update();
        place(app, thing).translation().x
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} {b}");
    near(side(&mut app), -0.025);
    set(&mut app, OFF_AXIS.name(), 0.2);
    near(side(&mut app), -0.01);
    set(&mut app, FLESH_M.name(), 0.1);
    near(side(&mut app), -0.02);
}

#[test]
fn what_cannot_stay_goes_at_once() {
    let mut app = app();
    let who = app.world_mut().spawn(Transform::default()).id();
    let gone = app.world_mut().spawn_empty().id();
    app.world_mut().entity_mut(gone).despawn();
    let joint = LodgeJoint { entity: who, parent: None, flesh: true };
    for (who, joints) in [(who, Vec::new()), (who, vec![joint]), (gone, vec![joint])] {
        let thing = app.world_mut().spawn_empty().id();
        let taken = ShotTaken { token: 0, who, by: who, touch: Touch { at: Vec3::Y, dir: Vec3::Z, depth_m: DEPTH } };
        app.world_mut().write_message(LodgeProjectile { taken, thing, fit: Transform::IDENTITY, joints, turn: 0.0 });
        app.update();
        assert!(app.world().get_entity(thing).is_err());
    }
}

#[test]
fn a_flight_whose_hit_never_comes_is_forgotten_past_the_cap() {
    let mut app = app();
    let (who, _) = dummy(&mut app, 0.0);
    shoot(&mut app, 0, DEPTH, 1.1, 0.0);
    let (ended, mut struck) = (host(&app).ended[0].ended, Struck::default());
    for token in 0..9 {
        struck.keep(&sf_combat::projectile::Ended { token, ..ended }, Some(who), 4);
    }
    assert_eq!(struck.waiting().collect::<Vec<_>>(), [5, 6, 7, 8]);
}
