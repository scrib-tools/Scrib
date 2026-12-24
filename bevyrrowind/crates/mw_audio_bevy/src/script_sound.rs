//! What a script plays (superfargoth `docs/specs/audio.md` "Scripts"; BG-146): the voice line of a `Say` on its speaker and
//! the track of a `StreamMusic` over the moods. Switch `audio.script.enabled`: off, the messages are read and dropped.
//!
//! As `OpenMW` at 4e718b50 (`apps/openmw/mwsound/soundmanagerimp.cpp` `say`, `streamMusic`, `updateMusic`, `clear`): a new
//! line cuts its speaker's old one, the player's own is not positional, a missing file changes nothing; no playlist, not even
//! the death track, breaks into a script's track, only another script's; a loaded game ends both. [`ScriptLines`] says whose
//! line still plays (`SayDone`): as long as the voice's entity is there, so not after a failed file or without a card. Out of
//! earshot it plays silent ([`PlayLine`]), and no line counts for long after its file should have ended (`Limits`).

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_asset::Assets;
use bevy_audio::AudioPlayer;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use bevy_time::{Real, Time};
use mw_rpg_bevy::dialogue::{ScriptLines, ScriptMusic, ScriptSay, ScriptSaysSent, key};
use sf_audio::{Attenuation, Bus, SCRIPT_LINE_MAX_S, SCRIPT_OVERTIME_S, SCRIPT_SOUND};
use sf_audio_bevy::{AudioBank, AudioCues, AudioDucking, AudioSystems, CueInstance, Music, PlayLine, PlaySound, Sound, SoundAt, Voice};
use sf_character_bevy::{Character, CharacterPlacement};
use sf_records::{RecordDb, RecordId};
use sf_save_bevy::LoadDone;
use sf_tunables_bevy::TunablesAppExt;
use sf_vfs::Vfs;

/// Where the files are, how far a voice carries, the switch, and the lines that play.
#[derive(Resource)]
struct ScriptSounds {
    vfs: Arc<Vfs>,
    range: Attenuation,
    on: bool,
    lines: Vec<Line>,
    limits: Limits,
}

/// How long a line may hold its script, whatever its voice does (a lost sound device ends none).
struct Limits {
    /// Beyond the length of its file.
    overtime_s: f32,
    /// When the file does not say.
    max_s: f32,
}

/// A line that plays, the entity its voice is on (`None`: the listener) and its cue.
struct Line {
    say: ScriptSay,
    on: Option<Entity>,
    cue: RecordId,
    /// Seconds since the `Say`.
    age_s: f32,
}

/// This module's systems, before and after [`AudioSystems`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ScriptSoundSystems;

/// A game was loaded, a script wants a line or a track, the switch was turned, or a line plays. Every message the set reads
/// is read here, always, so none left over wakes it later.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn script_sound_waits(
    (mut done, mut says, mut tracks): (MessageReader<LoadDone>, MessageReader<ScriptSay>, MessageReader<ScriptMusic>),
    sounds: Res<ScriptSounds>,
    mut was_on: Local<Option<bool>>,
) -> bool {
    let told = [done.read().count(), says.read().count(), tracks.read().count()] != [0; 3];
    let turned = was_on.replace(sounds.on) != Some(sounds.on);
    told || turned || !sounds.lines.is_empty()
}

pub(super) fn add(app: &mut App, db: &RecordDb, vfs: &Arc<Vfs>) {
    let range = mw_audio::voice::voice_attenuation(db);
    let limits = Limits { overtime_s: SCRIPT_OVERTIME_S.default_value(), max_s: SCRIPT_LINE_MAX_S.default_value() };
    app.insert_resource(ScriptSounds { vfs: Arc::clone(vfs), range, on: SCRIPT_SOUND.default_value(), lines: Vec::new(), limits })
        .add_message::<ScriptSay>()
        .add_message::<ScriptMusic>()
        .add_message::<LoadDone>()
        .init_resource::<ScriptLines>()
        // The whole set after what the scripts sent: its condition is asked once, before the first of it.
        .configure_sets(Update, ScriptSoundSystems.after(ScriptSaysSent).run_if(script_sound_waits))
        .add_systems(Update, (end_with_the_game, say, stream_music).chain().before(AudioSystems).in_set(ScriptSoundSystems))
        .add_systems(Update, keep_audible.after(AudioSystems).in_set(ScriptSoundSystems));
    let _ = app.add_tunable(&SCRIPT_SOUND).bind_resource(|s: &mut ScriptSounds, on| s.on = on);
    let _ = app.add_tunable(&SCRIPT_OVERTIME_S).bind_resource(|s: &mut ScriptSounds, v| s.limits.overtime_s = v);
    let _ = app.add_tunable(&SCRIPT_LINE_MAX_S).bind_resource(|s: &mut ScriptSounds, v| s.limits.max_s = v);
    duck_music(app);
}

/// Speech over music, whoever speaks.
pub(super) fn duck_music(app: &mut App) {
    let mut ducker = app.world_mut().resource_mut::<AudioDucking>();
    for rule in mw_audio::voice::ducking() {
        ducker.0.add_rule(rule);
    }
}

/// The voices that speak now: a speaker's is its child, the player's nobody's.
#[derive(SystemParam)]
struct Spoken<'w, 's>(Query<'w, 's, (Entity, &'static Voice, Option<&'static ChildOf>), With<CueInstance>>);

impl Spoken<'_, '_> {
    fn cut(&self, speaker: Option<Entity>, commands: &mut Commands) {
        for (e, voice, parent) in &self.0 {
            if voice.bus == Bus::Voice && parent.map(ChildOf::parent) == speaker {
                commands.entity(e).try_despawn();
            }
        }
    }
}

