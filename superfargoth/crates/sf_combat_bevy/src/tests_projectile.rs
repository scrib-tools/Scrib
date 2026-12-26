//! The projectile shell headless: who a flight ends on, what ends it otherwise, and that every launch ends once.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{ActionClass, CharacterId, Command};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick};
use sf_combat::HurtShape;
use sf_combat::projectile::{End, Impacts, Launch, MAX_LIVE, ProjectileSpec};
use sf_controller::{GroundBody, GroundHit, GroundProbe, ProbeQuery, SurfaceId};
use sf_coords::WorldPos;

use crate::projectile::*;
use crate::tests::{app as fight_app, spawn};
use crate::{CombatSystems, Combatant};

/// Who launches; no body of its own unless a test spawns one.
const CASTER: CharacterId = CharacterId(9);
const BYSTANDER: CharacterId = CharacterId(3);
/// 20 m/s along +Z at chest height: a third of a metre a tick.
const SPEED: f32 = 20.0;

/// The world: a wall across `z`, if any, of a surface, and a body that can move or none.
#[derive(Resource, Default)]
struct Wall(Option<f32>, SurfaceId, Option<GroundBody>);

impl GroundProbe for Wall {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let from = WorldPos::ORIGIN.delta_f32(q.origin).z;
            *o = self.0.map(|z| z - from).filter(|d| (0.0..=q.max).contains(d)).map(|d| GroundHit { body: self.2, ..GroundHit::new(q.origin.offset(q.dir * d), Vec3::NEG_Z, d, self.1) });
        }
    }
}

/// Everything that came out.
#[derive(Resource, Default)]
struct Seen {
    spawned: Vec<u64>,
    ended: Vec<ProjectileEnded>,
}

/// A body outside the action layer, offered every tick.
#[derive(Resource)]
struct Mover(BodyTarget);

fn app() -> App {
    flying(fight_app())
}

/// `app` with flights, their world and what comes out of them.
fn flying(mut app: App) -> App {
    app.add_plugins(SfProjectilePlugin::<Wall>::default())
        .init_resource::<Wall>()
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, (|m: Option<Res<Mover>>, mut t: ResMut<ProjectileTargets>| t.extra.extend(m.map(|m| m.0))).in_set(CombatSystems::Targets))
        .add_systems(
            FixedUpdate,
            (|mut s: MessageReader<ProjectileSpawned>, mut e: MessageReader<ProjectileEnded>, mut seen: ResMut<Seen>| {
                seen.spawned.extend(s.read().map(|s| s.launch.token));
                seen.ended.extend(e.read().cloned());
            })
            .in_set(CombatSystems::Apply),
        );
    app.update();
    app
}

fn launch(app: &mut App, token: u64) {
    launch_at(app, token, 1.2);
}

/// Like [`launch`], `height` over the ground.
fn launch_at(app: &mut App, token: u64, height: f32) {
    let spec = ProjectileSpec { radius: 0.1, speed: (SPEED, SPEED), gravity_scale: 0.0, drag: 0.0, life_s: 1.0, owner_grace_s: 0.2, impact: Impacts::default() };
    let from = WorldPos::ORIGIN.offset(Vec3::Y * height);
    app.world_mut().write_message(LaunchProjectile(Launch { token, owner: CASTER, spec, from, vel: Vec3::Z * SPEED, burst_m: 0.0 }));
}

/// Ninety ticks: longer than a flight lasts. `(token, end, hit)` of what ended.
fn fly(app: &mut App) -> Vec<(u64, End, Option<Entity>)> {
    for _ in 0..90 {
        app.update();
    }
    ends(app)
}

fn ends(app: &App) -> Vec<(u64, End, Option<Entity>)> {
    app.world().resource::<Seen>().ended.iter().map(|e| (e.ended.token, e.ended.end, e.hit)).collect()
}

