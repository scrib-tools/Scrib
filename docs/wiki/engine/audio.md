# Audio

## What it does
Sound is a mixer of buses over `bevy_audio`. The framework core holds buses, attenuation, cues, music, footsteps,
impacts and ambience logic (testable without a device); the Morrowind adapter turns SOUN/SNDG/DOOR records, music
folders and voice INFOs into that data; the game glue turns facts into sounds. Agents cannot hear: every start and stop
is an event and an `info!` line.

## How it works
- **Core** (`superfargoth/crates/sf_audio`, Bevy-free): `Bus` (`lib.rs:34`: Master, Ambience, Weather, Sfx, Music, Ui,
  Voice, Movie), `Mixer` (`:85`), `SoundBank`/`SoundFile`, `OneShotScheduler`, `attenuation.rs`, sound groups (cues
  with variants), `music.rs` player, `mood.rs` (`MusicMoods`: which music when, from `sf.audio.music` records), `footsteps.rs`, `impacts.rs` (physics impacts and slides), `ambience.rs` layers,
  `volume.rs` (`VolumeSettings`, perceptual slider curve, mutes, ducking rules: speech ducks music).
- **Bevy plugin** (`sf_audio_bevy`): `SfAudioPlugin` (`lib.rs:209`): bus loops and one-shots (`BusSound`),
  random sets (`OneShotSets`), cue one-shots 2D or positional, looping emitters, ambience beds, music. Positional
  voices take their curve from `sf_audio::Attenuation`; `SpatialListener` only pans. Features: `physics`
  (`PhysicsAudioPlugin`, `physics.rs:19`), `weather` (`WeatherAudioPlugin`, `weather.rs:15`: beds, thunder),
  `settings` (`SettingsAudioPlugin`, `settings.rs:17`: volumes from the settings store, persisted in the profile).
  `AudioVolumes` (when changed) and `AudioDucking` (each frame) write the mixer; `AudioEvent` messages for every start/stop, written and logged by `tell`.
- **At rest** only the one-shot sets, music, ducking and fades run. Seven systems wait for a cause (`requests_wait`: a `BusSound` or `ContactSound`,
  volumes, mute or `ListenerOutdoors` changed, the exposure easing, a slide, a new emitter, a voice without a sink, a bed), `play_cues` for a cue
  (`cues_wait`). Asked once, before the first of the seven: a new request goes into the condition, and its writer before `AudioSystems`, or it waits a frame.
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
  the script runtime plays them); the word for the boots' weight class (`Footwear::word`); a music folder's tracks via the VFS (`vfs_tracks`); NPC voices (`voice.rs`): INFO selection, idle chatter timing (quiet while a greeting is in progress),
  lip-sync envelope, which moves the mouth (`mw_audio_bevy/src/mouths.rs`: `LipSync` x `audio.mouth.gain` -> `Talking` of `mw_actors_bevy/src/faces.rs`; `audio.mouth.enabled`, off). The greeting itself (when to say Hello, stop, turn) is the walkers'
  (`mw_walkers_bevy/src/greeting.rs`, MA4c2), not `voice.rs`.
- **Game glue** (`mw_audio_bevy::add`, `lib.rs:84`, called at `mw_exterior_bevy/src/exterior.rs:288`): listener on the
  door-using camera; door open sound travels with the player through a load; `LoopEmitter` children spawned with the
  cell's near level and unloaded with it (`emitter_census` logs counts); music (below); a swing door's open or close sound on each toggle
  (`swing_door_sounds`, from the door shell's `DoorChanged`, IN33c3; travel doors: `door_sounds`).
- **Cue records** (`sf_audio/src/cue_records.rs` `CueDef`): several sounds under one name, never the same twice in a row; `levels` and `rates` bring each
  sound to the others' loudness and speed. A signal (screens, a lock that opens) has one sound, what repeats has several.
- **Steps** (`mw_audio_bevy/src/steps.rs`; `sf_audio/src/footsteps.rs` `StepRows`): the clips' `SoundGen` keys (graph `footstep` events; walkers and
  action bodies alike, found from the animator up to its `Footsteps`), else a `StrideTimer`, play the rows of `sf.audio.step`
  (`base/records/step_sounds.ron`): by event, ground and footwear, the best fit of each layer. `audio.step.enabled` (off; on in the game): the ground (`water` for feet
  in it, `InWater`), louder the faster, `land` after a fall, swimming strokes. Off: the footwear alone. The land (`TerrainHeights`) is the surface
  `ground` (`SurfaceId::GROUND`), whatever its texture; a run's rows have `from_mps`; a sneaking body is silent (`audio.step.sneak_volume`). Files of
  the install that no record names become sounds in `base/records/sounds.ron` (`SOUN`).
