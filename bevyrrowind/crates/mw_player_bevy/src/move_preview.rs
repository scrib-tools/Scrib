//! A one-shot move preview on the player avatar (`AN37b`, owner check `ANIM-13`): a test scene names a graph slot,
//! the avatar plays its clip once in the full-body montage slot, in place, and hands back to locomotion. Used by
//! `level-sparring` to cycle the key-pose combat moves (`mw_graphs::poses`) before any rule plays them (backstep and
//! knockdown `C2c`, guards `C2b2`, parry and riposte `C2d`, kick `C9`, jumping attack `C3c`, the parried recoil). In
//! place: the moves' root travel moves the body only once their rows drive it.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_anim::RootMotionMode;
use sf_anim_bevy::Animator;
use sf_anim_graph::{MontageClip, SlotId, SlotRequest};

use crate::avatar::{PlayerFeed, TRAVERSAL_BLEND_IN, TRAVERSAL_BLEND_OUT};

/// The key-pose move slots of the humanoid graph (`mw_graphs` `sources.ron`, `AN37`), in preview order.
pub const POSE_MOVES: [&str; 9] = [
    "dodge.backstep",
    "guard.sword_1h.hold",
    "parry.sword_1h",
    "riposte.sword_1h",
    "react.parried",
    "kick.front",
    "attack.sword_1h.jump",
    "guard.sword_2h.hold",
    "guard.shield.hold",
];

/// A move the scene asked for (taken next update) and the last one started.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct MovePreview {
    pub request: Option<String>,
    pub playing: Option<String>,
}

/// Adds the preview.
pub fn add(app: &mut App) {
    app.init_resource::<MovePreview>().add_systems(Update, play_requested);
}

/// Plays graph slot `name` in the avatar's full-body montage slot, once, in place.
pub fn play_move(a: &mut Animator, name: &str) -> Result<SlotId, String> {
    let asset = a.asset.clone();
    let graph = &asset.graph;
    let slot = graph.slot(mw_graphs::names::slots::FULL).ok_or("the graph has no full-body slot")?;
    let clip = graph.slot_clip(name).ok_or_else(|| format!("the graph has no clip for {name}"))?;
    let req = SlotRequest {
        root_motion: RootMotionMode::Ignore,
        // The traversal slot's blends: a preview hands over like a played move.
        blend_in: TRAVERSAL_BLEND_IN,
        blend_out: TRAVERSAL_BLEND_OUT,
        priority: 2,
        ..SlotRequest::new(MontageClip::Bound(clip))
    };
    a.instance.play_slot(&asset.binding(), slot, req).map_err(|e| e.to_string())?;
    Ok(slot)
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn play_requested(mut preview: ResMut<MovePreview>, bodies: Query<&PlayerFeed>, mut animators: Query<&mut Animator>) {
    let Some(name) = preview.request.take() else { return };
    let Some(mut a) = bodies.iter().find_map(|f| f.animator).and_then(|e| animators.get_mut(e).ok()) else {
        bevy_log::warn!("move preview: no player avatar to play {name}");
        preview.playing = None;
        return;
    };
    match play_move(&mut a, &name) {
        Ok(_) => preview.playing = Some(name),
        Err(e) => {
            bevy_log::warn!("move preview: {name} did not start ({e})");
            preview.playing = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_anim::fixtures::biped;
    use sf_anim::{Clip, ClipRules, CookSettings, Skeleton, cook_clip};
    use sf_anim_bevy::{AnimAsset, AnimTier};
    use sf_anim_graph::{CompileSource, compile_str};
    use sf_bake::ProductKey;

    use super::*;

    struct Clips(Clip);

    impl CompileSource for Clips {
        fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
            Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }

    fn clip(skeleton: &Skeleton) -> Clip {
        let src = sf_anim::fixtures::gait(skeleton, "move", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
        cook_clip(skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap()
    }

    /// A graph with the full-body slot and every pose-move slot.
    fn animator() -> Animator {
        let skeleton = biped();
        let clip = clip(&skeleton);
        let clips: Vec<String> = POSE_MOVES.iter().map(|m| format!("{m:?}: (source: \"{m}\")")).collect();
        let slots: Vec<String> = POSE_MOVES.iter().map(|m| format!("{m:?}")).collect();
        let ron = format!(
            r#"(clips: {{"idle": (source: "idle"), {}}},
                nodes: {{"idle": Clip(clip: "idle"), "full_slot": Slot(slot: "full", input: "idle", group: None, mask: None)}},
                layers: [(node: "full_slot")],
                slot_clips: [{}])"#,
            clips.join(", "),
            slots.join(", ")
        );
        let graph = compile_str("preview", &ron, &skeleton, &mut Clips(clip.clone())).unwrap();
        let bound = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
        Animator::new(Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), bound).unwrap()))
    }

    /// Each move starts in the full-body slot from its own start and plays out; a name the graph lacks refuses.
    #[test]
    fn each_pose_move_plays_once_in_the_full_body_slot() {
        for name in POSE_MOVES {
            let mut a = animator();
            let slot = play_move(&mut a, name).unwrap_or_else(|e| panic!("{name}: {e}"));
            a.update(0.1, AnimTier::A0);
            let m = a.instance.montage(slot).unwrap_or_else(|| panic!("{name} plays"));
            assert!((m.time - 0.1).abs() < 1e-3, "{name}: playhead {}", m.time);
            for _ in 0..40 {
                a.update(0.1, AnimTier::A0);
            }
            assert!(a.instance.montage(slot).is_none(), "{name} plays once and hands back");
        }
        assert!(play_move(&mut animator(), "no.such.move").is_err());
    }
}
