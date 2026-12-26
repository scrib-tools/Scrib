# Step sounds (lane sound)
**To test:** `bevyrrowind scene level-step-sounds` with sound (switch "Steps sound by the ground", Insert; on there, on in the game too: `audio.step.enabled`). Walk,
run and sneak over the ground and the strips (wood, stone, metal), jump from the three blocks. Listen for: the soft ground against the hard strips, a run with
sounds of its own, silence while sneaking, a landing that fits the height. In the game: wade and swim.

Researched. The owner's answer (25th, 15:19): C, boots and ground, and sneaking is silent. Built so.

## How
Records `sf.audio.step` and their cues in `bevyrrowind/base/records/step_sounds.ron`; sounds of files the game never named: `SOUN` in `sounds.ron` there. Lookup
`sf_audio/src/footsteps.rs`, systems `mw_audio_bevy/src/steps.rs`. One more needs: a line in the file.

## Heard on a page, never in the game
The steps, landings, splash and strokes are the laptop's first choices, by measurement; metal is a Guess at another pitch (nothing was chosen). "Run" from 3 m/s
is a Guess. All land is soft, a paved road too.

## Tested
25th, green: `sf_audio`, `mw_audio`, `mw_audio_bevy` whole (feature `dev`), `mw_exterior_bevy` `step_sounds`, the named tests of `sf_controller` (surfaces) and `mw_mods` (base
records), clippy of these five libraries with `--all-targets`, the censuses. Not run: CI, clippy and the other tests of `mw_exterior_bevy`, the whole of `sf_controller` and
`mw_mods` (the script refuses more than three crates an hour), `cargo deny`, hakari (`mw_audio_bevy` now depends on `sf_action`, a crate of ours), the game.

## For the laptop
Start the scene once and look for `sf.audio.step names sounds that are not there` and `no such sound` in the log: no file name of `sounds.ron` was seen by this session.

## State at 13:13 UTC, 25th
In `claude/after` at c7d461999. Green before the last merges: `sf_audio` whole, `mw_audio` whole, `mw_mods` base records, the sound, touch lab, break-in and feel tests of
`mw_exterior_bevy` and `mw_rpg_bevy`. On the merged tree, 13:35 UTC: the named tests of `mw_exterior_bevy`, `mw_rpg_bevy` and `mw_audio_bevy` green (56). Clippy only for `sf_audio` and
`mw_audio`. Not run: clippy of the game crates, `cargo deny`, hakari, CI, the game. A build stopped by `timeout` leaves damaged objects ("undefined hidden symbol"): `cargo clean -p` what it built.

## The approved sounds (owner, 25th, 19:20: "all the sounds seem very good", both for variety)
In the game and on: `audio.step.enabled`, `audio.event.enabled`, `audio.impact.enabled` are `true` in `base/records/tunables.ron`; delete a row there to
turn one off. Cues with two choices hold both (`levels`, `rates`: each at the loudness and speed it was heard at); signals (screens, a lock that opens, a trap
disarmed) have the first alone. Brought in: steps, landings, splash, locked doors (stone and metal by the door's opening sound), chests, blows, shots, hits and
slides, touch lab, screens, the bag's levels.
**To check on the laptop:** the log for `no such sound` and `names sounds that are not there`; whether metal and stone doors rattle by their make (the opening
sounds' names in `event_sounds.ron`, `on`, are not checked against the install); the slide loops' seams; the frame time with impacts on (never measured).
Not brought in, because nothing in the game plays them yet: `blow_critical`, `block_shield`, `fall_*`, `splash_thing`, `chest_closes`, `ui_level_up`.

## Not in tonight's cut (25th, 21:45)
The approved sounds came after the last cut (20:11): in `claude/after`, not in `ci/after26`, where the steps, event and impact sounds exist and are off.
**Open, for the owner:** on by default? This lane's order says on; the audit of 21:25 (`docs/reviews/night-audit-2125.md`, 3) says off before a batch takes
them, as they were heard on a page only and no frame time is known. Off = delete the rows `audio.step.enabled`, `audio.event.enabled`,
`audio.impact.enabled` in `base/records/tunables.ron` (no test names those rows). Not changed by this lane.
**To bring them in alone:** 447c34408 327f3da69 c5fee5671 e56317f3e 29bb2f2a2 84ea4c087, in this order; no conflict on `ci/after26` (1e0958cde). Tested there:
`sf_audio`, `mw_audio` and `mw_audio_bevy` whole, green (119), and the censuses. Not run there: clippy, the tests of `mw_exterior_bevy` and `mw_rpg_bevy`, CI, the game.

## Next
1. A place for the six above: a critical blow and a shield's block in `hit_feel.ron`'s way, a falling body, a thing into water, a chest that closes, a level gained.
2. Locks, traps, chests and raised skills: built, `event-sounds.md`.
3. Terrain layers get a surface word each, then snow, ash and wet ground.
4. The systems of `steps.rs` move into `sf_audio_bevy` (feature `steps`); a walker of the sample is heard.
5. A falling body: `Sound:` keys of death clips are played for shooters only (`clip_sounds.rs`); limp bodies are silent. Cues `fall_*` are in the laptop's files.
6. The lane's other rows, not begun: interface sounds, echo and walls between, ambience beds, music and danger, one mix file. Bevy's audio has no filter
   or reverb (audio.md "Backend").

## Lines to add
- CHANGELOG: Feet sound by the ground, the boots and the pace, landings and swimming are heard, sneaking is silent (`audio.step.enabled`; scene `level-step-sounds`).
- ROADMAP 2.6: steps by ground `[~]`, built, off, awaiting AU-10.
