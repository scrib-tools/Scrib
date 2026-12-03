//! IN35 headless tests (`held.rs` module docs): a real grab of a redware cup links it to the player body with
//! its class and the class's carry gates; in third person its carry use runs (the runtime holds it in the
//! hand), a switch to first person stops the use and keeps the link (the spring holds it), back to third person
//! the use runs again; a stagger drops it through the use's `on_interrupt` and the link goes.

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PlayerView;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::Frame;
use sf_interaction::data::register_kinds;
use sf_interaction_bevy::{
    ActiveUse, HeldProp, HolderBones, InteractionPlugin, InterruptCause, InterruptUse, ObjectUseSystems, PropPlacement, UseProp,
};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{CarryInput, HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming, PhysicsSystems};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, from_grid};

use crate::data::PackVocabulary;

const OBJECT_USE: &str = include_str!("../../mw_mods/data/records/object_use.ron");
const CUP: PlacementId = PlacementId(71);

/// The hand frame's bones at a fixed pose in front of the body (the runtime needs them every frame; the
/// player host samples them from the drawn skeleton in the game).
fn bones(mut q: Query<&mut HolderBones>) {
    for mut b in &mut q {
        for name in ["Bip01 R Hand", "Bip01 L Hand", "Bip01 Head", "Bip01 Spine2"] {
            b.0.insert(name.into(), Frame { translation: Vec3::new(0.3, -0.5, -0.6), rotation: Quat::IDENTITY });
        }
    }
}

/// The app with a player body holding the cup: (app, body, the cup's pivot).
fn holding() -> (App, Entity, Entity) {
    let ws = WorldspaceId::new("held");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .insert_resource(PackVocabulary(mw_interaction::data::vocabulary()))
        .init_resource::<PlayerView>()
        .add_systems(Update, crate::held::link.after(PhysicsSystems::Carry).before(ObjectUseSystems::Step))
        .add_systems(Update, mw_player_bevy::held::ends.after(crate::held::link))
        .add_systems(Update, bones.before(ObjectUseSystems::Step).after(crate::held::link));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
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
fn a_carried_cup_rides_its_carry_use_in_third_person_and_the_spring_in_first() {
    let (mut app, body, cup) = holding();
    assert!(holds(&app, body));
    let held = app.world().get::<HeldProp>(body).expect("linked").clone();
    assert_eq!((held.prop, held.class.as_ref().map(RecordId::as_str)), (cup, Some("cup")));
    // The cup's carry class (`one_hand` in the base mod): full pace, sprint yes, roll no.
    assert_eq!((held.gates.speed_mul, held.gates.can_sprint, held.gates.can_roll), (1.0, true, false));
    // Third person: the carry use runs, the cup is in the right hand (no clip yet: attached at once).
    let active = app.world().get::<ActiveUse>(body).expect("the carry use runs");
    assert_eq!(active.use_id.as_str(), "cup.carry");
    assert!(matches!(app.world().get::<UseProp>(cup).map(|p| p.placement), Some(PropPlacement::InHand { .. })));

    // First person: the use stops, the link and the grab stay; the spring holds it.
    app.world_mut().resource_mut::<PlayerView>().first_person = true;
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().get::<ActiveUse>(body).is_none(), "no use in first person");
    assert!(holds(&app, body) && app.world().get::<HeldProp>(body).is_some(), "the link survives the switch");
    assert_eq!(app.world().get::<HeldAttach>(body).copied(), Some(HeldAttach(None)));
    let holder = app.world().get::<Holder>(body).unwrap();
    assert!(!holder.carrier.attached(), "on the spring");

    // Back to third person: the use runs again.
    app.world_mut().resource_mut::<PlayerView>().first_person = false;
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().get::<ActiveUse>(body).is_some(), "the use again in third person");
    assert!(holds(&app, body));

    // A stagger: the carry use's `on_interrupt` (drop) lets go through the carrier; the link goes.
    app.world_mut().write_message(InterruptUse { holder: body, cause: InterruptCause::Stagger });
    for _ in 0..3 {
        app.update();
    }
    assert!(!holds(&app, body), "dropped");
    assert!(app.world().get::<HeldProp>(body).is_none() && app.world().get::<ActiveUse>(body).is_none());
}

#[test]
fn putting_down_ends_the_use_and_the_link() {
    let (mut app, body, _) = holding();
    assert!(app.world().get::<ActiveUse>(body).is_some());
    app.world_mut().write_message(CarryInput::Drop(body));
    for _ in 0..3 {
        app.update();
    }
    assert!(!holds(&app, body));
    assert!(app.world().get::<HeldProp>(body).is_none() && app.world().get::<ActiveUse>(body).is_none());
}
