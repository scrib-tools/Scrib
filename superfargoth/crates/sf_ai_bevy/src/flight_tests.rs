//! `AI37`'s first piece, headless tests for [`crate::flight`]: a struck timid actor runs to a place far from who struck
//! it, cries once and never fights; it stops, looks back and is sent home once the threat is far and unseen, or after
//! `ai.morale.give_up_s`, unless it is still chased; it never runs past who struck it; the store's `ai.morale.flee_m` and
//! `ai.flight.enabled` change it. A fighter (an action body) is steered along the same way, round walls.

use std::collections::BTreeMap;

use bevy_app::{App, FixedFirst};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_ai::{Concern, ConcernRelation, HostileReason, Pin, RelationOf, TemperamentId};
use sf_action_bevy::ActionBody;
use sf_combat_bevy::npc::{NpcEngage, NpcLook, NpcSteer};
use sf_controller_bevy::{Dormant, Mover};
use sf_ids::ActorKey;
use sf_nav::{AgentClassId, GridBackend, GridCell, GridConfig, PolyFlags, QueryFilter, TileKey};
use sf_nav_bevy::{NavCorridor, NavMeshes, NavPlugin, NavQueryPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::WorldspaceId;

use crate::barks::{BarkCue, FLEE};
use crate::fighter_tests::action_body;
use crate::sight_tests::{PLAYER, Walls, app as sight_app, mover, step as fixed_update, target, wpos};
use crate::{
    AiActor, AiAwareness, AiCombat, AiConcernPlugin, AiConcernRules, AiDamaged, AiEngaged, AiFlight, AiFlightConfig, AiHostilities, AiObserver, AiPin,
    AiRelations,
};

const CLASS: AgentClassId = AgentClassId(0);
/// Where the timid actor stands.
const HOME: Vec3 = Vec3::new(30.5, 0.0, 10.5);

/// Everyone has the one temperament.
struct Everyone(TemperamentId);

impl RelationOf for Everyone {
    fn relation(&self, _observer: ActorKey, _concern: &Concern) -> ConcernRelation {
        ConcernRelation::Stranger
    }

    fn temperament(&self, _observer: ActorKey) -> Option<TemperamentId> {
        Some(self.0)
    }
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("yard")
}

/// `.` is floor, `^` floor that only a link leads over.
fn cell(c: char) -> Option<GridCell> {
    let flags = match c {
        '.' => PolyFlags::WALK,
        '^' => PolyFlags::WALK | PolyFlags::LINK,
        _ => return None,
    };
    Some(GridCell::new(0.0, sf_nav::AreaId(1), flags))
}

/// A floor of `rows` ([`cell`], one meter a cell), everyone of the temperament `name`.
fn app(name: &str, rows: &[&str]) -> App {
    let mut backend = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 64 }).unwrap();
    backend.insert_rows(&ws(), CLASS, 0.5, rows, cell).unwrap();
    let mut app = sight_app(60.0);
    app.add_plugins((TunablesPlugin, NavPlugin, NavQueryPlugin, AiConcernPlugin::<Walls>::default()))
        .insert_resource(NavMeshes(Box::new(backend)));
    app.update();
    let id = app.world().resource::<AiConcernRules>().0.temperaments().id(name).expect("shipped temperament");
    app.insert_resource(AiRelations(Box::new(Everyone(id))));
    app.world_mut().resource_mut::<AiFlightConfig>().enabled = true;
    app
}

/// An open yard, 60 m by 60 m.
fn yard(name: &str) -> App {
    let row = ".".repeat(60);
    app(name, &vec![row.as_str(); 60])
}

fn step(app: &mut App) {
    app.world_mut().run_schedule(FixedFirst);
    fixed_update(app);
}

fn npc(app: &mut App) -> Entity {
    let nav = NavCorridor::new(ActorKey(1), CLASS, ws(), 1.4).with_filter(QueryFilter::default());
    app.world_mut().spawn((AiActor(ActorKey(1)), AiObserver { eye_m: crate::sight_tests::EYE }, mover(HOME, 0.0), nav)).id()
}

