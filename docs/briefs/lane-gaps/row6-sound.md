# Row 6: impact sounds, battle music, script voice and music
Read at e5a45457. `sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`, `ab.rs` = `mw/mw_audio_bevy/src/lib.rs`, OMW = OpenMW 4e718b50. No remote lane changes audio files; don't edit `script_audio.rs` (lane-answers).
Order 6b, 6c, 6a; one commit each.

**All slices**
- Each gets a switch tunable: off in the game until the owner passes it, on in its test scene.
- No audio crate is in `CATALOG` (`mw/mw_devtools_bevy/src/perf/tunables.rs:33`): add `sf_audio::TUNABLES`, registered by `SfAudioPlugin`.
- New record kinds register in `mw/mw_mods/src/lib.rs:139` and `:563`. Model: `mw/mw_player_bevy/src/surface_fx.rs`.
- Without a device, `playback: false` still gives `AudioEvent`s, voice entities and gains. Not checkable: the sound itself, decoding, a track ending (call `finished` by hand).
- `exterior::build(.., headless)` needs an install and bake (`travel_reach_tests.rs:110`, ignored). Instead test the game's own `mw_audio_bevy::add` (`mw/mw_exterior_bevy/src/exterior.rs:282`) with made-up db and VFS.

## 6b Battle music starts and ends with a fight
**Now.** `MusicPlayer` (`sf/sf_audio/src/music.rs:40`: moods, shuffle, 3 s crossfade), `MusicMood` (`mw/mw_audio/src/lib.rs:358`: 5 s hold), `music_mood` (`ab.rs:151`) work. Nothing writes `CombatMusic` (`ab.rs:62`). Folders are Rust (`MUSIC_DIRS`, `mw_audio/src/lib.rs:313`).

**Who fights.** Any `AiCombat` targeting `PerceptTarget::Player(HOST_KEY)`, as `keep_hunted` (`mw/mw_rpg_bevy/src/dialogue/travel.rs:214`). **Trap:** only `decide_combat` removes `AiCombat` (`sf/sf_ai_bevy/src/combat.rs:428`) and it skips `Dormant` (:372). A dead walker is `Held` (`mw/mw_walkers_bevy/src/physics.rs:174`), so dormant: it can keep `AiCombat` and battle would never end. Count only `Without<Dormant>` and not dead. `keep_hunted` lacks the filter: report it as a bug.

**OMW** (`scripts/omw/music/`: `music.lua` in `files/data-mw`, `actor.lua` in `files/data`): an actor counts while it has combat targets; dead, out of range or inactive clears it. Battle outranks explore; death plays one track first.

**Engine.** Record `sf.audio.music`, id = mood: `(folders, tracks, when: Always | Fighting | Dead, priority, once)`; highest match wins. A mood without tracks must not switch (today: silence, `music.rs:109-138`). Request every frame, else an old wish sticks once `min_hold_s` > 0.

**Morrowind.** `base/records/music.ron`: explore, battle, death (`music/special/mw_death.mp3`). Remove `MUSIC_DIRS` and `CombatMusic`; `ab.rs` computes Fighting, and Dead from `sf_death_bevy::Dead`.
- Rest is refused near enemies (`mw_rpg_bevy/src/rest.rs:9`): nothing to add. Interiors: same moods; an enemy left behind unloads.

**Tunables.** `audio.music.battle` (switch), `.battle_hold_s` 5, `.crossfade_s` 3, `.min_hold_s` 0.

**Tests.** `sf_audio`: `an_empty_mood_keeps_the_old_track`, `the_highest_matching_mood_wins`. `mw_audio_bevy`: `a_fight_starts_and_ends_battle_music`, `a_dead_or_dormant_enemy_ends_it`, `npcs_fighting_each_other_do_not`, `player_death_plays_once`, `a_record_adds_a_mood`, `the_hold_is_live`.

**Try.** `--set audio.music.battle=true`, hit someone who fights back; log `audio: music <path>`. (Unchecked: sparring dummy.)

## 6c Script `Say` and `StreamMusic` are heard (BG-146)
**Now.** `script_audio.rs:48` sends `ScriptSay` (+ toast) and `ScriptMusic`; no reader. The bank holds only dialogue INFO voices (`mw/mw_audio/src/voice.rs:204`). `VoicePlugin` is dev-only (`ab.rs:126`): don't depend on it.

