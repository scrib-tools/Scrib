# Rain on the screen: handoff (lane `ground`, 2026-12-25)

**For the owner:** scene `level-screen-rain` (branch `claude/after-screen-rain`), switch "Drops on the screen" on the panel (Insert), on there, off in the game. You stand in a thunderstorm: drops land near the edges of the picture and run down. Step under the porch on the right: they dry. Draw and aim the bow: they go. In the game: a thunderstorm, console `set water.lens.rain.enabled on`.

Spec: `superfargoth/docs/specs/screen-rain.md`; the owner's answer A is in its part "Owner". Branch `claude/after-screen-rain`, compiles, NOT in `claude/after`: the last cut of the evening was made before it was done.

## Written (slices 1 to 3)
- Rule, roof check, CPU twin of the drops: `sf_water/src/lens_rain.rs`; the lens steps it in `lens.rs` `step_rain`, beside the dive's drops, which are unchanged.
- Drawing: `sf_water_bevy/src/lens.rs` (`WaterLensSky` is what the host tells, `LENS_RAIN` the switch), `shaders/water_lens.wesl` `rain_beads`, `rain_runs`. The same pass, one more `vec4` in its uniform.
- The game's host: `mw_exterior_bevy/src/lens_rain.rs`: only kinds that wet the ground, only where precipitation is on (never indoors), rays up against static collision, `PlayerAim`, `FightGate`.
- The scene: `levels/screen-rain.ron`, `.kit.ron`, a row in `scenes.ron`, check WA-53 (`visual-checks/terrain-water.md`). No Rust of its own; one more needs: a file.
- Bound and in the catalog: `water.lens.rain.*`. The switch is off everywhere.

## Tests
Linux, headless, 2026-12-25, on `claude/after` of 13:05 UTC merged in:
- `sf_water` "lens" 19 passed, `sf_water_bevy` "lens" 7 passed (the shader compiles, its constants are the twin's), `mw_environment_bevy` "lens" 2 passed (every value follows a live set).
- Clippy with all targets on the touched crates: nothing in the new code. `-D warnings` stops at two older findings in `sf_sky_bevy` (`night.rs:143`, `sun_glare.rs:79`; lane `minds` had them).
- `design-census`, `tunables-catalog`, `tunables-census` green.
- The scene, 14:34 UTC: `mw_exterior_bevy` `level::screen_rain_tests::` 3 passed (off tells nobody; storm wets in the yard, more looking up, less looking down; porch dry; drizzle dry; gone while aiming; the panel binds). `level::tests`, `level::kit`, `level::weather_pick`, `level::moss_tests` 16 passed.
- Clippy with all targets on `mw_exterior_bevy`, 14:38 UTC: only the two older findings in `sf_sky_bevy`.
- Merges clean with `claude/after` 009f85dfc and with `main` of 14:23 UTC (measured, not merged).
- Not run: the other tests of `mw_exterior_bevy`, all of `mw_devtools_bevy` (only compiled; three crates an hour), the rest of the three crates above, CI.

## Unproven
- Nobody has seen it, no GPU has run the shader, no cost measured: `ab water.lens.rain.enabled false,true` in a storm.
- Every number but the clear middle's idea is a guess. Leaves with collision would count as a roof.
- `FightGate` is somebody hostile to the player, also one who has not seen them yet.
- The fight (`FightGate`) empties the lens in code only; no test and no thing in the scene fights the player.
- The host needs `mw_*` for the camera, the aim and the fight gate only; the rest could move beside the weather's host (`direction.md` 17:50, finding 2). `level/prints.rs` of foot-shapes: not looked at in this run.

## Next
1. The laptop opens the scene once (below), then `claude/after-screen-rain` goes into `claude/after` or `main`.
2. The owner's look, then `enabled` and `strength` into the player's options (`option_pages.ron`, `l10n`).
3. Then the row `ground-snow` (deep snow, answer B, tunable per boots and people): no branch yet.

## Lines to add
- CHANGELOG: Rain on the screen: drops at the edges in heavy rain, off (`water.lens.rain.enabled`), scene `level-screen-rain`.
- Wiki page of the water: the lens has a second source, `lens_rain.rs`.

## For the laptop
`bash bevyrrowind/tools/owner_launch.sh scene level-screen-rain`: does the log stay free of shader errors for `water_lens`, and do drops show in the yard within about 5 s? Then `ab water.lens.rain.enabled false,true` with the camera still: ms of `water_lens`.
