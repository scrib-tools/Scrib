//! The talk lab's voice keys (owner check DJ-7; `levels/talk-lab.ron`): the NPC nearest the
//! player says its Morrowind Thief or Attack voice line through the real bark queue
//! ([`super::barks`]: compiled Voice rules, gaps, subtitle toast, presenter).
//!
//! Named stand-ins: in the game these cues come from crime's theft witnesses (`OffenceDef.say`,
//! crime `LW9a`) and the AI's combat start (`AI30`), neither built on this branch; the keys send the
//! same [`BarkCue`] those emitters will, so the check sees the voice side as the game will run it.
//! Removal path: the keys stay as lab controls; nothing else depends on them.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_rpg::ActorKey;
use sf_rpg::barks::{BarkCue, BarkHost, BarkUrgency};
use sf_rpg::rules::DialogueTick;

use super::barks::BarkWorld;
use super::checks::LabCommand;

/// A theft witness's concept (rpg-adapter.md "Voice barks": Thief -> `bark.thief`).
pub const THIEF: &str = "bark.thief";
/// Combat start's concept (Attack -> `bark.attack`).
pub const ATTACK: &str = "bark.attack";

pub(super) fn add(app: &mut App) {
    app.add_message::<LabCommand>().add_message::<BarkCue>().add_systems(Update, lab_voice);
}

/// A lab key's concept and urgency (`mw_audio_bevy::voices::urgency`'s mapping).
pub fn cue_of(cmd: LabCommand) -> Option<(&'static str, BarkUrgency)> {
    match cmd {
        LabCommand::Thief => Some((THIEF, BarkUrgency::Reaction)),
        LabCommand::Attack => Some((ATTACK, BarkUrgency::Combat)),
        LabCommand::RaiseSkills | LabCommand::ResetChecks | LabCommand::Chat => None,
    }
}

/// The actor nearest the host's player, if any.
fn nearest(world: &BarkWorld) -> Option<ActorKey> {
    let host = world.host();
    host.actors
        .iter()
        .filter_map(|(k, (_, pos))| host.nearest_player(*pos).map(|(_, d)| (*k, d)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k)
}

#[allow(clippy::needless_pass_by_value)]
fn lab_voice(mut commands: MessageReader<LabCommand>, world: BarkWorld, tick: Option<Res<DialogueTick>>, mut cues: MessageWriter<BarkCue>) {
    for cmd in commands.read() {
        let Some((concept, urgency)) = cue_of(*cmd) else { continue };
        let Some(speaker) = nearest(&world) else {
            warn!("talk lab: nobody near the player to say {concept}");
            continue;
        };
        let now = tick.as_deref().copied().unwrap_or_default();
        cues.write(BarkCue::new(speaker, concept, urgency, now));
        info!("talk lab: {concept} cued for {speaker:?}");
    }
}

#[cfg(test)]
#[path = "lab_voices_tests.rs"]
mod tests;
