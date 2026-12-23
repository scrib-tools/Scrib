//! First-person arms ([`crate::ViewArms`]) on the synthetic biped.

use bevy::camera::visibility::RenderLayers;
use sf_anim_bevy::{AnimEvent, Animator, SkeletonBinding};

use super::*;
use crate::{ArmsBody, ArmsTrail, ViewArms};

fn player(worn: &[&str], carried: Vec<HeldItem>) -> Character {
    let state = CharacterState { worn: Some(worn.iter().map(|w| RecordId::new(w)).collect()), held: Some(carried), person: None };
    Character::Record { kind: "player".into(), id: RecordId::new("player"), state }
}

/// A dressed player and their arms beside them, both built.
fn stage(worn: &[&str], carried: Vec<HeldItem>) -> (App, Entity, Entity) {
    let mut app = app();
    let root = app.world_mut().spawn((Transform::from_xyz(3.0, 0.0, 1.0), Visibility::default())).id();
    let count = carried.len();
    let of = app.world_mut().spawn((player(worn, carried), ChildOf(root))).id();
    let arms = app.world_mut().spawn((ViewArms { of, layers: RenderLayers::layer(62) }, ChildOf(root))).id();
    run_until(&mut app, |w| w.get::<CharacterBody>(of).is_some() && w.get::<ArmsBody>(arms).is_some_and(|b| b.props.len() == count));
    app.update();
    (app, of, arms)
}

fn at(app: &App, e: Entity) -> Vec3 {
    app.world().get::<GlobalTransform>(e).unwrap().translation()
}

fn materials(app: &App, arms: Entity) -> Vec<String> {
    let mut v: Vec<_> = app.world().get::<ArmsBody>(arms).unwrap().outfit.meshes.iter().map(|m| m.material_name.clone()).collect();
    v.sort();
    v
}

/// The arms take every drawn joint of the body, also through a bone moved by hand, and a trail
/// turns the arm it names without moving its shoulder or anything else.
#[test]
fn the_arms_take_the_bodys_drawn_joints_and_trail_about_the_shoulder() {
    let (mut app, of, arms) = stage(&["shirt"], vec![]);
    let (thigh, shin) = (biped().find("thigh_l").unwrap(), biped().find("shin_l").unwrap_or_else(|| biped().find("foot_l").unwrap()));
    let body = app.world().get::<CharacterBody>(of).unwrap().body;
    app.world_mut().get_mut::<Transform>(of).unwrap().translation.y = 0.5;
    app.world_mut().get_mut::<Transform>(body).unwrap().scale = Vec3::new(1.1, 1.2, 1.1);
    app.update();
    let joints = |app: &App| {
        let theirs = app.world().get::<SkeletonBinding>(body).unwrap().joints.clone();
        let mine = app.world().get::<ArmsBody>(arms).unwrap().binding.joints.clone();
        theirs.into_iter().zip(mine).map(|(a, b)| (at(app, a), at(app, b))).collect::<Vec<_>>()
    };
    for (j, (a, b)) in joints(&app).into_iter().enumerate() {
        assert!(a.distance(b) < 1e-4, "joint {j}: {a} {b}");
    }
    app.world_mut().get_mut::<ArmsTrail>(arms).unwrap().set_if_neq(ArmsTrail { turn: Quat::from_rotation_x(0.3), offset: Vec3::ZERO, roots: vec![thigh] });
    app.update();
    let now = joints(&app);
    assert!(now[thigh].0.distance(now[thigh].1) < 1e-4, "its root stays on the body");
    assert!(now[shin].0.distance(now[shin].1) > 0.05, "what hangs on it turns");
    let other = biped().find("thigh_r").unwrap();
    assert!(now[other].0.distance(now[other].1) < 1e-4);
}