fn hit(app: &mut App, victim: Entity, by: Entity) {
    app.world_mut().write_message(AiDamaged { victim, by: Some(by), at: wpos(Vec3::ZERO), harm: 0.2 });
}

/// `n` ticks of a host that walks the actor along its way at 3 m/s and turns it to the threat at the end.
fn run(app: &mut App, e: Entity, n: usize) {
    for _ in 0..n {
        step(app);
        let Some((next, threat)) = app.world().get::<AiFlight>(e).map(|f| (f.next(), f.threat_at)) else { continue };
        let mut m = app.world_mut().get_mut::<Mover>(e).unwrap();
        let from = m.loco.position;
        if let Some(to) = next {
            m.loco.position = from.offset(from.delta_f32(to).with_y(0.0).clamp_length_max(3.0 / 60.0));
        }
        m.loco.motion.yaw = sf_ai::yaw_toward(from, next.unwrap_or(threat)).unwrap_or_default();
    }
}

fn at(app: &App, e: Entity) -> sf_coords::WorldPos {
    app.world().get::<Mover>(e).unwrap().loco.position
}

fn set(app: &mut App, id: &'static str, value: &'static str) {
    app.world_mut().write_message(SetTunable::new(id, value, SetBy::Console));
    app.update();
}

fn flee_cries(app: &App) -> usize {
    app.world().resource::<Messages<BarkCue>>().iter_current_update_messages().filter(|c| c.concept.as_str() == FLEE).count()
}

#[test]
fn a_struck_timid_actor_flees_and_never_engages() {
    let mut app = yard("flee");
    let e = npc(&mut app);
    let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(&mut app);
    // An older quarrel does not turn the flight into a fight.
    let (now, cfg) = (app.world().resource::<crate::AiPerceptClock>().clock(), app.world().resource::<crate::AiCombatConfig>().0);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(1)).add(PLAYER, HostileReason::Script, now, &cfg);
    hit(&mut app, e, player);
    hit(&mut app, e, player);
    step(&mut app);
    assert_eq!(flee_cries(&app), 1, "one cry for one flight");
    for _ in 0..60 {
        run(&mut app, e, 1);
        assert!(app.world().get::<AiCombat>(e).is_none(), "it never fights");
    }
    let w = app.world();
    let flight = w.get::<AiFlight>(e).expect("it runs");
    assert!(flight.flees(PLAYER));
    assert_eq!(w.get::<AiPin>(e).map(|p| p.0), Some(Pin::Combat));
    assert!(w.resource::<AiHostilities>().is_empty(), "nothing that asks for the player's enemies finds it");
    let refuge = flight.refuge().expect("a way");
    let far = wpos(HOME).delta_f32(refuge).length();
    println!("refuge {far:.1} m from home, now {:.1} m away", wpos(HOME).delta_f32(at(&app, e)).length());
    assert!(far > 20.0 && wpos(HOME).delta_f32(at(&app, e)).length() > 2.0);
}

#[test]
fn a_shot_from_far_off_sends_it_as_far_again() {
    // An open field, 60 m by 110 m; the shooter is 35 m off: farther than `flee_m` already.
    let row = ".".repeat(60);
    let mut app = app("flee", &vec![row.as_str(); 110]);
    let e = npc(&mut app);
    let home = wpos(HOME + Vec3::new(0.0, 0.0, 35.0));
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = home;
    let player = target(&mut app, HOME);
    step(&mut app);
    hit(&mut app, e, player);
    // Struck again before its way has come: the way of the new blow counts.
    step(&mut app);
    hit(&mut app, e, player);
    run(&mut app, e, 60);
    let refuge = |app: &App| at(app, e).delta_f32(app.world().get::<AiFlight>(e).unwrap().refuge().expect("a way")).length();
    println!("{:.1} m to run after a shot from 35 m", refuge(&app));
    assert!(refuge(&app) > 25.0, "{:?}", app.world().get::<AiFlight>(e));
    // Asleep before its way came: awake it asks for the same.
    hit(&mut app, e, player);
    step(&mut app);
    app.world_mut().entity_mut(e).insert(Dormant);
    step(&mut app);
    app.world_mut().entity_mut(e).remove::<Dormant>();
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = home;
    run(&mut app, e, 60);
    assert!(refuge(&app) > 25.0, "{:?}", app.world().get::<AiFlight>(e));
}

