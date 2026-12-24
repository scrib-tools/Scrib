//! `IN6a` headless tests (`physics` feature): a listed chair is promoted (kinematic body, one
//! `PromoteToEntity` for its cell), slides 0.4 m on its moves, rests once on the first tick without
//! one (body fixed, slots moved through `IndexChange::Move`, overlay pose written, pivot drawn
//! there); refusals for an unlisted piece, a move before promotion and a non-static body; leaving
//! mid-move writes where it stands.

use bevy_transform::components::Transform;
use glam::{IVec3, Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::{ClipFamily, IkTargets, Occupancy, SlotDef, SlotKind, SlotRef, TagFilter, TagId, VerbDef};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsStreaming, PhysicsSystems};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{Placement, PlacementClass, PlacementFlags, RecordRef, WorldspaceId};
use sf_world_bevy::{PromoteToEntity, WorldOverlay};
use smallvec::{SmallVec, smallvec};

use super::*;

const CHAIR: PlacementId = PlacementId(11);
const CELL: IVec3 = IVec3::new(2, 0, -1);
const SEAT_Z: f32 = 0.1;

fn step_world(mut physics: ResMut<Physics>) {
    physics.worlds.step();
}

/// What the furniture systems wrote, gathered every fixed tick.
#[derive(Resource, Default)]
struct Seen {
    rested: Vec<FurnitureRested>,
    refused: Vec<FurnitureRefused>,
    promoted: Vec<PromoteToEntity>,
}

fn gather(
    mut seen: ResMut<Seen>,
    mut rested: MessageReader<FurnitureRested>,
    mut refused: MessageReader<FurnitureRefused>,
    mut promoted: MessageReader<PromoteToEntity>,
) {
    seen.rested.extend(rested.read().copied());
    seen.refused.extend(refused.read().copied());
    seen.promoted.extend(promoted.read().cloned());
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn start() -> WorldTransform {
    WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(1.0, 0.0, 2.0)), rotation: Quat::from_rotation_y(0.5), ..WorldTransform::IDENTITY }
}

