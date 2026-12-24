//! Made-up dressed people for this crate's tests: a synthetic biped on a real animator, no install, no renderer.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_transform::prelude::*;
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, cook_clip};
use sf_anim_bevy::{AnimAsset, Animator, spawn_rig};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_character::OutfitKey;
use sf_character_bevy::{CharacterBody, OutfitCacheKey, SmoothBodies};

struct Walk(sf_anim::Clip);

impl CompileSource for Walk {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// The biped on a walk, its graph carrying `curves` besides its own.
pub fn asset(curves: &[&str]) -> Arc<AnimAsset> {
    let skeleton = biped();
    let walk = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let clip = cook_clip(&skeleton, &walk, &ClipRules::default(), &CookSettings::default()).unwrap();
    let ron = r#"(nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")])"#;
    let mut graph = compile_str("walk", ron, &skeleton, &mut Walk(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    graph.curves.extend(curves.iter().map(|c| (*c).to_owned()));
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// A body under `root` with its rig and, when `posed`, its animator.
pub fn body(world: &mut World, root: Entity, asset: &Arc<AnimAsset>, posed: bool) -> Entity {
    let body = world.spawn((Transform::IDENTITY, ChildOf(root))).id();
    let skeleton = Arc::clone(&asset.skeleton);
    world.run_system_once(move |mut commands: Commands| { spawn_rig(&mut commands, body, &skeleton); }).unwrap();
    if posed {
        world.entity_mut(body).insert(Animator::new(Arc::clone(asset)));
    }
    body
}

/// What a root wears on `body`, with `meshes`.
pub fn worn(body: Entity, meshes: Vec<Entity>) -> CharacterBody {
    let key = OutfitCacheKey { skeleton: "made_up".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    CharacterBody { body, skeleton: "made_up".into(), key, outfit: Arc::default(), meshes, cloth_joints: Vec::new() }
}

/// A dressed person: root and body.
pub fn person(world: &mut World, asset: &Arc<AnimAsset>) -> (Entity, Entity) {
    let root = world.spawn(Transform::IDENTITY).id();
    let body = body(world, root, asset, true);
    world.entity_mut(root).insert(worn(body, Vec::new()));
    (root, body)
}