fn mover(entity: Entity, z: f32) -> Mover {
    let feet = WorldPos::ORIGIN.offset(Vec3::Z * z);
    Mover(BodyTarget { entity, id: CharacterId(1 << 63), feet, prev_feet: feet, yaw: 0.0, hurt: HurtShape::from_capsule(0.3, 1.8) })
}

#[test]
fn a_flight_ends_on_a_fighter() {
    let mut app = app();
    let fighter = spawn(&mut app, BYSTANDER, Vec3::Z * 5.0, 0.0);
    launch(&mut app, 7);
    assert_eq!(fly(&mut app), [(7, End::Character(BYSTANDER), Some(fighter))]);
    assert_eq!(app.world().resource::<Seen>().spawned, [7]);
    assert!(app.world().resource::<Projectiles>().0.is_empty());
}

#[test]
fn a_flight_ends_on_a_townsman_who_fights_nobody() {
    let mut app = app();
    let townsman = spawn(&mut app, BYSTANDER, Vec3::Z * 5.0, 0.0);
    app.world_mut().entity_mut(townsman).remove::<Combatant>();
    launch(&mut app, 1);
    assert_eq!(fly(&mut app), [(1, End::Character(BYSTANDER), Some(townsman))]);
}

#[test]
fn a_flight_ends_on_the_hosts_own_body_and_a_body_that_is_both_is_one_target() {
    let mut app = app();
    let walker = app.world_mut().spawn_empty().id();
    app.insert_resource(mover(walker, 5.0));
    launch(&mut app, 1);
    assert_eq!(fly(&mut app), [(1, End::Character(CharacterId(1 << 63)), Some(walker))]);

    // The same entity as an action body further off: the host's stale copy in front of it is not there any more.
    let both = spawn(&mut app, BYSTANDER, Vec3::Z * 8.0, 0.0);
    app.insert_resource(mover(both, 5.0));
    launch(&mut app, 2);
    assert_eq!(fly(&mut app)[1..], [(2, End::Character(BYSTANDER), Some(both))]);
}

#[test]
fn the_dead_and_the_skipped_are_flown_through() {
    let mut app = app();
    let dead = spawn(&mut app, BYSTANDER, Vec3::Z * 3.0, 0.0);
    app.world_mut().get_mut::<Combatant>(dead).unwrap().fighter.vitals.health.cur = 0.0;
    let elsewhere = spawn(&mut app, CharacterId(4), Vec3::Z * 5.0, 0.0);
    app.add_systems(FixedUpdate, (move |mut t: ResMut<ProjectileTargets>| t.skip.push(elsewhere)).in_set(CombatSystems::Targets));
    launch(&mut app, 1);
    assert_eq!(fly(&mut app), [(1, End::Expired, None)]);
}

#[test]
fn a_wall_in_front_of_a_body_stops_it() {
    let mut app = app();
    spawn(&mut app, BYSTANDER, Vec3::Z * 5.0, 0.0);
    app.insert_resource(Wall(Some(4.0), SurfaceId::DEFAULT, None));
    launch(&mut app, 1);
    assert_eq!(fly(&mut app), [(1, End::World, None)]);
    let at = WorldPos::ORIGIN.delta_f32(app.world().resource::<Seen>().ended[0].ended.at);
    assert!((at - Vec3::new(0.0, 1.2, 4.0)).length() < 1e-3, "at the wall: {at}");
}

/// What stopped it is told on: its surface, and whether it can move.
#[test]
fn a_flight_says_what_surface_stopped_it_and_whether_that_moves() {
    for body in [None, Some(GroundBody(7))] {
        let mut app = app();
        app.insert_resource(Wall(Some(4.0), SurfaceId(3), body));
        launch(&mut app, 1);
        assert_eq!(fly(&mut app), [(1, End::World, None)]);
        let ended = app.world().resource::<Seen>().ended[0].ended;
        assert_eq!((ended.surface, ended.on_mover), (3, body.is_some()));
    }
}

