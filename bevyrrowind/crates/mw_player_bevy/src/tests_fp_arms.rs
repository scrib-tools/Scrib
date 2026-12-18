//! The player's first-person arms: who sees what, when they exist, and the real body's pose on them.

use bevy_asset::AssetApp;
use bevy_math::{Affine3A, Vec3};
use bevy_transform::prelude::Transform;
use sf_character_bevy::{ArmsTrail, CharacterBody, PartRole, RoleLayers, ShadowLayers, ViewRole, carry_pose, match_joints};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

use super::*;
use crate::tests::{self, Statics};

/// A second camera on a player in first person draws the body whole (head, arms, weapon) and none of
/// the first-person arms, before, on and after both view switches; the owner's draws the arms and not
/// the body's. Frame by frame, on the layers Bevy's visibility pairs cameras and meshes by.
#[test]
fn others_see_the_whole_body_and_only_the_owner_the_arms_across_view_switches() {
    let keymap = mw_controls_bevy::keymap();
    let (mut app, player) = tests::app_setup(60, &keymap, |app| {
        app.add_plugins((
            bevy_asset::AssetPlugin::default(),
            TunablesPlugin,
            sf_camera_bevy::SfCameraPlugin::<Statics>::default(),
            sf_character_bevy::SfCharacterPlugin,
        ))
        .init_asset::<bevy_mesh::Mesh>()
        .init_asset::<bevy_pbr::StandardMaterial>()
        .init_asset::<bevy_mesh::skinning::SkinnedMeshInverseBindposes>()
        .register_tunables(sf_camera::eye::TUNABLES);
        crate::avatar::add_first_person(app);
        add(app);
    });
    let (ws, shadow) = (RenderLayers::layer(1), RenderLayers::layer(2));
    let sees = RenderLayers::from_layers(&[0, 1]);
    let avatar = app.world_mut().spawn((crate::avatar::avatar_bundle(), ws.clone(), ShadowLayers(shadow.clone()), ChildOf(player))).id();
    let parts = ViewRole::ALL.map(|role| app.world_mut().spawn((PartRole(role), bevy_mesh::Mesh3d::default(), ChildOf(avatar))).id());
    let owner = app.world_mut().spawn((PlayerCamera::new(player), Camera::default(), sees.clone(), Transform::default())).id();
    let other = app.world_mut().spawn((Camera::default(), sees.clone(), Transform::default())).id();
    let elsewhere = app.world_mut().spawn((Camera::default(), RenderLayers::layer(5), Transform::default())).id();
    for _ in 0..3 {
        app.update();
    }
    let arms = app.world_mut().query_filtered::<Entity, With<ViewArms>>().single(app.world()).expect("one pair of arms");
    assert!(app.world().get::<CharacterBody>(arms).is_none());
    let mesh = app.world_mut().spawn((bevy_mesh::Mesh3d::default(), RenderLayers::layer(OWN_VIEW_LAYER), Visibility::Inherited, ChildOf(arms))).id();
    let draws = |app: &App, camera: Entity, mesh: Entity| {
        let at = |e: Entity| app.world().get::<RenderLayers>(e).cloned().unwrap_or_default();
        at(camera).intersects(&at(mesh))
    };
    let arms_shown = |app: &App| *app.world().get::<Visibility>(arms).unwrap() != Visibility::Hidden;
    let view = |app: &mut App, v: ViewChoice| app.world_mut().get_mut::<PlayerCamera>(owner).unwrap().set_view(v);
    let check = |app: &App, first: bool, when: &str| {
        for (part, role) in parts.iter().zip(ViewRole::ALL) {
            assert!(draws(app, other, *part), "{when}: the other camera draws {role:?}");
            assert_eq!(draws(app, owner, *part), !first || role == ViewRole::Body, "{when}: the owner's camera and {role:?}");
            assert!(!draws(app, elsewhere, *part), "{when}");
            let casts = app.world().get::<RenderLayers>(*part).unwrap().intersects(&ws.clone().union(&shadow));
            assert!(casts, "{when}: {role:?} casts");
        }
        assert!(!draws(app, other, mesh) && !draws(app, elsewhere, mesh), "{when}: the arms are the owner's alone");
        assert_eq!(draws(app, owner, mesh) && arms_shown(app), first, "{when}: the owner's arms");
    };
    check(&app, false, "third person");

    // Not dressed yet: the body's own arms stay in the owner's view.
    view(&mut app, ViewChoice::FirstPerson);
    app.update();
    assert_eq!(app.world().get::<RoleLayers>(avatar), Some(&RoleLayers::first_person(false)));
    view(&mut app, ViewChoice::ThirdPerson);
    app.update();

    app.world_mut().entity_mut(arms).insert(ArmsReady);
    for (i, v) in [ViewChoice::FirstPerson, ViewChoice::ThirdPerson, ViewChoice::FirstPerson].into_iter().enumerate() {
        view(&mut app, v);
        for frame in 0..4 {
            app.update();
            check(&app, v == ViewChoice::FirstPerson, &format!("switch {i}, frame {frame}"));
            // A camera that travels is given its world's layers again.
            app.world_mut().entity_mut(owner).insert(sees.clone());
        }
    }

    // The switch, live: off is the body's own arms, as before.
    app.world_mut().write_message(SetTunable::new("camera.fp.arms", "off", SetBy::Console));
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().get_entity(arms).is_err());
    assert_eq!(app.world().get::<RoleLayers>(avatar), Some(&RoleLayers::first_person(false)));
    assert_eq!([owner, other].map(|c| app.world().get::<RenderLayers>(c).cloned()), [Some(sees.clone()), Some(sees)]);
}