/// Gear changes dress the arms again on the rig they have; the old ones stay until then.
#[test]
fn a_gear_change_rebuilds_the_arms_without_a_gap() {
    let (mut app, of, arms) = stage(&["shirt"], vec![]);
    assert_eq!(materials(&app, arms), ["skin"], "the arm alone: no chest, legs or head");
    let rig = app.world().get::<ArmsBody>(arms).unwrap().binding.joints.clone();
    *app.world_mut().get_mut::<Character>(of).unwrap() = player(&["shirt", "gloves"], vec![]);
    let shown = std::cell::Cell::new(true);
    run_until(&mut app, |w| {
        let b = w.get::<ArmsBody>(arms).unwrap();
        shown.set(shown.get() && !b.meshes.is_empty() && b.meshes.iter().all(|&m| w.get_entity(m).is_ok()));
        b.outfit.meshes[0].material_name == "cloth"
    });
    assert!(shown.get(), "never without arms");
    assert_eq!(materials(&app, arms), ["cloth"]);
    assert_eq!(app.world().get::<ArmsBody>(arms).unwrap().binding.joints, rig);
    let found = app.world_mut().query::<(&Mesh3d, &RenderLayers)>().iter(app.world()).filter(|(_, l)| **l == RenderLayers::layer(62)).count();
    assert_eq!(found, 1, "the old arm is gone");
}

/// A held item is copied onto the arms' joint of the same name, without its light; it goes with
/// the item.
#[test]
fn held_items_are_in_the_arms_hands_without_a_second_light() {
    let (mut app, of, arms) = stage(&[], vec![held("torch", "hand_l", true)]);
    let prop = app.world().get::<HeldProps>(of).unwrap().props[0].entity;
    let copy = app.world().get::<ArmsBody>(arms).unwrap().props[0].clone();
    assert!(at(&app, prop).distance(at(&app, copy.entity)) < 1e-4);
    let hand = app.world().get::<ArmsBody>(arms).unwrap().binding.joints[biped().find("hand_l").unwrap()];
    assert_eq!(app.world().get::<ChildOf>(copy.entity).unwrap().parent(), hand);
    let meshes: Vec<_> = app.world().get::<Children>(copy.entity).unwrap().to_vec();
    assert!(!meshes.is_empty() && meshes.iter().all(|&m| app.world().get::<RenderLayers>(m) == Some(&RenderLayers::layer(62)) && app.world().get::<Mesh3d>(m).is_some()));
    assert_eq!(app.world_mut().query::<&crate::HeldLightSlot>().iter(app.world()).count(), 1, "one torch light");

    // The host's own material on the prop (a lit torch) reaches the copy.
    let lit = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let source = app.world().get::<Children>(prop).unwrap().iter().find(|&c| app.world().get::<Mesh3d>(c).is_some()).unwrap();
    app.world_mut().entity_mut(source).insert(MeshMaterial3d(lit.clone()));
    app.update();
    assert_eq!(app.world().get::<MeshMaterial3d<StandardMaterial>>(meshes[0]).map(|m| &m.0), Some(&lit));

    // What is hidden in the character's hand is in the arms' too, and back with it.
    for shown in [Visibility::Hidden, Visibility::Inherited] {
        app.world_mut().entity_mut(prop).insert(shown);
        app.update();
        assert_eq!(app.world().get::<Visibility>(copy.entity), Some(&shown));
    }

    *app.world_mut().get_mut::<Character>(of).unwrap() = player(&[], vec![held("sword", "hand_l", false)]);
    run_until(&mut app, |w| w.get::<HeldProps>(of).unwrap().props[0].entity != prop && w.get::<ArmsBody>(arms).unwrap().props.first().is_some_and(|p| p.source != prop));
    assert!(app.world().get_entity(copy.entity).is_err());
    assert_eq!(app.world().get::<ArmsBody>(arms).unwrap().props.len(), 1);
}

/// The arms carry nothing that other systems take for a character, and play no events of their own.
#[test]
fn the_arms_are_no_character() {
    let (mut app, of, arms) = stage(&["shirt"], vec![held("sword", "hand_l", false)]);
    let mut under = vec![arms];
    let mut i = 0;
    while let Some(&e) = under.get(i) {
        under.extend(app.world().get::<Children>(e).into_iter().flatten().copied());
        i += 1;
    }
    for &e in &under {
        let w = app.world();
        assert!(w.get::<Character>(e).is_none() && w.get::<CharacterBody>(e).is_none() && w.get::<HeldProps>(e).is_none());
        assert!(w.get::<Animator>(e).is_none() && w.get::<crate::PartRole>(e).is_none());
    }
    let body = app.world().get::<CharacterBody>(of).unwrap().body;
    for _ in 0..60 {
        app.update();
        let events: Vec<_> = app.world_mut().resource_mut::<Messages<AnimEvent>>().drain().collect();
        assert!(events.iter().all(|e| e.entity == body));
    }
}