#[test]
fn a_flight_that_meets_nothing_expires() {
    let mut app = app();
    launch(&mut app, 1);
    for _ in 0..50 {
        app.update();
    }
    assert_eq!(ends(&app), [], "a second of flight");
    assert_eq!(fly(&mut app), [(1, End::Expired, None)]);
}

/// The body rolls as the flight passes it: through, and on to whoever stands behind.
#[test]
fn a_dodge_lets_it_through_to_the_one_behind() {
    let mut app = app();
    let press = |tick: Res<ActionTick>, mut chars: Query<&mut ActionCharacter>, mut done: Local<bool>| {
        for mut c in chars.iter_mut().filter(|c| c.id == BYSTANDER) {
            let mut cmd = Command::empty(tick.0);
            if !std::mem::replace(&mut *done, true) {
                cmd.buttons.pressed.insert(ActionClass::Dodge);
            }
            c.command = cmd;
        }
    };
    app.add_systems(FixedUpdate, press.after(ActionSystems::Command).before(ActionSystems::Step));
    spawn(&mut app, BYSTANDER, Vec3::Z * 2.0, 0.0);
    let behind = spawn(&mut app, CharacterId(4), Vec3::Z * 9.0, 0.0);
    launch(&mut app, 1);
    assert_eq!(fly(&mut app), [(1, End::Character(CharacterId(4)), Some(behind))]);
}

#[test]
fn a_body_that_teleports_past_a_flight_is_not_swept_over_it() {
    let mut app = app();
    let jumper = spawn(&mut app, BYSTANDER, Vec3::Z * 30.0, 0.0);
    launch(&mut app, 1);
    for _ in 0..10 {
        app.update();
    }
    app.world_mut().get_mut::<ActionBody>(jumper).unwrap().teleport(WorldPos::ORIGIN.offset(Vec3::Z * -30.0), 0.0);
    assert_eq!(fly(&mut app), [(1, End::Expired, None)]);
}

#[test]
fn a_clear_ends_what_flies_and_what_was_about_to() {
    let mut app = app();
    spawn(&mut app, BYSTANDER, Vec3::Z * 9.0, 0.0);
    launch(&mut app, 1);
    for _ in 0..5 {
        app.update();
    }
    launch(&mut app, 2);
    app.world_mut().write_message(ClearProjectiles);
    app.update();
    assert_eq!(ends(&app), [(1, End::Cleared, None), (2, End::Cleared, None)]);
    assert!(app.world().resource::<Projectiles>().0.is_empty());
    launch(&mut app, 3);
    assert_eq!(fly(&mut app).len(), 3, "the clear is over: the next one flies");
    assert!(matches!(ends(&app)[2], (3, End::Character(BYSTANDER), Some(_))));
}

#[test]
fn an_override_of_the_cap_expires_the_oldest_sooner() {
    use sf_tunables_bevy::sf_tunables::{SetBy, Value};
    use sf_tunables_bevy::{Tunables, TunablesPlugin};
    let mut app = app();
    app.add_plugins(TunablesPlugin);
    app.update();
    let volley = |app: &mut App| {
        (0..20).for_each(|token| launch(app, token));
        app.update();
        let n = app.world().resource::<Projectiles>().0.iter().count();
        app.world_mut().write_message(ClearProjectiles);
        app.update();
        n
    };
    assert_eq!(volley(&mut app), 20);
    let mut store = app.world_mut().resource_mut::<Tunables>();
    let id = store.id_of(&MAX_LIVE).expect("the plugin registered it").untyped();
    store.0.set_by(id, Value::Int(16), SetBy::Console).expect("in range");
    app.update();
    app.world_mut().resource_mut::<Seen>().ended.clear();
    assert_eq!(volley(&mut app), 16);
    let expired: Vec<u64> = ends(&app).iter().filter(|e| e.1 == End::Expired).map(|e| e.0).collect();
    assert_eq!(expired, [0, 1, 2, 3], "the oldest go first");
}

