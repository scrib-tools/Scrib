//! Surf audio: Swash's live-synthesised beach (`sf_audio::surf`, a port of `src/audio/*` at `3ff9796`) played through
//! `bevy_audio` as one streaming voice on the Ambience bus (`shore-sim.md` S9). The main world hands the synth a packed
//! frame (`shore-sector` energies, listener pose, sea state, wind, waterline distance) and one-shot events each update;
//! a custom [`Decodable`] source pulls the synth on the audio thread, block by block (128 samples at 48 kHz), exactly as
//! Swash's `AudioWorkletProcessor` does (`audio/worklet.ts`). Its sink gain follows `AudioMixer`'s Ambience bus each
//! frame, so the player's volume sliders and mutes apply; the layers' balance is [`SurfAudio::mix`] (`AudioMix`).
//!
//! The host fills [`SurfAudio`] (the shore plugin does in `sf_shore_bevy::audio`); with `playback: false` or without
//! `bevy_audio`'s `AudioPlugin` the plugin still packs frames for the synth and plays nothing.

use std::sync::{Arc, Mutex};

use bevy_app::{App, Plugin, Update};
use bevy_asset::{Asset, Assets};
use bevy_audio::{AddAudioSource, AudioPlayer, AudioSink, AudioSinkPlayback, ChannelCount, Decodable, PlaybackSettings, Sample, SampleRate, Source, Volume};
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_reflect::TypePath;
use bevy_time::{Real, Time};
use sf_audio::surf::{
    AudioEvent, AudioFrame, AudioMix, BLOCK, EVENT_FLOATS, FRAME_SIZE, SAMPLE_RATE, SurfSynth, SurfTuning, pack_event, pack_frame,
};

use crate::{AudioMixer, AudioSystems, Bus};

/// The synth and what the main world last handed it, shared between the update system and the audio thread.
pub struct SurfSynthShared {
    synth: SurfSynth,
    frame: Option<[f32; FRAME_SIZE]>,
    events: Vec<[f32; EVENT_FLOATS]>,
    mix: AudioMix,
    mix_dirty: bool,
    tuning: SurfTuning,
    tuning_dirty: bool,
    frames_pushed: u64,
    events_pushed: u64,
    left: [f32; BLOCK],
    right: [f32; BLOCK],
    /// Sample index within the block being handed out (0..2*BLOCK, interleaved L/R).
    at: usize,
}

impl SurfSynthShared {
    pub fn new() -> Self {
        Self {
            synth: SurfSynth::new(SAMPLE_RATE, 1),
            frame: None,
            events: Vec::new(),
            mix: AudioMix::default(),
            mix_dirty: true,
            tuning: SurfTuning::SWASH,
            tuning_dirty: false,
            frames_pushed: 0,
            events_pushed: 0,
            left: [0.0; BLOCK],
            right: [0.0; BLOCK],
            at: 2 * BLOCK,
        }
    }

    /// Frames handed to the synth so far (headless tests).
    pub fn frames_pushed(&self) -> u64 {
        self.frames_pushed
    }

    /// Events handed to the synth so far (headless tests).
    pub fn events_pushed(&self) -> u64 {
        self.events_pushed
    }

    fn next_sample(&mut self) -> f32 {
        if self.at >= 2 * BLOCK {
            if self.tuning_dirty {
                self.synth.set_tuning(&self.tuning);
                self.tuning_dirty = false;
            }
            if self.mix_dirty {
                self.synth.set_mix(&self.mix);
                self.mix_dirty = false;
            }
            if let Some(frame) = self.frame.take() {
                self.synth.set_frame(&frame, 0);
            }
            for ev in std::mem::take(&mut self.events) {
                self.synth.trigger(&ev, 0);
            }
            self.synth.render(&mut self.left, &mut self.right, 0);
            self.at = 0;
        }
        let n = self.at / 2;
        let v = if self.at.is_multiple_of(2) { self.left[n] } else { self.right[n] };
        self.at += 1;
        v
    }
}

impl Default for SurfSynthShared {
    fn default() -> Self {
        Self::new()
    }
}

/// The shared synth state of the plugin (headless tests pull samples from it through [`SurfAudioStream`]).
#[derive(Resource, Clone)]
pub struct SurfStream(pub Arc<Mutex<SurfSynthShared>>);