fn chair_def() -> Arc<InteractableDef> {
    let seat = SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame { translation: Vec3::new(0.0, 0.45, SEAT_Z), ..Frame::default() },
        band: 0.45,
        verb: VerbDef { verb: TagId::of("sit"), priority: 0, requires: TagFilter::default() },
        entrances: smallvec![],
        clips: ClipFamily("seat.chair".into()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    };
    Arc::new(InteractableDef {
        id: RecordId::new("chair"),
        slots: vec![seat],
        verbs: SmallVec::new(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    })
}

fn placement() -> Placement {
    Placement {
        id: CHAIR,
        base: RecordRef::new("stat", "chair_01"),
        model: None,
        transform: start(),
        class: PlacementClass::Static,
        flags: PlacementFlags::empty(),
    }
}

/// A world with a floor, the chair's `kind` body listed for streaming, the chair indexed and (with
/// `list`) listed as movable furniture, and its pivot. Returns the app, the body and the pivot.
fn app(kind: BodyKind, list: bool) -> (App, BodyId, Entity) {
    let mut app = App::new();
    app.add_plugins((TunablesPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Physics>()
        .init_resource::<PhysicsStreaming>()
        .init_resource::<WorldOverlay>()
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, step_world.in_set(PhysicsSystems::Step))
        .add_systems(FixedUpdate, gather.after(FurnitureSystems::Rest));
    app.update();
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let floor = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    physics.insert(&ws(), &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
    let body = physics.insert(&ws(), &BodyDesc::new(kind, start(), ShapeRef::Box(Vec3::new(0.25, 0.45, 0.25)), Layer::STATIC));
    physics.worlds.set_active(Some(ws()));
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws(), CHAIR, body);
    if list {
        app.world_mut().resource_mut::<Furniture>().list(&ws(), CELL, placement(), Some(RecordId::new("chair")));
    }
    app.world_mut().write_message(IndexChange::Insert {
        placement: CHAIR,
        def: chair_def(),
        object: furniture::frame_of(&start()),
        owner: Entity::PLACEHOLDER,
        disabled: SmallVec::new(),
    });
    let pivot = app
        .world_mut()
        .spawn((
            Transform { translation: start().pos.to_f64().as_vec3(), rotation: start().rotation, ..Transform::IDENTITY },
            FurniturePivot { worldspace: ws(), id: CHAIR, origin: WorldPos::ORIGIN },
        ))
        .id();
    fixed(&mut app, 1);
    (app, body, pivot)
}

fn fixed(app: &mut App, runs: usize) {
    for _ in 0..runs {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn kind(app: &App, body: BodyId) -> Option<BodyKind> {
    app.world().resource::<Physics>().world(&ws()).and_then(|w| w.kind(body))
}

fn seen(app: &App) -> &Seen {
    app.world().resource::<Seen>()
}

/// The chair's pose `d` metres back along its own -Z.
fn pulled(d: f32) -> WorldTransform {
    let s = start();
    WorldTransform { pos: s.pos.offset(s.rotation * Vec3::new(0.0, 0.0, -d)), ..s }
}

/// `ticks` moves along -Z to `distance`, one per tick.
fn slide(app: &mut App, distance: f32, ticks: u16) {
    for i in 1..=ticks {
        let pose = pulled(distance * f32::from(i) / f32::from(ticks));
        app.world_mut().write_message(MoveFurniture { placement: CHAIR, pose, keep_claims: false });
        fixed(app, 1);
    }
}

/// A use that ends before its piece's first move (its user was taken from it) leaves the piece at rest: it can be loosened.
#[test]
fn a_chair_whose_use_ends_before_its_first_move_is_at_rest() {
    let (mut app, body, _) = app(BodyKind::Fixed, true);
    let prop = app.world_mut().spawn(FurnitureProp { placement: CHAIR, start: Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY }, start_at: WorldPos::ORIGIN, keep_claims: true }).id();
    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert_eq!(kind(&app, body), Some(BodyKind::Kinematic));
    app.world_mut().entity_mut(prop).despawn();
    fixed(&mut app, 2);
    assert_eq!(kind(&app, body), Some(BodyKind::Fixed));
    assert_eq!(app.world().resource::<Furniture>().get(CHAIR).unwrap().state, PieceState::Rested { body });
    assert!(seen(&app).rested.is_empty(), "it never moved");
    app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert!(matches!(kind(&app, body), Some(BodyKind::Dynamic { .. })));
}

#[test]
fn a_promoted_chair_slides_rests_and_its_slots_and_overlay_follow() {
    let (mut app, body, pivot) = app(BodyKind::Fixed, true);
    let seat_before = app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: CHAIR, slot: 0 }).unwrap().world;

    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert_eq!(kind(&app, body), Some(BodyKind::Kinematic));
    assert_eq!(seen(&app).promoted, vec![PromoteToEntity { worldspace: ws(), cell: CELL, placement: CHAIR }]);
    assert!(matches!(app.world().resource::<Furniture>().get(CHAIR).unwrap().state, PieceState::Promoted { .. }));

    slide(&mut app, 0.4, 20);
    assert!(seen(&app).rested.is_empty(), "no rest while moves keep coming");
    assert_eq!(kind(&app, body), Some(BodyKind::Kinematic));
    fixed(&mut app, 3);

    let target = pulled(0.4);
    let rested = &seen(&app).rested;
    assert_eq!(rested.len(), 1, "one rest: {rested:?}");
    assert!(rested[0].pose.pos.delta_f32(target.pos).length() < 1e-3);
    assert_eq!(kind(&app, body), Some(BodyKind::Fixed));
    assert!(seen(&app).refused.is_empty());

    // Slots follow: the object frame and the seat moved 0.4 m back, the seat keeps its offset.
    let frame = *app.world().resource::<InteractionFrames>().current(CHAIR).unwrap();
    assert!(frame.translation.distance(target.pos.to_f64().as_vec3()) < 1e-3);
    let seat = app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: CHAIR, slot: 0 }).unwrap().world;
    assert!((seat.translation.distance(seat_before.translation) - 0.4).abs() < 1e-3, "{seat:?} vs {seat_before:?}");

    // The overlay holds the rest pose (the next cell load spawns it there).
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(CHAIR).map(|(w, p)| (w.clone(), p.transform));
    let (w, t) = overlay.expect("moved placement in the overlay");
    assert_eq!(w, ws());
    assert!(t.pos.delta_f32(target.pos).length() < 1e-3);
    assert!(t.rotation.angle_between(target.rotation) < 1e-4);

    // The pivot is drawn at the body.
    app.world_mut().run_schedule(Update);
    let drawn = app.world().get::<Transform>(pivot).unwrap().translation;
    assert!(drawn.distance(target.pos.to_f64().as_vec3()) < 1e-3, "{drawn}");

    // Pushed back: the next move makes it kinematic again, then it rests at the start.
    slide(&mut app, 0.0, 1);
    assert_eq!(kind(&app, body), Some(BodyKind::Kinematic));
    fixed(&mut app, 2);
    assert_eq!(seen(&app).rested.len(), 2);
    assert!(seen(&app).rested[1].pose.pos.delta_f32(start().pos).length() < 1e-3);
}

