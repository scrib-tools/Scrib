//! Morrowind label names (AIL-1): slot words, activity text, places by nearest slot / interior /
//! exterior grid, origins without the game prefix, and the `mw.ai.labels.place_near_m` override
//! through the store.

use bevy_app::App;
use bevy_math::{DVec3, Quat, Vec3};
use sf_ai::slot_use::SlotPhase;
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::{Frame, IndexedSlot, KindTag, SlotRef, TagFilter, TagId};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::{Location, PlacementId, WorldspaceId};

use sf_ai_bevy::LabelNames;
use sf_records::RecordId;

use crate::labels::*;
use sf_interaction_bevy::InteractionIndex;

fn slot(kind: KindTag, at: Vec3) -> IndexedSlot<Entity> {
    let frame = Frame { translation: at, rotation: Quat::IDENTITY };
    IndexedSlot {
        local: Frame::default(),
        world: frame,
        kind,
        band: 0.45,
        owner: Entity::PLACEHOLDER,
        tags: std::iter::empty().collect(),
        users: TagFilter::default(),
        adverts: std::iter::empty().collect(),
    }
}

const CHAIR: PlacementId = PlacementId(0xc4a1);
const BED: PlacementId = PlacementId(0xbed);

/// Two bases under made-up names.
const BASES: &str = r#"[
    define(kind: "sf.interact.clip_family", id: "seat", value: (base: (at: slot, parts: (loop: [(clip: "{slot}")])))),
    define(kind: "sf.interact.clip_family", id: "cot", value: (base: (at: slot, sleeps: true, parts: (loop: [(clip: "{slot}")])))),
]"#;

fn world_with_index() -> World {
    let mut world = World::new();
    let mut index = InteractionIndex::default();
    let seat = KindTag::Pose { family: TagId::of("seat") };
    index.0.insert(SlotRef { placement: CHAIR, slot: 0 }, slot(seat, Vec3::new(10.0, 0.0, 10.0)));
    let bed = KindTag::Pose { family: TagId::of("cot") };
    index.0.insert(SlotRef { placement: BED, slot: 0 }, slot(bed, Vec3::new(20.0, 0.0, 10.0)));
    world.insert_resource(index);
    world.insert_resource(crate::walkers::slot_use_tests::test_bases(BASES));
    world
}

fn loc(ws: WorldspaceId, x: f64, z: f64) -> Location {
    Location::new(ws, WorldPos::from_f64(DVec3::new(x, 0.0, z)))
}

#[test]
fn slot_words_by_kind() {
    let data = crate::walkers::slot_use_tests::test_bases(BASES);
    let w = |k| slot_word(&slot(k, Vec3::ZERO), Some(&**data.life()));
    // A pose slot is called by its base record (made-up names), else `pose`.
    assert_eq!(w(KindTag::Pose { family: TagId::of("cot") }), "cot");
    assert_eq!(w(KindTag::Pose { family: TagId::of("seat") }), "seat");
    assert_eq!(slot_word(&slot(KindTag::Pose { family: TagId::of("cot") }, Vec3::ZERO), None), "pose");
    assert_eq!(w(KindTag::Surface { family: TagId::of("counter") }), "counter");
    assert_eq!(w(KindTag::Door), "door");
    assert_eq!(w(KindTag::Light), "lamp");
}

#[test]
fn activity_follows_the_slot_phase() {
    let s = SlotRef { placement: CHAIR, slot: 0 };
    assert_eq!(activity_text(&SlotPhase::<SlotRef>::Seeking { retry_at: 0.0 }, "seat"), None);
    assert_eq!(activity_text(&SlotPhase::Claiming { slot: s, repicked: false }, "seat").as_deref(), Some("claiming seat"));
    assert_eq!(activity_text(&SlotPhase::Queued { slot: s, until: 9.0 }, "seat").as_deref(), Some("waiting for seat"));
    assert_eq!(activity_text(&SlotPhase::Approaching(s), "seat").as_deref(), Some("going to seat"));
    assert_eq!(activity_text(&SlotPhase::Entering(s), "seat").as_deref(), Some("getting onto seat"));
    assert_eq!(activity_text(&SlotPhase::Using(s), "seat").as_deref(), Some("sitting on seat"));
    assert_eq!(activity_text(&SlotPhase::Using(s), "bed").as_deref(), Some("lying in bed"));
    assert_eq!(activity_text(&SlotPhase::Using(s), "counter").as_deref(), Some("using counter"));
    let out = SlotPhase::Exiting { slot: s, urgent: false, seek: false };
    assert_eq!(activity_text(&out, "seat").as_deref(), Some("leaving seat"));
    assert_eq!(activity_text(&SlotPhase::<SlotRef>::Done, "seat"), None);
}

#[test]
fn places_by_nearest_slot_then_interior_then_exterior_grid() {
    let world = world_with_index();
    let ext = mw_world::ids::exterior();
    let names = MwLabelNames;
    // 1 m from the chair, 9 m from the bed.
    assert_eq!(names.place(&world, &loc(ext.clone(), 11.0, 10.0)), "seat");
    assert_eq!(names.place(&world, &loc(ext.clone(), 19.0, 10.0)), "cot");
    // Nothing within 3 m: the grid square (one square is 8192 units = 117.0 m; engine z = -MW y).
    assert_eq!(names.place(&world, &loc(ext.clone(), 15.0, 10.0)), "exterior 0,-1");
    assert_eq!(names.place(&world, &loc(ext, -120.0, -240.0)), "exterior -2,2");
    let inside = mw_world::ids::interior("Balmora, Lucky Lockup");
    assert_eq!(names.place(&world, &loc(inside, 500.0, 500.0)), "balmora, lucky lockup");
}

#[test]
fn origins_drop_the_game_prefix_and_objects_use_slot_words() {
    let world = world_with_index();
    let names = MwLabelNames;
    assert_eq!(names.origin(&world, &RecordId::new("mw.shop")), "shop");
    assert_eq!(names.origin(&world, &RecordId::new("q_main_quest")), "q_main_quest");
    assert_eq!(names.object(&world, BED), "cot");
    assert_eq!(names.object(&world, PlacementId(0x77)), "00000077");
}

#[test]
fn the_place_radius_is_a_tunable_bound_by_the_plugin() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    add(&mut app);
    app.update();
    assert_eq!(*app.world().resource::<MwLabelSettings>(), MwLabelSettings::default());
    let world = world_with_index();
    let far = loc(mw_world::ids::exterior(), 15.0, 10.0);
    assert_eq!(MwLabelNames.place(&world, &far), "exterior 0,-1");
    app.world_mut().write_message(SetTunable::new("mw.ai.labels.place_near_m", "5.5", SetBy::Console));
    app.update();
    let settings = *app.world().resource::<MwLabelSettings>();
    assert_eq!(settings, MwLabelSettings { place_near_m: 5.5 });
    let mut world = world;
    world.insert_resource(settings);
    // 5 m from the chair and the bed: both within 5.5 m, the nearer (lower SlotRef on a tie) wins.
    assert_eq!(MwLabelNames.place(&world, &far), "cot");
}