/// What the ears hear this frame (`app/contracts.ts:69-88`). The host fills it each frame; events are drained by the
/// plugin and handed to the synth once.
#[derive(Resource, Clone, Debug)]
pub struct SurfAudio {
    /// Push frames to the synth: off lets it fade out in 1.5 s (Swash `suspend()`; the shore panel's `shore.audio`).
    pub enabled: bool,
    /// Listener pose, sectors, sea state, wind, waterline distance, daylight/fauna/fire (`AudioFrame`).
    pub frame: AudioFrame,
    /// Layer balance (`AudioMix`: surf, foam, bed, wind, underwater, events around 1).
    pub mix: AudioMix,
    /// The synth's tunable values (`surf.*` tunables of the host), handed over when they change.
    pub tuning: SurfTuning,
    /// One-shot sounds queued for the next update (steps, stones, splashes).
    pub events: Vec<AudioEvent>,
    /// Whether the streaming voice entity was spawned (headless check).
    pub voice_started: bool,
}

impl Default for SurfAudio {
    fn default() -> Self {
        Self { enabled: true, frame: AudioFrame::default(), mix: AudioMix::default(), tuning: SurfTuning::SWASH, events: Vec::new(), voice_started: false }
    }
}

impl SurfAudio {
    /// Orders a one-shot sound for the next update.
    pub fn trigger(&mut self, event: AudioEvent) {
        self.events.push(event);
    }
}

/// The surf's streaming source asset: `bevy_audio` decodes it by pulling [`SurfAudioSource`] samples from the shared synth.
#[derive(Asset, TypePath)]
pub struct SurfAudioStream {
    shared: Arc<Mutex<SurfSynthShared>>,
}

impl SurfAudioStream {
    pub fn new(shared: Arc<Mutex<SurfSynthShared>>) -> Self {
        Self { shared }
    }
}

impl Decodable for SurfAudioStream {
    type Decoder = SurfAudioSource;

    fn decoder(&self) -> Self::Decoder {
        SurfAudioSource { shared: Arc::clone(&self.shared) }
    }
}

/// The rodio source draining the live synth on the audio thread: stereo `f32` at [`SAMPLE_RATE`], endless.
pub struct SurfAudioSource {
    shared: Arc<Mutex<SurfSynthShared>>,
}

impl SurfAudioSource {
    pub fn new(shared: Arc<Mutex<SurfSynthShared>>) -> Self {
        Self { shared }
    }
}

impl Iterator for SurfAudioSource {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let mut shared = self.shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Some(shared.next_sample())
    }
}

impl Source for SurfAudioSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        std::num::NonZero::new(2u16).expect("two channels")
    }

    fn sample_rate(&self) -> SampleRate {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "48000 is a positive integer")]
        std::num::NonZero::new(SAMPLE_RATE as u32).expect("48 kHz")
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// Marks the surf's streaming voice entity.
#[derive(Component)]
pub struct SurfVoice;

#[derive(Resource, Clone, Copy)]
struct SurfPlayback(bool);

/// Adds the surf audio voice: call it beside `SfAudioPlugin` and fill [`SurfAudio`] each frame. `playback: false`
/// plays nothing (tests, headless logs) while still packing frames for the synth.
pub struct SurfAudioPlugin {
    pub playback: bool,
}

impl Plugin for SurfAudioPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SurfStream(Arc::new(Mutex::new(SurfSynthShared::new()))))
            .insert_resource(SurfPlayback(self.playback))
            .init_resource::<AudioMixer>()
            .init_resource::<SurfAudio>()
            .add_systems(Update, drive_surf.after(AudioSystems));
    }

    fn finish(&self, app: &mut App) {
        if self.playback && app.is_plugin_added::<bevy_audio::AudioPlugin>() {
            app.add_audio_source::<SurfAudioStream>();
        }
    }
}

/// The gain the surf voice plays at: the Ambience bus of `sf_audio`'s mixer (its volumes, mutes and ducking).
pub fn surf_bus_gain(mixer: &AudioMixer) -> f32 {
    mixer.0.bus_gain(Bus::Ambience)
}