#[test]
fn refusals_name_why() {
    let (mut app, _, _) = app(BodyKind::Fixed, false);
    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert_eq!(seen(&app).refused, vec![FurnitureRefused { placement: CHAIR, why: FurnitureRefusal::NotListed }]);
    assert!(seen(&app).promoted.is_empty());

    app.world_mut().resource_mut::<Furniture>().list(&ws(), CELL, placement(), Some(RecordId::new("chair")));
    app.world_mut().write_message(MoveFurniture { placement: CHAIR, pose: pulled(0.2), keep_claims: false });
    fixed(&mut app, 3);
    assert_eq!(seen(&app).refused[1], FurnitureRefused { placement: CHAIR, why: FurnitureRefusal::NotPromoted });
    assert!(seen(&app).rested.is_empty());

    let (mut app, body, _) = app_dynamic();
    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert_eq!(seen(&app).refused, vec![FurnitureRefused { placement: CHAIR, why: FurnitureRefusal::NotStatic }]);
    assert!(matches!(kind(&app, body), Some(BodyKind::Dynamic { .. })));
}

fn app_dynamic() -> (App, BodyId, Entity) {
    app(BodyKind::Dynamic { asleep: true }, true)
}

#[test]
fn leaving_mid_move_writes_where_it_stands() {
    let (mut app, body, _) = app(BodyKind::Fixed, true);
    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    slide(&mut app, 0.3, 6);
    furniture::leave(app.world_mut(), CHAIR, false);
    assert_eq!(kind(&app, body), Some(BodyKind::Fixed));
    assert!(app.world().resource::<Furniture>().get(CHAIR).is_none());
    let placed = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(CHAIR).map(|(_, p)| p.transform.pos);
    assert!(placed.expect("written").delta_f32(pulled(0.3).pos).length() < 1e-3);
}

/// A claim on the chair's seat by actor 9.
fn claim_seat(app: &mut App) {
    let terms = sf_interaction::SlotTerms { group: None, queue: None, reach: 0.0, users: TagFilter::default(), enabled: true };
    let op = Op::Claim { slot: SlotRef { placement: CHAIR, slot: 0 }, terms, tags: SmallVec::new() };
    let user = sf_interaction::UserKey::Actor(sf_ids::ActorKey(9));
    app.world_mut().write_message(ClaimRequest(Request { user, priority: 20, op }));
    fixed(app, 1);
}

fn seat_claimed(app: &App) -> bool {
    app.world().resource::<InteractionClaims>().0.claim_on(SlotRef { placement: CHAIR, slot: 0 }).is_some()
}

