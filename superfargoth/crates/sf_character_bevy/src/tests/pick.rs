//! What a ray meets on a staged body (`crate::pick`).

use bevy::ecs::system::SystemState;
use sf_view_bevy::stage_layers;

use super::*;
use crate::{OnStage, StagePick, StagePicks};

/// The worn item met two metres ahead of `at`, looking back at the body: "bare" is the body itself, `None` nothing.
fn met(app: &mut App, root: Entity, at: Vec3) -> Option<String> {
    let world = app.world_mut();
    let mut state = SystemState::<StagePicks>::new(world);
    let picks = state.get(world).unwrap();
    let body = picks.pose(root).expect("prepared");
    body.hit(at + Vec3::Z * 2.0, Vec3::NEG_Z).map(|h| h.owner.map_or("bare", RecordId::as_str).to_owned())
}

fn wear(app: &mut App, root: Entity, worn: &[&str]) {
    let state = CharacterState { worn: Some(worn.iter().map(|w| RecordId::new(w)).collect()), held: None, person: None };
    *app.world_mut().get_mut::<Character>(root).unwrap() = npc(state);
    app.update();
    run_until(app, |w| w.get::<StagePick>(root).is_some_and(|p| p.prepared_ms().is_some()) && w.get::<crate::CharacterBuild>(root).is_none());
}

/// Two worn layers, the coat ten centimetres ahead of the shirt: the outer one is met, without it the inner one, without that
/// the bare body; nothing beside them or from behind (one-sided); a joint that moves takes its piece along; the preparation
/// goes with the stage.
#[test]
fn the_outer_piece_under_the_ray_is_met_where_its_joint_is() {
    let mut content = Content::new();
    let slot = |n: &str| content.slots.get(n).unwrap();
    let ahead = glam::Affine3A::from_translation(Vec3::new(0.0, 0.0, 0.1));
    let kind = PartKind::Rigid { joint: "root".into(), offset: ahead };
    let (coat, arm) = (RecordId::new("coat"), slot(slot::LEFT_UPPER_ARM));
    let wearable = Wearable { parts: vec![(arm, coat.clone())], hides: vec![], layer: Layer::ARMOR, first_person: vec![] };
    content.parts.insert(coat.clone(), BodyPart { model: path("meshes/cloth.nif"), slot: arm, kind, node_filter: None });
    content.wearables.insert(coat, wearable);
    let mut app = app();
    app.insert_resource(Characters::new(Arc::new(content)));
    let root = app.world_mut().spawn(npc(CharacterState { worn: Some(vec![]), held: None, person: None })).id();
    run_until(&mut app, |w| w.get::<CharacterBody>(root).is_some());
    (0..20).for_each(|_| app.update());
    assert!(app.world().get::<StagePick>(root).is_none(), "nothing is kept of a body that is on no stage");
    app.world_mut().entity_mut(root).insert(OnStage(stage_layers()));

    let hips = joint(app.world(), root, "root");
    // Low on the metre-wide quad: the legs hang on other joints.
    let place = |app: &App| app.world().get::<GlobalTransform>(hips).unwrap().transform_point(Vec3::new(0.5, 0.3, 0.0));
    for (worn, want) in [(vec!["coat", "shirt"], "coat"), (vec!["shirt"], "shirt"), (vec![], "bare")] {
        wear(&mut app, root, &worn);
        let at = place(&app);
        assert_eq!(met(&mut app, root, at), Some(want.to_owned()), "wearing {worn:?}");
        assert_eq!(met(&mut app, root, at + Vec3::X * 3.0), None, "beside the body");
        assert_eq!(met(&mut app, root, at - Vec3::Z * 2.5), None, "from behind");
    }
    wear(&mut app, root, &["shirt"]);
    let at = place(&app);
    let moved = GlobalTransform::from(app.world().get::<GlobalTransform>(hips).unwrap().affine() * glam::Affine3A::from_translation(Vec3::X * 5.0));
    let aside = moved.transform_point(Vec3::new(0.5, 0.3, 0.0));
    *app.world_mut().get_mut::<GlobalTransform>(hips).unwrap() = moved;
    assert_eq!((met(&mut app, root, at), met(&mut app, root, aside)), (None, Some("shirt".into())), "where the joint is now");
    app.world_mut().entity_mut(root).remove::<OnStage>();
    app.update();
    assert!(app.world().get::<StagePick>(root).is_none(), "gone with the stage");
}
