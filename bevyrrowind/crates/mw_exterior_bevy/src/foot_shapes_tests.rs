use std::time::Duration;

use bevy::math::DVec3;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use mw_world::foot_prints::PrintRule;
use sf_anim::fixtures::{biped, gait, quadruped};
use sf_anim::{
    Clip, ClipRules, CookSettings, Looping, RigHints, RigProfile, RootMotionMode, RootMotionRules, Skeleton, cook_clip, detect_profile,
};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_anim_graph::{CompileSource, compile_str};
use sf_character::{CharacterState, OutfitKey};
use sf_character_bevy::{OutfitCacheKey, SmoothBodies};
use sf_coords::WorldPos;
use sf_surface_bevy::sf_surface::print::Picture;
use sf_surface_bevy::{KickupSettings, PrintMark, PrintSettings, SurfaceOrigin, SurfaceSettings, TrailStamp};
use sf_terrain_bevy::TerrainHeightsMap;
use sf_terrain_bevy::sf_terrain::{HeightTile, ResidentTile, TerrainHeights, TileCoord};
use sf_world_bevy::ActiveWorldspace;

use super::*;

/// The game's own files: every shape draws, every rule names one that is there, and a rule uses each of the five.
#[test]
fn every_rule_names_a_shape_that_draws() {
    let db = mw_mods::base_record_db();
    let shapes: Vec<RecordId> = db.iter::<PrintShape>().map(|(id, _)| id.clone()).collect();
    for (id, shape) in db.iter::<PrintShape>() {
        let picture = Picture::of(shape).unwrap_or_else(|| panic!("{id:?} draws nothing"));
        assert!(picture.texels.iter().any(|t| t[1] > 200), "{id:?} presses nothing");
    }
    let used: Vec<RecordId> = db.iter::<PrintRule>().filter(|(_, r)| !r.shape.is_empty()).map(|(_, r)| RecordId::new(&r.shape)).collect();
    assert!(used.iter().all(|s| shapes.contains(s)), "{used:?} of {shapes:?}");
    for name in ["boot", "bare", "paw", "claw", "hoof"] {
        assert!(used.contains(&RecordId::new(&format!("print/{name}"))), "{name}");
    }
}

struct Walk(Clip, Skeleton);

impl CompileSource for Walk {
    fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, Clip), String> {
        Ok((sf_bake::ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
    fn profile(&mut self) -> Result<Option<RigProfile>, String> {
        detect_profile(&self.1, &RigHints::default()).map(Some).map_err(|e| e.to_string())
    }
}

fn walker(skeleton: Skeleton, legs: &[(&str, &str, f32)]) -> Arc<AnimAsset> {
    let src = gait(&skeleton, "walk", 1.0, 1.0, 0.3, 0.6, legs);
    let rules = ClipRules { looping: Looping::Whole, root_motion: RootMotionRules { mode: RootMotionMode::Drive, ..RootMotionRules::default() }, ..ClipRules::default() };
    let clip = cook_clip(&skeleton, &src, &rules, &CookSettings::default()).unwrap();
    let ron = r#"(profile_limbs: Support, nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")])"#;
    let graph = compile_str("walk", ron, &skeleton, &mut Walk(clip.clone(), skeleton.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// Two seconds of a made-up body at the origin of made-up ground, its rule from a made-up record: the marks of its feet.
fn marks_of(asset: Arc<AnimAsset>, on: bool) -> (Vec<PrintMark>, usize) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    mw_world::foot_prints::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, RecordId::new("ann"), tes3::esp::Npc { id: "ann".into(), race: "zorp".into(), ..Default::default() }).unwrap();
    db.define(src, RecordId::new("race.zorp"), PrintRule { shape: "flipper".into(), size: 1.5 }).unwrap();

    let ws = sf_world::WorldspaceId::new("made up");
    let mut heights = TerrainHeights::new();
    heights.insert(Arc::new(ResidentTile::new(HeightTile::flat(TileCoord::new(0, 0, 0), 0.0))));
    let mut ground = TerrainHeightsMap::default();
    ground.0.insert(ws.clone(), heights);

    let mut app = App::new();
    app.add_plugins((TimePlugin, SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws)))
        .insert_resource(ground)
        .insert_resource(SurfaceSettings::default())
        .insert_resource(KickupSettings { on: false })
        .insert_resource(SurfaceOrigin(WorldPos::from_f64(DVec3::ZERO)))
        .insert_resource(PrintSettings { on, ..PrintSettings::default() })
        .add_message::<TrailStamp>()
        .add_message::<PrintMark>()
        .add_systems(PostUpdate, crate::trails::foot_stamps.after(sf_anim_bevy::AnimSystems::Apply));
    add(&mut app, &Arc::new(db));
    let body = app.world_mut().spawn((Transform::IDENTITY, GlobalTransform::IDENTITY, Animator::new(asset), AnimLod::forced(AnimTier::A0))).id();
    let key = OutfitCacheKey { skeleton: "made_up".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let dressed = CharacterBody { body, skeleton: "made_up".into(), key, outfit: Default::default(), meshes: vec![], cloth_joints: vec![] };
    app.world_mut().spawn((Character::Record { kind: "NPC_".into(), id: RecordId::new("ann"), state: CharacterState::default() }, dressed));
    let (mut marks, mut stamps) = (Vec::new(), 0);
    for _ in 0..120 {
        app.update();
        marks.extend(app.world().resource::<Messages<PrintMark>>().iter_current_update_messages().cloned());
        stamps += app.world().resource::<Messages<TrailStamp>>().iter_current_update_messages().count();
    }
    (marks, stamps)
}

fn sides_are_right(marks: &[PrintMark]) {
    for left in [true, false] {
        assert!(marks.iter().filter(|m| m.left == left).count() >= 2, "left {left}: {marks:?}");
    }
    for m in marks {
        assert_eq!((&m.shape, m.scale), (&RecordId::new("flipper"), 1.5));
        // The body faces +Z: its left is +X.
        assert_eq!(m.left, m.at.to_f64().x > 0.0, "{m:?}");
    }
}

#[test]
fn a_walker_presses_left_and_right_marks_of_its_shape() {
    let legs = [("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)];
    let (marks, stamps) = marks_of(walker(biped(), &legs), true);
    sides_are_right(&marks);
    assert!(stamps >= marks.len(), "the oval stays under every print");
    let (marks, stamps) = marks_of(walker(biped(), &legs), false);
    assert!(marks.is_empty() && stamps > 0, "off: only ovals");
}

#[test]
fn four_legs_press_four_sides() {
    let legs = [("thigh_l", "paw_l", 0.0), ("thigh_r", "paw_r", 0.5), ("upper_l", "wrist_l", 0.25), ("upper_r", "wrist_r", 0.75)];
    let (marks, _) = marks_of(walker(quadruped(1.0), &legs), true);
    sides_are_right(&marks);
    let front = |m: &&PrintMark| m.at.to_f64().z > 0.2;
    assert!(marks.iter().any(|m| front(&m)) && marks.iter().any(|m| !front(&m)), "front and hind feet: {marks:?}");
}
