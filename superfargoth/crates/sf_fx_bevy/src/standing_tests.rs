//! What stands and burns on ([`StandingFx`]): how much runs for it, counted, on the real renderer (llvmpipe will do).

use bevy::camera::primitives::Aabb;
use bevy_hanabi::EffectProperties;

use super::*;
use crate::{FxSource, StandingFx, StandingStats};

/// A flame that is there from its first frame: 20 alive on average, 1 s each.
pub(super) fn torch() -> EmitterDef {
    EmitterDef { speed: (0.2, 0.4), size_m: vec![(0.0, 0.2)], capacity: 20, ..card(Spawn::Rate(20.0), GREEN, 1.0) }
}

pub(super) fn effect(emitter: EmitterDef) -> Arc<EffectDef> {
    let def = EffectDef { max_distance_m: 60.0, emitters: vec![emitter] };
    def.check().unwrap();
    Arc::new(def)
}

impl Stage {
    pub(super) fn stand(&mut self, effect: &Arc<EffectDef>, at: DVec3) -> Entity {
        let fx = StandingFx { effect: FxSource::Made(effect.clone()), offset: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 };
        self.app.world_mut().spawn((fx, to_grid(WorldPos::from_f64(EYE + at)), Visibility::Inherited, ChildOf(self.root))).id()
    }

    pub(super) fn standing(&self) -> StandingStats {
        *self.app.world().resource::<StandingStats>()
    }

