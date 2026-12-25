//! Thin Bevy plugin for `sf_audio` (audio.md): bus loops and one-shots ([`BusSound`]: weather
//! beds, thunder), random one-shot sets ([`OneShotSets`]: region ambience), cue one-shots (2D or
//! positional), physics impacts and slide loops ([`ContactSound`]; the `physics` feature's
//! [`physics::PhysicsAudioPlugin`] feeds them), looping emitters, ambience beds and the music player, all
//! played through `bevy_audio` at the mixer's bus gains. The weather glue is the `weather`
//! feature's [`weather::WeatherAudioPlugin`], so this crate builds without the render stack. Positional voices take their distance
//! curve from `sf_audio::Attenuation`; Bevy's `SpatialListener` (the host puts it on the camera)
//! only pans them. Every start and stop is an [`AudioEvent`] message and an `info!` line (agents
//! cannot hear; the log is the headless check).
//!
//! The player's volume mixer: [`AudioVolumes`] (per-bus slider levels and mutes through
//! `sf_audio`'s perceptual curve) and [`AudioDucking`] (rules and host holds) write the mixer
//! each frame. The `settings` feature's `settings::SettingsAudioPlugin` feeds the volumes from
//! the settings store (`sf_ui_bevy`), which persists them in the profile.

use std::collections::{BTreeMap, HashMap};

use bevy_app::{App, Plugin, Update};
use bevy_asset::{AssetServer, Assets, Handle, LoadState};
use bevy_audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, SpatialAudioSink, SpatialListener, SpatialScale,
    Volume,
};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use bevy_math::Vec3;
use bevy_time::{Real, Time};
use bevy_transform::components::{GlobalTransform, Transform};
pub use sf_audio;
use sf_audio::{
    AmbienceLayers, Attenuation, Bus, Cue, CueBank, Ducker, FADE_S, LoopChange, Mixer, MusicCommand, MusicPlayer,
    MusicVoiceId, OUTDOOR_FADE_S, OneShotScheduler, SoundBank, VolumeSettings, equal_power, fade_toward,
    reconcile_loops,
};
use sf_records::RecordId;
use sf_vfs::SharedVfs;

mod contacts;
#[cfg(feature = "projectiles")]
pub mod flight;
#[cfg(feature = "physics")]
pub mod physics;
#[cfg(feature = "settings")]
pub mod settings;
mod mood;
pub mod sound;
pub mod surf;
#[cfg(feature = "weather")]
pub mod weather;

pub use contacts::{ContactAudio, ContactSound, ImpactsOn, PlaySoundScaled, SlideVoice};
use contacts::ContactClock;
pub use mood::{Moods, MusicFacts};
pub use sound::Sound;

/// One-shot voices allowed at once; plays over the budget are dropped (audio.md "Voice budget").
pub const MAX_ONE_SHOTS: usize = 64;

/// The bus mixer (change a bus volume here; voices follow within a frame).
#[derive(Resource, Default, Clone, Debug)]
pub struct AudioMixer(pub Mixer);

/// The player's volume settings (slider levels and mutes per bus); written into [`AudioMixer`]
/// when changed. A settings menu (or `settings::SettingsAudioPlugin`) writes this, not the mixer.
#[derive(Resource, Default, Clone, Debug)]
pub struct AudioVolumes(pub VolumeSettings);

/// A run-only master mute (a `--mute` launch flag): while `true` the master bus stays muted
/// whatever [`AudioVolumes`] say, so a settings reload can't unmute the run, and nothing is
/// written to the player's settings. Absent or `false` changes nothing.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionMute(pub bool);

/// Ducking rules and holds (audio.md "Volume mixer"): add rules (speech ducking music), switch
/// named holds from game state (`set_hold("menu", true)`). Bus triggers follow the playing voices.
#[derive(Resource, Default, Clone, Debug)]
pub struct AudioDucking(pub Ducker);

/// Whether the listener is under the open sky (the host sets it from the active worldspace).
/// Indoors the mixer's outdoor exposure eases to 0: weather loops and thunder go silent, no
/// region ambience is drawn and outdoor ambience beds give way to indoor ones (audio.md "Snapshots").
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListenerOutdoors(pub bool);

impl Default for ListenerOutdoors {
    fn default() -> Self {
        Self(true)
    }
}

/// Sound id -> file, from the content adapter.
#[derive(Resource, Default, Clone, Debug)]
pub struct AudioBank(pub SoundBank);

