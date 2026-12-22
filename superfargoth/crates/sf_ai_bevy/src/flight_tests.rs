//! `AI37`'s first piece, headless tests for [`crate::flight`]: a struck timid actor runs to a place far from who struck
//! it, cries once and never fights; it stops, looks back and is sent home once the threat is far and unseen, or after
//! `ai.morale.give_up_s`; the store's `ai.morale.flee_m` and `ai.flight.enabled` change it.

use std::collections::BTreeMap;

use bevy_app::{App, FixedFirst};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_ai::{Concern, ConcernRelation, HostileReason, Pin, RelationOf, TemperamentId};
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;
use sf_nav::{AgentClassId, GridBackend, GridCell, GridConfig, PolyFlags, QueryFilter};
use sf_nav_bevy::{NavCorridor, NavMeshes, NavPlugin, NavQueryPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::WorldspaceId;

use crate::barks::{BarkCue, FLEE};
use crate::sight_tests::{PLAYER, Walls, app as sight_app, mover, step as fixed_update, target, wpos};
use crate::{
    AiActor, AiAwareness, AiCombat, AiConcernPlugin, AiConcernRules, AiDamaged, AiFlight, AiFlightConfig, AiHostilities, AiObserver, AiPin,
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

/// A floor of `rows` (`.` walkable, one meter a cell), everyone of the temperament `name`.
fn app(name: &str, rows: &[&str]) -> App {
    let mut backend = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 64 }).unwrap();
    backend.insert_rows(&ws(), CLASS, 0.5, rows, |c| (c == '.').then_some(GridCell::new(0.0, sf_nav::AreaId(1), PolyFlags::WALK))).unwrap();
    let mut app = sight_app(60.0);
    app.add_plugins((TunablesPlugin, NavPlugin, NavQueryPlugin, AiConcernPlugin::<Walls>::default()))
        .insert_resource(NavMeshes(Box::new(backend)));
    app.update();
    let id = app.world().resource::<AiConcernRules>().0.temperaments().id(name).expect("shipped temperament");
    app.insert_resource(AiRelations(Box::new(Everyone(id))));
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
    assert_eq!(refuge("ai.flight.enabled", "false"), None);
}

#[test]
fn every_flight_tunable_reaches_the_config() {
    let mut app = yard("flee");
    let rows = [("ai.morale.replan_m", "7"), ("ai.morale.rally_m", "8"), ("ai.morale.rally_s", "9"), ("ai.morale.give_up_s", "11"), ("ai.morale.hurry", "3")];
    for (id, v) in rows {
        set(&mut app, id, v);
    }
    let c = app.world().resource::<AiFlightConfig>();
    let got: BTreeMap<_, _> =
        [("ai.morale.replan_m", c.replan_m), ("ai.morale.rally_m", c.rally_m), ("ai.morale.rally_s", c.rally_s), ("ai.morale.give_up_s", c.give_up_s), ("ai.morale.hurry", c.hurry)]
            .into_iter()
            .collect();
    for (id, v) in rows {
        assert!((got[id] - v.parse::<f32>().unwrap()).abs() < 1e-6, "{id}: {got:?}");
    }
}