/// `IN9b`: a stand-in prop whose use slides it (here a `UseProp` stepped by hand, as the object-use runtime
/// writes it) promotes the chair, moves it by the same rigid move each tick, and rests it once the use ends; its
/// own holder's claim (`keep_claims`) survives the 0.4 m move, which ends a claim otherwise (`OwnerMoved`).
#[test]
fn a_use_prop_slides_the_chair_and_keeps_its_holders_claim() {
    for keep in [true, false] {
        let (mut app, body, _) = app(BodyKind::Fixed, true);
        claim_seat(&mut app);
        assert!(seat_claimed(&app));
        // The use's frames: origin at the chair, turned to the seat facing (a quarter turn off the body here).
        let seat = Quat::from_rotation_y(0.5 + std::f32::consts::FRAC_PI_2);
        let start = Frame { translation: Vec3::ZERO, rotation: seat };
        let prop = FurnitureProp { placement: CHAIR, start, start_at: start_pose().pos, keep_claims: keep };
        let holder = app.world_mut().spawn_empty().id();
        let e = app.world_mut().spawn((prop, UseProp { holder, world: start, placement: PropPlacement::Rest })).id();
        for i in 0..=20u8 {
            let back = seat * Vec3::new(0.0, 0.0, -0.4 * f32::from(i) / 20.0);
            app.world_mut().get_mut::<UseProp>(e).unwrap().world = Frame { translation: back, rotation: seat };
            fixed(&mut app, 1);
        }
        assert!(seen(&app).rested.is_empty(), "moving while the use runs");
        app.world_mut().entity_mut(e).remove::<UseProp>();
        fixed(&mut app, 3);
        assert_eq!(seen(&app).rested.len(), 1);
        let to = seen(&app).rested[0].pose;
        let expect = start_pose().pos.offset(seat * Vec3::new(0.0, 0.0, -0.4));
        assert!(to.pos.delta_f32(expect).length() < 1e-3, "slid along the seat's -z");
        assert!(to.rotation.angle_between(start_pose().rotation) < 1e-4, "the body keeps its own rotation");
        assert_eq!(kind(&app, body), Some(BodyKind::Fixed));
        assert_eq!(seat_claimed(&app), keep, "keep_claims {keep}");
    }
}

fn start_pose() -> WorldTransform {
    start()
}

