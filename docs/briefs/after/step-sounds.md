# Step sounds (lane sound)
**To test:** `bevyrrowind scene level-step-sounds` with sound (switch "Steps sound by the ground", Insert; on there, off in the game: `audio.step.enabled`). Walk and
run over the strips (wood, bare floor, stone, metal), jump from the three blocks. Listen for: another sound on each strip, louder at a run, a landing that
fits the height. In the game: console `audio.step.enabled true`, then wade and swim.

Researched; the page for the owner has no answer yet (`docs/reviews/sheet-step-sounds-2026-12-25.html`): boots, ground, or both. Built as "both"; the others are fewer
rows in the file.

## How
Records `sf.audio.step` in `bevyrrowind/base/records/step_sounds.ron`, lookup `sf_audio/src/footsteps.rs`, systems `mw_audio_bevy/src/steps.rs`. One more needs: a line in the file.

## Nobody has heard it
The sounds of wood, stone and metal are the boots' own at another pitch, a Guess. The ids of water, landing and strokes come from OpenMW's code; that the install has
them is not checked (a missing one is one warning in the log).

## Tested
25th, green: `sf_audio`, `mw_audio`, `mw_audio_bevy` whole (feature `dev`) and clippy of them; `mw_exterior_bevy` `level::step_sounds_tests` alone; the censuses. Not run: CI, the
other tests of `mw_exterior_bevy`, its clippy, `cargo deny`, hakari (one dependency was added to `mw_audio_bevy`: `sf_swim_bevy`), the game.

## Next
1. The laptop's choices (`claude/orders`, `docs/briefs/lanes/sounds_ready.ron`, `sounds_new.ron`, `sounds-chosen.md`; the rules in `sound.md`). First the test that
   `define(kind: "SOUN", ..)` in a base record file makes a sound that plays, with a made-up name: not written yet. Then the cues `step_<hard|soft>_<walk|run>_<boots>_<side>`
   take the place of the rows and the pitched guesses here. A row knows the ground and the boots, not walk or run: it needs a word for the pace.
   Then what is silent by that file: locked doors, chests, locks, traps, a skill raised.
2. Terrain layers get a surface word (`HeightSurface::surface` says `default`), then snow, ash and wet ground.
3. The systems of `steps.rs` move into `sf_audio_bevy` (feature `steps`); a walker of the sample is heard.
4. A falling body: `Sound:` keys of death clips are played for shooters only (`clip_sounds.rs`); limp bodies are silent.
5. The lane's other rows, not begun: interface sounds, echo and walls between, ambience beds, music and danger, one mix file. Bevy's audio has no filter
   or reverb (audio.md "Backend").

## Lines to add
- CHANGELOG: Feet sound by the ground and the boots, landings and swimming are heard (`audio.step.enabled`, off; scene `level-step-sounds`).
- ROADMAP 2.6: steps by ground `[~]`, built, off, awaiting AU-10.