/// Looking down the arms are drawn as the world is, so their shoulders (the body's own) meet it.
#[test]
fn the_arms_close_onto_the_body_looking_down() {
    let at = |deg: f32| closed(None, deg.to_radians());
    assert!(at(30.0) <= 0.0 && at(0.0) <= 0.0 && at(-10.0) <= 0.0);
    assert!(at(-25.0) > 0.0 && at(-25.0) < 1.0);
    assert!((at(-45.0) - 1.0).abs() < 1e-6 && (at(-85.0) - 1.0).abs() < 1e-6);
}

/// The last bake's two skeletons (skipped without them): every joint of the body is on the arms, and a
/// running pose is the same on both.
#[test]
fn the_real_bodys_joints_are_carried_over_exactly() {
    use mw_graphs::names::params as gp;
    let (Some(body), Some(arms)) = (mw_testkit::last_humanoid(), mw_testkit::last_first_person()) else { return };
    let matched = match_joints(&body.skeleton, &arms.skeleton);
    for j in ["Bip01 L UpperArm", "Bip01 R UpperArm", "Bip01 L Hand", "Bip01 R Hand", "Weapon Bone", "Shield Bone"] {
        let (from, to) = (body.skeleton.find(j), arms.skeleton.find(j));
        assert!(to.is_some_and(|to| from.is_some() && matched[to] == from), "{j}: {from:?} {to:?}");
    }
    let mut a = Animator::new(body.clone());
    a.set_bool(gp::MOVING, true);
    a.set_bool(gp::ON_GROUND, true);
    a.set_vec2(gp::MOVE, bevy_math::Vec2::Y);
    a.set_float(gp::SPEED, 4.5);
    a.drive.velocity = Vec3::Z * 4.5;
    let (mut out, mut worst, mut shared) = (Vec::new(), 0.0f32, 0);
    for _ in 0..90 {
        a.update(1.0 / 60.0, sf_anim_bevy::AnimTier::A0);
        let mut drawn: Vec<Affine3A> = Vec::new();
        for j in 0..body.skeleton.len() {
            let local = a.output.pose.get(j).to_affine();
            drawn.push(body.skeleton.parent(j).map_or(local, |p| drawn[p] * local));
        }
        carry_pose(&drawn, &arms.skeleton, &matched, &ArmsTrail::default(), &mut out);
        let mut model: Vec<Affine3A> = Vec::new();
        for (j, t) in out.iter().enumerate() {
            let local = t.compute_affine();
            model.push(arms.skeleton.parent(j).map_or(local, |p| model[p] * local));
        }
        shared = 0;
        for (j, m) in model.iter().enumerate() {
            let Some(s) = matched[j] else { continue };
            shared += 1;
            for p in [Vec3::ZERO, Vec3::X, Vec3::Y] {
                worst = worst.max(m.transform_point3(p).distance(drawn[s].transform_point3(p)));
            }
        }
    }
    println!("{shared} joints shared of {} (body {}), worst {worst:.6} m", arms.skeleton.len(), body.skeleton.len());
    assert!(worst < 1e-3);
    let left: Vec<&str> = (0..body.skeleton.len()).filter(|j| !matched.contains(&Some(*j))).map(|j| body.skeleton.name(j)).collect();
    println!("not on the arms: {left:?}");
    assert!(left.len() <= 1, "only the file's own root node may differ: {left:?}");
}
