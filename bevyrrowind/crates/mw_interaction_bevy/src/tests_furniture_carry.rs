//! IN6: the player moves furniture (`furniture_carry.rs`), with the shipped records and a tap of the interact buttons: a
//! chair is carried and stays where it is put, seat and save with it; a table is dragged; a counter is too heavy.

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use glam::{DVec3, Quat};
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerMode};
use sf_player_bevy::{ButtonEdges, InteractButtons};
use mw_interaction::tunables::MOVE_FURNITURE;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::{SlotRef, SlotTerms, TagId, Tick, UserKey};
use sf_interaction_bevy::{Furniture, FurniturePivot, HeldProp, InteractionClaims, InteractionIndex, LoosenFurniture, PieceState, UseRefused};
use sf_ids::ActorKey;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, GrabMode, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{Holder, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};

use crate::FurnitureDefs;
use crate::furniture_carry::{IN_USE, SEATED, TOO_HEAVY};
use crate::tests::{aim, chair_def, placement, residency};

pub(crate) const PIECE: PlacementId = PlacementId(80);
const CHAIR: &str = "furn_com_r_chair_01";
const TABLE: &str = "furn_com_rm_table_03";
pub(crate) const COUNTER: &str = "furn_de_bar_01";
const TAP: ButtonEdges = ButtonEdges { down: false, pressed: true, released: true };

#[derive(Resource, Default)]
struct Refused(Vec<TagId>);

fn gather(mut seen: ResMut<Refused>, mut refused: MessageReader<UseRefused>) {
    seen.0.extend(refused.read().map(|r| r.reason));
}

/// A floor, the piece 1.2 m in front of the player, whose eye is 1.6 m up; sat on through `chair_def`'s seat.
pub(crate) fn room(record: &str) -> (App, Entity, BodyId) {
    let mut db = RecordDb::new();
    crate::tests_object_use::apply(&mut db);
    let mut app = crate::tests_object_use::rebuilt(&db);
    let ws = WorldspaceId::new("test");
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<WorldOverlay>()
        .init_resource::<Refused>()
        .add_systems(bevy_app::Last, gather);
    app.world_mut().resource_mut::<FurnitureDefs>().0.insert(RecordId::new(record), chair_def());
    let on = app.add_tunable(&MOVE_FURNITURE).id();
    app.world_mut().resource_mut::<Tunables>().write(on, true, SetBy::Console).unwrap();
    let body = app.world_mut().spawn((PlayerBody, Holder::new(HolderLimits::default()), CellCoord::default(), Transform::from_xyz(0.0, 1.6, 0.0))).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(body), last_ground: None });
    let at = placement(PIECE, record, DVec3::new(0.0, 0.45, -1.2), Quat::IDENTITY);
    let floor = WorldTransform { pos: WorldPos::from_f64(DVec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.insert(&ws, &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
    let id = physics.insert(&ws, &BodyDesc::fixed(at.placement.transform, ShapeRef::Box(Vec3::new(0.25, 0.45, 0.25)), Layer::STATIC));
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PIECE, id);
    app.world_mut().spawn((FurniturePivot { worldspace: ws, id: PIECE, origin: WorldPos::ORIGIN }, Transform::default()));
    residency(&mut app, &at, true);
    frames(&mut app, 4);
    (app, body, id)
}

pub(crate) fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// Aims at the piece and taps the second interact button.
pub(crate) fn tap_second(app: &mut App) {
    aim(app, PIECE);
    frames(app, 3);
    *app.world_mut().resource_mut::<InteractButtons>() = InteractButtons { secondary: TAP, ..Default::default() };
    app.update();
    *app.world_mut().resource_mut::<InteractButtons>() = InteractButtons::default();
    frames(app, 6);
}

fn holder(app: &App, body: Entity) -> (Option<BodyId>, Option<GrabMode>) {
    let h = &app.world().get::<Holder>(body).unwrap().carrier;
    (h.held(), h.mode())
}

fn seat(app: &App) -> Vec3 {
    app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: PIECE, slot: 0 }).unwrap().world.translation
}

