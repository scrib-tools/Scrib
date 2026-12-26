//! Headless: whom an enforcer looks for ([`crate::pursuit::seek_wanted`]), and a chase over a load ([`crate::pursuit::pursue`]).

use bevy_app::{App, FixedUpdate};
use sf_ai::{
    AwarenessBand, AwarenessConfig, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, ModernPolicy,
    PerceptClock, PerceptTarget, Stimulus,
};
use sf_ai_bevy::{
    AiActor, AiAwareness, AiCombatConfig, AiConcernFeeds, AiConcernRules, AiDirectives, AiFleeRequest, AiFlightConfig, AiHostilities,
    AiPerceptClock, AiPerceptionSettings, AiRelations, AiSeeks,
};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_crime::CrimeEffect;
use sf_ids::{ActorKey, PlayerKey};
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::{Location, WorldspaceId};

use super::*;
use crate::tests_arrest::{GUARD, P, app, jur};

const WANTED: PerceptTarget = PerceptTarget::Player(PlayerKey(1));

fn sought(app: &mut App, guard: Entity) -> Vec<PerceptTarget> {
    app.world_mut().run_schedule(FixedUpdate);
    app.world().get::<AiSeeks>(guard).map_or_else(Vec::new, |s| s.0.clone())
}

#[test]
fn only_the_law_that_wants_a_player_looks_for_it_and_only_while_it_does() {
    let mut app = app(0, 0);
    let mut guard = |key, law| app.world_mut().spawn((AiActor(ActorKey(key)), LawEnforcer(jur(law)))).id();
    let (here, elsewhere) = (guard(7, "a"), guard(8, "b"));
    let quarry = PerceptTarget::Actor(ActorKey(50));
    app.world_mut().entity_mut(elsewhere).insert(AiSeeks(vec![quarry]));
    assert!(sought(&mut app, here).is_empty(), "nobody is wanted");

    app.world_mut().resource_mut::<CrimeView>().bounties.insert((P, jur("a")), 60);
    assert_eq!(sought(&mut app, here), [WANTED]);
    assert_eq!(sought(&mut app, elsewhere), [quarry], "another law, and its own quarry kept");

    app.world_mut().write_message(SetTunable::new("crime.witness.enabled", "false", SetBy::Console));
    app.update();
    assert!(sought(&mut app, here).is_empty(), "switched off");
    app.world_mut().write_message(SetTunable::new("crime.witness.enabled", "true", SetBy::Console));
    app.update();
    assert_eq!(sought(&mut app, here), [WANTED]);

    app.world_mut().insert_resource(AiPerceptionSettings::default());
    app.world_mut().resource_mut::<AiPerceptionSettings>().awareness.sought_alertness = 1.0;
    assert!(sought(&mut app, here).is_empty(), "no faster than a stranger: no mark, which would be a concern");
    assert_eq!(sought(&mut app, elsewhere), [quarry], "others' marks stay");
    app.world_mut().resource_mut::<AiPerceptionSettings>().awareness.sought_alertness = 2.0;
    assert_eq!(sought(&mut app, here), [WANTED]);

    app.world_mut().resource_mut::<CrimeView>().bounties.insert((P, jur("a")), 0);
    assert!(sought(&mut app, here).is_empty(), "paid");
    assert_eq!(sought(&mut app, elsewhere), [quarry]);
}

