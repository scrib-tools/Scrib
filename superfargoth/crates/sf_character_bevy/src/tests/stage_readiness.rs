//! A stage with a readiness of its own ([`StageReadiness`]): what is put away in the world is out there.

use sf_view_bevy::stage_layers;

use super::*;
use crate::{OnStage, StageCopy, StageDouble, StageReadiness};

/// The joint `name` of the staged character's double.
fn double_joint(w: &World, root: Entity, name: &str) -> Entity {
    let body = w.get::<StageDouble>(root).unwrap().body().expect("a double");
    w.get::<sf_anim_bevy::SkeletonBinding>(body).unwrap().joints[biped().find(name).unwrap()]
}

/// How the prop of `item` is in the world: parent, place, visibility.
fn prop(w: &World, root: Entity, item: &str) -> (Entity, Transform, Visibility) {
    let e = w.get::<HeldProps>(root).unwrap().props.iter().find(|p| p.item.item.as_str() == item).unwrap().entity;
    (w.get::<ChildOf>(e).unwrap().parent(), *w.get::<Transform>(e).unwrap(), *w.get::<Visibility>(e).unwrap())
}

/// The stage's copy of the one mesh of `item`.
fn copy(app: &mut App, root: Entity, item: &str) -> (Entity, Visibility) {
    let w = app.world_mut();
    let e = w.get::<HeldProps>(root).unwrap().props.iter().find(|p| p.item.item.as_str() == item).unwrap().entity;
    let mesh = w.get::<Children>(e).unwrap()[0];
    let mut copies = w.query_filtered::<(Entity, &crate::ViewCopy, &Visibility), With<StageCopy>>();
    let found: Vec<_> = copies.iter(w).filter(|(_, c, _)| c.source == mesh).map(|(e, _, v)| (e, *v)).collect();
    assert_eq!(found.len(), 1, "one copy of the {item}");
    found[0]
}

/// Put away in the world, out on the stage: each thing is shown, hidden and placed by its own two mounts, on the double, the
/// frame the stage's readiness changes; the world's props never move. Without one the stage is as the world; without a double
/// it shows the same things. It goes with the stage.
#[test]
fn held_things_follow_the_stages_own_readiness_and_the_worlds_stay() {
    let mut app = app();
    app.add_plugins(bevy::camera::visibility::VisibilityPlugin);
    let both = HeldItem { sheathed: Some(Mount::at("thigh_l")), ..held("sword", "hand_r", false) };
    // Steps back for what is drawn.
    let lamp = HeldItem { hand: Hand::Off, drawn: None, sheathed: Some(Mount::at("hand_l")), ..held("torch", "hand_l", false) };
    let state = CharacterState { worn: None, held: Some(vec![held("shield", "hand_r", false), both, lamp]), person: None };
    let a = app.world_mut().spawn(npc(state)).id();
    run_until(&mut app, |w| w.get::<HeldProps>(a).is_some());
    let world = |app: &App| ["shield", "sword", "torch"].map(|i| prop(app.world(), a, i));
    let before = world(&app);
    assert_eq!(before.map(|p| p.2), [Visibility::Hidden, Visibility::Inherited, Visibility::Inherited], "put away");

    let shown = |app: &mut App| ["shield", "sword", "torch"].map(|i| copy(app, a, i).1 == Visibility::Visible);
    // Where a copy is, from a joint of the double.
    let off = |app: &mut App, item: &str, name: &str, offset: Vec3| {
        let e = copy(app, a, item).0;
        let w = app.world();
        let mount = w.get::<GlobalTransform>(double_joint(w, a, name)).unwrap().transform_point(offset);
        w.get::<GlobalTransform>(e).unwrap().translation().distance(mount)
    };
    let drawn_at = Vec3::new(0.0, -0.3, 0.0);
    app.world_mut().entity_mut(a).insert((OnStage(stage_layers()), StageDouble::default(), StageReadiness(Readiness::Drawn)));
    for _ in 0..4 {
        app.update();
        assert_eq!(world(&app), before, "the world's props stay");
    }
    assert_eq!(shown(&mut app), [true, true, false], "out on the stage");
    assert!(off(&mut app, "shield", "hand_r", drawn_at) < 1e-3 && off(&mut app, "sword", "hand_r", drawn_at) < 1e-3, "in the double's hand");

    app.world_mut().entity_mut(a).insert(StageReadiness(Readiness::Sheathed));
    app.update();
    assert_eq!(shown(&mut app), [false, true, true], "put away there too");
    app.update();
    assert!(off(&mut app, "sword", "thigh_l", Vec3::ZERO) < 1e-3, "on its other mount");
    app.world_mut().entity_mut(a).insert(StageReadiness(Readiness::Drawn));
    (0..2).for_each(|_| app.update());
    assert!(off(&mut app, "sword", "hand_r", drawn_at) < 1e-3, "and back in the hand");
    assert_eq!(world(&app), before);

    // Drawn in the world, put away on the stage.
    app.world_mut().entity_mut(a).insert((CharacterReadiness(Readiness::Drawn), StageReadiness(Readiness::Sheathed)));
    (0..2).for_each(|_| app.update());
    assert_eq!(shown(&mut app), [false, true, true]);
    assert_eq!(world(&app).map(|p| p.2), [Visibility::Inherited, Visibility::Inherited, Visibility::Hidden]);
    app.world_mut().entity_mut(a).remove::<StageReadiness>();
    (0..2).for_each(|_| app.update());
    assert_eq!(shown(&mut app), [true, true, false], "none of its own: the world's");

    app.world_mut().entity_mut(a).insert((CharacterReadiness(Readiness::Sheathed), StageReadiness(Readiness::Drawn)));
    app.world_mut().entity_mut(a).remove::<StageDouble>();
    (0..3).for_each(|_| app.update());
    assert_eq!(shown(&mut app), [true, true, false], "without a double too");
    app.world_mut().entity_mut(a).remove::<OnStage>();
    app.update();
    assert!(app.world().get::<StageReadiness>(a).is_none(), "gone with the stage");
    assert_eq!(world(&app), before, "the world's props as they were");
}