- **Events** (`mw_audio_bevy/src/events.rs`; `sf_audio/src/event_records.rs` `EventSounds`): a refused locked thing, a try at a lock or trap, an opened container
  (at the thing) and the player's raised skill play the cue of the `sf.audio.event` record (`base/records/event_sounds.ron`): by the thing's record id, the sound a door opens with (doors of one make),
  its kind (`door`, `container`), else the event's own. `audio.event.enabled` (off; on in the game). A closing chest and a lock opened with its key are silent.
- **A shooter's clips** (`mw_audio_bevy/src/clip_sounds.rs` `anim_sounds`): the `Sound: <id>` keys (`mw_anim::events::SOUND`) of a move's clip play on
  the body whose `Wielded` class shoots (`ArmedClass::shoots`): the pull and the release, as the clip has them. Each key once, whatever the clip's weight
  (it may still blend in); never those of the first-person arms, a walk or a melee class. An id without a cue is silent. While `combat.ranged.enabled`
  is off a bow is of the sword's class, so nothing changes. What clips do not say (whoosh, wall): "Flights"; the whoosh of a blade: "Blows".
- **Flights** (`sf_audio_bevy/src/flight.rs`, feature `projectiles`, `FlightAudioPlugin`): any projectile by the record `sf.audio.flight`
  (`release`, `loop`, `world: {"default": .., "<surface>": ..}`, all optional, `"none"` = silent). Whoever launches it sends the record's
  `FlightSounds` along as a `FlightSound` message; shots do (`sf_shots_bevy/src/flight.rs`; which: `mw_rpg_bevy/src/shot.rs` `sounds`, own id, else `arrow`, `bolt`, `thrown`; the
  live records). Release on the shooter; the loop on an entity of its own that follows the flight, not its look, for the nearest
  `audio.flight.max_loops`; the world's sound once at the point, by surface, for `End::World` alone. A body hit is hit feel's. An unknown cue
  warns once a run. Nothing runs while no sounding flight is in the air. `bevyrrowind/base/records/flight_sounds.ron` ships without a sound.
- **Cue records** (`sf.audio.cue`, `sf_audio/src/cue_records.rs`, loaded by `mw_audio_bevy/src/cue_records.rs`): sounds under a name of their
  own with a range of pitch and volume; bus and reach are the first sound's. A cue nothing can play is one warning (`play_cues`).
- **Blows** (`mw_player_bevy/src/blow_sounds.rs`): swing, hit by material and weapon, guard; `combat.sound.enabled`, `combat.sound.swing.enabled`
  (on). Rows: `base/records/{hit_feel,blow_sounds}.ron`. A miss is the swing alone. A wall struck is silent.
- **Music** (`mw_audio_bevy/src/music.rs`): moods from `bevyrrowind/base/records/music.ron` (explore, battle, death; one more is
  one more record, taken live in dev builds). Each frame `facts` says whether somebody fights the player and whether the
  player is dead (`sf_death_bevy::Dead`); `sf_audio_bevy/src/mood.rs` `choose` asks for the mood. A fighter is an `AiCombat` on the
  player that is neither `Dormant` nor dead: only `decide_combat` removes `AiCombat`, and it skips dormant bodies, so corpses and
  those left behind keep it. A knocked-down enemy is dormant too: past the 5 s hold its fight's music stops until it is up.
- **Scripts** (`mw_audio_bevy/src/script_sound.rs`): a script's `Say` plays on its speaker (an actor by its key; the player: not
  positional) and cuts that speaker's old line; the file joins the bank on demand, as mp3 or wav whatever the name says.
  Its four systems run only for a cause (`script_sound_waits`: an unread `ScriptSay`, `ScriptMusic` or `LoadDone`, the switch
  turned, a line that plays), the whole set after `ScriptSaysSent`: the condition is asked once, before the first of them.
  `StreamMusic` is `MusicPlayer::play_now`: a crossfade, then no mood until the track ends, cannot load, or `clear_now` (a loaded
  game, the main menu, the switch turned off). Speech ducks music in every build. In `dev`, the line is the speaker's `Speaking` too:
  lip sync, and no bark over it.