/// A guard of law `a` at 20 m from a player that law wants, on the stack `saved` or an empty one; `sees`: it is Alerted.
#[allow(clippy::default_trait_access)] // `MoverParams` is not a dependency
fn watch(saved: Option<DirectiveStack>, sees: bool) -> App {
    let mut app = app(60, 0);
    app.init_resource::<AiDirectives>().init_resource::<AiHostilities>().init_resource::<AiPerceptClock>().init_resource::<AiCombatConfig>();
    app.init_resource::<AiFlightConfig>().init_resource::<AiConcernFeeds>().init_resource::<AiConcernRules>().init_resource::<AiRelations>();
    app.add_message::<AiFleeRequest>();
    app.world_mut().resource_mut::<CrimeView>().players[0].place.worldspace = Some(WorldspaceId::new("hall"));
    app.world_mut().resource_mut::<AiDirectives>().insert(saved.unwrap_or_else(|| DirectiveStack::new(GUARD, GameTime::default())));
    let mut meter = AiAwareness::default();
    if sees {
        let sight = Stimulus::Sight { target: WANTED, gain: 1.0, pos: WorldPos::ORIGIN, velocity: glam::Vec3::ZERO, concerned: true };
        meter.0.apply(&AwarenessConfig::default(), &sight, PerceptClock::new(0, 0.5));
        assert_eq!(meter.0.band(WANTED), AwarenessBand::Alerted);
    }
    let at = WorldPos::ORIGIN.offset(glam::Vec3::new(20.0, 0.0, 0.0));
    app.world_mut().spawn((AiActor(GUARD), LawEnforcer(jur("a")), Mover::new(at, 0.0, Default::default(), WorldPos::ORIGIN), meter));
    app
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn stack(app: &App) -> &DirectiveStack {
    app.world().resource::<AiDirectives>().get(GUARD).expect("a stack")
}

/// The guard's directives of the origin `of`.
fn of(app: &App, of: &str) -> Vec<DirectiveId> {
    let of = Some(RecordId::new(of));
    stack(app).iter().filter(|d| d.spec.origin == of).map(|d| d.id).collect()
}

#[test]
fn a_chase_saved_on_the_way_leaves_the_guard_after_a_load_and_a_running_one_stays() {
    let mut old = watch(None, true);
    let noise = DirectiveKind::Investigate(Location::new(WorldspaceId::new("hall"), WorldPos::ORIGIN));
    let clock = stack(&old).clock();
    old.world_mut().resource_mut::<AiDirectives>().get_mut(GUARD).expect("a stack").push(
        DirectiveSpec::new(noise, DirectiveSource::Reaction).origin("noise"),
        clock,
        &ModernPolicy,
        &mut Vec::new(),
    );
    run(&mut old, 1);
    let chase = of(&old, pursuit::ORIGIN);
    assert_eq!(chase.len(), 1, "on its way");
    run(&mut old, 10);
    assert_eq!(of(&old, pursuit::ORIGIN), chase, "the same walk all along");
    let (saved, law) = (stack(&old).clone(), crime_save(old.world()).unwrap_or_default());

    // The player is gone from its sight: nothing starts a new chase.
    let mut app = watch(Some(saved.clone()), false);
    crime_load(app.world_mut(), law.clone());
    run(&mut app, 1);
    assert!(of(&app, pursuit::ORIGIN).is_empty(), "free");
    assert_eq!(of(&app, "noise").len(), 1, "what others gave it stays");
    assert_eq!(app.world().resource::<CrimePursuits>().chasing(GUARD), None);

    // Still in its sight: one chase, its own.
    let mut app = watch(Some(saved), true);
    crime_load(app.world_mut(), law.clone());
    run(&mut app, 1);
    let fresh = of(&app, pursuit::ORIGIN);
    assert!(fresh.len() == 1 && fresh != chase, "{fresh:?} after {chase:?}");
    run(&mut app, 10);
    assert_eq!(of(&app, pursuit::ORIGIN), fresh, "and it goes on");

    // Loaded over a running game: its chase is not the save's.
    let empty = DirectiveStack::new(GUARD, GameTime::default());
    old.world_mut().resource_mut::<AiDirectives>().insert(empty);
    crime_load(old.world_mut(), law);
    assert_eq!(old.world().resource::<CrimePursuits>().chasing(GUARD), None);
    run(&mut old, 1);
    assert_eq!(of(&old, pursuit::ORIGIN).len(), 1);
}

/// BG-624: in reach the guard stops before the player and speaks once it faces them; how far they may step back and how
/// well it must face them follow the tunables.
#[test]
fn a_guard_in_reach_stands_before_the_player_and_speaks_once_it_faces_them() {
    let mut app = watch(None, true);
    let guard = app.world_mut().query_filtered::<Entity, With<LawEnforcer>>().single(app.world()).expect("the guard");
    let put = |app: &mut App, x: f32| {
        app.world_mut().get_mut::<Mover>(guard).expect("its mover").loco.position = WorldPos::ORIGIN.offset(glam::Vec3::X * x);
        run(app, 1);
        app.world().get::<sf_ai_bevy::body::AiStandBefore>(guard).map(|s| s.0)
    };
    let talks = |app: &App| app.world().resource::<CrimeArrests>().session(P).is_some();
    assert_eq!(put(&mut app, 2.5), None, "out of reach: it walks");
    assert_eq!(put(&mut app, 1.5), Some(WorldPos::ORIGIN));
    assert!(put(&mut app, 2.5).is_some() && !talks(&app), "a step back is not a way off; it looks past the player");
    app.world_mut().write_message(SetTunable::new("crime.pursuit.slack_m", "0", SetBy::Console));
    app.update();
    assert_eq!(put(&mut app, 2.5), None, "no slack: it follows");
    assert!(put(&mut app, 1.5).is_some());
    app.world_mut().write_message(SetTunable::new("crime.pursuit.face_deg", "180", SetBy::Console));
    app.update();
    run(&mut app, 2);
    assert!(talks(&app), "any way it looks will do");
}

/// BG-484: a guard who fights for the law when the game is saved calms at a pardon after the load, too; who fought in the
/// game that was left is not taken for one who does in the loaded one.
#[test]
fn a_pardon_after_a_load_ends_the_fight_the_law_had_begun() {
    let pardon = || LawEffect(CrimeEffect::Pardon(sf_crime::Pardon { player: P, jurisdiction: jur("a"), through: sf_crime::CrimeId(0), tick: 0 }));
    let fighting = |app: &App| app.world().resource::<AiHostilities>().hostile(GUARD, WANTED);
    let mut old = watch(None, false);
    old.world_mut().write_message(LawEffect(CrimeEffect::GuardFights { guard: GUARD, player: P }));
    run(&mut old, 1);
    assert!(fighting(&old));
    let law = crime_save(old.world()).expect("a fight for the law is saved");
    let fights = old.world().resource::<AiHostilities>().clone();

    // The law's section alone, then the fight itself, which the AI's section holds.
    let mut app = watch(None, false);
    crime_load(app.world_mut(), law);
    app.insert_resource(fights);
    run(&mut app, 1);
    assert!(fighting(&app), "it goes on after the load");
    app.world_mut().resource_mut::<CrimeView>().bounties.clear();
    app.world_mut().write_message(pardon());
    run(&mut app, 1);
    assert!(!fighting(&app), "paid");

    crime_load(old.world_mut(), sf_crime::CrimeSave::default());
    assert!(!old.world().resource::<CrimePursuits>().fights(GUARD, P), "the last game's");
}
