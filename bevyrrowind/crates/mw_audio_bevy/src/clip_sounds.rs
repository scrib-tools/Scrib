//! The sounds a fighter's own clips name (`Sound: <id>` text keys, `mw_anim::events::SOUND`), on the body: the pull and the
//! release of a shot, as the clip has them (superfargoth combat-delivery.md "Sounds of a shot"). For a body whose weapon class
//! shoots; a melee class's clips stay as silent as they were.
//!
//! - Only a move's clip (a montage) is heard. It fires each key once whatever else blends, so its weight is not asked: a key in
//!   the first frames, while the clip still blends in, would be lost. A walk's `Sound:` keys are not this module's.
//! - The first-person arms play the same clips beside the body: they are nobody's ([`stepper`]).

use bevy_ecs::prelude::*;
use bevy_log::debug;
use mw_player_bevy::combat::{ArmedClass, PlayerCombat, Wielded};
use sf_anim_bevy::AnimEvent;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_character_bevy::ViewArms;
use sf_records::RecordId;

use crate::steps::stepper;

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn anim_sounds(
    mut events: MessageReader<AnimEvent>,
    combat: Option<Res<PlayerCombat>>,
    bodies: Query<(Entity, &Wielded)>,
    (parents, arms): (Query<&ChildOf>, Query<(), With<ViewArms>>),
    mut play: MessageWriter<PlaySound>,
) {
    let Some(combat) = combat else {
        events.clear();
        return;
    };
    for e in events.read().filter(|e| e.montage.is_some() && &*e.name == mw_anim::events::SOUND) {
        let Some(cue) = e.payload.as_deref() else { continue };
        let Some((body, wielded)) = stepper(e.entity, &parents, &arms, |b| bodies.get(b).ok()) else { continue };
        if combat.classes.get(wielded.class).is_some_and(ArmedClass::shoots) {
            debug!("audio: {body}'s clip plays {cue}");
            play.write(PlaySound { cue: RecordId::new(cue), at: SoundAt::Entity(body) });
        }
    }
}