/// Packs the frame and events into the synth, starts the streaming voice once, and keeps its sink on the Ambience
/// bus gain.
#[allow(clippy::too_many_arguments)]
fn drive_surf(
    stream: Res<SurfStream>,
    playback: Res<SurfPlayback>,
    time: Res<Time<Real>>,
    mixer: Res<AudioMixer>,
    mut audio: ResMut<SurfAudio>,
    assets: Option<ResMut<Assets<SurfAudioStream>>>,
    mut voice: Query<&mut AudioSink, With<SurfVoice>>,
    mut commands: Commands,
) {
    if audio.enabled {
        let mut frame = audio.frame.clone();
        frame.dt = time.delta_secs_f64();
        let mut packed = [0.0f32; FRAME_SIZE];
        pack_frame(&frame, &mut packed);
        let mut shared = stream.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.frame = Some(packed);
        for e in audio.events.drain(..) {
            let mut ev = [0.0f32; EVENT_FLOATS];
            if pack_event(&e, &mut ev) {
                shared.events.push(ev);
                shared.events_pushed += 1;
            }
        }
        shared.mix = audio.mix;
        shared.mix_dirty = true;
        if shared.tuning != audio.tuning {
            shared.tuning = audio.tuning;
            shared.tuning_dirty = true;
        }
        shared.frames_pushed += 1;
    } else {
        audio.events.clear();
    }
    if playback.0
        && !audio.voice_started
        && let Some(mut assets) = assets
    {
        let handle = assets.add(SurfAudioStream::new(Arc::clone(&stream.0)));
        commands.spawn((SurfVoice, AudioPlayer::<SurfAudioStream>(handle), PlaybackSettings::ONCE.with_volume(Volume::Linear(0.0))));
        audio.voice_started = true;
        info!("audio: surf voice started (Ambience bus, 48 kHz live synth)");
    }
    let gain = if audio.enabled { surf_bus_gain(&mixer) } else { 0.0 };
    for mut sink in &mut voice {
        sink.set_volume(Volume::Linear(gain));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

    use std::time::Duration;

    use bevy_app::App;
    use bevy_time::{TimePlugin, TimeUpdateStrategy};
    use sf_audio::surf::{AudioFrame, SAMPLE_RATE, SurfSector};

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(TimePlugin)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
            .add_plugins(crate::SfAudioPlugin { bank: sf_audio::SoundBank::default(), playback: false, vfs: None })
            .add_plugins(SurfAudioPlugin { playback: false });
        app
    }

    #[test]
    fn frames_reach_the_synth_and_its_stream_makes_sound() {
        let mut app = app();
        app.update();
        let mut audio = app.world_mut().resource_mut::<SurfAudio>();
        audio.enabled = true;
        audio.frame.position = [-4.0, 1.7, -2.0];
        audio.frame.shore_distance = 1.5;
        audio.frame.sea_state = 0.42;
        audio.frame.sectors[0] = SurfSector { breaking: 3.0, swash: 2.0, foam: 3.0, distance: 4.0 };
        app.update();
        let shared = Arc::clone(&app.world().resource::<SurfStream>().0);
        assert!(shared.lock().expect("lock").frames_pushed() >= 1, "one frame handed to the synth");
        let mut source = SurfAudioStream::new(Arc::clone(&shared)).decoder();
        let n = (SAMPLE_RATE as usize * 3) / 10 * 2; // 0.3 s of stereo
        let samples: Vec<f32> = source.by_ref().take(n).collect();
        assert_eq!(samples.len(), n);
        let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(samples.iter().all(|v| v.is_finite()), "finite samples");
        assert!(peak > 1e-3, "the breaking sector is heard: peak {peak}");
    }

    #[test]
    fn events_are_packed_once_and_disabled_frames_are_not_pushed() {
        let mut app = app();
        app.update();
        let id = app.world().resource::<SurfStream>().0.clone();
        let before = id.lock().expect("lock").frames_pushed();
        {
            let mut audio = app.world_mut().resource_mut::<SurfAudio>();
            audio.trigger(AudioEvent {
                kind: sf_audio::surf::SoundKind::RockWater,
                position: [0.0, 0.0, 0.0],
                energy: 0.8,
                size: None,
                wetness: None,
            });
        }
        app.update();
        assert_eq!(id.lock().expect("lock").events_pushed(), 1);
        app.update();
        assert_eq!(id.lock().expect("lock").events_pushed(), 1, "drained, not repeated");
        {
            let mut audio = app.world_mut().resource_mut::<SurfAudio>();
            audio.enabled = false;
        }
        app.update();
        assert_eq!(id.lock().expect("lock").frames_pushed(), before + 2, "off pushes no frame");
    }

    #[test]
    fn the_voice_plays_at_the_ambience_bus_gain() {
        let mut app = app();
        app.update();
        assert!((surf_bus_gain(app.world().resource::<AudioMixer>()) - 1.0).abs() < 1e-6);
        {
            let mut mixer = app.world_mut().resource_mut::<AudioMixer>();
            mixer.0.set_volume(Bus::Ambience, 0.5);
            mixer.0.set_volume(Bus::Master, 0.5);
        }
        assert!((surf_bus_gain(app.world().resource::<AudioMixer>()) - 0.25).abs() < 1e-6);
        app.world_mut().resource_mut::<AudioMixer>().0.set_muted(Bus::Ambience, true);
        assert_eq!(surf_bus_gain(app.world().resource::<AudioMixer>()), 0.0);
    }

    /// `AudioFrame` is the same struct the shore's hearing packs (`sf_audio::surf::AudioFrame`).
    #[test]
    fn the_default_frame_is_the_open_beach() {
        let f = AudioFrame::default();
        assert_eq!(f.position, [0.0, 1.7, 0.0]);
        assert_eq!(f.forward, [0.0, 0.0, -1.0]);
        assert_eq!(f.fauna, 0.0);
        assert!(f.fire.is_none());
    }
}