/// A street 4 m wide along z, 60 m of it behind an archer who shoots from 35 m; the wall is 10 m behind the actor.
fn shot_in_a_street(nearer_m: Option<&'static str>) -> (App, Entity) {
    let rows: Vec<String> =
        (0..110).map(|z| (0..60).map(|x| if (28..32).contains(&x) && z >= 4 { '.' } else { '#' }).collect()).collect();
    let mut app = app("flee", &rows.iter().map(String::as_str).collect::<Vec<_>>());
    if let Some(v) = nearer_m {
        set(&mut app, "ai.morale.nearer_m", v);
    }
    let e = npc(&mut app);
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = wpos(Vec3::new(30.5, 0.0, 14.5));
    // The archer at the side: past them the street is wide enough to keep clear of them.
    let player = target(&mut app, Vec3::new(28.5, 0.0, 49.5));
    step(&mut app);
    hit(&mut app, e, player);
    (app, e)
}

#[test]
fn a_shot_in_a_street_never_sends_it_at_the_archer() {
    let (mut app, e) = shot_in_a_street(None);
    let away = |app: &App| at(app, e).delta_f32(wpos(Vec3::new(28.5, 0.0, 49.5))).length();
    let (start, mut nearest) = (away(&app), f32::MAX);
    for _ in 0..60 * 5 {
        run(&mut app, e, 1);
        nearest = nearest.min(away(&app));
    }
    println!("{start:.1} m from the archer, never nearer than {nearest:.1} m, {:.1} m in the end", away(&app));
    assert!(nearest > start - 1.0, "it ran at the archer: {nearest} m");
    assert!(away(&app) > start + 5.0, "it runs what the street leaves: {} m", away(&app));
    let f = app.world().get::<AiFlight>(e).unwrap();
    assert!(f.next().is_none() && !f.waits_for_a_way() && !f.over, "at the end it stands: {f:?}");
}

/// A street 4 m wide along z that `at_z` says the floor of; the actor at `z`, shot from 35 m farther up. Where it is after 5 s
/// and the refuge it chose.
fn shot_with_a_street_behind(z: f32, links: bool, at_z: impl Fn(usize) -> char) -> (f32, Option<f64>) {
    let rows: Vec<String> = (0..120).map(|z| (0..60).map(|x| if (28..32).contains(&x) { at_z(z) } else { '#' }).collect()).collect();
    let mut app = app("flee", &rows.iter().map(String::as_str).collect::<Vec<_>>());
    let e = npc(&mut app);
    if links {
        let mut nav = app.world_mut().get_mut::<NavCorridor>(e).unwrap();
        let filter = nav.filter.clone().with_links();
        nav.set_filter(filter);
    }
    let home = wpos(Vec3::new(30.5, 0.0, z));
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = home;
    let player = target(&mut app, Vec3::new(28.5, 0.0, z + 35.0));
    step(&mut app);
    hit(&mut app, e, player);
    run(&mut app, e, 60 * 5);
    let refuge = app.world().get::<AiFlight>(e).and_then(AiFlight::refuge).map(|r| r.to_f64().z);
    (at(&app, e).delta_f32(home).z, refuge)
}

#[test]
fn a_shot_with_a_few_metres_free_behind_still_makes_it_run() {
    let (went, _) = shot_with_a_street_behind(10.5, false, |z| if z >= 4 { '.' } else { '#' });
    println!("{went:.1} m along the street");
    assert!(went.abs() > 4.0, "it stood still with 6 m free: {went}");
}

#[test]
fn a_flight_never_leads_over_a_link() {
    // Ten metres of floor behind it, then a ledge, then the far ground that would be far enough.
    let floor = |edge: char| move |z| if z == 30 { edge } else { '.' };
    let (open, _) = shot_with_a_street_behind(40.5, true, floor('.'));
    let (ledge, refuge) = shot_with_a_street_behind(40.5, true, floor('^'));
    println!("{open:.1} m on open ground, {ledge:.1} m before a ledge");
    assert!(open.abs() > 12.0, "the fixture: without the ledge it runs on");
    assert!(ledge.abs() > 4.0 && ledge.abs() < 10.0, "it went {ledge} m");
    assert!(refuge.is_none_or(|z| z > 30.0), "{refuge:?}");
}

