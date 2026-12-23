//! The door party on the crossing scene ([`crate::link_cross`]'s tests: a real `Streaming` over an exterior and an
//! interior, bodies as `attach` leaves them), through the real fade: the player's body, the travel and the stacks are
//! real, the walk itself is `follow_tests.rs`'.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use bevy_app::{Last, Update};
use bevy_math::{DVec3, Quat, Vec3};
use mw_ai::MorrowindPolicy;
use sf_ai::{CombatConfig, DirectiveKind, DirectiveSource, DirectiveSpec, GameTime, HostileReason, PerceptClock};
use sf_ai_bevy::AiBodilessStats;
use sf_controller::Locomotion;
use sf_controller_bevy::MoverParams;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::{PlacementOverlay, WorldspaceId};
use sf_world_bevy::{StreamingSystems, WorldspaceRegistry, to_grid};

use super::*;
use crate::link_cross::tests::{HOME_X, ID, Scene, arrive, inside, out_at, outside, scene_with, settle_steady};
use crate::poses::persist_actor_poses;

const FAR: PlacementId = PlacementId(60);
const HOUSEBOUND: PlacementId = PlacementId(61);
const FOE: PlacementId = PlacementId(62);
const GUIDE: PlacementId = PlacementId(63);
const FRIEND: PlacementId = PlacementId(64);
const BYSTANDER: PlacementId = PlacementId(65);

fn player() -> ActorKey {
    ActorKey::player(HOST_KEY)
}

/// Every overlay a save would have held, one a frame since the arrival.
#[derive(Resource, Default)]
struct Saves(Vec<PlacementOverlay>);

fn save(world: &World) -> PlacementOverlay {
    let mut copy = world.resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner).clone();
    persist_actor_poses(world, &mut copy);
    copy
}