#[test]
fn a_lead_in_use_is_found_by_its_slot_verb_and_bounds_turn_with_the_seat() {
    use sf_interaction::data::{Vocabulary, register_kinds};
    use sf_records::{RecordDb, RecordFormat, apply_record_file};
    let ron = r#"[
        define(kind: "sf.interact.prop_class", id: "chair", value: (keypoints: { "back_top": "top" })),
        define(kind: "sf.interact.use", id: "chair.carry", value: (hands: both, grips: { "left": (at: "back_top"), "right": (at: "back_top") }, clips: "c")),
        define(kind: "sf.interact.use", id: "chair.pull_out", value: (hands: both, grips: { "left": (at: "back_top"), "right": (at: "back_top") }, then: "slot:sit", clips: "p")),
    ]"#;
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("t", &[]);
    apply_record_file(&mut db, src, ron, RecordFormat::Ron).unwrap();
    let (table, issues) = sf_interaction::object_use::ObjectUseTable::from_db(&db, &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    let chair = RecordId::new("chair");
    assert_eq!(furniture::lead_in(&table, &chair, TagId::of("sit")).map(|u| u.id.as_str()), Some("chair.pull_out"));
    assert!(furniture::lead_in(&table, &chair, TagId::of("lie")).is_none());

    // A 0.4 x 0.9 x 0.6 box seen from a seat turned a quarter: x and z swap.
    let b = furniture::bounds_in(Vec3::new(-0.2, 0.0, -0.3), Vec3::new(0.2, 0.9, 0.3), Quat::IDENTITY, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    assert!((b.min - Vec3::new(-0.3, 0.0, -0.2)).length() < 1e-5 && (b.max - Vec3::new(0.3, 0.9, 0.2)).length() < 1e-5, "{b:?}");
}

/// The object-use table with the chair class weighing `mass` kg.
fn chair_mass(app: &mut App, mass: f32) {
    use sf_interaction::data::{Vocabulary, register_kinds};
    use sf_records::{RecordDb, RecordFormat, apply_record_file};
    let ron = format!(r#"[ define(kind: "sf.interact.prop_class", id: "chair", value: (keypoints: {{ "seat": "top" }}, mass_kg: {mass:?})) ]"#);
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("t", &[]);
    apply_record_file(&mut db, src, &ron, RecordFormat::Ron).unwrap();
    assert!(rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default()));
}

fn world(app: &App) -> &sf_physics_bevy::sf_physics::PhysicsWorld {
    app.world().resource::<Physics>().world(&ws()).unwrap()
}

/// `IN6b`: a loosened chair is a dynamic body on the props' layer with its class's mass (the carrier can grab it);
/// dropped, it falls, sleeps and rests: fixed, static layer back, slots and overlay follow, one `FurnitureRested`.
#[test]
fn a_loosened_chair_is_dynamic_with_its_class_mass_and_rests_once_asleep() {
    let (mut app, body, _) = app(BodyKind::Fixed, true);
    chair_mass(&mut app, 7.0);
    app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert!(matches!(kind(&app, body), Some(BodyKind::Dynamic { .. })));
    assert!((world(&app).mass(body).unwrap() - 7.0).abs() < 1e-3, "the class's mass_kg");
    assert_eq!(world(&app).layer(body), Some(Layer::PROP));
    assert_eq!(seen(&app).promoted, vec![PromoteToEntity { worldspace: ws(), cell: CELL, placement: CHAIR }]);
    assert!(matches!(app.world().resource::<Furniture>().get(CHAIR).unwrap().state, PieceState::Loose { .. }));
    // Loosened again: nothing changes.
    app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert!(seen(&app).refused.is_empty());

    // Dropped from 0.2 m above the floor, a metre east.
    let drop = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(2.0, 0.65, 2.0)), ..start() };
    app.world_mut().resource_mut::<Physics>().world_mut(&ws()).unwrap().set_pose(body, drop);
    let mut ticks = 0;
    while seen(&app).rested.is_empty() && ticks < 600 {
        fixed(&mut app, 1);
        ticks += 1;
    }
    assert_eq!(seen(&app).rested.len(), 1, "rested once asleep (after {ticks} ticks)");
    let to = seen(&app).rested[0].pose;
    assert!((to.pos.to_f64().y - 0.45).abs() < 0.02, "on the floor: {:?}", to.pos);
    assert_eq!(kind(&app, body), Some(BodyKind::Fixed));
    assert_eq!(world(&app).layer(body), Some(Layer::STATIC));
    assert!(matches!(app.world().resource::<Furniture>().get(CHAIR).unwrap().state, PieceState::Rested { .. }));
    let placed = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(CHAIR).map(|(_, p)| p.transform.pos);
    assert!(placed.expect("written").delta_f32(to.pos).length() < 1e-4);
    fixed(&mut app, 1); // the index applies the move on the next tick
    let seat = app.world().resource::<InteractionIndex>().0.get(SlotRef { placement: CHAIR, slot: 0 }).unwrap().world;
    assert!((seat.translation.x - 2.0).abs() < 0.2, "the slot followed: {:?}", seat.translation);

    // A rested piece loosens again (no second entity promotion).
    app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    assert!(matches!(kind(&app, body), Some(BodyKind::Dynamic { .. })));
    assert_eq!(seen(&app).promoted.len(), 1);
}

#[test]
fn loosening_an_unlisted_or_kinematic_piece_is_refused() {
    let (mut unlisted, body, _) = app(BodyKind::Fixed, false);
    unlisted.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut unlisted, 1);
    assert_eq!(seen(&unlisted).refused, vec![FurnitureRefused { placement: CHAIR, why: FurnitureRefusal::NotListed }]);
    assert_eq!(kind(&unlisted, body), Some(BodyKind::Fixed));

    let (mut moved, body, _) = app(BodyKind::Fixed, true);
    moved.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut moved, 1);
    moved.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut moved, 1);
    assert_eq!(seen(&moved).refused, vec![FurnitureRefused { placement: CHAIR, why: FurnitureRefusal::NotStatic }]);
    assert_eq!(kind(&moved, body), Some(BodyKind::Kinematic), "a use moves it");
}

