# Locks, traps, chests and raised skills are heard (lane sound)
**To test:** `bevyrrowind scene level-break-in` with sound (switch "Locks and chests are heard", Insert, section Locks; on there, off in the game:
`audio.event.enabled`). F11, go to the chest in the back room: use it (rattle), pick it (a click when it gives, another when it holds), open it.

Researched (OpenMW, Source, Daggerfall Unity). The owner's page `docs/reviews/sheet-event-sounds-2026-12-25.html` is not answered: built is what every way needs, with
Morrowind's own sounds. Spec: `superfargoth/docs/specs/event-sounds.md`. One more sound needs: a line in `bevyrrowind/base/records/event_sounds.ron`.

## Nobody has heard it
The game never ran with it. Volumes are the laptop's proposal; the sprung trap's is the file's own. Look in the log for `sf.audio.event names sounds that are not there`.

## Tested
25th, after a merge with `claude/after`: `sf_audio`, `mw_audio`, `mw_audio_bevy` whole (feature `dev`), clippy of these three with `--all-targets` (`--no-deps`), the
censuses, the wiki's references. Not run: `mw_exterior_bevy` (`break_in_tests` got one line for this scene, and the panel has a new row: run
`test -p mw_exterior_bevy break_in_tests`), the base records in `mw_mods`, CI, `cargo deny`, hakari (`mw_audio_bevy` now depends on `sf_crime`, `sf_crime_bevy`, `sf_stats_bevy`, crates of ours), the game.
Clippy with the dependencies was red on `sf_controller_bevy` before the merge (`way.rs:40` `manual_midpoint`; `lib.rs:1172` `feed_animators` over 100 lines): not this lane's, left alone.

## Next
1. The answer to the page; then doors by material.
2. A closing chest and a lock opened with its key are silent (no message, or `LockChanged` alone).
3. The rest of `step-sounds.md`, "Next".

## Lines to add
- CHANGELOG: A locked door or chest, a try at a lock or trap, an opened chest and a raised skill are heard (`audio.event.enabled`, off; scene `level-break-in`).