/// The scene with the player beside [`ID`], who follows them, and the followers' systems.
fn party(interior_active: bool, more: &[(PlacementId, f64)]) -> Scene {
    let mut s = scene_with(interior_active, more);
    let app = &mut s.app;
    app.init_resource::<AiDirectives>().init_resource::<AiHostilities>().init_resource::<Saves>();
    app.world_mut().resource_mut::<FadeTransition>().fade_secs = 0.02;
    add(app);
    let body = ActionBody::new(Locomotion::new(out_at(HOME_X + 2.0), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let walker = app.world_mut().spawn((PlayerBody, body)).id();
    let gameplay = s.outside[1];
    // The player's body and its gameplay anchor go where the travel puts them (`mw_player_bevy::arrive`).
    let go = move |mut arrived: MessageReader<TravelArrived>,
                   mut bodies: Query<&mut ActionBody>,
                   registry: Res<WorldspaceRegistry>,
                   mut commands: Commands| {
        for t in arrived.read() {
            let feet = t.to.pos.offset(Vec3::NEG_Y * ARRIVAL_EYE_M);
            bodies.get_mut(walker).unwrap().teleport(feet, 0.0);
            let root = registry.get(&t.to.worldspace).expect("made by the travel").root;
            commands.entity(gameplay).insert((ChildOf(root), to_grid(feet)));
        }
    };
    app.add_systems(Update, go.after(StreamingSystems::Transition));
    app.add_systems(Last, |world: &mut World, mut on: Local<bool>, mut cursor: Local<MessageCursor<TravelArrived>>| {
        *on |= cursor.read(world.resource::<Messages<TravelArrived>>()).count() > 0;
        if *on {
            let copy = save(world);
            world.resource_mut::<Saves>().0.push(copy);
        }
    });
    order(&mut s, ID, DirectiveKind::Follow(player()));
    s
}

/// A script's order for `id`.
fn order(s: &mut Scene, id: PlacementId, kind: DirectiveKind) {
    let key = ActorKey(id.0);
    let mut stack = DirectiveStack::new(key, GameTime::default());
    stack.push(DirectiveSpec::new(kind, DirectiveSource::Script), GameTime::default(), &MorrowindPolicy, &mut Vec::new());
    s.app.world_mut().resource_mut::<AiDirectives>().insert(stack);
}

fn travel(s: &mut Scene, to: Location, party: bool, reload: bool) {
    let to = Location::new(to.worldspace, to.pos.offset(Vec3::Y * ARRIVAL_EYE_M));
    let traveler = s.outside[0];
    s.app.world_mut().write_message(StartTravel { traveler, to, rotation: Quat::IDENTITY, reload, party });
    for _ in 0..20_000 {
        s.app.update();
        let world = s.app.world();
        if world.resource::<FadeTransition>().is_active() || !world.resource::<DoorParty>().coming.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            settle_steady(&mut s.app);
            return;
        }
    }
    panic!("the travel never ended: {:?}", s.app.world().resource::<DoorParty>());
}

/// The worldspaces `id` has a body in.
fn places(s: &mut Scene, id: PlacementId) -> Vec<WorldspaceId> {
    let world = s.app.world_mut();
    let mut bodies = world.query::<(&CharacterPlacement, &ActorSpace)>();
    bodies.iter(world).filter(|(p, _)| p.0 == id).map(|(_, space)| space.0.clone()).collect()
}

fn feet(s: &mut Scene, id: PlacementId) -> WorldPos {
    let world = s.app.world_mut();
    let mut bodies = world.query::<(&CharacterPlacement, &Mover)>();
    bodies.iter(world).find(|(p, _)| p.0 == id).expect("a body").1.loco.position
}

fn kept_at(overlay: &PlacementOverlay, id: PlacementId) -> Option<WorldspaceId> {
    overlay.placed(id).map(|(ws, _)| ws.clone())
}

fn follows_player(s: &Scene, id: PlacementId) -> bool {
    s.app.world().resource::<AiDirectives>().get(ActorKey(id.0)).and_then(leader_of) == Some(player())
}

/// Around the landing, a step off or two, and awake: tier 0 does not hold it.
fn beside_the_landing(s: &mut Scene, id: PlacementId, landing: &Location) {
    let gap = feet(s, id).delta_f32(landing.pos).length();
    assert!((0.5..=2.5 * FOLLOW_DOOR_STEP_M.default_value()).contains(&gap), "{gap} m from the landing");
    assert!(!s.app.world().resource::<AiLogical>().contains(ActorKey(id.0)), "tier 0 does not hold it");
}

fn home() -> Location {
    Location::new(outside(), out_at(HOME_X))
}

#[test]
fn a_follower_comes_in_through_the_door_as_one_body_and_goes_out_again() {
    for interior_active in [false, true] {
        let mut s = party(interior_active, &[]);
        assert_eq!(places(&mut s, ID), [outside()]);
        travel(&mut s, arrive(), true, false);
        assert_eq!(places(&mut s, ID), [inside()], "one body, inside (loaded before: {interior_active})");
        beside_the_landing(&mut s, ID, &arrive());
        assert!(follows_player(&s, ID));
        // Whenever the arrival's autosave was written, it holds the follower inside.
        let saves = std::mem::take(&mut s.app.world_mut().resource_mut::<Saves>().0);
        assert!(!saves.is_empty());
        for (frame, saved) in saves.iter().enumerate() {
            assert_eq!(kept_at(saved, ID), Some(inside()), "the save of frame {frame}");
        }

        travel(&mut s, home(), true, false);
        assert_eq!(places(&mut s, ID), [outside()], "one body, outside again");
        let gap = feet(&mut s, ID).delta_f32(home().pos).length();
        assert!(gap < 0.01, "no navmesh out there: the landing itself, {gap} m off");
        assert!(follows_player(&s, ID));
        assert_eq!(s.app.world().resource::<AiBodilessStats>().spawned, 0, "never through the unseen spawn");
    }
}

#[test]
fn who_stays_and_who_comes() {
    let more = [
        (FAR, HOME_X + 2.0 - 11.6),
        (HOUSEBOUND, HOME_X - 1.0),
        (FOE, HOME_X - 2.0),
        (GUIDE, HOME_X - 3.0),
        (FRIEND, HOME_X - 4.0),
        (BYSTANDER, HOME_X - 5.0),
    ];
    let mut s = party(false, &more);
    for id in [FAR, HOUSEBOUND, FOE] {
        order(&mut s, id, DirectiveKind::Follow(player()));
    }
    order(&mut s, GUIDE, DirectiveKind::Escort { who: player(), to: arrive() });
    order(&mut s, FRIEND, DirectiveKind::Follow(ActorKey(ID.0)));
    let foe = PerceptTarget::Player(HOST_KEY);
    let clock = PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
    let _ = s.app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(FOE.0)).add(foe, HostileReason::Attacked, clock, &CombatConfig::default());
    s.app.insert_resource(StaysOutside(Arc::new(|_, key| key == ActorKey(HOUSEBOUND.0))));

    // Whom a trip charges for: the same people. None of them stays outside when the trip lands there.
    let company = s.app.world_mut().run_system_cached(travel_company).unwrap();
    let keys = |ids: &[PlacementId]| ids.iter().map(|id| ActorKey(id.0)).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(company.outside.iter().copied().collect::<std::collections::BTreeSet<_>>(), keys(&[ID, FRIEND, HOUSEBOUND]));
    assert_eq!(company.inside.iter().copied().collect::<std::collections::BTreeSet<_>>(), keys(&[ID, FRIEND]));

    travel(&mut s, arrive(), true, false);
    for id in [ID, FRIEND] {
        assert_eq!(places(&mut s, id), [inside()], "{id:?} comes along");
        beside_the_landing(&mut s, id, &arrive());
    }
    let apart = feet(&mut s, ID).delta_f32(feet(&mut s, FRIEND)).length();
    assert!(apart > 0.5, "each on its own spot: {apart} m");
    let saved = save(s.app.world());
    for id in [FAR, HOUSEBOUND, FOE, GUIDE, BYSTANDER] {
        assert_ne!(places(&mut s, id), [inside()], "{id:?} stays");
        assert_ne!(kept_at(&saved, id), Some(inside()), "{id:?} is kept where it was");
    }
    assert!(!s.app.world().resource::<AiHostilities>().hostile(ActorKey(FOE.0), foe), "the fight is given up");

    // Out again: they are where they were, one body each.
    travel(&mut s, home(), true, false);
    for id in [ID, FRIEND, FAR, HOUSEBOUND, FOE, GUIDE, BYSTANDER] {
        assert_eq!(places(&mut s, id), [outside()], "{id:?} once, outside");
    }
    let stood = feet(&mut s, FAR).delta_f32(out_at(HOME_X + 2.0 - 11.6)).length();
    assert!(stood < 0.5 && follows_player(&s, FAR), "who was too far is where the player left it, still following: {stood} m off");
}

