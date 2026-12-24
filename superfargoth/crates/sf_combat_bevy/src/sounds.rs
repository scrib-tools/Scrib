//! When a swing is heard (`docs/specs/combat-hit-feel.md` "Sounds"): one [`SwingCue`] per blade of a move, shortly before it can hit
//! ([`sf_combat::sounds::SoundTuning::heard`]), whether it will land or not. A swing broken off before that moment is never heard.
//! Presentation: it only reads the fight, and no camera is asked.

use bevy_ecs::prelude::*;
use sf_action_bevy::ActionCharacter;
use sf_combat::HitSource;
use sf_combat::sounds::SoundTuning;

use crate::{CombatData, Combatant};

/// `combat.sound.*`, copied in by the host.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BlowSounds(pub SoundTuning);

/// `who`'s blade starts to move, for the content's sounds.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwingCue {
    pub who: Entity,
}

/// `CombatSystems::Apply`: the swings of this tick. A shot has no blade.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn swings(sounds: Res<BlowSounds>, data: Res<CombatData>, fighters: Query<(Entity, &Combatant, &ActionCharacter)>, mut out: MessageWriter<SwingCue>) {
    for (who, c, a) in &fighters {
        let Some(swing) = c.fight.swing.as_ref().filter(|s| s.mov == a.state.mov && !c.fighter.dead()) else { continue };
        let Some(spec) = data.movesets.spec(c.fighter.moveset, swing.mov) else { continue };
        let (from, to) = a.output.clock;
        if spec.hits.iter().any(|h| h.source == HitSource::Blade && sounds.0.heard(h.start.secs(), from.secs(), to.secs())) {
            out.write(SwingCue { who });
        }
    }
}
