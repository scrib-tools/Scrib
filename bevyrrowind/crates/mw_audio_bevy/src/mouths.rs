//! The mouth follows the voice (`voice-mouths.md`): the loudness of the line somebody says ([`LipSync`]) becomes the
//! [`Talking`] of the face, which opens the mouth by it. The line ends, or the switch goes off: the mouth closes and the
//! face blinks again.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use mw_actors_bevy::faces::Talking;
use sf_audio::{MOUTH_ENABLED, MOUTH_GAIN};
use sf_audio_bevy::AudioSystems;
use sf_tunables_bevy::TunablesAppExt;

use crate::voices::{LipSync, VoiceSystems};

/// `audio.mouth.*`.
#[derive(Resource, Debug)]
struct Mouths {
    on: bool,
    gain: f32,
}

pub(crate) fn add(app: &mut App) {
    app.insert_resource(Mouths { on: MOUTH_ENABLED.default_value(), gain: MOUTH_GAIN.default_value() });
    let _ = app.add_tunable(&MOUTH_ENABLED).bind_resource(|m: &mut Mouths, v| m.on = v);
    let _ = app.add_tunable(&MOUTH_GAIN).bind_resource(|m: &mut Mouths, v| m.gain = v);
    app.add_systems(Update, (open, close).chain().after(VoiceSystems).before(AudioSystems));
}

/// Marks the [`Talking`] this module gave: one that somebody else set is not taken away.
#[derive(Component)]
struct ByVoice;

/// A mouth this module moves already, or one nobody moves.
type OursToMove = Or<(With<ByVoice>, Without<Talking>)>;

#[allow(clippy::needless_pass_by_value)]
fn open(mut commands: Commands, mouths: Res<Mouths>, mut lines: Query<(Entity, &LipSync, Option<&mut Talking>), OursToMove>) {
    if !mouths.on {
        return;
    }
    for (e, lip, talking) in &mut lines {
        let loud = lip.level * mouths.gain;
        match talking {
            Some(mut t) => t.0 = loud,
            None => {
                commands.entity(e).try_insert((Talking(loud), ByVoice));
            }
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn close(mut commands: Commands, mouths: Res<Mouths>, talkers: Query<(Entity, Has<LipSync>), With<ByVoice>>) {
    for (e, speaks) in &talkers {
        if !speaks || !mouths.on {
            commands.entity(e).try_remove::<(Talking, ByVoice)>();
        }
    }
}
