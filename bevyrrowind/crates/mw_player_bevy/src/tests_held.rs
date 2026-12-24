//! A use on the player's body (map-in-hand.md H2b): its hand targets reach the graph, and nothing of them stays once it is let go.

use std::sync::Arc;

use mw_walkers_bevy::held_host::{HeldHost, UseSpace};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{Clip, ClipRules, CookSettings, cook_clip};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller::CharacterFrame;
use sf_interaction_bevy::UseHands;
use sf_interaction_bevy::sf_interaction::Frame;

use super::*;
use crate::avatar::PlayerFeed;
use crate::tests::app;

struct Clips(Clip);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// The biped with the hand IK of the shipped graph.
fn asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let mut source = Clips(cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap());
    let ron = r#"(params: [(name: "hand_ik_l", kind: Float(0.0)), (name: "hand_ik_r", kind: Float(0.0))],
        nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")], procedural: [
            HandIk(upper: Joint("upperarm_l"), lower: Joint("forearm_l"), hand: Joint("hand_l"), target: "hand_l", weight: "hand_ik_l", max_lod: 0),
            HandIk(upper: Joint("upperarm_r"), lower: Joint("forearm_r"), hand: Joint("hand_r"), target: "hand_r", weight: "hand_ik_r", max_lod: 0),
        ])"#;
    let graph = compile_str("avatar", ron, &skeleton, &mut source).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(source.0.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

#[test]
fn a_use_lets_go_of_the_players_hands() {
    let (mut app, player) = app(60);
    app.add_systems(PostUpdate, grip::feed);
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    let mut space = UseSpace::new(WorldPos::ORIGIN);
    space.sampled = Some((CharacterFrame::new(WorldPos::ORIGIN, 0.0), Vec3::ONE));
    let target = Some((Frame { translation: Vec3::new(0.0, 1.2, 0.4), rotation: Quat::IDENTITY }, 1.0));
    app.world_mut().entity_mut(player).insert((PlayerBody, feed, space, UseHands { ik: [target; 2], ..UseHands::default() }));
    app.update();
    let hands = |app: &App| {
        let a = app.world().get::<Animator>(animator).unwrap();
        let weight = |name: &str| a.instance.params.get(a.param(name).unwrap())[0];
        let aimed = a.drive.ik_targets.iter().filter(|t| t.is_some()).count();
        ([weight("hand_ik_l"), weight("hand_ik_r")], aimed)
    };
    assert_eq!(hands(&app), ([1.0; 2], 2), "both hands on the use");
    app.world_mut().entity_mut(player).remove::<UseHands>();
    app.update();
    assert_eq!(hands(&app), ([0.0; 2], 0), "both let go");
}

/// What `sf_held_page_bevy` leaves to the game: the body is readied for a page's use, and the host goes with the page.
#[test]
fn a_page_brings_a_host_and_takes_it_away_again() {
    let mut app = App::new();
    app.add_plugins(sf_console_bevy::sf_tunables_bevy::TunablesPlugin);
    held_page::add(&mut app);
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, body, Transform::default())).id();
    let sheet = app.world_mut().spawn_empty().id();
    app.world_mut().trigger(sf_held_page_bevy::PageTaken { holder: player, sheet, use_id: RecordId::new("slate.read") });
    app.world_mut().flush();
    let world = app.world();
    assert!(world.get::<HeldHost>(player).is_some() && world.get::<UseSpace>(player).is_some() && world.get::<sf_physics_bevy::HeldAttach>(player).is_some());
    app.update();
    assert!(app.world().get::<HeldHost>(player).is_none(), "no page, no use: taken back");

    // A host that was there before stays.
    app.world_mut().entity_mut(player).insert(HeldHost::default());
    app.world_mut().trigger(sf_held_page_bevy::PageTaken { holder: player, sheet, use_id: RecordId::new("slate.read") });
    app.update();
    assert!(app.world().get::<HeldHost>(player).is_some());
}