#[test]
fn nearer_m_decides_how_much_nearer_a_way_may_come() {
    // Allowed to come as near as it likes, it runs past the archer.
    let (mut app, e) = shot_in_a_street(Some("50"));
    run(&mut app, e, 60);
    let z = app.world().get::<AiFlight>(e).unwrap().refuge().expect("a way").to_f64().z;
    assert!(z > 60.0, "behind the archer: {z}");
}

#[test]
fn a_near_blow_asks_for_flee_m_only() {
    // A corridor along z: 31 m of floor from the player past the actor, 34 m behind the player. `flee_m` lies ahead; two
    // metres more only behind them, and that is no way.
    let rows: Vec<String> =
        (0..70).map(|z| (0..60).map(|x| if (29..32).contains(&x) && z >= 4 { '.' } else { '#' }).collect()).collect();
    let mut app = app("flee", &rows.iter().map(String::as_str).collect::<Vec<_>>());
    let e = npc(&mut app);
    let z = 33.5;
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = wpos(Vec3::new(30.5, 0.0, z));
    let player = target(&mut app, Vec3::new(30.5, 0.0, z + 2.0));
    step(&mut app);
    hit(&mut app, e, player);
    run(&mut app, e, 30);
    let f = app.world().get::<AiFlight>(e).unwrap();
    let away = f.threat_at.delta_f32(f.refuge().expect("a way")).length();
    println!("refuge {away:.1} m from who struck it");
    assert!((29.0..31.5).contains(&away), "{away} m: {f:?}");
}

#[test]
fn a_bold_actor_still_fights() {
    let mut app = yard("fight");
    let e = npc(&mut app);
    let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(&mut app);
    hit(&mut app, e, player);
    run(&mut app, e, 30);
    assert!(app.world().get::<AiFlight>(e).is_none() && app.world().get::<AiCombat>(e).is_some());
}

#[test]
fn flight_ends_when_the_threat_is_far_and_unseen() {
    let mut app = yard("flee");
    // Never by the clock in this test.
    app.world_mut().resource_mut::<AiFlightConfig>().give_up_s = 600.0;
    let e = npc(&mut app);
    let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(&mut app);
    hit(&mut app, e, player);
    run(&mut app, e, 60 * 20);
    let f = app.world().get::<AiFlight>(e).unwrap();
    assert!(f.next().is_none() && !f.over, "it stands at the end of its way and still sees the player 30 m off: {f:?}");
    let away = at(&app, e).delta_f32(f.threat_at).length();
    assert!(away > 25.0, "{away} m");
    // The player goes out of the world.
    let _ = app.world_mut().despawn(player);
    run(&mut app, e, 60 * 6);
    let w = app.world();
    let f = w.get::<AiFlight>(e).unwrap();
    assert!(f.over && !f.flees(PLAYER), "{f:?}");
    assert_eq!(f.home.0, wpos(HOME));
    assert!(w.get::<AiAwareness>(e).unwrap().0.get(PLAYER).is_none(), "nothing left to search for");
    assert!(w.get::<AiPin>(e).is_none());
}

#[test]
fn a_cornered_actor_faces_the_threat_and_gives_up_in_the_end() {
    // A room of 6 m by 6 m around it.
    let rows: Vec<String> =
        (0..60).map(|z| (0..60).map(|x| if (28..34).contains(&x) && (8..14).contains(&z) { '.' } else { '#' }).collect()).collect();
    let mut app = app("flee", &rows.iter().map(String::as_str).collect::<Vec<_>>());
    let e = npc(&mut app);
    let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(&mut app);
    hit(&mut app, e, player);
    run(&mut app, e, 60 * 10);
    let f = app.world().get::<AiFlight>(e).unwrap();
    assert!(f.next().is_none() && !f.over, "cornered: {f:?}");
    let away = at(&app, e).delta_f32(f.threat_at).length();
    assert!(away > 3.0, "in the farthest corner it could reach: {away} m");
    run(&mut app, e, 60 * 21);
    assert!(app.world().get::<AiFlight>(e).unwrap().over, "give_up_s after the blow");
}

