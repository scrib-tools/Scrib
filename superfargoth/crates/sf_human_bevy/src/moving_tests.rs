//! A person moved by a clip, without a window: a made walk on a made skeleton. How it looks is the owner's.

use std::sync::Arc;
use std::time::Duration;

use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, Curve, Looping, RootMotionMode, RootMotionRules, SourceTrack, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, BodyProportions, SfAnimPlugin, SkeletonBinding, spawn_rig};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_character::{RigMap, auto_map};
use sf_human::{HumanModel, HumanShape, Twist, TwistRig, evaluate, sample};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::{Human, HumanBody, HumanLibrary, HumanMover, HumanPlugin};

struct Walk(sf_anim::Clip);

impl CompileSource for Walk {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// A walk whose feet stay flat, so that the height of a sole is that of its ankle.
fn walk() -> (Arc<AnimAsset>, Arc<RigMap>) {
    let skeleton = biped();
    let mut src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    for (thigh, foot) in [("thigh_l", "foot_l"), ("thigh_r", "foot_r")] {
        let turn = src.tracks.iter().find(|t| t.joint == thigh).and_then(|t| t.rotation.clone()).expect("the thigh turns");
        let back = Curve::linear(turn.times, turn.values.iter().map(|q| q.inverse()).collect());
        src.tracks.push(SourceTrack { joint: foot.into(), rotation: Some(back), ..SourceTrack::default() });
    }
    let root_motion = RootMotionRules { mode: RootMotionMode::Drive, ..RootMotionRules::default() };
    let rules = ClipRules { looping: Looping::Whole, root_motion, ..ClipRules::default() };
    let clip = cook_clip(&skeleton, &src, &rules, &CookSettings::default()).unwrap();
    let graph = compile_str("walk", r#"(nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")])"#, &skeleton, &mut Walk(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    let (mut map, _) = auto_map(&skeleton);
    map.auto_align(&skeleton);
    (Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap()), Arc::new(map))
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)))
        .add_plugins((SfAnimPlugin, HumanPlugin));
    app.world_mut().write_message(SetTunable::new("character.human.enabled", "true", SetBy::Console));
    app.update();
    app
}

/// Beside `human`, one with the bare skeleton that walks in step.
fn walkers(app: &mut App, human: Human) -> (Entity, Entity) {
    let (asset, map) = walk();
    let world = app.world_mut();
    let rig = |world: &mut World| {
        let who = world.spawn((Transform::default(), Animator::new(Arc::clone(&asset)), AnimLod::forced(AnimTier::A0))).id();
        spawn_rig(&mut world.commands(), who, &asset.skeleton);
        world.flush();
        who
    };
    let (who, plain) = (rig(world), rig(world));
    world.entity_mut(who).insert((human, HumanMover(map)));
    (who, plain)
}

fn legs(weight: f32) -> HumanShape {
    HumanShape(vec![("legs".to_owned(), weight)])
}

