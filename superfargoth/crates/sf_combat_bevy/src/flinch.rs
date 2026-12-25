//! The flinch of a light hit (`docs/specs/combat-hit-feel.md` "Flinch"): a [`HitLanded`] that poise held against puts a
//! [`Flinching`] on whoever was struck, player or not, and it runs out on frame time. The host shows its weights on the body
//! ([`sf_combat::flinch::PARAMS`]); a camera that follows the body tilts in first person ([`PlayerCamera::set_tilt`]).
//! Presentation: nothing of the fight reads it, it is never saved, and without a struck body nothing here runs.

use bevy_ecs::prelude::*;
use bevy_time::Time;
use sf_camera_bevy::PlayerCamera;
use sf_combat::flinch::{Flinch, FlinchTuning, flinches};

use crate::{Combatant, HitLanded};

/// `combat.flinch.*`, copied in by the host. Default: off.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct FlinchFeel(pub FlinchTuning);

/// A flinch under way, on the struck character. In its last frame every weight is 0; it is gone the frame after.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Flinching(pub Flinch);

/// `Update`: the frame's weights and the camera's tilt. A host shows them after this.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlinchSystems;

/// `CombatSystems::Apply`: light hits to [`Flinching`].
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn start(mut commands: Commands, feel: Res<FlinchFeel>, mut hits: MessageReader<HitLanded>, fighters: Query<(&Combatant, Option<&Flinching>)>) {
    if !feel.0.on {
        hits.clear();
        return;
    }
    for h in hits.read().filter(|h| flinches(h.tier, h.guard)) {
        let Ok((who, now)) = fighters.get(h.defender) else { continue };
        let mut flinch = now.map_or_else(Flinch::default, |f| f.0);
        flinch.hit(h.side, who.fight.swing.is_some(), &feel.0);
        commands.entity(h.defender).try_insert(Flinching(flinch));
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn run(mut commands: Commands, time: Res<Time>, feel: Res<FlinchFeel>, mut struck: Query<(Entity, &mut Flinching)>, mut cameras: Query<&mut PlayerCamera>) {
    for (e, mut f) in &mut struck {
        if f.0.over() {
            commands.entity(e).try_remove::<Flinching>();
            continue;
        }
        f.0.advance(time.delta_secs(), &feel.0);
        let (pitch, roll) = f.0.view(&feel.0);
        for mut cam in cameras.iter_mut().filter(|c| c.follow == e) {
            cam.set_tilt(pitch, roll);
        }
    }
}
