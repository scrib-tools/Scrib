# Locks, traps, chests and raised skills are heard (lane sound)
**To test:** `bevyrrowind scene level-break-in` with sound (switch "Locks and chests are heard", Insert, section Locks; on in the game too:
`audio.event.enabled`). F11, go to the chest in the back room: use it (rattle), pick it (a click when it gives, another when it holds), open it.

Researched (OpenMW, Source, Daggerfall Unity). The owner approved the sounds on the laptop's page (25th, 19:20). Spec: `superfargoth/docs/specs/event-sounds.md`. One more sound needs: a line in `bevyrrowind/base/records/event_sounds.ron`.

## Heard on a page, never in the game
The game never ran with it. Volumes are the laptop's proposal; the sprung trap's is the file's own. Look in the log for `sf.audio.event names sounds that are not there`.

## Tested
25th, after a merge with `claude/after`: `sf_audio`, `mw_audio`, `mw_audio_bevy` whole (feature `dev`), clippy of these three with `--all-targets` (`--no-deps`), the
censuses, the wiki's references. `break_in_tests` of `mw_exterior_bevy` (scene, switch, panel row).
Not run: the rest of `mw_exterior_bevy`, the base records in `mw_mods`, CI, `cargo deny`, hakari (`mw_audio_bevy` now depends on `sf_crime`, `sf_crime_bevy`, `sf_stats_bevy`, crates of ours), the game.
Clippy with the dependencies was red on `sf_controller_bevy` before the merge (`way.rs:40` `manual_midpoint`; `lib.rs:1172` `feed_animators` over 100 lines): not this lane's, left alone.

## Next
1. Doors by material: built (`on` takes the sound a door opens with); check the names on an install.
2. A closing chest and a lock opened with its key are silent (no message, or `LockChanged` alone).
3. The rest of `step-sounds.md`, "Next".

## Lines to add
- CHANGELOG: A locked door or chest, a try at a lock or trap, an opened chest and a raised skill are heard (`audio.event.enabled`; scene `level-break-in`).
