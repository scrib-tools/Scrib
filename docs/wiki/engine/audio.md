# Audio

## What it does
Sound is a mixer of buses over `bevy_audio`. The framework core holds buses, attenuation, cues, music, footsteps,
impacts and ambience logic (testable without a device); the Morrowind adapter turns SOUN/SNDG/DOOR records, music
folders and voice INFOs into that data; the game glue turns facts into sounds. Agents cannot hear: every start and stop
is an event and an `info!` line.

## How it works
- **Core** (`superfargoth/crates/sf_audio`, Bevy-free): `Bus` (`lib.rs:34`: Master, Ambience, Weather, Sfx, Music, Ui,
  Voice, Movie), `Mixer` (`:85`), `SoundBank`/`SoundFile`, `OneShotScheduler`, `attenuation.rs`, sound groups (cues
  with variants), `music.rs` player, `footsteps.rs`, `impacts.rs` (physics impacts and slides), `ambience.rs` layers,
  `volume.rs` (`VolumeSettings`, perceptual slider curve, mutes, ducking rules: speech ducks music).
- **Bevy plugin** (`sf_audio_bevy`): `SfAudioPlugin` (`lib.rs:209`): bus loops and one-shots (`BusSound`),
  random sets (`OneShotSets`), cue one-shots 2D or positional, looping emitters, ambience beds, music. Positional
  voices take their curve from `sf_audio::Attenuation`; `SpatialListener` only pans. Features: `physics`
  (`PhysicsAudioPlugin`, `physics.rs:19`), `weather` (`WeatherAudioPlugin`, `weather.rs:15`: beds, thunder),
  `settings` (`SettingsAudioPlugin`, `settings.rs:17`: volumes from the settings store, persisted in the profile).
  `AudioVolumes` and `AudioDucking` write the mixer each frame; `AudioEvent` messages for every start/stop.
- **Broken files** (`sf_audio_bevy/src/sound.rs`): voices play `Sound`, not Bevy's `AudioSource`, whose player unwraps the
  decoder and ends the game. `SoundLoader` opens the decoder once at load: a file no decoder takes is a failed asset and
  one error line with the file and its mod (`SfAudioPlugin::vfs`), never a sound. A wav cut off inside its samples plays
  what is left, with a warning. A cut mp3 or ogg just ends early.
- **Voices that never sound** (`end_silent_voices`): only a started one-shot ends by itself, so one whose file is missing
  or broken, or that has no sound card one frame after loading, is ended here; it would hold its slot (`MAX_ONE_SHOTS`,
  the cue's cap) and duck the music for good. A bad track leaves its playlists (`MusicPlayer::failed`) and the next one
  starts. A loop stays, silent, until its owner stops it. A bad file is read, and logged, once per run (`BrokenSounds`).
- **Morrowind content** (`mw_audio`, Bevy-free): every `SOUN` is a bank entry and a one-variant positional cue
  (range bytes in metres via `fAudio*` GMSTs); `SNDG` creature cues `<creature>/<kind>`; door sounds; loop emitters
  from lights with a sound and the vanilla `PlayLoopSound3D` activator idiom (`loop_script`, a named scaffold until
  the script runtime plays them); footsteps by boots weight class; `Music/Explore` and `Music/Battle` playlists via
  the VFS; NPC voices (`voice.rs`): INFO selection, idle chatter timing (quiet while a greeting is in progress),
  lip-sync envelope. The greeting itself (when to say Hello, stop, turn) is the walkers'
  (`mw_walkers_bevy/src/greeting.rs`, MA4c2), not `voice.rs`.
- **Game glue** (`mw_audio_bevy::add`, `lib.rs:79`, called at `mw_exterior_bevy/src/exterior.rs:226`): listener on the
  door-using camera; door open sound travels with the player through a load; `LoopEmitter` children spawned with the
  cell's near level and unloaded with it (`emitter_census` logs counts); explore/battle music; footsteps from clip
  `SoundGen` text keys (graph `footstep` events; walkers and action bodies alike, found from the animator up to its `Footsteps`), else a `StrideTimer`; a swing door's open or close sound on each toggle
  (`swing_door_sounds`, from the door shell's `DoorChanged`, IN33c3; travel doors: `door_sounds`).
- **Dev-feature only** (`mw_audio_bevy` `dev`, `VoicePlugin` `lib.rs:492`): NPC voices (the Hello the walker greeting asks
  for, answered by `say_hellos` `lib.rs:547` on the fixed tick; idle chatter, `SayVoice`, `LipSync`), NPC boots.
  Without them no NPC greets (nobody can say Hello). Gated until the owner hears them (visual-checks AU-3..AU-5).

## Bevy features used
`bevy_audio` (default features off in the workspace, `Cargo.toml:24`), `SpatialListener`, messages for audio events.

## Switches and counters
Volume sliders via the options screen (audio page). Log lines per start/stop; `emitter_census`. No `--off` part for
audio.

## Known limits
`CombatMusic` is never set (no combat yet), so battle music does not play. Interior `AmbienceLayers` "cell" beds
are missing (not built, a follow-up); any pack with interiors needs them. Voices are dev-only. No reverb or
occlusion in the code reviewed here.

## Specs
`superfargoth/docs/specs/audio.md`, `video.md` (movie bus).
