# `claude/after-switches`: live switches for what needed a restart (lane solid, 2026-12-25)

Row `switches` of `docs/briefs/lanes/NEXT.md`, `superfargoth/docs/specs/feature-switches.md` FS-L4 to FS-L8. Not for version 1. CI never ran on
this branch.

**Built: FS-L6, what falls.** `weather.precip.enabled` (on): rain, snow, ash and dust in the air. Off, neither system that places the drops or
decides on their occlusion map runs, nothing is drawn, the map is not redrawn. The weather goes on: wetness, sound, lightning, rings on the water.
**To try it:** in rain, Ctrl+F3, "Rain, snow and ash in the air"; or the console, `ab weather.precip.enabled on,off`, camera still.

**Tested,** Linux, headless: `sf_precip_bevy` (16, one new), `mw_devtools_bevy` tunables and parts (21), clippy on `sf_precip_bevy` and
`sf_weather_bevy`, the tunables census, the wiki check. Not run: the tests of `mw_exterior_bevy` and `sf_weather_bevy`, the app's build, `cargo hakari`,
`cargo deny` (`sf_precip_bevy` gained `sf_tunables` and `sf_tunables_bevy`). Nobody has seen it run. What it saves is not known: only the laptop can measure.

**Next,** one switch per slice, each with a test that nothing runs when off (pattern: `switched_off_nothing_of_it_runs`, `sf_precip_bevy/src/tests.rs`).
Where the code is was found by search, not yet studied:
1. FS-L7 particles: `mw_assets/src/particles.rs` `start_particles`, `simulate_particles`, `upload_particles`. `claude/after-particles` changes that
   file: look there first, the switch belongs beside its engine part.
2. FS-L4 lamp shadows: `shadow.lamp.count` 0 already turns them off live; left are a switch of that name and one for the redraw of what moves.
3. FS-L8 lamps themselves: only `--off lights` today (`apps/bevyrrowind/src/main.rs`, `no_lights`).
4. FS-L5 water: `mw_environment_bevy/src/water.rs`; `claude/after-sea` and `claude/after-shore` change it, so last.

**The row `lamps` of `NEXT.md` looks built already** (for the coordination): the weight by contrast against the sky is `shadow.lamp.day_gate` (on),
shadows of still things are kept per lamp (`local-shadows.md`), and the ceiling was measured on 2026-12-22: lamp shadows off save at most 0.2 to
0.3 ms (`docs/ledger/perf.md`, `p0a_walk`). Not built: weighing a lamp against the other lamps near it.

**Lines for the shared files.** CHANGELOG: Rain, snow and ash in the air can be switched off and on in the running game (FS-L6).

**Merge:** clean with `main` 01880ee3e. `claude/after-particles` changes the line that adds `update` in `sf_precip_bevy/src/occlusion.rs`: keep both
(its `tell_landing` must go on running when the switch is off, so that it sees the empty map).
**Lane solid:** #17 is at 38e6cd9a2, green, reviewed with 0 to fix, in batch 18. `claude/after-dev-panel` is done, its handoff is there.