fn stood(app: &App, id: BodyId) -> WorldPos {
    app.world().resource::<Physics>().world(&WorldspaceId::new("test")).unwrap().pose(id).unwrap().pos
}

pub(crate) fn refused(app: &App) -> Vec<TagId> {
    app.world().resource::<Refused>().0.clone()
}

#[test]
fn a_chair_is_carried_and_stays_where_it_is_put() {
    let (mut app, body, id) = room(CHAIR);
    let seat_before = seat(&app);
    tap_second(&mut app);
    assert_eq!(holder(&app, body), (Some(id), Some(GrabMode::Carry)), "refused: {:?}", refused(&app));
    let held = app.world().get::<HeldProp>(body).expect("linked");
    assert_eq!(held.class.as_ref().map(RecordId::as_str), Some("chair"));
    assert!(!held.gates.can_sprint);
    // Two metres to the east, then the interact button.
    for _ in 0..60 {
        app.world_mut().get_mut::<Transform>(body).unwrap().translation.x += 2.0 / 60.0;
        app.update();
    }
    frames(&mut app, 20);
    assert_eq!(holder(&app, body).0, Some(id));
    let slot = SlotRef { placement: PIECE, slot: 0 };
    assert!(app.world().resource::<InteractionIndex>().0.get(slot).is_none(), "nobody is sent to a seat in someone's hands");
    *app.world_mut().resource_mut::<InteractButtons>() = InteractButtons { use_btn: TAP, ..Default::default() };
    app.update();
    *app.world_mut().resource_mut::<InteractButtons>() = InteractButtons::default();
    let rested = |app: &App| matches!(app.world().resource::<Furniture>().get(PIECE).unwrap().state, PieceState::Rested { .. });
    let mut n = 0;
    while !rested(&app) && n < 900 {
        app.update();
        n += 1;
    }
    assert!(rested(&app), "rests");
    assert_eq!(holder(&app, body).0, None);
    frames(&mut app, 3);
    let now = stood(&app, id);
    assert!((now.to_f64().x - 2.0).abs() < 0.5, "{now:?}");
    let saved = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(PIECE).map(|(_, p)| p.transform.pos);
    assert!(saved.expect("in the overlay").delta_f32(now).length() < 1e-3);
    assert!((seat(&app) - seat_before).x > 1.5, "the seat came along: {:?}", seat(&app));
}

/// An NPC takes a piece up with `LoosenFurniture` alone (`mw_walkers_bevy` `npc_hold`): its seat is not offered at the old
/// place while it is away, and is again where it rests (BG-460).
#[test]
fn a_piece_someone_else_takes_up_offers_no_seat_until_it_rests() {
    let (mut app, _, id) = room(CHAIR);
    let seat_before = seat(&app);
    let slot = SlotRef { placement: PIECE, slot: 0 };
    let offered = |app: &App| app.world().resource::<InteractionIndex>().0.get(slot).is_some();
    app.world_mut().write_message(LoosenFurniture { placement: PIECE });
    frames(&mut app, 3);
    assert!(!offered(&app), "loose");
    let ws = WorldspaceId::new("test");
    let there = WorldTransform { pos: WorldPos::from_f64(DVec3::new(2.0, 0.5, -1.2)), ..WorldTransform::IDENTITY };
    assert!(app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().set_pose(id, there));
    for _ in 0..900 {
        app.update();
        if matches!(app.world().resource::<Furniture>().get(PIECE).unwrap().state, PieceState::Rested { .. }) {
            break;
        }
    }
    frames(&mut app, 3);
    assert!(offered(&app), "at rest");
    assert!((seat(&app) - seat_before).x > 1.5, "{:?}", seat(&app));
}