fn until(app: &mut App, what: &str, mut each: impl FnMut(&mut App), done: impl Fn(&App) -> bool) {
    for _ in 0..1000 {
        app.update();
        each(app);
        if done(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("{what}");
}

fn body(app: &App, who: Entity) -> &HumanBody {
    app.world().get(who).expect("a body")
}

fn at(app: &App, e: Entity) -> GlobalTransform {
    *app.world().get(e).expect("a place")
}

/// Each foot's lowest point as it is drawn stands as high as the clip has it, in the person's size: with the binds, bones, scale and
/// lengths there are in this very frame.
fn soles_stand(app: &App, (who, plain): (Entity, Entity), model: &HumanModel) {
    let b = body(app, who);
    if !b.moved() {
        return;
    }
    let person = evaluate(model, b.shape().unwrap());
    let skin = app.world().get::<SkinnedMesh>(b.meshes().next().unwrap()).unwrap();
    assert_eq!(skin.joints, b.joints());
    let binds = app.world().resource::<Assets<SkinnedMeshInverseBindposes>>().get(&skin.inverse_bindposes).unwrap();
    let palette: Vec<Mat4> = b.joints().iter().zip(binds.iter()).map(|(j, bind)| at(app, *j).to_matrix() * *bind).collect();
    let skins = model.twists.as_ref().map_or(&model.skin, |t| &t.skin);
    let scale = app.world().get::<Transform>(who).unwrap().scale.y;
    let bones = app.world().get::<SkeletonBinding>(plain).unwrap();
    for (foot, group) in [("foot_l", "left_leg"), ("foot_r", "right_leg")] {
        let vertices = &model.groups.iter().find(|g| g.name == group).unwrap().vertices;
        let drawn = |&v: &u32| {
            let (p, s) = (Vec3::from(person.positions[v as usize]), &skins[v as usize]);
            (0..4).map(|i| palette[usize::from(s.joints[i])].transform_point3(p) * s.weights[i]).sum::<Vec3>().y
        };
        let low = vertices.iter().map(drawn).fold(f32::INFINITY, f32::min);
        let ankle = at(app, bones.find(&biped(), foot).unwrap()).translation();
        // In step: a clip that began again would have the foot elsewhere on its way.
        let own = at(app, app.world().get::<SkeletonBinding>(who).unwrap().find(&biped(), foot).unwrap()).translation();
        assert!((own.z - ankle.z * scale).abs() < 0.005 * scale, "{foot}: {own}, the clip {ankle}, size {scale}");
        let clip = ankle.y - 0.05;
        assert!((low - clip * scale).abs() < 0.005 * scale, "{foot}: {low}, the clip {clip}, size {scale}");
    }
}

#[test]
fn a_person_walks_with_its_soles_where_the_clip_has_them_and_changes_on_the_way() {
    let model = sample::made_up();
    let mut app = app();
    let both = walkers(&mut app, Human::default());
    until(&mut app, "nobody walks", |_| (), |a| body(a, both.0).moved());
    // One stride, then a slider that is dragged, then another stride. Every frame is whole.
    for _ in 0..60 {
        app.update();
        soles_stand(&app, both, &model);
    }
    let foot = app.world().get::<SkeletonBinding>(both.0).unwrap().find(&biped(), "foot_l").unwrap();
    let before = at(&app, foot).translation();
    let bones = app.world().get::<SkeletonBinding>(both.0).unwrap().joints.clone();
    for step in 1..=10_u8 {
        app.world_mut().get_mut::<Human>(both.0).unwrap().shape = legs(f32::from(step) / 10.0);
        app.update();
        soles_stand(&app, both, &model);
    }
    let last = legs(1.0);
    until(&mut app, "the last shape", |a| soles_stand(a, both, &model), |a| body(a, both.0).shape() == Some(&last));
    let mut far = 0.0_f32;
    for _ in 0..60 {
        app.update();
        soles_stand(&app, both, &model);
        far = far.max(at(&app, foot).translation().distance(before));
    }
    assert!(far > 0.2, "the feet move: {far}");
    assert_eq!(app.world().get::<SkeletonBinding>(both.0).unwrap().joints, bones, "on the same bones");
    assert!(app.world().get::<Transform>(both.0).unwrap().scale.y > 1.0, "long legs: a larger body");
}

#[test]
fn a_person_without_a_mover_stands_on_joints_of_its_own_and_again_when_it_is_taken_off() {
    let mut app = app();
    let both = walkers(&mut app, Human::default());
    until(&mut app, "nobody walks", |_| (), |a| body(a, both.0).moved());
    app.world_mut().entity_mut(both.0).remove::<HumanMover>();
    until(&mut app, "nobody stands", |_| (), |a| !body(a, both.0).moved());
    app.update();
    let e = app.world().entity(both.0);
    assert!(!e.contains::<BodyProportions>());
    assert_eq!(e.get::<Transform>().unwrap().scale, Vec3::ONE);
    let model = sample::made_up();
    for (joint, &entity) in model.joints.iter().zip(body(&app, both.0).joints()) {
        assert!(at(&app, entity).translation().distance(Vec3::from(joint.position)) < 1e-5, "{}", joint.name);
    }
}

/// The finer joints of a real model: the mesh hangs on them, and they go with the figure.
#[test]
fn a_model_with_finer_joints_walks_on_them() {
    let mut model = sample::made_up();
    model.name = "zz-finer".to_owned();
    let number = |n: &str| u16::try_from(model.joints.iter().position(|j| j.name == n).unwrap()).unwrap();
    let mut joints: Vec<Twist> = (0..).zip(&model.joints).map(|(follows, j)| Twist { name: j.name.clone(), follows, driver: None, share: 0.0 }).collect();
    joints.push(Twist { name: "zz_half".to_owned(), follows: number("left_elbow"), driver: Some(number("left_hand")), share: 0.5 });
    model.twists = Some(TwistRig { joints, skin: model.skin.clone() });
    let mut app = app();
    app.world_mut().resource_mut::<HumanLibrary>().insert(model.clone()).unwrap();
    let both = walkers(&mut app, Human { model: model.name.clone(), ..Human::default() });
    until(&mut app, "nobody walks", |_| (), |a| body(a, both.0).moved());
    let halves = |app: &mut App| app.world_mut().query::<&Name>().iter(app.world()).filter(|n| n.contains("zz_half")).count();
    assert_eq!((body(&app, both.0).joints().len(), halves(&mut app)), (model.joints.len() + 1, 1));
    app.world_mut().get_mut::<Human>(both.0).unwrap().shape = legs(0.5);
    let wish = legs(0.5);
    until(&mut app, "the new shape", |a| soles_stand(a, both, &model), |a| body(a, both.0).shape() == Some(&wish));
    assert_eq!(halves(&mut app), 1, "the old one is gone");
    app.world_mut().entity_mut(both.0).remove::<Human>();
    app.update();
    assert_eq!(halves(&mut app), 0);
}
