//! Physics impact and slide sounds (audio.md "Impacts"): [`ContactSound`] messages (one per
//! contact report, positions in the listener's frame) go through `sf_audio::ImpactAudio`; hits
//! play as cues at the contact point ([`PlaySoundScaled`]), slides as looping positional voices
//! that follow the latest contact. The physics bridge is the `physics` feature's
//! `physics::PhysicsAudioPlugin`; anything else that reports contacts can write the messages.

use std::collections::HashMap;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Real, Time};
use bevy_audio::SpatialListener;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_audio::{
    ContactSample, IMPACT_BLOW_NS, IMPACT_BLOW_VOLUME, IMPACT_COOLDOWN_S, IMPACT_ENABLED, IMPACT_FULL_SPEED, IMPACT_MAX_PER_TICK, IMPACT_MIN_SPEED, IMPACT_MIN_VOLUME,
    IMPACT_OVERRIDE_RATIO, IMPACT_SLIDE_FADE_S, IMPACT_SLIDE_FULL, IMPACT_SLIDE_HOLD_S, IMPACT_SLIDE_MIN, IMPACT_SLIDE_MIN_LEVEL,
    ImpactAudio, SlideChange,
};
use sf_tunables_bevy::TunablesAppExt;

use crate::{
    AudioBank, AudioCues, AudioEvent, AudioMixer, CueInstance, PlaySound, Player, SoundAt, Start, Voice, listener_pos, spawn_voice, tell,
};

/// The impact state: fill `.0.map` (surface pairs -> cues) from the content adapter.
#[derive(Resource, Default, Clone, Debug)]
pub struct ContactAudio(pub ImpactAudio);

/// Whether [`play_contacts`] moved the clock of the impacts this frame. In a frame it does not run in, [`Self::rest`] does,
/// or a thing that bounces would still be in the cooldown of its first hit when it lands again.
#[derive(Resource, Default)]
pub(crate) struct ContactClock {
    moved: bool,
}

impl ContactClock {
    /// After [`play_contacts`], every frame.
    pub(crate) fn rest(&mut self, impacts: &mut ContactAudio, dt: f32) {
        if !std::mem::take(&mut self.moved) {
            impacts.0.wait(dt);
        }
    }
}

/// `audio.impact.enabled`: the physics bridge reports contacts at all.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImpactsOn(pub bool);

pub(crate) fn add(app: &mut App) {
    app.init_resource::<ContactAudio>().init_resource::<ContactClock>().insert_resource(ImpactsOn(IMPACT_ENABLED.default_value()));
    let _ = app.add_tunable(&IMPACT_ENABLED).bind_resource(|on: &mut ImpactsOn, v| on.0 = v);
    let _ = app.add_tunable(&IMPACT_MIN_SPEED).bind_resource(|c: &mut ContactAudio, v| c.0.params.min_speed = v);
    let _ = app.add_tunable(&IMPACT_FULL_SPEED).bind_resource(|c: &mut ContactAudio, v| c.0.params.full_speed = v);
    let _ = app.add_tunable(&IMPACT_MIN_VOLUME).bind_resource(|c: &mut ContactAudio, v| c.0.params.min_volume = v);
    let _ = app.add_tunable(&IMPACT_COOLDOWN_S).bind_resource(|c: &mut ContactAudio, v| c.0.params.cooldown_s = v);
    let _ = app.add_tunable(&IMPACT_OVERRIDE_RATIO).bind_resource(|c: &mut ContactAudio, v| c.0.params.override_ratio = v);
    let _ = app
        .add_tunable(&IMPACT_MAX_PER_TICK)
        .bind_resource(|c: &mut ContactAudio, v| c.0.params.max_per_tick = usize::try_from(v).unwrap_or(1));
    let _ = app.add_tunable(&IMPACT_BLOW_NS).bind_resource(|c: &mut ContactAudio, v| c.0.params.blow_ns = v);
    let _ = app.add_tunable(&IMPACT_BLOW_VOLUME).bind_resource(|c: &mut ContactAudio, v| c.0.params.blow_volume = v);
    let _ = app.add_tunable(&IMPACT_SLIDE_MIN).bind_resource(|c: &mut ContactAudio, v| c.0.params.slide_min = v);
    let _ = app.add_tunable(&IMPACT_SLIDE_FULL).bind_resource(|c: &mut ContactAudio, v| c.0.params.slide_full = v);
    let _ = app.add_tunable(&IMPACT_SLIDE_MIN_LEVEL).bind_resource(|c: &mut ContactAudio, v| c.0.params.slide_min_level = v);
    let _ = app.add_tunable(&IMPACT_SLIDE_HOLD_S).bind_resource(|c: &mut ContactAudio, v| c.0.params.slide_hold_s = v);
    let _ = app.add_tunable(&IMPACT_SLIDE_FADE_S).bind_resource(|c: &mut ContactAudio, v| c.0.params.slide_fade_s = v);
}