/// Two launchers, each with its own store of what it launched, both in the air at once: each end is in one store only.
#[test]
fn two_launchers_in_the_air_at_once_never_share_a_token() {
    let mut app = app();
    let (mut spells, mut arrows) = (Vec::new(), Vec::new());
    for _ in 0..3 {
        for store in [&mut spells, &mut arrows] {
            let token = app.world_mut().resource_mut::<ProjectileTokens>().take();
            store.push(token);
            launch(&mut app, token);
        }
        app.update();
    }
    assert_eq!(app.world().resource::<Projectiles>().0.iter().count(), 6);
    for (token, ..) in fly(&mut app) {
        assert!(spells.contains(&token) != arrows.contains(&token), "{token}");
    }
    assert_eq!(ends(&app).len(), 6);
}

/// A strike needs no flight to find the bodies; each is answered once, a cleared one too.
#[test]
fn a_field_strikes_fighters_and_the_hosts_bodies_on_its_tick() {
    use sf_combat::field::{Field, Strike};
    #[derive(Resource, Default)]
    struct Out(Vec<FieldStruck>);
    let mut app = app();
    app.init_resource::<Out>().add_systems(FixedUpdate, (|mut m: MessageReader<FieldStruck>, mut out: ResMut<Out>| out.0.extend(m.read().cloned())).after(CombatSystems::Delivery));
    let other = app.world_mut().spawn_empty().id();
    app.insert_resource(mover(other, 3.0));
    app.update();
    let strike = Strike { field: Field::Beam { length_m: 9.0, radius_m: 0.2 }, from: WorldPos::ORIGIN.offset(Vec3::Y * 1.2), dir: Vec3::Z, grow_m: 0.0, owner: CASTER, spares_owner: true };
    app.world_mut().write_message(StrikeField { token: 4, strike });
    (0..5).for_each(|_| app.update());
    app.world_mut().write_message(StrikeField { token: 5, strike });
    app.world_mut().write_message(ClearProjectiles);
    (0..5).for_each(|_| app.update());
    let out = &app.world().resource::<Out>().0;
    let got: Vec<(u64, bool, Vec<Entity>)> = out.iter().map(|f| (f.token, f.went.is_some(), f.reached.iter().map(|r| r.entity).collect())).collect();
    assert_eq!(got, [(4, true, vec![other]), (5, false, vec![])]);
}

/// The fight with [`BYSTANDER`] at `z`, knocked down: nothing hands it back.
fn downed(z: f32) -> (App, Entity) {
    let stands = r#"(Medium, Front): (slot: "react.app.medium.front") }"#;
    let falls = r#"(Medium, Front): (slot: "react.app.medium.front"), (Knockdown, Front): (slot: "react.app.down", get_up: (slot: "react.app.up", roll_out: 0.5, free: 0.8)) }"#;
    assert!(crate::tests::SHEET.contains(stands), "the test sheet changed");
    let mut app = flying(crate::tests::app_with(&crate::tests::SHEET.replace(stands, falls)));
    let who = spawn(&mut app, BYSTANDER, Vec3::Z * z, 0.0);
    let key = app.world().get::<Combatant>(who).unwrap().fighter.moveset;
    let down = app.world().resource::<crate::CombatData>().movesets.sheets[&key].reactions.lookup(sf_combat::Tier::Knockdown, sf_combat::Side::Front).expect("the sheet has a knockdown");
    app.world_mut().get_mut::<ActionCharacter>(who).unwrap().state.forced = Some(sf_action::Forced { rule: down, side: 0 });
    app.update();
    assert_eq!(app.world().get::<ActionCharacter>(who).unwrap().state.mov, down);
    (app, who)
}

