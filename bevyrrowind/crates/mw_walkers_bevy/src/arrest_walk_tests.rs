//! BG-624: a guard comes for a wanted player, over the real walk, sight and chase (`sf_crime_bevy::pursuit`) in the search
//! tests' room ([`super::search_tests`]). The player is an obstacle to avoid, as in the game.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_ai::{AwarenessBand, DirectiveStack, GameTime};
use sf_ai_bevy::body::AiHurry;
use sf_ai_bevy::{AiAwareness, AiCombatConfig, AiDirectives, AiHostilities, Perceivable};
use sf_controller_bevy::{AvoidObstacle, Mover, MoverParams};
use sf_coords::WorldPos;
use sf_crime_bevy::pursuit::{pursue, seek_wanted};
use sf_crime_bevy::sf_crime::{JurisdictionId, PlaceView};
use sf_crime_bevy::{
    ArrestEvent, ArrestRequest, CrimeArrestSettings, CrimeArrests, CrimeJurisdictions, CrimeLaw, CrimePlayer, CrimePursuitSettings,
    CrimePursuits, CrimeView, LawCommand, LawEffect, LawEnforcer, advance_arrests,
};
use sf_ids::{ActorKey, PlayerId, PlayerKey};
use sf_records::RecordId;

use super::drive_tests::{home, nav_ws, wrap};
use super::search_tests::{HZ, TARGET, app as room, clear, planar, raise, spawn_stationary_at};
use crate::directive_drive::DirectiveDrive;
use crate::reaction::{Phase, Reaction};

const GUARD: ActorKey = ActorKey(2);

/// What a guard did from the first moment within reach (2 m).
#[derive(Default, Debug)]
struct Came {
    /// Ticks until he was in reach, and until the arrest opened.
    reached: Option<usize>,
    opened: Option<usize>,
    /// The way he walked in reach after half a second to stop, m, and how far round the player he went, rad.
    moved: f32,
    round: f32,
    /// How far off the player he looks when the arrest opens, rad.
    off: f32,
}

struct Scene {
    app: App,
    guard: Entity,
    player: Entity,
}

#[derive(Resource, Default)]
struct Opened(bool);

/// A guard on post, `yaw`, and a player `from` him whom his law wants for `bounty`.
fn scene(from: Vec3, yaw: f32, bounty: i32) -> Scene {
    let mut app = room(false);
    let law = JurisdictionId(RecordId::new("made-up law"));
    app.init_resource::<AiDirectives>().init_resource::<AiHostilities>().init_resource::<AiCombatConfig>();
    app.init_resource::<CrimePursuits>().init_resource::<CrimePursuitSettings>().init_resource::<CrimeArrestSettings>();
    app.init_resource::<CrimeArrests>().init_resource::<CrimeJurisdictions>().init_resource::<CrimeLaw>();
    app.init_resource::<sf_interaction_bevy::InteractionTick>().init_resource::<Opened>();
    app.add_message::<ArrestRequest>().add_message::<ArrestEvent>().add_message::<LawEffect>().add_message::<LawCommand>();
    let feet = home().offset(from);
    let mut view = CrimeView::default();
    view.players.push(CrimePlayer {
        id: PlayerId::HOST,
        key: PlayerKey(1),
        handle: sf_script::Handle(0),
        place: PlaceView { worldspace: Some(nav_ws()), pos: feet },
        exterior: feet,
    });
    view.bounties.insert((PlayerId::HOST, law.clone()), bounty);
    app.insert_resource(view);
    app.add_systems(
        FixedUpdate,
        (
            |mut t: ResMut<sf_interaction_bevy::InteractionTick>| t.0.0 += 1,
            advance_arrests,
            |mut e: MessageReader<ArrestEvent>, mut o: ResMut<Opened>| o.0 |= e.read().any(|e| matches!(e, ArrestEvent::Opened(_))),
            seek_wanted,
            pursue,
        )
            .chain(),
    );
    let guard = spawn_stationary_at(&mut app, home(), yaw, GUARD.0);
    app.world_mut().entity_mut(guard).insert((LawEnforcer(law), DirectiveDrive::default()));
    app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(GUARD, GameTime::default()));
    let params = MoverParams::default();
    let player = app
        .world_mut()
        .spawn((
            Mover::new(feet, 0.0, params, WorldPos::ORIGIN),
            Perceivable { target: TARGET, chest_m: 1.2, head_m: 1.6 },
            AvoidObstacle { position: feet, velocity: Vec3::ZERO, radius: params.radius },
        ))
        .id();
    Scene { app, guard, player }
}

impl Scene {
    fn feet(&self, who: Entity) -> WorldPos {
        self.app.world().get::<Mover>(who).unwrap().loco.position
    }

    /// One tick, the player walking at `v`.
    fn tick(&mut self, v: Vec3) {
        let to = self.feet(self.player).offset(v / 60.0);
        let w = self.app.world_mut();
        w.get_mut::<Mover>(self.player).unwrap().loco.position = to;
        *w.get_mut::<AvoidObstacle>(self.player).unwrap() =
            AvoidObstacle { position: to, velocity: v, radius: MoverParams::default().radius };
        w.resource_mut::<CrimeView>().players[0].place.pos = to;
        self.app.update();
    }