/// Cue id -> sound group (variants, bus, attenuation), from the content adapter.
#[derive(Resource, Default, Clone, Debug)]
pub struct AudioCues(pub CueBank);

/// Ambience bed layers; the plugin keeps one looping voice per wanted sound.
#[derive(Resource, Default, Clone, Debug)]
pub struct AmbienceLoops(pub AmbienceLayers);

/// The music player: the host sets playlists and calls `request(Some("mood"))`.
#[derive(Resource, Clone, Debug)]
pub struct Music(pub MusicPlayer);

impl Default for Music {
    fn default() -> Self {
        Self(MusicPlayer::new(0x5EED))
    }
}

/// Where a cue plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundAt {
    /// Non-positional (UI, the player's own sounds); the cue's attenuation is ignored.
    Listener,
    /// A fixed world point.
    Point(Vec3),
    /// Follows an entity (the voice is its child).
    Entity(Entity),
    /// Follows an entity at an offset in its local space (a door beside the player that
    /// travels with them through a load).
    Offset(Entity, Vec3),
}

/// A non-positional sound on a bus from a system that keeps its own state (weather beds and
/// thunder). A `Loop` sets the looping sound's target level on its bus (0 fades it out; a new
/// one starts silent and fades in); a `OneShot` plays once at `volume`.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum BusSound {
    Loop { sound: RecordId, volume: f32, bus: Bus },
    OneShot { sound: RecordId, volume: f32, bus: Bus },
}

/// A set of random one-shots drawn while on (region ambience: birds, distant wind).
#[derive(Clone, Debug, PartialEq)]
pub struct OneShotSet {
    /// Stable key (keeps the set's scheduler across frames; its seed).
    pub key: u64,
    /// Seconds between draws, uniform in this range.
    pub interval_s: [f32; 2],
    /// Sound and chance (0..1) per draw.
    pub sounds: Vec<(RecordId, f32)>,
    pub volume: f32,
}

/// The one-shot sets on this frame; drawn on the Ambience bus while the listener is outdoors.
#[derive(Resource, Default, Clone, Debug)]
pub struct OneShotSets(pub Vec<OneShotSet>);

/// The plugin's systems (feeders such as the weather bridge run before).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AudioSystems;

/// Those of them that only answer a cause and do not run without one ([`requests_wait`]).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RequestSystems;

/// Play a cue once (gameplay, UI and animation events write these).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlaySound {
    pub cue: RecordId,
    pub at: SoundAt,
}

/// [`PlaySound`] for a sound whose end somebody waits for (a scripted speech): it always starts, silent out of earshot, and is
/// heard as soon as the listener comes near. No distance and no cap culls it.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlayLine(pub PlaySound);

/// A looping positional sound on its entity (a fire, a waterfall). The plugin adds a child voice.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct LoopEmitter {
    pub cue: RecordId,
}

/// What started or stopped (for tests and other plugins); the plugin writes them with [`tell`], a log line each.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum AudioEvent {
    LoopStart { sound: RecordId, target: f32 },
    LoopStop { sound: RecordId },
    OneShot { sound: RecordId, volume: f32, bus: Bus },
    Cue { cue: RecordId, sound: RecordId, bus: Bus },
    MusicStart { path: String },
}

/// A playing sound. Loops fade `level` toward `target`; one-shots play once at `target`.
#[derive(Component, Clone, Debug)]
pub struct Voice {
    pub sound: RecordId,
    pub bus: Bus,
    /// The sound's own volume (bank, times the cue's random volume).
    pub base: f32,
    pub level: f32,
    pub target: f32,
    pub looping: bool,
}

/// A positional voice's distance curve (gain from the listener distance each frame).
#[derive(Component, Clone, Copy, Debug)]
pub struct SpatialVoice(pub Attenuation);

/// The cue a voice was started for (instance caps).
#[derive(Component, Clone, Debug)]
pub struct CueInstance(pub RecordId);

/// Marks an ambience bed voice (owned by `AmbienceLoops`).
#[derive(Component)]
pub struct AmbienceBed;

/// A music track voice.
#[derive(Component, Clone, Copy, Debug)]
pub struct MusicVoice(pub MusicVoiceId);

/// Marks an emitter whose child voice has been spawned.
#[derive(Component)]
struct EmitterStarted;

/// Adds the audio systems. `playback: false` runs the voices and events without touching the
/// asset server or an output device (tests, headless logs); `true` needs `AssetPlugin`, before or after.
pub struct SfAudioPlugin {
    pub bank: SoundBank,
    pub playback: bool,
    /// The files the sounds come from: a broken one is reported with its mod's name.
    pub vfs: Option<SharedVfs>,
}

