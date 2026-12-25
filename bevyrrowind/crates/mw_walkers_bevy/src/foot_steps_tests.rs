//! `anim.steps.*` (foot-steps.md), set as a player or a mod sets them, reach every animated body: a made-up biped that stops
//! out of a long step steps into its stance, and glides there without them.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_math::{Quat, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::prelude::*;
use sf_anim::fixtures::{biped, sampled};
use sf_anim::{ClipRules, CookSettings, SourceClip, SourceCurve, SourceTrack, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimSteps, AnimTier, Animator, SfAnimPlugin, StepTuning, spawn_rig};
use sf_anim_graph::foot_steps::{STEPS_HEIGHT, STEPS_HEIGHT_MAX, STEPS_MIN, STEPS_ON, STEPS_START_PHASE, STEPS_START_SWING, STEPS_TIME};
use sf_anim_graph::{CompileSource, GroundSample, compile_str};
use sf_bake::ProductKey;
use sf_tunables_bevy::sf_tunables::{AnyDef, Value};
use sf_tunables_bevy::{Tunables, TunablesPlugin};

use crate::walkers::{STEP_TUNABLES, add_step_tunables};

struct Poses(Vec<sf_anim::Clip>);

impl CompileSource for Poses {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        let c = self.0.iter().find(|c| c.name == reference).ok_or("no such clip")?;
        Ok((ProductKey::new("anim.cook", reference), c.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// `stride` (both feet down, a long step apart) and, when `to` is set, `stand`.
fn asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let pose = |name: &str, apart: f32| {
        let thigh = |joint: &str, by: f32| SourceTrack { joint: joint.into(), rotation: Some(sampled(1.0, move |_| Quat::from_rotation_x(by))), ..SourceTrack::default() };
        let src = SourceClip {
            name: name.into(),
            duration: 1.0,
            tracks: vec![thigh("thigh_l", -apart), thigh("thigh_r", apart)],
            curves: ["contact.foot_l", "contact.foot_r"].map(|n| SourceCurve { name: n.into(), curve: sampled(1.0, |_| 1.0) }).into(),
            ..SourceClip::default()
        };
        cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap()
    };
    let mut poses = Poses(vec![pose("stride", 0.3), pose("stand", 0.0)]);
    let ron = r#"(
    params: [(name: "to", kind: Bool(false))],
    legs: [
        (name: "l", joints: [Joint("thigh_l"), Joint("shin_l"), Joint("foot_l")], contact: "contact.foot_l"),
        (name: "r", joints: [Joint("thigh_r"), Joint("shin_r"), Joint("foot_r")], contact: "contact.foot_r"),
    ],
    nodes: {
        "sm": StateMachine(
            states: [(name: "stride", node: "stride"), (name: "stand", node: "stand")],
            transitions: [(from: "stride", to: "stand", when: [IsTrue("to")], blend: Inertialize(0.15))],
        ),
        "stride": Clip(clip: "stride"),
        "stand": Clip(clip: "stand"),
    },
    layers: [(node: "sm")],
    procedural: [FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"])],
)"#;
    let graph = compile_str("steps", ron, &skeleton, &mut poses).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(poses.0.iter().find(|p| p.name == c.reference).unwrap().clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// The settle steps a body begins after a stop, with `set` over the defaults.
fn steps_begun(set: &[(&'static dyn AnyDef, Value)]) -> (StepTuning, u32) {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TransformPlugin, SfAnimPlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)));
    add_step_tunables(&mut app);
    for (def, to) in set {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.0.id(def.name()).expect("registered");
        t.0.set(id, to.clone()).expect("in range");
    }
    let asset = asset();
    let body = app.world_mut().spawn((Transform::IDENTITY, Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
    let skeleton = asset.skeleton.clone();
    app.world_mut().commands().queue(move |w: &mut bevy_ecs::world::World| {
        spawn_rig(&mut w.commands(), body, &skeleton);
        w.flush();
    });
    let to = asset.graph.param("to").unwrap();
    let mut begun = 0;
    for k in 0..120 {
        let mut a = app.world_mut().get_mut::<Animator>(body).unwrap();
        a.drive.ground = vec![Some(GroundSample { point: Vec3::ZERO, normal: Vec3::Y }); 2];
        a.instance.params.set_bool(to, k >= 30);
        app.update();
        begun += app.world().get::<Animator>(body).unwrap().output.feet.stepped;
    }
    (app.world().resource::<AnimSteps>().0, begun)
}

#[test]
fn the_step_tunables_reach_the_feet() {
    assert_eq!(STEP_TUNABLES.len(), 7);
    assert_eq!(steps_begun(&[]), (StepTuning::default(), 0), "off by default, and the feet glide");
    let on: (&dyn AnyDef, Value) = (&STEPS_ON, Value::Bool(true));
    assert_eq!(steps_begun(std::slice::from_ref(&on)).1, 2, "each foot once");
    let (set, begun) = steps_begun(&[
        on,
        (&STEPS_MIN, Value::Float(0.25)),
        (&STEPS_TIME, Value::Float(0.5)),
        (&STEPS_HEIGHT, Value::Float(0.4)),
        (&STEPS_HEIGHT_MAX, Value::Float(0.2)),
    ]);
    assert_eq!(set, StepTuning { on: true, min: 0.25, time: 0.5, height: 0.4, height_max: 0.2, ..StepTuning::default() });
    assert_eq!(begun, 2);
    // A wider threshold than the feet are off lets them stand.
    assert_eq!(steps_begun(&[(&STEPS_ON, Value::Bool(true)), (&STEPS_MIN, Value::Float(0.3))]).1, 0);
}

#[test]
fn the_start_tunables_reach_the_bodies() {
    let (set, _) = steps_begun(&[(&STEPS_START_PHASE, Value::Bool(true)), (&STEPS_START_SWING, Value::Float(0.5))]);
    assert_eq!(set, StepTuning { start_phase: true, start_swing: 0.5, ..StepTuning::default() });
}

/// `anim.steps.clip_parts` reaches every graph that names it, live: on, off, and off again by default.
#[test]
fn the_clip_parts_switch_reaches_the_graphs() {
    let skeleton = biped();
    let src = SourceClip { name: "stand".into(), duration: 1.0, ..SourceClip::default() };
    let mut poses = Poses(vec![cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap()]);
    let ron = r#"(params: [(name: "own_steps", kind: Bool(false), switch: Some("anim.steps.clip_parts"))],
        nodes: { "stand": Clip(clip: "stand") }, layers: [(node: "stand")])"#;
    let graph = compile_str("switched", ron, &skeleton, &mut poses).unwrap();
    let asset = Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), poses.0.into_iter().map(Arc::new).collect()).unwrap());
    let mut app = App::new();
    app.add_plugins((TimePlugin, TransformPlugin, SfAnimPlugin, TunablesPlugin));
    app.update();
    let body = app.world_mut().spawn((Transform::IDENTITY, Animator::new(asset))).id();
    let on = |app: &App| {
        let a = app.world().get::<Animator>(body).unwrap();
        a.instance.params.get(a.param("own_steps").unwrap())[0] > 0.5
    };
    app.update();
    assert!(!on(&app), "off in the game");
    for to in [true, false] {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.0.id("anim.steps.clip_parts").expect("registered by the animation's own plugin");
        t.0.set(id, Value::Bool(to)).unwrap();
        app.update();
        assert_eq!(on(&app), to);
    }
}