    /// Until the arrest opens, `secs` at most.
    fn comes(&mut self, v: Vec3, secs: usize) -> Came {
        let mut c = Came::default();
        let mut last = None;
        for t in 0..secs * HZ {
            self.tick(v);
            let (g, p) = (self.feet(self.guard), self.feet(self.player));
            let way = p.delta_f32(g);
            if planar(g, p) <= 2.0 {
                c.reached.get_or_insert(t);
            }
            if let Some((at, bearing)) = last.filter(|_| c.reached.is_some_and(|r| t > r + HZ / 2)) {
                c.moved += planar(g, at);
                c.round += wrap(way.x.atan2(way.z) - bearing).abs();
            }
            last = Some((g, way.x.atan2(way.z)));
            if self.app.world().resource::<Opened>().0 {
                c.opened = Some(t);
                c.off = wrap((-way.x).atan2(-way.z) - self.app.world().get::<Mover>(self.guard).unwrap().loco.motion.yaw).abs();
                break;
            }
        }
        println!("{c:?}");
        c
    }
}

fn after(c: &Came) -> usize {
    c.opened.expect("no arrest") - c.reached.expect("never in reach")
}

#[test]
fn a_guard_beside_the_player_speaks_at_once() {
    let c = scene(Vec3::Z * 1.5, 0.0, 60).comes(Vec3::ZERO, 10);
    assert!(c.opened.is_some_and(|t| t <= HZ + HZ / 4), "{c:?}");
}

#[test]
fn a_guard_runs_up_stops_and_speaks_also_to_a_player_who_walks() {
    for v in [Vec3::ZERO, Vec3::X * 0.8] {
        let c = scene(Vec3::Z * 10.0, 0.0, 60).comes(v, 20);
        assert!(after(&c) <= HZ / 2 && c.off < 0.8, "{v}: {c:?}");
    }
}

/// The step of a warning (a game's ladder may have one): he stands before the player for its 8 s and does not circle; a
/// player who walks off is followed, and he stops again.
#[test]
fn a_guard_who_warns_stands_before_the_player_and_follows_one_who_walks_off() {
    let mut s = scene(Vec3::Z * 10.0, 0.0, 3);
    let c = s.comes(Vec3::ZERO, 30);
    assert!(after(&c) > 7 * HZ && c.moved < 0.3 && c.round < 0.2 && c.off < 0.8, "{c:?}");

    let mut s = scene(Vec3::Z * 6.0, 0.0, 3);
    while planar(s.feet(s.guard), s.feet(s.player)) > 2.0 {
        s.tick(Vec3::ZERO);
    }
    for _ in 0..4 * HZ {
        s.tick(Vec3::X * 1.5);
    }
    let left = planar(s.feet(s.guard), s.feet(s.player));
    let c = s.comes(Vec3::ZERO, 20);
    assert!(left < 4.0 && c.opened.is_some() && c.moved < 0.3, "{left} m behind; {c:?}");
}

/// Back from a search on the way to his post, he sees the player: he comes at once, not after the way to the post.
#[test]
fn a_guard_on_his_way_back_from_a_search_comes_too_and_ends_on_his_post() {
    let mut s = scene(Vec3::new(6.0, 0.0, 9.0), 0.5, 0);
    s.tick(Vec3::ZERO);
    let phase = |s: &Scene| s.app.world().get::<Reaction>(s.guard).unwrap().phase();
    s.app.world_mut().entity_mut(s.player).remove::<Perceivable>();
    raise(&mut s.app, s.guard, AwarenessBand::Searching);
    assert!((0..20 * HZ).any(|_| { s.tick(Vec3::ZERO); planar(s.feet(s.guard), home()) > 4.0 }), "never went to look");
    clear(&mut s.app, s.guard);
    s.tick(Vec3::ZERO);
    assert_eq!(phase(&s), Phase::Return);
    let from = planar(s.feet(s.guard), home());
    let law = s.app.world().get::<LawEnforcer>(s.guard).unwrap().0.clone();
    s.app.world_mut().resource_mut::<CrimeView>().bounties.insert((PlayerId::HOST, law.clone()), 60);
    raise(&mut s.app, s.guard, AwarenessBand::Alerted);
    s.app.world_mut().entity_mut(s.player).insert(Perceivable { target: TARGET, chest_m: 1.2, head_m: 1.6 });
    let mut nearest = from;
    assert!((0..15 * HZ).any(|_| {
        s.tick(Vec3::ZERO);
        nearest = nearest.min(planar(s.feet(s.guard), home()));
        s.app.world().resource::<Opened>().0
    }), "no arrest");
    assert!(nearest > from - 1.5, "he went {} m back first", from - nearest);

    // Paid: he is on his post in the end, at his own pace.
    s.app.world_mut().resource_mut::<CrimeView>().bounties.insert((PlayerId::HOST, law), 0);
    s.app.world_mut().entity_mut(s.player).remove::<Perceivable>();
    clear(&mut s.app, s.guard);
    assert!((0..40 * HZ).any(|_| { s.tick(Vec3::ZERO); phase(&s) == Phase::Routine && planar(s.feet(s.guard), home()) < 0.5 }), "left his post");
    assert!(!s.app.world().entity(s.guard).contains::<AiHurry>() && s.app.world().get::<AiAwareness>(s.guard).is_some());
}