#[derive(Resource)]
struct Playback(bool);

/// Sounds that did not load, by path. Their handles are kept: the next play finds the failure
/// instead of reading the file, and logging it, once more.
#[derive(Resource, Default)]
struct BrokenSounds(HashMap<String, Handle<Sound>>);

/// Where voices get their sounds.
#[derive(SystemParam)]
struct Player<'w> {
    playback: Res<'w, Playback>,
    server: Option<Res<'w, AssetServer>>,
    broken: Res<'w, BrokenSounds>,
}

impl Player<'_> {
    /// The sound of a file; `None` when nothing is played (headless).
    fn sound(&self, path: &str) -> Option<Handle<Sound>> {
        let server = self.server.as_deref().filter(|_| self.playback.0)?;
        Some(self.broken.0.get(path).cloned().unwrap_or_else(|| server.load(path.to_owned())))
    }
}

/// A one-shot whose file was loaded last frame: it has started by now, or it never will.
#[derive(Component)]
struct Due;

impl Plugin for SfAudioPlugin {
    fn build(&self, app: &mut App) {
        mood::add(app);
        contacts::add(app);
        app.init_resource::<AudioMixer>()
            .init_resource::<ListenerOutdoors>()
            .init_resource::<AudioVolumes>()
            .init_resource::<AudioDucking>()
            .init_resource::<AudioCues>()
            .init_resource::<AmbienceLoops>()
            .init_resource::<Music>()
            .init_resource::<OneShotSets>()
            .insert_resource(AudioBank(self.bank.clone()))
            .insert_resource(Playback(self.playback))
            .init_resource::<BrokenSounds>()
            .add_message::<AudioEvent>()
            .add_message::<BusSound>()
            .add_message::<PlaySound>()
            .add_message::<PlaySoundScaled>()
            .add_message::<PlayLine>()
            .add_message::<ContactSound>()
            .configure_sets(Update, RequestSystems.run_if(requests_wait))
            .add_systems(
                Update,
                (
                    (end_silent_voices, apply_volumes, ease_outdoor, route_bus_sounds).chain().in_set(RequestSystems),
                    schedule_one_shot_sets,
                    (reconcile_ambience, contacts::play_contacts).chain().in_set(RequestSystems),
                    // By itself, or every step on a road would wake the others.
                    play_cues.run_if(cues_wait),
                    start_emitters.in_set(RequestSystems),
                    (mood::choose, drive_music).chain(),
                    duck_buses,
                    fade_voices,
                )
                    .chain()
                    .in_set(AudioSystems),
            );
    }

    /// The sounds' asset type and loader need the asset server and Bevy's audio, which a game may add after this plugin:
    /// here every plugin is in, and no frame has run.
    fn finish(&self, app: &mut App) {
        if self.playback {
            sound::add(app, self.vfs.clone());
        }
    }
}

/// How to start a voice beyond its `Voice` data.
#[derive(Default)]
struct Start {
    spatial: Option<Attenuation>,
    pitch: Option<f32>,
    /// Gain from distance at start (1 when non-positional).
    distance_gain: Option<f32>,
}

fn spawn_voice<'a>(
    commands: &'a mut Commands,
    player: &Player,
    path: &str,
    voice: Voice,
    mixer: &Mixer,
    start: &Start,
) -> EntityCommands<'a> {
    let gain = mixer.gain(voice.bus, voice.level, voice.base) * start.distance_gain.unwrap_or(1.0);
    let looping = voice.looping;
    let mut e = commands.spawn(voice);
    if let Some(sound) = player.sound(path) {
        let mut settings = if looping { PlaybackSettings::LOOP } else { PlaybackSettings::DESPAWN };
        settings = settings.with_volume(Volume::Linear(gain));
        if let Some(att) = start.spatial {
            // Scale the world so the whole audible range sits inside 1 unit, where rodio's own
            // inverse-square law is flat: it only pans and our curve sets the distance gain.
            settings = settings.with_spatial(true).with_spatial_scale(SpatialScale::new(1.0 / att.max_m.max(1.0)));
        }
        if let Some(pitch) = start.pitch {
            settings = settings.with_speed(pitch);
        }
        e.insert((AudioPlayer(sound), settings));
    }
    if let Some(att) = start.spatial {
        e.insert(SpatialVoice(att));
    }
    e
}