#[test]
fn who_stays_outside_still_goes_out_with_the_player() {
    let mut s = party(false, &[]);
    travel(&mut s, arrive(), true, false);
    s.app.insert_resource(StaysOutside(Arc::new(|_, _| true)));
    travel(&mut s, home(), true, false);
    assert_eq!(places(&mut s, ID), [outside()]);
    travel(&mut s, arrive(), true, false);
    assert_ne!(places(&mut s, ID), [inside()]);
}

#[test]
fn a_move_of_the_player_alone_takes_nobody() {
    let mut s = party(false, &[]);
    travel(&mut s, arrive(), false, false);
    assert!(!places(&mut s, ID).contains(&inside()));
    assert_ne!(kept_at(&save(s.app.world()), ID), Some(inside()));
}

#[test]
fn the_door_radius_is_a_live_tunable() {
    let mut s = party(false, &[]);
    s.app.update();
    s.app.world_mut().write_message(SetTunable::new("mw.ai.follow.door_m", "1.0", SetBy::Console));
    settle_steady(&mut s.app);
    assert!((s.app.world().resource::<FollowDoorSettings>().door_m - 1.0).abs() < 1e-6, "set");
    travel(&mut s, arrive(), true, false);
    assert!(!places(&mut s, ID).contains(&inside()), "two metres off is too far now");
}

#[test]
fn a_save_after_the_door_loads_one_body_that_still_follows() {
    let mut s = party(false, &[]);
    travel(&mut s, arrive(), true, false);
    let (overlay, stacks) = (save(s.app.world()), s.app.world().resource::<AiDirectives>().get(ActorKey(ID.0)).cloned().unwrap());
    let stood = feet(&mut s, ID);
    // The player goes on without them, then loads.
    travel(&mut s, home(), false, false);
    assert!(!places(&mut s, ID).contains(&outside()));
    *s.app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner) = overlay;
    s.app.world_mut().resource_mut::<AiDirectives>().insert(stacks);
    travel(&mut s, arrive(), false, true);
    assert_eq!(places(&mut s, ID), [inside()], "one body where the save had it");
    assert!(feet(&mut s, ID).delta_f32(stood).length() < 0.01, "on its spot");
    assert!(follows_player(&s, ID));
}