/// A corridor two metres wide and a bend: east along z 9..11 from x 28, then south along x 48..50.
fn bend() -> Vec<String> {
    let open = |x: usize, z: usize| ((28..50).contains(&x) && (9..12).contains(&z)) || ((47..50).contains(&x) && (9..58).contains(&z));
    (0..60).map(|z| (0..60).map(|x| if open(x, z) { '.' } else { '#' }).collect()).collect()
}

/// A promoted fighter's body at [`HOME`], on a yard of `rows`.
fn fighter(app: &mut App) -> Entity {
    let e = npc(app);
    let mut body = action_body(100, HOME);
    body.0.loco.position = wpos(HOME);
    app.world_mut().entity_mut(e).remove::<Mover>().insert(body);
    e
}

fn feet(app: &App, e: Entity) -> sf_coords::WorldPos {
    app.world().get::<ActionBody>(e).unwrap().loco.position
}

/// `n` ticks of a host whose fighter runs where its stick points, 4 m/s at full.
fn run_fighter(app: &mut App, e: Entity, n: usize, mut each: impl FnMut(&App)) {
    for _ in 0..n {
        step(app);
        if let Some(s) = app.world().get::<NpcSteer>(e).copied() {
            let mut b = app.world_mut().get_mut::<ActionBody>(e).unwrap();
            let from = b.loco.position;
            b.loco.position = from.offset(from.delta_f32(s.to).with_y(0.0).normalize_or_zero() * s.gait * 4.0 / 60.0);
        }
        each(app);
    }
}

#[test]
fn a_fleeing_fighter_is_steered_along_the_path_round_a_wall() {
    let rows = bend();
    let mut app = app("flee", &rows.iter().map(String::as_str).collect::<Vec<_>>());
    let e = fighter(&mut app);
    let player = target(&mut app, HOME - Vec3::new(1.5, 0.0, 0.0));
    step(&mut app);
    hit(&mut app, e, player);
    let mut slow = 0;
    run_fighter(&mut app, e, 60 * 15, |app| {
        let p = feet(app, e).to_f64();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // inside the yard
        let cell = rows[p.z as usize].as_bytes()[p.x as usize];
        assert_eq!(cell, b'.', "inside a wall at {p:?}");
        assert!(app.world().get::<AiCombat>(e).is_none());
        let f = app.world().get::<AiFlight>(e);
        slow += usize::from(f.is_some_and(|f| f.way.len() > 1) && app.world().get::<NpcSteer>(e).is_some_and(|s| s.gait < 1.0));
    });
    assert_eq!(slow, 0, "full stick up to the last point");
    let w = app.world();
    let f = w.get::<AiFlight>(e).expect("in flight");
    let away = wpos(HOME).delta_f32(feet(&app, e));
    println!("it stands {away:?} from home");
    assert!(f.next().is_none() && away.z > 15.0 && away.x > 15.0, "round the bend: {f:?}");
    // At the end it stands and looks back, engaged with nobody.
    assert_eq!(w.get::<NpcEngage>(e), Some(&NpcEngage { target: None }));
    assert!(w.get::<NpcSteer>(e).is_none());
    assert_eq!(w.get::<NpcLook>(e), Some(&NpcLook(f.threat_at)));
    // Over: what the flight put on it goes, the flight stays for the walker it becomes.
    let _ = app.world_mut().despawn(player);
    run_fighter(&mut app, e, 60 * 6, |_| {});
    let w = app.world();
    assert!(w.get::<AiFlight>(e).is_some_and(|f| f.over && f.home.0 == wpos(HOME)));
    assert!(w.get::<NpcEngage>(e).is_none() && w.get::<NpcLook>(e).is_none() && w.get::<AiEngaged>(e).is_none());
}