/// Whether messages came since the last look. For conditions: ask every reader before any `||`, or one keeps old messages.
fn any_new<M: Message>(messages: &mut MessageReader<M>) -> bool {
    let any = !messages.is_empty();
    messages.clear();
    any
}

/// A cue is asked for. After the frame's contacts, which ask for some.
fn cues_wait(mut plays: MessageReader<PlaySound>, mut scaled: MessageReader<PlaySoundScaled>, mut lines: MessageReader<PlayLine>) -> bool {
    let waits = [any_new(&mut plays), any_new(&mut scaled), any_new(&mut lines)];
    waits.contains(&true)
}

/// Whether [`RequestSystems`] have something to do. Asked once a frame, before the first of them: what a skipped system
/// still has to finish must show here.
#[allow(clippy::too_many_arguments, clippy::type_complexity, clippy::needless_pass_by_value)] // system parameters
fn requests_wait(
    mut bus_sounds: MessageReader<BusSound>,
    mut contacts: MessageReader<ContactSound>,
    volumes: Res<AudioVolumes>,
    session: Option<Res<SessionMute>>,
    outdoors: Res<ListenerOutdoors>,
    mixer: Res<AudioMixer>,
    loops: Res<AmbienceLoops>,
    beds: Query<&Voice, With<AmbienceBed>>,
    impacts: Res<ContactAudio>,
    unstarted: Query<(), (With<LoopEmitter>, Without<EmitterStarted>)>,
    silent: Query<(), (With<AudioPlayer<Sound>>, Without<AudioSink>, Without<SpatialAudioSink>)>,
) -> bool {
    let asked = [any_new(&mut bus_sounds), any_new(&mut contacts)].contains(&true);
    let turned = volumes.is_changed() || session.is_some_and(|s| s.is_changed()) || outdoors.is_changed();
    asked
        || turned
        || (mixer.0.outdoor - exposure(*outdoors)).abs() > 0.0
        || impacts.0.slide_count() > 0
        || !unstarted.is_empty()
        || !silent.is_empty()
        || !beds_rest(&loops.0.desired(mixer.0.outdoor), beds.iter().map(|v| v.target))
}

type Unstarted<'a> = (Entity, &'a AudioPlayer<Sound>, Option<&'a Voice>, Option<&'a MusicVoice>, Has<Due>);

