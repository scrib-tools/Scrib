//! A clip on the whole of a body that stands where it is, in the graph's full-body slot with the feet where they stand:
//! what an everyday gesture (`mannerism`) and an activity's clips over a spot (`standing`) play, and the person's own
//! pace they play it at ([`OwnPace`]). Both stop only a clip that is still theirs.

use bevy_ecs::prelude::*;
use sf_anim_bevy::Animator;
use sf_anim_graph::join::JoinSpec;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, MontageId, SlotId, SlotRequest};
use sf_interaction_bevy::sf_interaction::data::ClipSettle;
use sf_interaction_bevy::sf_interaction::mannerism::Person;

/// The person whose pace a walker's whole-body clips keep (`Person::pace`): the gestures' host gives it with their
/// habits; a body without plays at 1.
#[derive(Component, Clone, Debug)]
pub struct OwnPace(pub Person);

fn full_slot(a: &Animator) -> Option<SlotId> {
    a.asset.graph.slot(mw_graphs::names::slots::FULL)
}

/// Whether this body has `clip`.
pub(crate) fn has(a: &Animator, clip: &str) -> bool {
    a.asset.graph.slot_clip(clip).is_some()
}

/// Whether nothing plays on the whole body.
pub(crate) fn free(a: &Animator) -> bool {
    full_slot(a).is_some_and(|s| a.instance.montage(s).is_none())
}

pub(crate) fn plays(a: &Animator, id: MontageId) -> bool {
    full_slot(a).is_some_and(|s| a.instance.montage(s).is_some_and(|m| m.id == id))
}

/// How a clip is played.
#[derive(Clone, Copy, Debug)]
pub(crate) struct How {
    pub rate: f32,
    pub blend_s: f32,
    pub settle: ClipSettle,
    /// Again and again (a clip without a loop range: once).
    pub loops: bool,
}

/// Plays `clip` in place of what plays there. `Err`: why not.
pub(crate) fn play(a: &mut Animator, clip: &str, how: How) -> Result<MontageId, String> {
    let slot = full_slot(a).ok_or("this body has no full-body slot")?;
    let asset = a.asset.clone();
    let bound = asset.graph.slot_clip(clip).ok_or("this body has no such clip")?;
    let req = SlotRequest {
        rate: how.rate,
        loops: if how.loops { LOOP_FOREVER } else { 0 },
        blend_in: how.blend_s,
        blend_out: how.blend_s,
        settle_in: how.settle.enter,
        settle_out: how.settle.leave,
        keep_feet: true,
        ..SlotRequest::new(MontageClip::Bound(bound))
    };
    a.instance.play_slot(&asset.binding(), slot, req).map_err(|e| e.to_string())
}

/// Blends `id` out, if it still plays.
pub(crate) fn stop(a: &mut Animator, id: MontageId, blend_s: f32, settle: ClipSettle) {
    let asset = a.asset.clone();
    if plays(a, id)
        && let Some(slot) = full_slot(a)
    {
        a.instance.stop_slot(&asset.binding(), slot, JoinSpec::new(blend_s, settle.leave));
    }
}
