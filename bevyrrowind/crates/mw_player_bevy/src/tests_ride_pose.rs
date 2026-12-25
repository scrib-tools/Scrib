//! The rider sits (headless): made-up mounts as shipped, a fixture body with the shipped graph's limb IK, the real hand feed.

use std::sync::Arc;

use sf_anim::fixtures::{biped, gait};
use sf_anim::{Clip, ClipRules, CookSettings, Looping, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimTier};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_coords::WorldPos;
use sf_mount_bevy::sf_mount::{MountFile, Side};
use sf_world::{PlacementId, WorldspaceId};

use super::*;
use crate::tests_combat::armed_with;

const DT: f32 = 1.0 / 60.0;

struct Clips(Clip);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// A body whose slot has the clips `names`.
fn asset(names: &str) -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "sit", 1.0, 0.0, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let clip = cook_clip(&skeleton, &src, &ClipRules { looping: Looping::Whole, ..ClipRules::default() }, &CookSettings::default()).expect("cooks");
    let ron = r#"(
        params: [(name: "hand_ik_l", kind: Float(0.0)), (name: "hand_ik_r", kind: Float(0.0)), (name: "foot_ik_l", kind: Float(0.0)), (name: "foot_ik_r", kind: Float(0.0))],
        clips: {"walk": (source: "walk"), "seat.chair.b48.loop": (source: "s")},
        nodes: {"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "full", input: "walk", group: None, mask: None)},
        layers: [(node: "full_slot")],
        procedural: [
            HandIk(upper: Joint("upperarm_l"), lower: Joint("forearm_l"), hand: Joint("hand_l"), target: "hand_l", weight: "hand_ik_l", max_lod: 0),
            HandIk(upper: Joint("upperarm_r"), lower: Joint("forearm_r"), hand: Joint("hand_r"), target: "hand_r", weight: "hand_ik_r", max_lod: 0),
            HandIk(upper: Joint("thigh_l"), lower: Joint("shin_l"), hand: Joint("foot_l"), target: "foot_l", weight: "foot_ik_l", pole: (0.0, 0.0, 1.0), max_lod: 0),
            HandIk(upper: Joint("thigh_r"), lower: Joint("shin_r"), hand: Joint("foot_r"), target: "foot_r", weight: "foot_ik_r", pole: (0.0, 0.0, 1.0), max_lod: 0),
        ],
        slot_clips: [NAMES],
    )"#
    .replace("NAMES", names);
    let graph = compile_str("ride", &ron, &skeleton, &mut Clips(clip.clone())).expect("compiles");
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).expect("an asset"))
}

/// The player up on a `kind`, its body drawn `scale` tall.
fn up_on(kind: &str, names: &str, scale: f32) -> (App, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        app.init_resource::<MountSettings>().init_resource::<NoSeat>().register_required_components::<PlayerBody, RidePose>();
        let play = |mut animators: Query<&mut Animator>| animators.iter_mut().for_each(|mut a| a.update(DT, AnimTier::A0));
        app.add_systems(PostUpdate, (run, crate::grip::feed, play).chain());
    });
    let animator = app.world_mut().spawn((Animator::new(asset(names)), Transform::from_scale(Vec3::splat(scale)))).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    let kind = Arc::new(MountFile::shipped().expect("the shipped mounts").get(kind).expect("a kind").clone());
    let mount = app.world_mut().spawn(Mount::new(kind, PlacementId(7), WorldspaceId::new("test"), WorldPos::ORIGIN, 0.0)).id();
    app.world_mut().entity_mut(player).insert((feed, riding(mount, RidePhase::Up)));
    (app, player, animator)
}

fn riding(mount: Entity, phase: RidePhase) -> Riding {
    Riding::new(mount, phase, Side::Left)
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

/// Where a joint of the drawn body is, from the feet of the one that moves.
fn joint(app: &App, animator: Entity, name: &str) -> Vec3 {
    let (a, drawn) = (app.world().get::<Animator>(animator).expect("an animator"), app.world().get::<Transform>(animator).expect("a place"));
    drawn.transform_point(a.output.model.translation(a.asset.skeleton.find(name).expect("a joint")))
}

fn wanted(app: &App, player: Entity) -> Holds {
    app.world().get::<RidePose>(player).expect("on every player body").holds.expect("it rides")
}

const SEAT: &str = "\"seat.chair.b48.loop\"";

/// On every shipped kind, for a small and a tall body: hips on the saddle, hands on the reins, feet in the stirrups.
#[test]
fn the_rider_sits_with_its_hands_and_feet_where_the_mount_has_them() {
    for kind in ["strider", "hauler"] {
        for scale in [0.9, 1.0, 1.1] {
            let (mut app, player, animator) = up_on(kind, SEAT, scale);
            frames(&mut app, 60);
            let h = wanted(&app, player);
            let hips = 0.5 * (joint(&app, animator, "thigh_l") + joint(&app, animator, "thigh_r"));
            assert!(hips.distance(h.hips) < 0.03, "{kind} {scale}: hips {hips}, wanted {}", h.hips);
            for (name, to) in [("hand_l", h.hands[0]), ("hand_r", h.hands[1]), ("foot_l", h.feet[0]), ("foot_r", h.feet[1])] {
                let at = joint(&app, animator, name);
                assert!(at.distance(to) < 0.04, "{kind} {scale}: {name} {at}, wanted {to}");
            }
            for (knee, thigh, foot) in [("shin_l", "thigh_l", "foot_l"), ("shin_r", "thigh_r", "foot_r")] {
                let middle = 0.5 * (joint(&app, animator, thigh) + joint(&app, animator, foot));
                assert!(joint(&app, animator, knee).z > middle.z, "{kind} {scale}: a knee bends forward");
            }
        }
    }
}

/// Getting off, or losing the mount, gives the body back where it was.
#[test]
fn off_the_mount_nothing_is_left_of_it() {
    let (mut app, player, animator) = up_on("strider", SEAT, 1.0);
    frames(&mut app, 60);
    let mount = app.world().get::<Riding>(player).expect("rides").mount;
    app.world_mut().entity_mut(player).insert(riding(mount, RidePhase::Off { side: Side::Left, t_s: 0.0 }));
    app.update();
    let share = app.world().get::<RidePose>(player).expect("a pose").share;
    assert!(share > 0.5 && share < 1.0, "it eases out: {share}");
    app.world_mut().entity_mut(player).remove::<Riding>();
    frames(&mut app, 60);
    let a = app.world().get::<Animator>(animator).expect("an animator");
    assert!(a.instance.montage(a.asset.graph.slot("full").expect("a slot")).is_none());
    assert!(a.drive.ik_targets.iter().all(Option::is_none));
    assert_eq!(app.world().get::<Transform>(animator).expect("a place").translation, Vec3::ZERO);
    assert!(!app.world().get::<PlayerFeed>(player).expect("a feed").riding);
}

/// A body without the clip stands in the saddle, and it is said once.
#[test]
fn without_the_clip_it_stands() {
    let (mut app, player, animator) = up_on("strider", "", 1.0);
    frames(&mut app, 30);
    assert!(app.world().get::<RidePose>(player).expect("a pose").holds.is_none());
    assert_eq!(app.world().get::<Transform>(animator).expect("a place").translation, Vec3::ZERO);
    assert_eq!(app.world().resource::<NoSeat>().0.len(), 1);
}