/// Ends what will never sound, so that it holds no voice slot, cap or duck: a one-shot or a track
/// whose file is missing or broken, and any one-shot without a sound card (`bevy_audio` starts a
/// voice in the frame its file is there, and only a started one-shot ends by itself). A loop stays,
/// silent, until its owner stops it.
fn end_silent_voices(
    server: Option<Res<AssetServer>>,
    sounds: Option<Res<Assets<Sound>>>,
    voices: Query<Unstarted, (Without<AudioSink>, Without<SpatialAudioSink>)>,
    mut broken: ResMut<BrokenSounds>,
    mut music: ResMut<Music>,
    mut commands: Commands,
) {
    let (Some(server), Some(sounds)) = (server, sounds) else { return };
    for (e, player, voice, track, due) in &voices {
        let one_shot = voice.is_some_and(|v| !v.looping);
        // Not loaded: a path the server refused, so nothing is on its way.
        if matches!(server.load_state(&player.0), LoadState::Failed(_) | LoadState::NotLoaded) {
            if let Some(track) = track {
                music.0.failed(track.0);
            } else if one_shot {
                commands.entity(e).try_despawn();
            }
            // A failed loop stays and comes by every frame: its path is written out once.
            let known = broken.0.values().any(|h| h.id() == player.0.id());
            if let Some(path) = player.0.path().filter(|_| !known) {
                broken.0.entry(path.to_string()).or_insert_with(|| player.0.clone());
            }
        } else if one_shot && sounds.contains(&player.0) {
            if due {
                commands.entity(e).try_despawn();
            } else {
                commands.entity(e).try_insert(Due);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn route_bus_sounds(
    mut sounds: MessageReader<BusSound>,
    mut events: MessageWriter<AudioEvent>,
    mut voices: Query<&mut Voice>,
    bank: Res<AudioBank>,
    mixer: Res<AudioMixer>,
    player: Player,
    mut commands: Commands,
    mut missing: Local<Vec<RecordId>>,
) {
    for s in sounds.read() {
        let (id, volume, bus, looping) = match s {
            BusSound::Loop { sound, volume, bus } => (sound, *volume, *bus, true),
            BusSound::OneShot { sound, volume, bus } => (sound, *volume, *bus, false),
        };
        if looping {
            if let Some(mut v) = voices.iter_mut().find(|v| v.looping && v.bus == bus && v.sound == *id) {
                if volume <= 0.0 && v.target > 0.0 {
                    tell(&mut events, AudioEvent::LoopStop { sound: id.clone() });
                }
                v.target = volume.max(0.0);
                continue;
            }
            if volume <= 0.0 {
                continue;
            }
        }
        let Some(file) = bank.0.get(id) else {
            if !missing.contains(id) {
                warn!("audio: no sound file for {id:?}");
                missing.push(id.clone());
            }
            continue;
        };
        // A one-shot's volume is its level (no fade); base stays the sound's own.
        let voice = Voice { sound: id.clone(), bus, base: file.volume, level: if looping { 0.0 } else { volume }, target: volume, looping };
        let event = if looping {
            AudioEvent::LoopStart { sound: id.clone(), target: volume }
        } else {
            AudioEvent::OneShot { sound: id.clone(), volume, bus }
        };
        tell(&mut events, event);
        spawn_voice(&mut commands, &player, &file.path, voice, &mixer.0, &Start::default());
    }
}

/// The frame's one-shot sets: each on set has a scheduler; draws play on the Ambience bus.
#[allow(clippy::too_many_arguments)]
fn schedule_one_shot_sets(
    sets: Res<OneShotSets>,
    time: Res<Time<Real>>,
    bank: Res<AudioBank>,
    mixer: Res<AudioMixer>,
    player: Player,
    mut events: MessageWriter<AudioEvent>,
    mut commands: Commands,
    mut schedulers: Local<BTreeMap<u64, OneShotScheduler>>,
) {
    if mixer.0.outdoor < 0.5 {
        return;
    }
    let on: Vec<_> = sets.0.iter().filter(|o| o.volume > 0.0).collect();
    schedulers.retain(|k, _| on.iter().any(|o| o.key == *k));
    for o in on {
        let sched = schedulers.entry(o.key).or_insert_with(|| OneShotScheduler::new(o.key));
        let chances: Vec<f32> = o.sounds.iter().map(|(_, c)| *c).collect();
        let Some(i) = sched.tick(time.delta_secs(), o.interval_s, &chances) else { continue };
        let id = &o.sounds[i].0;
        let Some(file) = bank.0.get(id) else { continue };
        tell(&mut events, AudioEvent::OneShot { sound: id.clone(), volume: o.volume, bus: Bus::Ambience });
        let voice = Voice { sound: id.clone(), bus: Bus::Ambience, base: file.volume, level: o.volume, target: o.volume, looping: false };
        spawn_voice(&mut commands, &player, &file.path, voice, &mixer.0, &Start::default());
    }
}

/// No bed is wanted and those that play fade out.
fn beds_rest(wanted: &[(RecordId, f32)], mut targets: impl Iterator<Item = f32>) -> bool {
    wanted.is_empty() && targets.all(|t| t <= 0.0)
}

/// Keeps one looping Ambience voice per wanted bed, weighted by the outdoor exposure.
#[allow(clippy::too_many_arguments)]
fn reconcile_ambience(
    loops: Res<AmbienceLoops>,
    bank: Res<AudioBank>,
    mixer: Res<AudioMixer>,
    player: Player,
    mut beds: Query<&mut Voice, With<AmbienceBed>>,
    mut events: MessageWriter<AudioEvent>,
    mut commands: Commands,
) {
    let wanted = loops.0.desired(mixer.0.outdoor);
    if beds_rest(&wanted, beds.iter().map(|v| v.target)) {
        return;
    }
    let playing: Vec<_> = beds.iter().map(|v| (v.sound.clone(), v.target)).collect();
    for change in reconcile_loops(&playing, &wanted) {
        match change {
            LoopChange::Start { sound, target } => {
                let Some(file) = bank.0.get(&sound) else { continue };
                tell(&mut events, AudioEvent::LoopStart { sound: sound.clone(), target });
                let voice = Voice { sound, bus: Bus::Ambience, base: file.volume, level: 0.0, target, looping: true };
                spawn_voice(&mut commands, &player, &file.path, voice, &mixer.0, &Start::default()).insert(AmbienceBed);
            }
            LoopChange::Retarget { sound, target } => {
                beds.iter_mut().filter(|v| v.sound == sound).for_each(|mut v| v.target = target);
            }
            LoopChange::Stop { sound } => {
                tell(&mut events, AudioEvent::LoopStop { sound: sound.clone() });
                beds.iter_mut().filter(|v| v.sound == sound).for_each(|mut v| v.target = 0.0);
            }
        }
    }
}

fn listener_pos(listener: &Query<&GlobalTransform, With<SpatialListener>>) -> Option<Vec3> {
    listener.iter().next().map(GlobalTransform::translation)
}

/// Resolves `PlaySound` and `PlaySoundScaled` cues and starts them, culled by distance and capped
/// per cue and overall; a `PlayLine` always starts.
#[allow(clippy::too_many_arguments)]
fn play_cues(
    mut plays: MessageReader<PlaySound>,
    mut scaled: MessageReader<PlaySoundScaled>,
    mut lines: MessageReader<PlayLine>,
    mut cues: ResMut<AudioCues>,
    bank: Res<AudioBank>,
    mixer: Res<AudioMixer>,
    player: Player,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    places: Query<&GlobalTransform>,
    instances: Query<(&CueInstance, &Voice)>,
    mut events: MessageWriter<AudioEvent>,
    mut commands: Commands,
    mut missing: Local<std::collections::HashSet<RecordId>>,
) {
    let ear = listener_pos(&listener);
    let mut one_shots = instances.iter().filter(|(_, v)| !v.looping).count();
    let mut started: Vec<RecordId> = Vec::new();
    let scaled = scaled.read().map(|s| (&s.play, s.volume.max(0.0), false));
    for (play, scale, line) in plays.read().map(|p| (p, 1.0, false)).chain(scaled).chain(lines.read().map(|l| (&l.0, 1.0, true))) {
        let cue = cues.0.resolve(&play.cue).and_then(|c| Some((bank.0.get(&c.sound)?, c)));
        let Some((file, cue)) = cue else {
            if missing.insert(play.cue.clone()) {
                warn!("audio: nothing to play for {}", play.cue.as_str());
            }
            continue;
        };
        let at = match play.at {
            SoundAt::Listener => None,
            SoundAt::Point(p) => Some(p),
            SoundAt::Entity(e) => Some(places.get(e).map_or(Vec3::ZERO, GlobalTransform::translation)),
            SoundAt::Offset(e, offset) => Some(places.get(e).map_or(Vec3::ZERO, |g| g.transform_point(offset))),
        };
        let spatial = if at.is_some() { cue.attenuation } else { None };
        let distance_gain = match (spatial, at, ear) {
            (Some(att), Some(p), Some(ear)) => att.gain(p.distance(ear)),
            _ => 1.0,
        };
        let live = instances.iter().filter(|(c, _)| c.0 == cue.cue).count() + started.iter().filter(|c| **c == cue.cue).count();
        let culled = distance_gain <= 0.0 || one_shots >= MAX_ONE_SHOTS || (cue.max_instances > 0 && live >= usize::from(cue.max_instances));
        if culled && !line {
            continue;
        }
        one_shots += 1;
        started.push(cue.cue.clone());
        tell(&mut events, AudioEvent::Cue { cue: cue.cue.clone(), sound: cue.sound.clone(), bus: cue.bus });
        let Cue { cue: cue_id, sound, bus, volume, pitch, .. } = cue;
        let voice = Voice { sound, bus, base: file.volume * volume * scale, level: 1.0, target: 1.0, looping: false };
        let start = Start { spatial, pitch: Some(pitch), distance_gain: Some(distance_gain) };
        let mut e = spawn_voice(&mut commands, &player, &file.path, voice, &mixer.0, &start);
        e.insert(CueInstance(cue_id));
        if let Some(p) = at {
            // Its place in its first frame already: transforms are propagated only at the frame's end.
            e.insert(GlobalTransform::from_translation(p));
        }
        match play.at {
            SoundAt::Listener => {}
            SoundAt::Point(p) => {
                e.insert(Transform::from_translation(p));
            }
            SoundAt::Entity(parent) => {
                e.insert((Transform::IDENTITY, ChildOf(parent)));
            }
            SoundAt::Offset(parent, offset) => {
                e.insert((Transform::from_translation(offset), ChildOf(parent)));
            }
        }
    }
}

/// Gives each new `LoopEmitter` a looping positional child voice (it goes with its entity).
fn start_emitters(
    emitters: Query<(Entity, &LoopEmitter), Without<EmitterStarted>>,
    mut cues: ResMut<AudioCues>,
    bank: Res<AudioBank>,
    mixer: Res<AudioMixer>,
    player: Player,
    mut commands: Commands,
) {
    for (entity, emitter) in &emitters {
        commands.entity(entity).insert(EmitterStarted);
        let Some(cue) = cues.0.resolve(&emitter.cue) else { continue };
        let Some(file) = bank.0.get(&cue.sound) else { continue };
        let voice = Voice { sound: cue.sound.clone(), bus: cue.bus, base: file.volume * cue.volume, level: 1.0, target: 1.0, looping: true };
        let start = Start { spatial: Some(cue.attenuation.unwrap_or_default()), pitch: Some(cue.pitch), distance_gain: Some(0.0) };
        spawn_voice(&mut commands, &player, &file.path, voice, &mixer.0, &start)
            .insert((CueInstance(cue.cue), Transform::IDENTITY, ChildOf(entity)));
    }
}

/// Ticks the music player, plays its commands and reports finished tracks.
#[allow(clippy::too_many_arguments)]
fn drive_music(
    time: Res<Time<Real>>,
    mut music: ResMut<Music>,
    mixer: Res<AudioMixer>,
    player: Player,
    mut voices: Query<(Entity, &MusicVoice, Option<&mut AudioSink>)>,
    mut events: MessageWriter<AudioEvent>,
    mut commands: Commands,
) {
    for (_, voice, sink) in &voices {
        if sink.is_some_and(AudioSinkPlayback::empty) {
            music.0.finished(voice.0);
        }
    }
    for cmd in music.0.tick(time.delta_secs()) {
        match cmd {
            MusicCommand::Start { voice, path } => {
                tell(&mut events, AudioEvent::MusicStart { path: path.clone() });
                let mut e = commands.spawn(MusicVoice(voice));
                if let Some(sound) = player.sound(&path) {
                    // Starts silent; the level below sets its gain from the next frame on.
                    let settings = PlaybackSettings::ONCE.with_volume(Volume::Linear(0.0));
                    e.insert((AudioPlayer(sound), settings));
                }
            }
            MusicCommand::Stop { voice } => {
                for (e, v, _) in &voices {
                    if v.0 == voice {
                        commands.entity(e).try_despawn();
                    }
                }
            }
        }
    }
    let levels: BTreeMap<_, _> = music.0.voices().collect();
    for (_, v, sink) in &mut voices {
        if let (Some(mut sink), Some(level)) = (sink, levels.get(&v.0)) {
            sink.set_volume(Volume::Linear(mixer.0.gain(Bus::Music, equal_power(*level), 1.0)));
        }
    }
}

/// Writes the player's volumes into the mixer when they change.
/// A [`SessionMute`] keeps the master bus muted over them.
fn apply_volumes(volumes: Res<AudioVolumes>, session: Option<Res<SessionMute>>, mut mixer: ResMut<AudioMixer>) {
    let session_changed = session.as_ref().is_some_and(DetectChanges::is_changed);
    if volumes.is_changed() || session_changed {
        volumes.0.apply(&mut mixer.0);
        if session.is_some_and(|s| s.0) {
            mixer.0.set_muted(Bus::Master, true);
        }
    }
}

/// Advances the duck envelopes from the buses that sound now (any voice with a level that is not out of earshot, any
/// music voice) and the host's holds, and writes the duck gains into the mixer.
fn duck_buses(
    time: Res<Time<Real>>,
    mut ducking: ResMut<AudioDucking>,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    voices: Query<(&Voice, Option<(&SpatialVoice, &GlobalTransform)>)>,
    music: Res<Music>,
    mut mixer: ResMut<AudioMixer>,
) {
    if ducking.0.rules().is_empty() {
        return;
    }
    let ear = listener_pos(&listener);
    let near = |place: Option<(&SpatialVoice, &GlobalTransform)>| {
        place.zip(ear).is_none_or(|((s, at), ear)| s.0.gain(at.translation().distance(ear)) > 0.0)
    };
    let tracks = music.0.voices().map(|(_, level)| (Bus::Music, level, None));
    let playing = triggers_playing(ducking.0.rules(), voices.iter().map(|(v, place)| (v.bus, v.level, place)).chain(tracks), near);
    ducking.0.tick(time.delta_secs(), |bus| playing[bus as usize]);
    let mut next = mixer.0.clone();
    ducking.0.apply(&mut next);
    if next != mixer.0 {
        mixer.0 = next;
    }
}

/// The buses a rule waits for that sound now. Whether a voice `(bus, level, place)` is `near` is asked only on such a bus,
/// and only until one is.
fn triggers_playing<T>(rules: &[sf_audio::DuckRule], voices: impl Iterator<Item = (Bus, f32, T)>, near: impl Fn(T) -> bool) -> [bool; Bus::COUNT] {
    let mut waits = [false; Bus::COUNT];
    for rule in rules {
        if let sf_audio::DuckTrigger::Bus(bus) = rule.trigger {
            waits[bus as usize] = true;
        }
    }
    let mut playing = [false; Bus::COUNT];
    if waits != playing {
        for (bus, level, place) in voices {
            let i = bus as usize;
            if waits[i] && !playing[i] && level > 0.0 {
                playing[i] = near(place);
            }
        }
    }
    playing
}

/// The outdoor exposure the listener's space asks for.
fn exposure(outdoors: ListenerOutdoors) -> f32 {
    if outdoors.0 { 1.0 } else { 0.0 }
}

/// Eases the mixer's outdoor exposure toward the listener's space.
fn ease_outdoor(time: Res<Time<Real>>, outdoors: Res<ListenerOutdoors>, mut mixer: ResMut<AudioMixer>) {
    if outdoors.is_changed() && !outdoors.is_added() {
        info!("audio: listener {}", if outdoors.0 { "outdoors" } else { "indoors (weather bus out)" });
    }
    let target = exposure(*outdoors);
    if (mixer.0.outdoor - target).abs() > 0.0 {
        let next = fade_toward(mixer.0.outdoor, target, time.delta_secs(), OUTDOOR_FADE_S);
        mixer.0.outdoor = next;
    }
}

/// A voice's output gain this frame: mixer x fade x distance curve.
pub fn voice_gain(mixer: &Mixer, voice: &Voice, spatial: Option<(&SpatialVoice, Vec3)>, ear: Option<Vec3>) -> f32 {
    let distance = match (spatial, ear) {
        (Some((s, at)), Some(ear)) => s.0.gain(at.distance(ear)),
        _ => 1.0,
    };
    mixer.gain(voice.bus, voice.level, voice.base) * distance
}

type VoiceItem = (
    Entity,
    &'static mut Voice,
    Option<&'static mut AudioSink>,
    Option<&'static mut SpatialAudioSink>,
    Option<&'static SpatialVoice>,
    Option<&'static GlobalTransform>,
);

/// Eases loop levels, applies bus and distance gains to the sinks, and drops faded-out loops. As it runs every frame, it
/// also moves the contacts' clock when nothing touched.
fn fade_voices(
    time: Res<Time<Real>>,
    mixer: Res<AudioMixer>,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    mut voices: Query<VoiceItem>,
    mut clock: ResMut<ContactClock>,
    mut impacts: ResMut<ContactAudio>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    clock.rest(&mut impacts, dt);
    let ear = listener_pos(&listener);
    for (e, mut v, sink, spatial_sink, spatial, at) in &mut voices {
        if v.looping {
            let level = fade_toward(v.level, v.target, dt, FADE_S);
            if (level - v.level).abs() > 0.0 {
                v.level = level;
            }
            if v.level <= 0.0 && v.target <= 0.0 {
                commands.entity(e).try_despawn();
                continue;
            }
        }
        let gain = voice_gain(&mixer.0, &v, spatial.zip(at.map(GlobalTransform::translation)), ear);
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(gain));
        }
        if let Some(mut sink) = spatial_sink {
            sink.set_volume(Volume::Linear(gain));
        }
    }
}

/// Writes the event and its log line.
fn tell(events: &mut MessageWriter<AudioEvent>, event: AudioEvent) {
    match &event {
        AudioEvent::LoopStart { sound, target } => info!("audio: loop start {} (target {target:.2})", sound.as_str()),
        AudioEvent::LoopStop { sound } => info!("audio: loop stop {}", sound.as_str()),
        AudioEvent::OneShot { sound, volume, bus } => info!("audio: one-shot {} (volume {volume:.2}, {bus:?})", sound.as_str()),
        AudioEvent::Cue { cue, sound, bus } => info!("audio: cue {} -> {} ({bus:?})", cue.as_str(), sound.as_str()),
        AudioEvent::MusicStart { path } => info!("audio: music {path}"),
    }
    events.write(event);
}

#[cfg(test)]
mod counts;
#[cfg(test)]
mod duck_tests;
#[cfg(test)]
mod long_life_tests;
#[cfg(test)]
mod request_tests;
#[cfg(test)]
mod tests;
