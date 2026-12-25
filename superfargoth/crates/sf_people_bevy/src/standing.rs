//! A clip on the whole of a body that stands where it is: an everyday gesture (the game's) and, with [`SpotClips`],
//! what an activity plays over a base at a spot ([`crate::activity`], "Clips over a spot"). Both play it the same way: in the
//! graph's full-body slot, with the person's own pace and the gestures' blend, the feet where they stand, and both stop only
//! a clip that is still theirs.
//!
//! The activity host says what should play ([`SpotClips`], on its component); [`play_spot_clips`] plays it right after, the
//! one place that writes the [`Animator`] for it.

use bevy_ecs::prelude::*;
use sf_anim_bevy::Animator;
use sf_anim_graph::join::JoinSpec;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, MontageId, SlotId, SlotRequest};
use sf_ai_bevy::AiActor;
use sf_controller_bevy::Mover;
use sf_interaction_bevy::mannerism::MannerismSettings;
use sf_interaction_bevy::sf_interaction::data::ClipSettle;
use sf_interaction_bevy::sf_interaction::mannerism::Person as Habits;

use crate::activity::WalkerActivity;
use crate::names::slots;

fn full_slot(a: &Animator) -> Option<SlotId> {
    a.asset.graph.slot(slots::FULL)
}

/// Whether this body has `clip`.
pub fn has(a: &Animator, clip: &str) -> bool {
    a.asset.graph.slot_clip(clip).is_some()
}

/// Whether nothing plays on the whole body.
pub fn free(a: &Animator) -> bool {
    full_slot(a).is_some_and(|s| a.instance.montage(s).is_none())
}

pub fn plays(a: &Animator, id: MontageId) -> bool {
    full_slot(a).is_some_and(|s| a.instance.montage(s).is_some_and(|m| m.id == id))
}

/// How a clip is played.
#[derive(Clone, Copy, Debug)]
pub struct How {
    pub rate: f32,
    pub blend_s: f32,
    pub settle: ClipSettle,
    /// Again and again (a clip without a loop range: once).
    pub loops: bool,
}

/// Plays `clip` in place of what plays there. `Err`: why not.
pub fn play(a: &mut Animator, clip: &str, how: How) -> Result<MontageId, String> {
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
pub fn stop(a: &mut Animator, id: MontageId, blend_s: f32, settle: ClipSettle) {
    let asset = a.asset.clone();
    if plays(a, id)
        && let Some(slot) = full_slot(a)
    {
        a.instance.stop_slot(&asset.binding(), slot, JoinSpec::new(blend_s, settle.leave));
    }
}

/// Where a clip that is played once is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Once {
    Asked,
    Plays,
    Over,
    Failed(String),
}

/// What an activity plays over its base at a spot.
#[derive(Debug, Default)]
pub struct SpotClips {
    /// The base's loop.
    pub hold: Option<String>,
    /// A clip over it, in its place.
    pub once: Option<(String, Once)>,
    /// Neither now: the body walks, greets somebody or holds a light up.
    pub off: bool,
    now: Option<Playing>,
}

#[derive(Debug)]
struct Playing {
    animator: Entity,
    id: MontageId,
    once: bool,
    blend_s: f32,
}

impl SpotClips {
    /// The clip that plays now, and whether it is played once.
    pub fn playing(&self) -> Option<(&str, bool)> {
        let once = self.now.as_ref()?.once;
        let clip = if once { self.once.as_ref().map(|o| &o.0) } else { self.hold.as_ref() };
        clip.map(|c| (c.as_str(), once))
    }

    fn goes_on(&self, p: &Playing) -> bool {
        !self.off && if p.once { self.once.as_ref().is_some_and(|o| o.1 == Once::Plays) } else { self.hold.is_some() }
    }

    fn step(&mut self, animator: &mut Mut<Animator>, (entity, turning): (Entity, bool), how: How) {
        if let Some(p) = self.now.take() {
            if p.animator == entity && plays(animator, p.id) && self.goes_on(&p) {
                self.now = Some(p);
            } else {
                if p.animator == entity {
                    stop(animator, p.id, p.blend_s, how.settle);
                }
                // Played out, or cut: it does not begin again.
                if let Some((_, state)) = self.once.as_mut().filter(|o| p.once && o.1 == Once::Plays) {
                    *state = Once::Over;
                }
            }
        }
        // The drawn body may still turn by its own clip, and a clip somebody else began plays out.
        if self.off || turning || !(self.now.is_some() || free(animator)) {
            return;
        }
        let begun = match &mut self.once {
            Some((clip, state)) if *state == Once::Asked => {
                let got = play(animator, clip, how);
                *state = got.as_ref().map_or_else(|why| Once::Failed(why.clone()), |_| Once::Plays);
                got.ok().map(|id| (id, true))
            }
            _ if self.now.is_some() => return,
            _ => {
                let Some(clip) = &self.hold else { return };
                let got = play(animator, clip, How { loops: true, ..how }).ok();
                if got.is_none() {
                    self.hold = None;
                }
                got.map(|id| (id, false))
            }
        };
        if let Some((id, once)) = begun {
            self.now = Some(Playing { animator: entity, id, once, blend_s: how.blend_s });
        }
    }
}

/// `FixedUpdate`, right after the activities: plays, replaces and stops their clips (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn play_spot_clips(
    set: Option<Res<MannerismSettings>>,
    mut bodies: Query<(&mut WalkerActivity, &Mover, &AiActor)>,
    mut animators: Query<&mut Animator>,
) {
    let set = set.map_or_else(MannerismSettings::default, |s| *s);
    for (mut w, mover, actor) in &mut bodies {
        let Some((entity, mut animator)) = mover.animator.and_then(|a| Some((a, animators.get_mut(a).ok()?))) else { continue };
        // Its own pace, the one of its gestures: of its key alone, whenever it came.
        let rate = Habits::new(actor.0.0, 0).pace(&set.habits);
        let how = How { rate, blend_s: set.blend_s, settle: ClipSettle::default(), loops: false };
        w.clips.step(&mut animator, (entity, mover.turning()), how);
    }
}

/// An activity that is over, or lost with its body, leaves no clip of its own.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn stop_on_remove(removed: On<Remove<WalkerActivity>>, runs: Query<&WalkerActivity>, mut animators: Query<&mut Animator>) {
    let Some(p) = runs.get(removed.entity).ok().and_then(|w| w.clips.now.as_ref()) else { return };
    if let Ok(mut a) = animators.get_mut(p.animator) {
        stop(&mut a, p.id, p.blend_s, ClipSettle::default());
    }
}
