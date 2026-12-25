# Step sounds (lane sound)
**To test:** `bevyrrowind scene level-step-sounds` with sound (switch "Steps sound by the ground", Insert; on there, off in the game: `audio.step.enabled`). Walk,
run and sneak over the ground and the strips (wood, stone, metal), jump from the three blocks. Listen for: the soft ground against the hard strips, a run with
sounds of its own, silence while sneaking, a landing that fits the height. In the game: console `audio.step.enabled true`, then wade and swim.

Researched. The owner's answer (25th, 15:19): C, boots and ground, and sneaking is silent. Built so.

## How
Records `sf.audio.step` and their cues in `bevyrrowind/base/records/step_sounds.ron`; sounds of files the game never named: `SOUN` in `sounds.ron` there. Lookup
`sf_audio/src/footsteps.rs`, systems `mw_audio_bevy/src/steps.rs`. One more needs: a line in the file.

## Nobody has heard it
The steps, landings, splash and strokes are the laptop's first choices, by measurement; metal is a Guess at another pitch (nothing was chosen). "Run" from 3 m/s
is a Guess. All land is soft, a paved road too.

## Tested
25th, green: `sf_audio`, `mw_audio`, `mw_audio_bevy` whole (feature `dev`), `mw_exterior_bevy` `step_sounds`, the named tests of `sf_controller` (surfaces) and `mw_mods` (base
records), clippy of these five libraries with `--all-targets`, the censuses. Not run: CI, clippy and the other tests of `mw_exterior_bevy`, the whole of `sf_controller` and
`mw_mods` (the script refuses more than three crates an hour), `cargo deny`, hakari (`mw_audio_bevy` now depends on `sf_action`, a crate of ours), the game.

## For the laptop
Start the scene once and look for `sf.audio.step names sounds that are not there` and `no such sound` in the log: no file name of `sounds.ron` was seen by this session.

## Next
1. The rest of the laptop's choices (`claude/orders`, `docs/briefs/lanes/sounds_ready.ron`, `sounds_new.ron`), not brought in: blows, impacts, shots, the interface and the
   bag's levels. They replace what the game plays today, and the order says off in the game until the owner has picked. So first a switch: a record "this cue
   instead of that one" that `CueBank::resolve` follows while a tunable is on; then the files as such rows.
2. What is silent: locked doors, chests, a lock opened or failed, a trap disarmed, a skill raised. The outcomes are in `sf_crime/src/lock.rs` `LockOutcome` and
   `mw_crime_bevy/src/lock_view.rs`; no code plays a sound there. The cues are in the laptop's files (`door_locked_*`, `chest_*`, `lock_*`, `trap_disarmed`).
3. Terrain layers get a surface word each, then snow, ash and wet ground.
4. The systems of `steps.rs` move into `sf_audio_bevy` (feature `steps`); a walker of the sample is heard.
5. A falling body: `Sound:` keys of death clips are played for shooters only (`clip_sounds.rs`); limp bodies are silent. Cues `fall_*` are in the laptop's files.
6. The lane's other rows, not begun: interface sounds, echo and walls between, ambience beds, music and danger, one mix file. Bevy's audio has no filter
   or reverb (audio.md "Backend").

## Lines to add
- CHANGELOG: Feet sound by the ground, the boots and the pace, landings and swimming are heard, sneaking is silent (`audio.step.enabled`, off; scene `level-step-sounds`).
- ROADMAP 2.6: steps by ground `[~]`, built, off, awaiting AU-10.