/// An arrow over one that lies goes on and a low one strikes; who may not be struck lets both through.
#[test]
fn a_flight_strikes_one_that_lies_where_it_lies() {
    let lie = |app: &mut App, who: Entity| {
        // It slid from 9 m to 5 m; a body along the flight, 0.2 m over the ground.
        let limbs = vec![(Vec3::new(0.0, 0.2, -0.8), Vec3::new(0.0, 0.2, 0.8), 0.15)];
        app.world_mut().get_mut::<Combatant>(who).unwrap().lying = Some(sf_combat::Lying { feet: WorldPos::ORIGIN.offset(Vec3::Z * 5.0), yaw: 0.0, limbs });
    };
    let hit = |who: Entity| (2, End::Character(BYSTANDER), Some(who));
    let (mut app, who) = downed(9.0);
    lie(&mut app, who);
    launch_at(&mut app, 1, 1.2);
    assert_eq!(fly(&mut app), [(1, End::Expired, None)]);
    launch_at(&mut app, 2, 0.2);
    assert_eq!(fly(&mut app)[1..], [hit(who)]);
    let at = WorldPos::ORIGIN.delta_f32(app.world().resource::<Seen>().ended[1].ended.at);
    assert!((3.5..5.0).contains(&at.z), "at its feet end, not at its root: {at}");

    let (mut app, who) = downed(9.0);
    lie(&mut app, who);
    app.world_mut().resource_mut::<crate::CombatData>().movesets.down.others = false;
    launch_at(&mut app, 2, 0.2);
    assert_eq!(fly(&mut app), [(2, End::Expired, None)]);

    let (mut app, who) = downed(9.0);
    lie(&mut app, who);
    app.world_mut().entity_mut(who).insert(sf_action_bevy::PlayerControls);
    launch_at(&mut app, 2, 0.2);
    assert_eq!(fly(&mut app), [(2, End::Expired, None)]);
}

/// The aim dot and the target bar go to the body that lies 4 m from its root and 0.2 m up, not over where it stood.
#[test]
fn the_aim_dot_goes_to_the_body_that_lies() {
    let (mut app, who) = downed(9.0);
    let over = |app: &App| {
        let (body, fighter) = (app.world().get::<ActionBody>(who), app.world().get::<Combatant>(who));
        crate::lock::aim_over_root(body, crate::lock::Lockable::default(), fighter)
    };
    assert_eq!(over(&app), Vec3::Y * crate::lock::Lockable::default().aim_height, "not lying yet");
    let limbs = vec![(Vec3::new(0.0, 0.2, -0.8), Vec3::new(0.0, 0.2, 0.8), 0.15)];
    app.world_mut().get_mut::<Combatant>(who).unwrap().lying = Some(sf_combat::Lying { feet: WorldPos::ORIGIN.offset(Vec3::Z * 5.0), yaw: 0.0, limbs });
    let at = over(&app);
    assert!(at.y < 0.5 && (-5.0..-3.0).contains(&at.z), "on the body: {at}");
}

/// Nothing but its clip has it on the ground: the flight meets the clip's pose.
#[test]
fn a_flight_strikes_one_that_lies_by_its_clip() {
    let (mut app, who) = downed(5.0);
    let key = app.world().get::<Combatant>(who).unwrap().fighter.moveset;
    let flat = (Vec3::Y * 0.2, bevy_math::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    let set = sf_combat::HurtSet::from_capsules([(0, flat, 0.15, 0.8, 0)], vec!["core".into()], &[sf_anim::Trs::IDENTITY]);
    app.world_mut().resource_mut::<crate::CombatData>().sockets.set_limbs(key, set);
    launch_at(&mut app, 1, 1.2);
    assert_eq!(fly(&mut app), [(1, End::Expired, None)]);
    launch_at(&mut app, 2, 0.2);
    assert_eq!(fly(&mut app)[1..], [(2, End::Character(BYSTANDER), Some(who))]);
}