#[test]
fn a_cornered_fighter_stands_and_faces_the_threat_instead_of_running_past_it() {
    // A dead end: the only way out is where the player stands.
    let rows = bend();
    let build = |clear: Option<&'static str>| {
        let mut app = app("flee", &rows.iter().map(String::as_str).collect::<Vec<_>>());
        if let Some(v) = clear {
            set(&mut app, "ai.morale.clear_m", v);
        }
        let e = fighter(&mut app);
        let player = target(&mut app, HOME + Vec3::new(3.0, 0.0, 0.0));
        step(&mut app);
        hit(&mut app, e, player);
        run_fighter(&mut app, e, 60, |_| {});
        (app, e)
    };
    let (app, e) = build(None);
    let w = app.world();
    let f = w.get::<AiFlight>(e).unwrap();
    assert!(f.next().is_none() && !f.over, "{f:?}");
    assert_eq!(w.get::<NpcLook>(e), Some(&NpcLook(f.threat_at)));
    assert!(wpos(HOME).delta_f32(feet(&app, e)).length() < 0.1, "it did not run at them");
    // The store's `ai.morale.clear_m`: with nothing to keep clear it takes the way past them.
    let (app, e) = build(Some("0"));
    assert!(wpos(HOME).delta_f32(feet(&app, e)).x > 2.0);
}

#[test]
fn a_chased_actor_runs_on_after_give_up_s() {
    let mut app = yard("flee");
    app.world_mut().resource_mut::<AiFlightConfig>().give_up_s = 8.0;
    let e = npc(&mut app);
    let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(&mut app);
    hit(&mut app, e, player);
    // The player stays about 6 m behind.
    for _ in 0..60 * 16 {
        run(&mut app, e, 1);
        let to = at(&app, e);
        let mut m = app.world_mut().get_mut::<Mover>(player).unwrap();
        let d = m.loco.position.delta_f32(to);
        m.loco.position = m.loco.position.offset(d.normalize_or_zero() * (d.length() - 6.0).clamp(0.0, 0.1));
    }
    let f = app.world().get::<AiFlight>(e).unwrap();
    assert!(!f.over, "still at its heels: {f:?}");
    // Left alone, it is over at once: the last blow is long past.
    let _ = app.world_mut().despawn(player);
    run(&mut app, e, 60 * 6);
    assert!(app.world().get::<AiFlight>(e).unwrap().over);
}

#[test]
fn flee_m_is_live_and_the_switch_turns_flight_off() {
    let refuge = |id: &'static str, value: &'static str| {
        let mut app = yard("flee");
        set(&mut app, id, value);
        let e = npc(&mut app);
        let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
        step(&mut app);
        hit(&mut app, e, player);
        for _ in 0..30 {
            step(&mut app);
        }
        let w = app.world();
        w.get::<AiFlight>(e).map(|f| wpos(HOME).delta_f32(f.refuge().expect("a way")).length())
    };
    let (near, far) = (refuge("ai.morale.flee_m", "10").unwrap(), refuge("ai.morale.flee_m", "25").unwrap());
    println!("refuge {near:.1} m away with flee_m 10, {far:.1} m with 25");
    assert!(far > near + 5.0);
    assert!(!crate::flight::ENABLED.default_value(), "off in the game until the owner has seen it");
    assert!(refuge("ai.flight.enabled", "true").is_some());
    let mut app = yard("flee");
    app.insert_resource(AiFlightConfig::default());
    let e = npc(&mut app);
    let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(&mut app);
    hit(&mut app, e, player);
    step(&mut app);
    assert!(app.world().get::<AiFlight>(e).is_none() && flee_cries(&app) == 0);
}

#[test]
fn every_flight_tunable_reaches_the_config() {
    let mut app = yard("flee");
    let rows = [("ai.morale.replan_m", "7"), ("ai.morale.clear_m", "1.5"), ("ai.morale.nearer_m", "3"), ("ai.morale.rally_m", "8"), ("ai.morale.rally_s", "9"), ("ai.morale.give_up_s", "11"), ("ai.morale.hurry", "3")];
    for (id, v) in rows {
        set(&mut app, id, v);
    }
    let c = app.world().resource::<AiFlightConfig>();
    let got: BTreeMap<_, _> =
        [("ai.morale.replan_m", c.replan_m), ("ai.morale.clear_m", c.clear_m), ("ai.morale.nearer_m", c.nearer_m), ("ai.morale.rally_m", c.rally_m), ("ai.morale.rally_s", c.rally_s), ("ai.morale.give_up_s", c.give_up_s), ("ai.morale.hurry", c.hurry)]
            .into_iter()
            .collect();
    for (id, v) in rows {
        assert!((got[id] - v.parse::<f32>().unwrap()).abs() < 1e-6, "{id}: {got:?}");
    }
}