/// One physics contact report (`sample.at` in the listener's frame: `GlobalTransform` space).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ContactSound(pub ContactSample);

/// A cue played at `volume` times its own (impacts scaled by speed; any caller may use it).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlaySoundScaled {
    pub play: PlaySound,
    pub volume: f32,
}

/// Lowest level of a playing slide voice (it stops on the core's `Stop`, not by fading to 0).
const MIN_LEVEL: f32 = 1e-4;

/// A slide loop's voice, keyed by the sliding body.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlideVoice(pub u64);

/// Runs the frame's contacts through the impact state: hits become [`PlaySoundScaled`], slide
/// loops start, follow their contact, and stop. Without either the clock is [`ContactClock`]'s.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
pub(crate) fn play_contacts(
    time: Res<Time<Real>>,
    mut contacts: MessageReader<ContactSound>,
    (mut state, mut clock): (ResMut<ContactAudio>, ResMut<ContactClock>),
    mut cues: ResMut<AudioCues>,
    bank: Res<AudioBank>,
    mixer: Res<AudioMixer>,
    player: Player,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    mut slides: Query<(&mut Voice, &mut Transform), With<SlideVoice>>,
    mut playing: Local<HashMap<u64, Entity>>,
    mut plays: MessageWriter<PlaySoundScaled>,
    mut events: MessageWriter<AudioEvent>,
    mut commands: Commands,
) {
    let samples: Vec<ContactSample> = contacts.read().map(|c| c.0).collect();
    if samples.is_empty() && state.0.slide_count() == 0 {
        return;
    }
    clock.moved = true;
    let frame = state.0.tick(time.delta_secs(), &samples);
    for hit in frame.impacts {
        let play = PlaySound { cue: hit.cue, at: SoundAt::Point(Vec3::from_array(hit.at)) };
        plays.write(PlaySoundScaled { play, volume: hit.volume });
    }
    let ear = listener_pos(&listener);
    for change in frame.slides {
        match change {
            SlideChange::Start { body, cue, level, at } => {
                if let Some(old) = playing.remove(&body) {
                    commands.entity(old).try_despawn();
                }
                let Some(cue) = cues.0.resolve(&cue) else { continue };
                let Some(file) = bank.0.get(&cue.sound) else { continue };
                tell(&mut events, AudioEvent::Cue { cue: cue.cue.clone(), sound: cue.sound.clone(), bus: cue.bus });
                // The core eases the level: the voice's target follows it, so the loop fade stays out
                // (and above 0: a loop at level 0 with target 0 is dropped by `fade_voices`).
                let level = level.max(MIN_LEVEL);
                let voice = Voice { sound: cue.sound.clone(), bus: cue.bus, base: file.volume * cue.volume, level, target: level, looping: true };
                let at = Vec3::from_array(at);
                let distance_gain = cue.attenuation.zip(ear).map(|(att, ear)| att.gain(at.distance(ear)));
                let start = Start { spatial: cue.attenuation, pitch: Some(cue.pitch), distance_gain };
                let e = spawn_voice(&mut commands, &player, &file.path, voice, &mixer.0, &start)
                    .insert((SlideVoice(body), CueInstance(cue.cue), Transform::from_translation(at)))
                    .id();
                playing.insert(body, e);
            }
            SlideChange::Update { body, level, at } => {
                let Some((mut voice, mut t)) = playing.get(&body).and_then(|e| slides.get_mut(*e).ok()) else { continue };
                (voice.level, voice.target) = (level.max(MIN_LEVEL), level.max(MIN_LEVEL));
                t.translation = Vec3::from_array(at);
            }
            SlideChange::Stop { body } => {
                if let Some(e) = playing.remove(&body) {
                    if let Ok((voice, _)) = slides.get(e) {
                        tell(&mut events, AudioEvent::LoopStop { sound: voice.sound.clone() });
                    }
                    commands.entity(e).try_despawn();
                }
            }
        }
    }
}