    /// Until nothing changes any more: compiled, seated, born.
    pub(super) fn settle(&mut self) {
        let begin = Instant::now();
        let mut calm = 0;
        while calm < 20 {
            let before = self.standing();
            self.run(1);
            assert_eq!(failures(&self.app), Vec::<String>::new());
            // The ones that simulate too: births wait for them.
            let cache = self.app.sub_app(RenderApp).world().resource::<PipelineCache>();
            let computes = cache.pipelines().filter(|p| matches!(p.descriptor, PipelineDescriptor::ComputePipelineDescriptor(_)));
            let cold = compiling(&self.app) || computes.into_iter().any(|p| matches!(p.state, CachedPipelineState::Queued | CachedPipelineState::Creating(_)));
            calm = if before == self.standing() && !cold { calm + 1 } else { 0 };
            assert!(begin.elapsed() < Duration::from_secs(120), "{before:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

#[derive(Resource, Default)]
struct Touched(usize);

type Written = Or<(Changed<EffectProperties>, Changed<Aabb>, Changed<Transform>, Changed<Visibility>)>;

fn count(q: Query<(), Written>, mut touched: ResMut<Touched>) {
    touched.0 += q.iter().count();
}

/// A hundred of one kind in view: a few instances, and a hundred frames in which nothing of theirs is written. They need no
/// `fx.enabled`: whoever made the effect has the switch.
#[test]
fn a_hundred_alike_cost_a_few_instances_and_nothing_while_they_stand() {
    let mut stage = Stage::new(Vec::new());
    stage.tune("fx.enabled", "false");
    let fire = effect(torch());
    for i in 0..100 {
        stage.stand(&fire, DVec3::new(f64::from(i % 10) - 4.5, f64::from(i / 10) * 0.7 - 3.0, -10.0));
    }
    stage.app.init_resource::<Touched>().add_systems(Last, count);
    stage.settle();
    let was = stage.standing();
    eprintln!("a hundred in view: {was:?}");
    assert_eq!((was.emitters, was.burning, was.simulated), (100, 100, was.instances));
    assert!(was.instances <= 10, "{was:?}");
    stage.app.world_mut().resource_mut::<Touched>().0 = 0;
    stage.run(100);
    let touched = stage.app.world().resource::<Touched>().0;
    assert_eq!((stage.standing(), touched), (was, 0), "a hundred idle frames");
    // The other arm: each its own; the budget holds.
    stage.tune("fx.share_m", "0");
    stage.settle();
    eprintln!("not shared: {:?}", stage.standing());
    assert_eq!(stage.standing().instances, 64);
}

/// Behind the eye they stand still, far away they have no instance; whoever comes near burns without being asked for again. Nothing
/// is left of those that go.
#[test]
fn the_unseen_and_the_far_rest() {
    let mut stage = Stage::new(Vec::new());
    let fire = effect(torch());
    let behind: Vec<_> = (0..50).map(|i| stage.stand(&fire, DVec3::new(f64::from(i) * 0.1, 0.0, 30.0))).collect();
    let far: Vec<_> = (0..50).map(|i| stage.stand(&fire, DVec3::new(f64::from(i) * 0.1, 0.0, -300.0))).collect();
    stage.settle();
    let was = stage.standing();
    eprintln!("behind and far: {was:?}");
    assert_eq!((was.emitters, was.burning, was.simulated), (100, 50, 0));
    let came = to_grid(there(0.0, 0.0));
    stage.app.world_mut().entity_mut(far[0]).insert(came);
    stage.settle();
    assert_eq!((stage.standing().burning, stage.standing().simulated), (51, 1), "{:?}", stage.standing());
    for entity in behind.into_iter().chain(far) {
        stage.app.world_mut().despawn(entity);
    }
    stage.run(3);
    let left = stage.standing();
    assert_eq!((left.emitters, left.groups, left.instances), (0, 0, 0));
    assert_eq!(stage.app.world_mut().query::<&EffectProperties>().iter(stage.app.world()).count(), 0);
}

/// Seen for the first time it already burns; of two on one instance the one that goes takes its flame along, the other stays. The
/// emitter's own pull turns with it.
#[test]
#[ignore = "needs a GPU adapter"]
fn born_burning_and_gone_at_once() {
    let mut stage = Stage::new(Vec::new());
    // Pulled 2 m along its own +Y in its life; a slow stream: without its past there would be one card after a second.
    let fire = effect(EmitterDef { speed: (0.0, 0.0), life_s: (4.0, 4.0), pull: [0.0, 0.25, 0.0], ..torch() });
    let fire = effect(EmitterDef { spawn: Spawn::Rate(5.0), ..fire.emitters[0].clone() });
    let left = stage.stand(&fire, DVec3::new(-3.0, 0.0, -10.0));
    let right = stage.stand(&fire, DVec3::new(2.0, 0.0, -10.0));
    // Lying on its side: +Y to the right.
    stage.app.world_mut().get_mut::<StandingFx>(right).unwrap().turn = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    let begin = Instant::now();
    while stage.shoot().lit() == 0 {
        assert!(begin.elapsed() < Duration::from_secs(120), "{:?}", stage.standing());
        stage.run(1);
    }
    let shot = stage.shoot();
    eprintln!("first seen: {} lit, {:?}", shot.lit(), stage.standing());
    assert!(shot.at(-3.0, 1.0, 8)[1] > 60, "nothing up the left one");
    assert!(shot.at(3.0, 0.0, 8)[1] > 60, "nothing along the right one");
    assert_eq!((shot.at(-3.0, -1.0, 8)[1], shot.at(2.0, 1.0, 8)[1]), (0, 0), "where nothing pulls");
    stage.app.world_mut().despawn(left);
    stage.run(3);
    let shot = stage.shoot();
    assert_eq!(shot.at(-3.0, 1.0, 20)[1], 0, "its flame stayed");
    assert!(shot.at(3.0, 0.0, 8)[1] > 60, "the other went out");
}

/// Every shader that is shared compiles and draws in its place.
#[test]
#[ignore = "needs a GPU adapter"]
fn every_shared_shader_draws() {
    let mut stage = Stage::new(Vec::new());
    let mut places = Vec::new();
    let mut right = -4.2;
    for blend in [Blend::Blend, Blend::Add] {
        for facing in [Facing::Camera, Facing::Velocity] {
            for texture in [None, Some("half.png".to_owned())] {
                let fire = effect(EmitterDef { blend, facing, texture, speed: (0.0, 0.0), size_m: vec![(0.0, 0.5)], ..torch() });
                stage.stand(&fire, DVec3::new(f64::from(right), 0.0, -10.0));
                places.push((right, fire));
                right += 1.2;
            }
        }
    }
    stage.settle();
    stage.run(10);
    let shot = stage.shoot();
    assert_eq!(stage.standing().instances, 8);
    for (right, fire) in places {
        assert!(shot.at(right - 0.1, 0.0, 1)[1] > 60, "{:?}: nothing drawn", fire.emitters[0]);
    }
}

/// Carried from one cube into the next it goes on burning, and what it left lives out on the old instance; then only one is left. Put
/// somewhere else at once, nothing of it stays behind.
#[test]
#[ignore = "needs a GPU adapter"]
fn carried_and_put_elsewhere() {
    let mut stage = Stage::new(Vec::new());
    stage.tune("fx.share_m", "2");
    let fire = effect(EmitterDef { speed: (0.0, 0.0), ..torch() });
    let hand = stage.stand(&fire, DVec3::new(-5.0, 0.0, -10.0));
    stage.settle();
    let mut most = 0;
    for i in 0..60 {
        let to = to_grid(there(f64::from(i) * 0.05 - 5.0, 0.0));
        stage.app.world_mut().entity_mut(hand).insert(to);
        stage.run(1);
        assert_eq!(stage.standing().emitters, 1);
        most = most.max(stage.standing().groups);
    }
    assert!(most >= 2, "never two: {most}");
    stage.run(80);
    assert_eq!((stage.standing().groups, stage.standing().burning), (1, 1));
    assert!(stage.shoot().at(-2.0, 0.0, 3)[1] > 60);
    let to = to_grid(there(4.0, 0.0));
    stage.app.world_mut().entity_mut(hand).insert(to);
    stage.run(4);
    let shot = stage.shoot();
    assert_eq!(shot.at(-2.0, 0.0, 8)[1], 0, "left behind");
    assert!(shot.at(4.0, 0.0, 4)[1] > 60, "not there at once");
}

/// `size` is one more scale: the same effect twice as large reaches twice as far, live.
#[test]
fn a_larger_one_reaches_farther() {
    let mut stage = Stage::new(Vec::new());
    let torch = stage.stand(&effect(torch()), DVec3::new(0.0, 0.0, -10.0));
    stage.settle();
    let reach = |stage: &mut Stage| {
        let world = stage.app.world_mut();
        world.query_filtered::<&Aabb, With<EffectProperties>>().single(world).expect("one instance").half_extents.max_element()
    };
    let was = reach(&mut stage);
    stage.app.world_mut().get_mut::<StandingFx>(torch).unwrap().size = 2.0;
    stage.settle();
    let is = reach(&mut stage);
    assert!((is / was - 2.0).abs() < 0.1, "{was} m, then {is} m");
}