/// Path requests and replies nobody took.
fn asked(app: &App) -> usize {
    app.world().resource::<sf_nav_bevy::NavQueries>().published().count()
}

/// The ticks a search across the yard takes, and more: its reply is there by then.
fn long_enough(app: &mut App) {
    for _ in 0..60 {
        step(app);
    }
}

/// A person in flight the tick it asked for its way: the reply comes ticks later.
fn just_struck(app: &mut App) -> Entity {
    let e = npc(app);
    let player = target(app, HOME + Vec3::new(0.0, 0.0, 1.5));
    step(app);
    hit(app, e, player);
    step(app);
    assert!(app.world().get::<AiFlight>(e).is_some_and(AiFlight::waits_for_a_way), "it asked for a way");
    e
}

/// The search under way when a navmesh tile is replaced fails, which says nothing about the way.
#[test]
fn a_search_a_replaced_tile_broke_is_asked_again() {
    let row = ".".repeat(60);
    let mut app = app("flee", &vec![row.as_str(); 110]);
    let e = just_struck(&mut app);
    step(&mut app);
    assert!(app.world().get::<AiFlight>(e).unwrap().waits_for_a_way(), "still searching");
    let far = TileKey { ws: ws(), class: CLASS, region: 0, x: 0, z: 1 };
    assert!(app.world_mut().resource_mut::<NavMeshes>().0.remove_tile(&far));
    long_enough(&mut app);
    assert!(app.world().get::<AiFlight>(e).unwrap().refuge().is_some(), "{:?}", app.world().get::<AiFlight>(e));
}

#[test]
fn a_flight_whose_actor_despawns_or_sleeps_leaves_no_path_request() {
    let mut app = yard("flee");
    let e = just_struck(&mut app);
    let _ = app.world_mut().despawn(e);
    long_enough(&mut app);
    assert_eq!(asked(&app), 0, "despawned");

    let mut app = yard("flee");
    let e = just_struck(&mut app);
    app.world_mut().entity_mut(e).insert(Dormant);
    long_enough(&mut app);
    assert_eq!(asked(&app), 0, "asleep");
    // Awake again it runs on.
    app.world_mut().entity_mut(e).remove::<Dormant>();
    run(&mut app, e, 60);
    assert!(app.world().get::<AiFlight>(e).unwrap().refuge().is_some());
    assert!(wpos(HOME).delta_f32(at(&app, e)).length() > 2.0);
}

#[test]
fn a_flight_taken_off_or_switched_off_releases_the_fighter() {
    for switch in [false, true] {
        let mut app = yard("flee");
        let e = fighter(&mut app);
        let player = target(&mut app, HOME + Vec3::new(0.0, 0.0, 1.5));
        step(&mut app);
        hit(&mut app, e, player);
        run_fighter(&mut app, e, 60, |_| {});
        assert!(app.world().get::<NpcSteer>(e).is_some() && app.world().get::<AiPin>(e).is_some(), "on the run");
        if switch {
            app.world_mut().resource_mut::<AiFlightConfig>().enabled = false;
            step(&mut app);
            assert!(app.world().get::<AiFlight>(e).unwrap().over);
        } else {
            // A corpse: the host takes the body's action components with it.
            app.world_mut().entity_mut(e).remove::<(ActionBody, AiFlight)>();
        }
        let w = app.world();
        assert!(w.get::<AiPin>(e).is_none() && w.get::<AiEngaged>(e).is_none(), "switch {switch}");
        assert!(w.get::<NpcEngage>(e).is_none() && w.get::<NpcSteer>(e).is_none() && w.get::<NpcLook>(e).is_none());
        assert!(w.get::<AiCombat>(e).is_none());
        assert_eq!(asked(&app), 0);
    }
}