- **Out of earshot** (`PlayLine`, `sf_audio_bevy/src/lib.rs` `play_cues`): distance and caps cull every one-shot except a `PlayLine`,
  which starts silent, takes its time and is heard once the listener comes near. A voice out of earshot ducks nothing.
- **Impacts** (`sf_audio_bevy/src/physics.rs`, `mw_audio_bevy/src/impacts.rs`): each contact the physics reports is a hit (or a slide)
  between two surfaces; `ImpactAudio` drops the soft and the too frequent ones and plays the cue of the pair, else of the thing that
  moves, else of what it hits, else of `default`. How a surface sounds is a record, `bevyrrowind/base/records/impact_sounds.ron`; what an
  item is made of too, `item_surfaces.ron`: its own record, then its class (`weapon.longblade`), then `weapon`. The game's items ask
  `mw_walkers_bevy/src/item_surfaces.rs`, a table made once for all items (surface ids are given out by the app's `Surfaces`); a level's
  object says `surface: ".."`. Both files are taken live in dev builds, the second for items that come into the world from then on.
  Models of the game have a surface by their textures' names (`texture_surfaces.ron`, [physics](physics.md)), terrain has none. Limp bodies are silent.
- **Blows on breakables** (`mw_audio_bevy/src/impacts.rs` `blows`): no contact of the physics, so `ImpactAudio::blow` gives the material's sound at
  `audio.impact.blow_ns` (which band) and `audio.impact.blow_volume`; the same records and switch.
- **Dev-feature only** (`mw_audio_bevy` `dev`, `VoicePlugin` `lib.rs:525`): NPC voices (the Hello the walker greeting asks
  for, spoken by `present_lines` `lib.rs:630`; idle chatter, `SayVoice`, `LipSync`), NPC boots.
  Without them no NPC greets (nobody can say Hello). Gated until the owner hears them (visual-checks AU-3..AU-5).

## Bevy features used
`bevy_audio` (default features off in the workspace, `Cargo.toml:24`), `SpatialListener`, messages for audio events.

## Switches and counters
Volume sliders via the options screen (audio page). Log lines per start/stop; `emitter_census`. No `--off` part for
audio. `audio.music.battle` (off): battle and death music; `audio.music.{battle_hold_s,crossfade_s,min_hold_s}`. Test scene
`level-fight-music` (AU-7, AU-8), log line `audio: music <path>`. `audio.script.enabled` (off): what scripts play; log
`audio: a script says <path>`, `no file` when it is missing. `audio.impact.enabled` (off; on in the game, `base/records/tunables.ron`): thrown, knocked and dropped things;
`audio.impact.*`: how hard, how loud, how often. Test scene `level-impact-sounds` (AU-9), log `audio: cue <id> -> <sound>`; a record that
names a sound the install lacks: `sf.audio.impact names sounds that are not there`. In the game's console: `StreamMusic "Special\MW_Triumph.mp3"`.

## Known limits
An arrow on a breakable sounds twice while `audio.impact.enabled` is on and its record has a `world`: the blow's material, and its own. A
flight's loop is cut, not faded, at its end, and plays on while the game is paused, as every loop does.
An item dropped from the bag sounds twice while impacts are on: the bag's click, then its landing. Only stone and wood have a slide
loop, whose seam nobody has checked; a hit's impulse picks no harder sound yet (one per surface).
Script lines and tracks are off in the game (AU-8). `SayDone` is 0 from the `Say` until the voice is gone (`ScriptLines`, written by `script_sound.rs` `keep_audible`), 1 when nothing plays: switch off, no file, speaker not loaded. A voice that never ends (a lost sound device) counts until
`audio.script.overtime_s` (5 s) after its file's length (`Sound::length`), or `audio.script.line_max_s` (120 s) when the file does not say; it is not cut. `StopSound` and `PlaySound3D*` do nothing (scripting-adapter.md).
A script's line comes from the speaker's feet, as every voice does (OpenMW: its head). Interior `AmbienceLayers` "cell" beds
are missing (not built, a follow-up); any pack with interiors needs them. Voices are dev-only. No reverb or
occlusion in the code reviewed here.

## Specs
`superfargoth/docs/specs/audio.md` ("Moods", "Scripts", "Impacts"), [ledger](../../ledger/audio.md), `video.md` (movie bus).