**OMW.** `soundmanagerimp.cpp:361` `say`: stops the speaker's line, plays at the head; the player's is 2D. `resourcehelpers.cpp:234`: the named file, else `.mp3`. `:351` `streamMusic`: playlists can't interrupt script music; they resume after it.

**Engine.** `MusicPlayer::play_now(path)`: crossfades in, moods wait until `finished`; `clear_now()`. Message `PlayTrack` in `sf_audio_bevy`. **Trap:** a track that fails to load never gets a sink, so `drive_music` (`sf/sf_audio_bevy/src/lib.rs:508`) never ends it and moods wait forever: treat a failed load as finished.

**Morrowind.** New `mw/mw_audio_bevy/src/script_sound.rs`, outside `dev`, before `AudioSystems`:
- Say: speaker key to entity by `CharacterPlacement` (as `voices::key`, `ab.rs:576`); `None` = `SoundAt::Listener`. Resolve the file, add bank entry and Voice cue on demand (split from `add_voices`), stop the speaker's running voice (with `dev`, end `Speaking` too), `PlaySound`. Missing: log only; the subtitle stays.
- Music: resolve, then `PlayTrack`; missing: log only. `clear_now` on load and new game.
- `add` needs the `Arc<Vfs>`, and a dependency on `mw_rpg_bevy` for the messages (check for a cycle with `cargo tree`; slower builds).
- Move `voice::ducking()` from `VoicePlugin` to `add`, once.

**Tunable.** `audio.script.enabled` (switch).

**Tests.** `sf_audio`: `play_now_holds_moods_until_it_ends`. `sf_audio_bevy`: `a_track_that_cannot_load_gives_the_mood_back`. `mw_audio_bevy`: `a_script_say_plays_on_its_speaker`, `the_players_say_is_not_positional`, `a_wav_name_finds_its_mp3`, `a_second_say_cuts_the_first`, `stream_music_beats_a_fight`.

**Try.** Switch on, run a script with either command.

## 6a Knocked objects make sound
**Why silent.** `PhysicsAudioPlugin` (`sf/sf_audio_bevy/src/physics.rs:19`) is behind feature `physics`, off at root `Cargo.toml:222`; no app adds it; nobody fills `ContactAudio` (`contacts.rs:23`). Built: contact reports (`sf/sf_physics/src/world.rs:722`, on), gates, slides, playback.

**Materials.** `MwItems` (`mw/mw_walkers_bevy/src/physics.rs:843`) doesn't override `ItemContent::surface`; walls and terrain are `default` too (`base/records/surface_fx.ron`). So the item decides.

**Engine.** Record `sf.audio.impact`, id = surface: `(hits: [(min_impulse, cue)], slide, against: {surface: ..})`, `default` = catch-all; `sf_audio` builds the `ImpactMap` from it, again on live records. `contact_sounds` skips `Layer::RAGDOLL`, else bodies clatter. Root feature on, `cargo hakari generate`, `bash tools/bevy_variants.sh`.

**Morrowind.** Add the plugin beside `physics::add` (`exterior.rs:310`), inside the `Part::Physics` check: it needs `Physics` and `PhysicsEvents`. `base/records/impact_sounds.ron`: surface to sound ids (`Item Misc Down` etc., as in `inventory.ron`). `base/records/item_surfaces.ron`: item class or id to surface name, read by `MwItems::surface`, interned in `Surfaces`. Level props: pass `object.surface` (`level.rs:439`).

**Tunables.** `audio.impact.enabled` (switch); the `ImpactParams` fields (`impacts.rs:119`).

**Tests.** `sf_audio`: `records_make_the_impact_map`. `sf_audio_bevy` (`physics`): `a_dropped_box_plays_its_cue`, `a_ragdoll_stays_silent`, `off_is_silent`. `mw_walkers_bevy`: `an_items_class_names_its_surface`. `mw_exterior_bevy`: `a_level_prop_keeps_its_surface`, `the_game_adds_impact_sounds`.

**Risks.** Every `sf_audio_bevy` user now builds physics. An inventory drop sounds twice (drop + landing).

**Try.** Switch on, throw a carried item (`V`); log `audio: cue ...`.

**Docs.** Wiki `audio.md` (says "no combat yet": wrong); spec Music, Impacts.