/// The world ends (the main menu): its scripts' track and the player's line with it.
pub fn end_script_sounds(world: &mut World) {
    if world.contains_resource::<ScriptSounds>() {
        let _ = world.run_system_cached(end);
    }
}

fn end(mut music: ResMut<Music>, spoken: Spoken, mut commands: Commands) {
    music.0.clear_now();
    spoken.cut(None, &mut commands);
}

/// A loaded game starts without what the old one's scripts played, and so does the game with the switch turned off.
fn end_with_the_game(
    mut done: MessageReader<LoadDone>,
    sounds: Res<ScriptSounds>,
    mut was_on: Local<bool>,
    music: ResMut<Music>,
    spoken: Spoken,
    commands: Commands,
) {
    let loaded = done.read().any(|d| d.0.is_ok());
    let turned_off = std::mem::replace(&mut *was_on, sounds.on) && !sounds.on;
    if loaded || turned_off {
        end(music, spoken, commands);
    }
}

#[allow(clippy::too_many_arguments)] // system parameters
fn say(
    mut says: MessageReader<ScriptSay>,
    mut sounds: ResMut<ScriptSounds>,
    actors: Query<(Entity, Option<&CharacterPlacement>), With<Character>>,
    spoken: Spoken,
    mut bank: ResMut<AudioBank>,
    mut cues: ResMut<AudioCues>,
    mut play: MessageWriter<PlayLine>,
    mut commands: Commands,
) {
    let lines: Vec<&ScriptSay> = says.read().filter(|_| sounds.on).collect();
    let mut spoke = Vec::new();
    // Of one frame's lines of a speaker the last is heard: the newest first, the others are cut unheard.
    for line in lines.iter().rev() {
        if spoke.contains(&line.speaker) {
            continue;
        }
        let Some(path) = mw_audio::vfs_file(&sounds.vfs, &line.path) else {
            warn!("audio: a script's Say: no file {}", line.path);
            continue;
        };
        let speaker = match line.speaker {
            None => None,
            Some(actor) => {
                let Some((e, _)) = actors.iter().find(|(e, placement)| key(*e, *placement) == actor) else {
                    info!("audio: a script's Say {path}: {actor:?} is not here");
                    continue;
                };
                Some(e)
            }
        };
        let cue = mw_audio::voice::voice_cue(line.path.strip_prefix("sound/").unwrap_or(&line.path));
        if !bank.0.0.contains_key(&cue) {
            mw_audio::voice::add_voice(cue.clone(), path.clone(), sounds.range, &mut bank.0, &mut cues.0);
        }
        spoken.cut(speaker, &mut commands);
        info!("audio: a script says {path} ({speaker:?})");
        #[cfg(feature = "dev")]
        if let (Some(e), Some(actor)) = (speaker, line.speaker) {
            crate::voices::script_line(&mut commands, e, actor, cue.clone(), path);
        }
        sounds.lines.retain(|l| l.say.speaker != line.speaker);
        sounds.lines.push(Line { say: (*line).clone(), on: speaker, cue: cue.clone(), age_s: 0.0 });
        play.write(PlayLine(PlaySound { cue, at: speaker.map_or(SoundAt::Listener, SoundAt::Entity) }));
        spoke.push(line.speaker);
    }
}

/// A voice that plays: its cue, whom it is on, its file.
type Playing<'a> = (&'a CueInstance, Option<&'a ChildOf>, Option<&'a AudioPlayer<Sound>>);

/// Tells the scripts whose line still plays: one whose voice is there, and not for longer than [`Limits`] says.
fn keep_audible(
    time: Res<Time<Real>>,
    files: Option<Res<Assets<Sound>>>,
    mut sounds: ResMut<ScriptSounds>,
    voices: Query<Playing>,
    mut audible: ResMut<ScriptLines>,
) {
    if !sounds.lines.is_empty() {
        let ScriptSounds { lines, limits, .. } = &mut *sounds;
        lines.retain_mut(|l| {
            let Some((.., player)) = voices.iter().find(|(cue, parent, _)| cue.0 == l.cue && parent.map(ChildOf::parent) == l.on) else {
                return false;
            };
            l.age_s += time.delta_secs();
            let length = player.zip(files.as_ref()).and_then(|(p, files)| files.get(&p.0)?.length());
            let goes_on = l.age_s <= length.map_or(limits.max_s, |s| s.as_secs_f32() + limits.overtime_s);
            if !goes_on {
                warn!("audio: a script's line {} never ended ({:.0} s): the script goes on", l.say.path, l.age_s);
            }
            goes_on
        });
    }
    let speakers = sounds.on.then(|| sounds.lines.iter().map(|l| l.say.speaker).collect());
    audible.set_if_neq(ScriptLines(speakers));
}

fn stream_music(mut tracks: MessageReader<ScriptMusic>, sounds: Res<ScriptSounds>, mut music: ResMut<Music>) {
    for track in tracks.read().filter(|_| sounds.on) {
        let Some(path) = mw_audio::vfs_file(&sounds.vfs, &track.path) else {
            warn!("audio: a script's StreamMusic: no file {}", track.path);
            continue;
        };
        music.0.play_now(&path);
    }
}

/// The systems [`script_sound_waits`] stands before, for the tests that count their runs.
#[cfg(test)]
pub(crate) fn resting() -> Vec<bevy_ecs::schedule::InternedSystemSet> {
    use crate::counts::of;
    vec![of(end_with_the_game), of(say), of(stream_music), of(keep_audible)]
}
