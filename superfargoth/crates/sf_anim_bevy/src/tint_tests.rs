//! The tint seam in a headless `App` with a fake provider (`physics-tint.md` "Tests", `AN40a`): exact cap, fallbacks,
//! ready gating, ends, promotion, unload, root motion under a tint, the pre-physics target, a tunable override.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sf_anim::tint::{Refusal, TintEnd, TintKind, TintPriority, TintRequest};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::tint::{ActiveTint, TakeoverStarted, TintCapable, TintEnded, TintFallbackPlay, TintFeedback, TintPlugin, TintRequested, TintSystems, TintTarget};
use crate::tests::{spawn_plain, walk_asset};
use crate::{AnimAsset, AnimTier, Animator, PhysicsPose, SfAnimPlugin};

#[derive(Resource, Default)]
struct Log {
    fallbacks: Vec<(Entity, Refusal)>,
    ended: Vec<(Entity, TintEnd)>,
}

/// The fake provider: readies every new tint at once and shows the rest pose at the envelope's weight.
fn fake_provider(
    mut tints: Query<(Entity, &ActiveTint, &Animator, Option<&mut PhysicsPose>)>,
    mut feedback: MessageWriter<TintFeedback>,
    mut commands: Commands,
) {
    for (root, tint, animator, pose) in &mut tints {
        if !tint.ready {
            feedback.write(TintFeedback::Ready(root));
        }
        let rest: Vec<sf_anim::Trs> = animator.asset.skeleton.rest().to_vec();
        match pose {
            Some(mut p) => p.weight = tint.sample.weight,
            None => {
                commands.entity(root).insert(PhysicsPose { pose: rest, weight: tint.sample.weight, weights: Vec::new() });
            }
        }
    }
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, TunablesPlugin, SfAnimPlugin, TintPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Log>()
        .add_systems(FixedUpdate, fake_provider.in_set(TintSystems::Provider))
        .add_systems(
            Last,
            |mut f: MessageReader<TintFallbackPlay>, mut e: MessageReader<TintEnded>, mut log: ResMut<Log>| {
                log.fallbacks.extend(f.read().map(|f| (f.root, f.refusal)));
                log.ended.extend(e.read().map(|e| (e.root, e.why)));
            },
        );
    app.update();
    app
}

fn capable(app: &mut App, asset: &Arc<AnimAsset>) -> Entity {
    let e = spawn_plain(app, asset, AnimTier::A0);
    app.world_mut().entity_mut(e).insert(TintCapable);
    e
}

fn stagger(app: &mut App, root: Entity) {
    let request = TintRequest::new(TintKind::Stagger, 1.0, TintPriority::Hit, 0);
    app.world_mut().write_message(TintRequested { root, request });
}

fn tinted(app: &mut App) -> usize {
    app.world_mut().query::<&ActiveTint>().iter(app.world()).count()
}

#[test]
fn six_requests_at_cap_four() {
    let asset = walk_asset();
    let mut app = app();
    app.world_mut().write_message(SetTunable::new("anim.tint.cap", "4", SetBy::Console));
    app.update();
    let roots: Vec<Entity> = (0..6).map(|_| capable(&mut app, &asset)).collect();
    for &r in &roots {
        stagger(&mut app, r);
    }
    app.update();
    assert_eq!(tinted(&mut app), 4);
    let log = app.world().resource::<Log>();
    assert_eq!(log.fallbacks, vec![(roots[4], Refusal::Cap), (roots[5], Refusal::Cap)], "fallbacks on the same tick");
}

#[test]
fn refusals_by_provider_and_preset() {
    let asset = walk_asset();
    let mut app = app();
    let plain = spawn_plain(&mut app, &asset, AnimTier::A0);
    let far = capable(&mut app, &asset);
    app.world_mut().entity_mut(far).insert(crate::AnimLod::forced(AnimTier::A2));
    app.update(); // the forced tier is chosen in PostUpdate, after the fixed step
    stagger(&mut app, plain);
    stagger(&mut app, far);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Log>().fallbacks, vec![(plain, Refusal::Unsupported), (far, Refusal::Tier)]);
    // Classic: switched off through the store, every request is refused by the preset.
    app.world_mut().write_message(SetTunable::new("anim.tint.enabled", "false", SetBy::Console));
    app.update();
    let ok = capable(&mut app, &asset);
    stagger(&mut app, ok);
    app.update();
    assert_eq!(app.world().resource::<Log>().fallbacks.last(), Some(&(ok, Refusal::Preset)));
    assert_eq!(tinted(&mut app), 0);
}