/// The chair loose, 1.5 m up and two metres east in someone's hands, turned by 1.2 and tilted as a view that looks up
/// tilts it.
fn carried() -> (App, BodyId, WorldTransform) {
    let (mut app, body, _) = app(BodyKind::Fixed, true);
    app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    let held = WorldTransform {
        pos: WorldPos::ORIGIN.offset(Vec3::new(3.0, 1.5, 2.0)),
        rotation: Quat::from_rotation_y(1.2) * Quat::from_rotation_x(0.4) * start().rotation,
        ..start()
    };
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let w = physics.world_mut(&ws()).unwrap();
    w.set_layer(body, Layer::HELD);
    w.set_pose(body, held);
    w.refresh_queries();
    (app, body, held)
}

/// `overlay` has the chair upright on the floor under `held`, facing as it was carried, at home there.
fn assert_put_down(overlay: &sf_world::PlacementOverlay, held: &WorldTransform) {
    let to = overlay.placed(CHAIR).expect("in the overlay").1.transform;
    let moved = held.pos.delta_f32(to.pos);
    assert!((to.pos.to_f64().y - 0.45).abs() < 0.01 && moved.x.hypot(moved.z) < 1e-4, "on the floor below: {:?}", to.pos);
    assert!((to.rotation * Vec3::Y).distance(Vec3::Y) < 1e-4, "upright: {}", to.rotation);
    let (now, was) = (to.rotation * Vec3::X, held.rotation * Vec3::X);
    assert!(Vec3::new(was.x, 0.0, was.z).angle_between(now) < 0.1, "faces as carried: {now} {was}");
    let live = WorldOverlay(Arc::new(std::sync::RwLock::new(overlay.clone())));
    let home = home::stored(&live, CHAIR).expect("a home");
    assert!(home.pos == to.pos && home.rotation == to.rotation, "at home where it rests");
}

#[test]
fn a_save_puts_a_carried_chair_on_the_floor_and_changes_nothing_live() {
    let (app, body, held) = carried();
    let live = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    let mut copy = live.clone();
    furniture::persist_moved_furniture(app.world(), &mut copy);
    assert_put_down(&sf_world::PlacementOverlay::from_bytes(&copy.to_bytes()).unwrap(), &held);

    assert_eq!(*app.world().resource::<WorldOverlay>().0.read().unwrap(), live);
    assert!(live.placed(CHAIR).is_none());
    let piece = app.world().resource::<Furniture>().get(CHAIR).unwrap();
    assert!(matches!(piece.state, PieceState::Loose { .. }) && piece.placement.transform == start());
    assert_eq!((world(&app).pose(body), world(&app).layer(body)), (Some(held), Some(Layer::HELD)));

    // One broken in the hands stays gone.
    let mut gone = live;
    gone.remove(CHAIR);
    furniture::persist_moved_furniture(app.world(), &mut gone);
    assert!(gone.is_removed(CHAIR));
}

/// The floor of its cell may leave first: it is noted before.
#[test]
fn a_chair_whose_cell_unloads_while_it_is_carried_is_put_down() {
    for floor_first in [false, true] {
        let (mut app, _, held) = carried();
        if floor_first {
            furniture::leave(app.world_mut(), PlacementId(5), false);
            let mut physics = app.world_mut().resource_mut::<Physics>();
            let w = physics.world_mut(&ws()).unwrap();
            let below = sf_controller::ProbeQuery::ray(WorldPos::ORIGIN.offset(Vec3::new(5.0, 1.0, 5.0)), Vec3::NEG_Y, 5.0);
            let (floor, _) = w.probe(Layer::STATIC).cast(&below).expect("the floor");
            assert!(w.remove(floor));
        }
        furniture::leave(app.world_mut(), CHAIR, false);
        assert!(app.world().resource::<Furniture>().get(CHAIR).is_none());
        assert_put_down(&app.world().resource::<WorldOverlay>().0.read().unwrap(), &held);
    }
    let (mut app, ..) = carried();
    furniture::leave(app.world_mut(), CHAIR, true);
    assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().placed(CHAIR).is_none(), "a load discards it");
}