/// Saved, or left with its cell, while the player holds it up: it stands on the floor below, and is still in the hands
/// after a save.
#[test]
fn a_chair_in_the_players_hands_is_on_the_floor_in_a_save_and_after_an_unload() {
    let (mut app, body, id) = room(CHAIR);
    tap_second(&mut app);
    // Looking up, so it is off the floor.
    app.world_mut().get_mut::<Transform>(body).unwrap().rotation = Quat::from_rotation_x(0.6);
    frames(&mut app, 60);
    let held = stood(&app, id);
    assert!(held.to_f64().y > 1.0, "in the air: {held:?}");
    let on_floor = |overlay: &sf_world::PlacementOverlay| {
        let to = overlay.placed(PIECE).expect("written").1.transform.pos;
        let by = held.delta_f32(to);
        assert!((to.to_f64().y - 0.45).abs() < 0.02 && by.x.hypot(by.z) < 0.02, "{held:?} to {to:?}");
    };
    let mut copy = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    sf_interaction_bevy::furniture::persist_moved_furniture(app.world(), &mut copy);
    on_floor(&copy);
    assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().placed(PIECE).is_none());
    assert_eq!((holder(&app, body).0, stood(&app, id)), (Some(id), held));

    residency(&mut app, &placement(PIECE, CHAIR, DVec3::new(0.0, 0.45, -1.2), Quat::IDENTITY), false);
    on_floor(&app.world().resource::<WorldOverlay>().0.read().unwrap());
}

fn terms() -> SlotTerms {
    SlotTerms { group: None, queue: None, reach: 0.0, users: sf_interaction::TagFilter::default(), enabled: true }
}

#[test]
fn a_table_is_dragged_and_a_counter_is_too_heavy() {
    let (mut app, body, id) = room(TABLE);
    let before = stood(&app, id);
    tap_second(&mut app);
    assert_eq!(holder(&app, body), (Some(id), Some(GrabMode::Drag)), "refused: {:?}", refused(&app));
    assert!(app.world().get::<Holder>(body).unwrap().speed_scale() < 0.9);
    for _ in 0..90 {
        app.world_mut().get_mut::<Transform>(body).unwrap().translation.z += 1.0 / 90.0;
        app.update();
    }
    let by = before.delta_f32(stood(&app, id));
    assert!(by.z > 0.5 && by.y.abs() < 0.1, "dragged along the floor: {by:?}");

    let (mut app, body, id) = room(COUNTER);
    let before = stood(&app, id);
    tap_second(&mut app);
    assert_eq!(holder(&app, body).0, None);
    assert_eq!(refused(&app), [TagId::of(TOO_HEAVY)]);
    assert_eq!(app.world().resource::<Furniture>().get(PIECE).unwrap().state, PieceState::Resident, "never loosened");
    assert!(before.delta_f32(stood(&app, id)).length() < 1e-6);
}

#[test]
fn a_piece_in_use_is_refused_and_the_switch_hides_the_action() {
    let slot = SlotRef { placement: PIECE, slot: 0 };
    for (user, reason) in [(UserKey::Actor(ActorKey(5)), IN_USE), (UserKey::Player(HOST_KEY), SEATED)] {
        let (mut app, body, _) = room(CHAIR);
        aim(&mut app, PIECE);
        frames(&mut app, 3);
        // Claimed in the frame of the press: the focus still offers what it offered before.
        app.world_mut().resource_mut::<InteractionClaims>().0.claim(slot, &terms(), user, &[], 200, Tick(1)).expect("free");
        app.world_mut().write_message(sf_interaction_bevy::ScriptActivate {
            target: sf_script_bevy::sf_script::Handle(PIECE.0),
            actor: sf_script_bevy::PLAYER,
            verb: Some(TagId::of("move")),
        });
        app.update();
        frames(&mut app, 1);
        assert_eq!(refused(&app), [TagId::of(reason)]);
        assert_eq!(holder(&app, body).0, None);
    }
    let (mut app, body, _) = room(CHAIR);
    let on = app.add_tunable(&MOVE_FURNITURE).id();
    app.world_mut().resource_mut::<Tunables>().write(on, false, SetBy::Console).unwrap();
    frames(&mut app, 2);
    tap_second(&mut app);
    assert_eq!((holder(&app, body).0, refused(&app).len()), (None, 0), "off: no Move action");
}