#[test]
fn cap_override_through_the_store() {
    let asset = walk_asset();
    let mut app = app();
    app.world_mut().write_message(SetTunable::new("anim.tint.cap", "1", SetBy::Console));
    app.update();
    let a = capable(&mut app, &asset);
    let b = capable(&mut app, &asset);
    stagger(&mut app, a);
    stagger(&mut app, b);
    app.update();
    assert_eq!(tinted(&mut app), 1);
    assert_eq!(app.world().resource::<Log>().fallbacks, vec![(b, Refusal::Cap)]);
}

#[test]
fn runs_its_envelope_then_ends() {
    let asset = walk_asset();
    let mut app = app();
    let root = capable(&mut app, &asset);
    stagger(&mut app, root);
    app.update();
    let mut peak = 0.0f32;
    for _ in 0..60 {
        app.update();
        if let Some(t) = app.world().get::<ActiveTint>(root) {
            peak = peak.max(t.sample.weight);
        }
    }
    assert!((peak - 0.8).abs() < 1e-3, "stagger weight 0.8 at intensity 1: {peak}");
    assert!(app.world().get::<ActiveTint>(root).is_none());
    assert!(app.world().get::<TintTarget>(root).is_none());
    assert_eq!(app.world().resource::<Log>().ended, vec![(root, TintEnd::Time)]);
}

#[test]
fn takeover_promotes_and_unload_drops() {
    let asset = walk_asset();
    let mut app = app();
    let a = capable(&mut app, &asset);
    let b = capable(&mut app, &asset);
    stagger(&mut app, a);
    stagger(&mut app, b);
    app.update();
    app.world_mut().write_message(TakeoverStarted { root: a });
    app.world_mut().entity_mut(b).despawn();
    app.update();
    let ended = &app.world().resource::<Log>().ended;
    assert!(ended.contains(&(a, TintEnd::Promoted)) && ended.contains(&(b, TintEnd::Unloaded)), "{ended:?}");
    assert!(app.world().get::<ActiveTint>(a).is_none());
}

#[test]
fn target_is_the_animated_pose_and_root_motion_runs() {
    let asset = walk_asset();
    let mut app = app();
    let root = capable(&mut app, &asset);
    stagger(&mut app, root);
    let thigh = asset.skeleton.find("thigh_l").unwrap();
    let rest = asset.skeleton.rest()[thigh].rotation;
    let mut swung = 0;
    for _ in 0..20 {
        app.update();
        let target = app.world().get::<TintTarget>(root).map(|t| t.0.get(thigh).map(|t| t.rotation));
        if let Some(Some(r)) = target {
            swung += usize::from(r.angle_between(rest) > 0.05);
        }
    }
    assert!(swung > 5, "the target is the walk, not the provider's rest pose ({swung})");
    let z = app.world().get::<Transform>(root).unwrap().translation.z;
    assert!(z > 0.3, "root motion keeps moving a tinted root (weight > 0): {z}");
}

/// Spec "Hits: bands and combat tiers": a refused request with a blow kicks the graph's `HitReact` springs (the
/// fallback); one without a blow plays nothing.
#[test]
fn a_refused_blow_kicks_the_hit_react_springs() {
    use sf_anim::tint::TintImpulse;
    let asset = crate::tests::walk_asset_with(r#"HitReact(joints: [(Joint("spine"), 1.0), (Joint("chest"), 1.0), (Joint("head"), 1.0)], depth: 3, falloff: 0.5, gain: 0.35, max_angle: 0.5235988, halflife: 0.12, max_lod: 2)"#);
    let mut app = app();
    let kicked = spawn_plain(&mut app, &asset, AnimTier::A0);
    let still = spawn_plain(&mut app, &asset, AnimTier::A0);
    app.update();
    let blow = TintImpulse { point: Vec3::new(0.0, 1.3, 0.2), impulse: Vec3::new(0.0, 0.0, -25.0), joint: None };
    let request = TintRequest { impulse: Some(blow), ..TintRequest::new(TintKind::Stagger, 1.0, TintPriority::Hit, 0) };
    app.world_mut().write_message(TintRequested { root: kicked, request });
    stagger(&mut app, still);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Log>().fallbacks, vec![(kicked, Refusal::Unsupported), (still, Refusal::Unsupported)]);
    let reaction = |e: Entity| app.world().get::<Animator>(e).unwrap().instance.hit_reaction();
    assert!(reaction(kicked) > 0.01, "the refused blow kicked the springs: {}", reaction(kicked));
    assert!(reaction(still) < 1e-6, "no blow, no kick: {}", reaction(still));
}