/// A chair a use slides is where the use has it, not on what is below, and its home stays where it stood.
#[test]
fn a_save_writes_a_sliding_chair_where_it_is() {
    let (mut app, _, _) = app(BodyKind::Fixed, true);
    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    let mut copy = sf_world::PlacementOverlay::new();
    furniture::persist_moved_furniture(app.world(), &mut copy);
    assert!(copy.placed(CHAIR).is_none(), "not moved yet");
    // On a base 1 m above the floor, with nothing right below it.
    let at = WorldTransform { pos: pulled(0.3).pos.offset(Vec3::Y), ..start() };
    app.world_mut().write_message(MoveFurniture { placement: CHAIR, pose: at, keep_claims: true });
    fixed(&mut app, 1);
    let mut copy = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    furniture::persist_moved_furniture(app.world(), &mut copy);
    assert!(copy.placed(CHAIR).unwrap().1.transform.pos.delta_f32(at.pos).length() < 1e-3);
    let home = home::stored(app.world().resource::<WorldOverlay>(), CHAIR).unwrap();
    assert!(home.pos.delta_f32(start().pos).length() < 1e-4);
    assert_eq!(copy.state(CHAIR, HOME_STATE_OWNER), app.world().resource::<WorldOverlay>().0.read().unwrap().state(CHAIR, HOME_STATE_OWNER));
}

/// A piece only the game moves (no prop class) turns, is written where it is by a save in mid-turn, and rests; it has no home.
#[test]
fn a_piece_without_a_class_turns_and_rests_with_no_home_and_a_save_has_it_in_mid_turn() {
    let (mut app, body, _) = app(BodyKind::Fixed, false);
    app.world_mut().resource_mut::<Furniture>().list(&ws(), CELL, placement(), None);
    app.world_mut().write_message(PromoteFurniture { placement: CHAIR });
    let turned = |ticks: u8| WorldTransform { rotation: Quat::from_rotation_y(f32::from(ticks) * 0.05) * start().rotation, ..start() };
    let has = |overlay: &sf_world::PlacementOverlay, ticks: u8| {
        let to = overlay.placed(CHAIR).expect("written").1.transform;
        assert!(to.pos.delta_f32(start().pos).length() < 1e-3 && to.rotation.angle_between(turned(ticks).rotation) < 1e-3, "{to:?}");
        assert!(overlay.state(CHAIR, HOME_STATE_OWNER).is_none(), "no home");
    };
    let live = |app: &App| app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
    for i in 1..=10 {
        app.world_mut().write_message(MoveFurniture { placement: CHAIR, pose: turned(i), keep_claims: false });
        fixed(&mut app, 1);
    }
    let mut copy = live(&app);
    furniture::persist_moved_furniture(app.world(), &mut copy);
    has(&copy, 10);
    assert!(live(&app).placed(CHAIR).is_none() && seen(&app).rested.is_empty(), "still turning");

    fixed(&mut app, 3);
    assert_eq!(seen(&app).rested.len(), 1);
    assert_eq!(kind(&app, body), Some(BodyKind::Fixed));
    has(&live(&app), 10);

    // Carried off, it has none either.
    app.world_mut().write_message(LoosenFurniture { placement: CHAIR });
    fixed(&mut app, 1);
    let mut copy = live(&app);
    furniture::persist_moved_furniture(app.world(), &mut copy);
    assert!(copy.state(CHAIR, HOME_STATE_OWNER).is_none(), "no home");
}
