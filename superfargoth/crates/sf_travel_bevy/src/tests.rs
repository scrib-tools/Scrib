//! The executor alone: the fade's two messages are written by the test (no streamed world), so what is checked is the
//! order and count of what goes out. The real fade is in the game's purchase test.

use bevy_ecs::system::SystemState;
use sf_coords::WorldPos;
use sf_ids::GameInstant;
use sf_travel::{Passenger, Pose, RideState, StopKey, TravelCost};
use sf_world::WorldspaceId;

use super::*;

fn plan() -> TravelPlan {
    let at = Location::new(WorldspaceId::new("made_up_place"), WorldPos::ORIGIN);
    let event = |kind| TravelEvent { tick: 1, player: PlayerId::HOST, ride: RideId(7), kind };
    let cost = TravelCost { gold: 12, game_ms: 5000, ..TravelCost::default() };
    TravelPlan {
        ride: RideState::board(
            RideId(7),
            sf_records::RecordId::new("balloons"),
            (StopKey::new("a"), StopKey::new("b")),
            GameInstant::default(),
            &cost,
            10.0,
            vec![Passenger::Player(PlayerId::HOST)],
        ),
        effects: vec![
            TravelEffect::Pay { amount: 12 },
            TravelEffect::FadeOut { secs: 1.0 },
            TravelEffect::Teleport { to: Pose { at, yaw: 0.0 }, with_followers: true, followers: vec![], ring_m: 1.0 },
            TravelEffect::SkipClock { ms: 5000 },
            TravelEffect::FadeIn { secs: 1.0 },
            TravelEffect::Event(event(TravelEventKind::Arrived)),
        ],
        departed: event(TravelEventKind::Departed),
    }
}

fn app() -> (App, Traveler) {
    let mut app = App::new();
    app.add_message::<StartTravel>().init_resource::<FadeTransition>().add_plugins(SfTravelPlugin);
    let entity = app.world_mut().spawn_empty().id();
    (app, Traveler { entity, offset: Vec3::Y })
}

fn start(app: &mut App, t: Traveler) -> Result<(), StartError> {
    start_plan(app, t, plan())
}

fn start_plan(app: &mut App, t: Traveler, plan: TravelPlan) -> Result<(), StartError> {
    let mut state = SystemState::<TripStarter>::new(app.world_mut());
    state.get_mut(app.world_mut()).unwrap().start(plan, t)
}

fn told(app: &mut App) -> Vec<TripMsg> {
    app.world_mut().resource_mut::<Messages<TripMsg>>().drain().collect()
}

#[test]
fn a_trip_pays_once_on_departure_skips_the_clock_on_landing_and_ends() {
    let (mut app, t) = app();
    start(&mut app, t).unwrap();
    assert_eq!(start(&mut app, t), Err(StartError::AlreadyTravelling));
    app.update();
    assert!(told(&mut app).is_empty(), "nothing is paid before the move starts");
    assert!(!app.world().resource::<ActiveTrips>().travelling(PlayerId::HOST));
    let to = app.world().resource::<ActiveTrips>().get(PlayerId::HOST).unwrap().to.clone();
    assert_eq!(to.pos, WorldPos::ORIGIN.offset(Vec3::Y), "the landing, raised by the traveler's offset");
    app.world_mut().write_message(TravelArrived { traveler: t.entity, to, rotation: Quat::IDENTITY, reload: false });
    app.update();
    let effect = |effect| TripMsg::Effect { player: PlayerId::HOST, ride: RideId(7), effect };
    assert_eq!(
        told(&mut app),
        [TripMsg::Departed(plan().departed), effect(TravelEffect::Pay { amount: 12 }), effect(TravelEffect::SkipClock { ms: 5000 })]
    );
    assert!(app.world().resource::<ActiveTrips>().travelling(PlayerId::HOST));
    app.update();
    assert!(matches!(told(&mut app)[..], [TripMsg::Arrived(_)]));
    assert!(app.world().resource::<ActiveTrips>().is_empty());
}

#[test]
fn a_move_that_never_starts_is_cancelled_unpaid() {
    let (mut app, t) = app();
    start(&mut app, t).unwrap();
    assert_eq!(app.world().resource::<FadeTransition>().next_timing(), Some((1.0, 1.0)));
    for _ in 0..=REQUEST_FRAMES {
        app.update();
    }
    assert_eq!(told(&mut app), [TripMsg::Cancelled { player: PlayerId::HOST, ride: RideId(7) }]);
    assert!(app.world().resource::<ActiveTrips>().is_empty());
    assert_eq!(app.world().resource::<FadeTransition>().next_timing(), None, "the next door fades at its own pace");
}

#[test]
fn a_load_drops_the_trip() {
    let (mut app, t) = app();
    start(&mut app, t).unwrap();
    app.world_mut().write_message(StartBlackout);
    app.update();
    assert!(app.world().resource::<ActiveTrips>().is_empty());
    assert!(told(&mut app).is_empty());
}

#[test]
fn the_followers_come_along_when_the_plan_says_so() {
    for party in [true, false] {
        let (mut app, t) = app();
        let mut plan = plan();
        let Some(TravelEffect::Teleport { with_followers, .. }) = plan.effects.get_mut(2) else { panic!() };
        *with_followers = party;
        start_plan(&mut app, t, plan).unwrap();
        let moves: Vec<StartTravel> = app.world_mut().resource_mut::<Messages<StartTravel>>().drain().collect();
        assert_eq!(moves.iter().map(|m| m.party).collect::<Vec<_>>(), [party]);
    }
}
