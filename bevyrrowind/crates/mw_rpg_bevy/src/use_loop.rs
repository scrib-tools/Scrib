//! The sound of a use that goes on (superfargoth `interaction-outcomes.md` "As built (held)"): a loop at the object for as
//! long as [`HeldUses`] has the use, then it fades and goes. Whatever ended it, leaving the world too, it ends the same way.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::IVec3;
use bevy_transform::prelude::Transform;
use sf_audio_bevy::{AudioSystems, LoopEmitter, Voice};
use sf_coords::WorldPos;
use sf_interaction_bevy::{HeldUses, HoldId, InteractionFrames, OutcomeSystems};
use sf_records::RecordId;
use sf_world::PlacementId;
use sf_world_bevy::WorldOrigin;
use sf_world_bevy::coords::origin_relative;

/// A loop that lasts as long as a held use.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldLoop {
    pub held: HoldId,
    pub target: PlacementId,
}

/// The loop `cue` of the use `held`, at `target`; [`follow`] puts it there.
pub(crate) fn start(commands: &mut Commands, cue: RecordId, held: HoldId, target: PlacementId) {
    commands.spawn((Name::new("held use loop"), LoopEmitter { cue }, HeldLoop { held, target }, Transform::default()));
}

pub(crate) fn add(app: &mut App) {
    // Before the voices: a loop that is over never gets one.
    app.add_systems(Update, follow.after(super::use_outcome::present).after(OutcomeSystems::Apply).before(AudioSystems));
}

/// Keeps each loop at its object (the origin moves), fades it when its use is over, and drops it once it is silent.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(
    uses: Option<Res<HeldUses>>,
    (frames, origin): (Res<InteractionFrames>, Option<Res<WorldOrigin>>),
    mut loops: Query<(Entity, &HeldLoop, &mut Transform, Option<&Children>)>,
    mut voices: Query<&mut Voice>,
    mut commands: Commands,
) {
    let cell = origin.map_or(IVec3::ZERO, |o| o.cell);
    for (entity, of, mut at, children) in &mut loops {
        if let Some(f) = frames.current(of.target) {
            let place = origin_relative(cell, WorldPos::from_f64(f.translation.as_dvec3()));
            at.set_if_neq(Transform::from_translation(place));
        }
        if uses.as_ref().is_some_and(|u| u.get(of.held).is_some()) {
            continue;
        }
        let mut sounds = false;
        for &child in children.into_iter().flatten() {
            if let Ok(mut voice) = voices.get_mut(child) {
                voice.target = 0.0;
                sounds = true;
            }
        }
        if !sounds {
            commands.entity(entity).despawn();
        }
    }
}
