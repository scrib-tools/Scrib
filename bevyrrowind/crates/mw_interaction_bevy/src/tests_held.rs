//! IN35 headless tests (`held.rs` module docs): a real grab of a redware cup links it to the player body with
//! its class and the class's carry gates; the player carries on the physics spring in both views (owner
//! 2026-12-03): no use runs and the carrier never attaches, a view switch changes nothing; putting it down ends
//! the link.

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PlayerView;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::data::register_kinds;
use sf_interaction_bevy::{ActiveUse, HeldProp, InteractionPlugin, ObjectUseSystems};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{CarryInput, Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming, PhysicsSystems};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, from_grid};

use crate::data::PackVocabulary;

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
const CUP: PlacementId = PlacementId(71);

/// The app with a player body holding the cup: (app, body, the cup's pivot).
fn holding() -> (App, Entity, Entity) {
    let ws = WorldspaceId::new("held");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .insert_resource(PackVocabulary(mw_interaction::data::vocabulary()))
        .init_resource::<PlayerView>()
        .add_systems(Update, crate::held::link.after(PhysicsSystems::Carry).before(ObjectUseSystems::Step));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, &OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    crate::data::rebuild(app.world_mut(), &db);
    let body = app.world_mut().spawn((PlayerBody, Holder::new(HolderLimits::default()), CellCoord::default(), Transform::from_xyz(0.0, 1.6, 0.0))).id();
    let at = WorldTransform { pos: from_grid(&CellCoord::default(), &Transform::from_xyz(0.0, 1.6, -1.0)), ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, at, ShapeRef::Box(Vec3::new(0.04, 0.05, 0.04)), Layer::DEBRIS);
    desc.mass = Some(0.3);
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, CUP, id);
    let pivot = app
        .world_mut()
        .spawn((
            ItemPivot { worldspace: ws, id: CUP, origin: WorldPos::ORIGIN },
            ItemBase { base: RecordRef::new("MISC", "misc_com_redware_cup_01"), model: None },
            Transform::default(),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().write_message(CarryInput::Grab(body));
    for _ in 0..3 {
        app.update();
    }
    (app, body, pivot)
}

fn holds(app: &App, body: Entity) -> bool {
    app.world().get::<Holder>(body).is_some_and(|h| h.carrier.held().is_some())
}

#[test]
fn a_carried_cup_is_linked_and_rides_the_spring_in_both_views() {
    let (mut app, body, cup) = holding();
    assert!(holds(&app, body));
    let held = app.world().get::<HeldProp>(body).expect("linked").clone();
    assert_eq!((held.prop, held.class.as_ref().map(RecordId::as_str)), (cup, Some("cup")));
    // The cup's carry class (`one_hand` in the base mod): full pace, sprint yes, roll no.
    assert_eq!((held.gates.speed_mul, held.gates.can_sprint, held.gates.can_roll), (1.0, true, false));
    for first_person in [false, true, false] {
        app.world_mut().resource_mut::<PlayerView>().first_person = first_person;
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().get::<ActiveUse>(body).is_none(), "no use on the player (first person {first_person})");
        assert!(!app.world().get::<Holder>(body).unwrap().carrier.attached(), "on the spring (first person {first_person})");
        assert!(holds(&app, body) && app.world().get::<HeldProp>(body).is_some(), "the link stays");
    }
}

#[test]
fn putting_down_ends_the_link() {
    let (mut app, body, _) = holding();
    assert!(app.world().get::<HeldProp>(body).is_some());
    app.world_mut().write_message(CarryInput::Drop(body));
    for _ in 0..3 {
        app.update();
    }
    assert!(!holds(&app, body));
    assert!(app.world().get::<HeldProp>(body).is_none());
}