#[test]
fn a_follow_counts_only_under_wandering_and_reactions() {
    let follow = || DirectiveKind::Follow(player());
    let on_top = |kinds: Vec<DirectiveKind>| followed(&kinds);
    let to = arrive();
    assert_eq!(on_top(vec![follow()]), Some(player()));
    assert_eq!(on_top(vec![DirectiveKind::Fight(player()), follow()]), Some(player()), "a fight does not end the follow");
    assert_eq!(on_top(vec![DirectiveKind::GoTo(to.clone()), follow()]), None, "sent somewhere first");
    assert_eq!(on_top(vec![DirectiveKind::Escort { who: player(), to }, follow()]), None);
    assert_eq!(on_top(vec![]), None);
}

#[test]
fn the_party_is_everyone_down_the_line_once() {
    let [lead, near, next, other, stranger] = [1, 2, 3, 4, 5].map(ActorKey);
    assert_eq!(party_of(lead, &[(near, lead), (next, near), (other, stranger)]), [near, next]);
    assert_eq!(party_of(lead, &[(near, next), (next, near)]), [], "two who follow each other follow nobody else");
    assert_eq!(party_of(lead, &[(near, lead), (lead, near)]), [near], "nor does the leader follow themselves");
}

#[test]
fn spots_are_behind_and_beside_first_and_never_through_a_wall() {
    use sf_nav::{GridBackend, GridCell, GridConfig, PolyFlags};
    let mut backend = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 20 }).unwrap();
    // A wall along z = 9, a door's sill at z = 10.5 with the room beyond.
    let rows: Vec<String> = (0..20).map(|z| if z < 10 { "#".repeat(20) } else { ".".repeat(20) }).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let made = |c| (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK));
    backend.insert_rows(&inside(), mw_bake::nav::HUMANOID, 0.5, &rows, made).unwrap();
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    let landing = Location::new(inside(), WorldPos::from_f64(DVec3::new(10.5, 0.0, 10.5)));
    let spots = clear_spots(&backend, mw_bake::nav::HUMANOID, &filter, &landing, 0.0, 1.2).unwrap();
    let off: Vec<Vec3> = spots.iter().map(|p| p.delta_f32(landing.pos)).collect();
    let off: Vec<Vec3> = off.iter().map(|d| -*d).collect();
    assert!(off.len() >= 8, "{off:?}");
    assert!(off.iter().all(|d| landing.pos.to_f64().z + f64::from(d.z) >= 10.0), "none in the wall: {off:?}");
    assert!(off[0].z.abs() < 0.01 && off[0].x.abs() > 1.0, "beside first, the wall is behind: {off:?}");
    let nowhere = Location::new(outside(), landing.pos);
    assert!(clear_spots(&backend, mw_bake::nav::HUMANOID, &filter, &nowhere, 0.0, 1.2).is_none(), "no navmesh there");
}

/// Hides `id` as a script does.
fn hide(world: &World, id: PlacementId) {
    world.resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner).set_disabled(id, true);
}

#[test]
fn a_follower_hidden_before_or_on_the_way_does_not_come_and_nobody_waits() {
    let mut s = party(false, &[]);
    hide(s.app.world(), ID);
    travel(&mut s, arrive(), true, false);
    assert_eq!(places(&mut s, ID), [outside()], "hidden before the door: left to whoever hides bodies");

    let mut s = party(false, &[]);
    // The frame they set out: on the way, no body inside yet.
    s.app.add_systems(Update, (|world: &mut World| {
        if !world.resource::<DoorParty>().coming.is_empty() {
            hide(world, ID);
        }
    }).after(cross_with_leader));
    travel(&mut s, arrive(), true, false);
    assert_eq!(places(&mut s, ID), [], "hidden on the way");
    let overlay = save(s.app.world());
    assert_eq!(kept_at(&overlay, ID), Some(inside()), "shown again, they are where the player went");
}
