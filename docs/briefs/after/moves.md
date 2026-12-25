# `claude/after`: what is in

The common branch of everything after version 1 (`AFTER-V1.md` on `claude/orders`). On top of `claude/ui`, never into it. It compiles after every push; `[skip ci]` always; never force.
A lane that merges its branch adds or changes its line here: in at which hash and what was tested, or out and why. The handoff of each branch stays in its own file beside this one.

| Branch | State |
|---|---|
| `claude/ui` | in at 787caf65b |
| `claude/after-hosts` (`items`) | in at 392222786. `cargo check --workspace --all-targets` clean, censuses green. Tests: ten crates whole at 37e17dc63 (`hosts.md`); not run since the last merge of `claude/ui`: `sf_ui_screens`, `mw_boot_bevy`. CI never ran |
| `water-host` (brings level, menu, swim, sample), `sample-world`, `arrows`, `people-host`, `setup` | not in yet |
| `claude/after-crafting` (`screens`) | in at 0fd600f61: things thrown together, notebook, tasting, by files; the sample's level `making`. Clippy and the named tests of `sf_ui_screens`, `sf_sample`, `mw_rpg_bevy` green (`crafting.md`). CI never ran |
| `claude/after-shore` (`menu`) | in at 0701608d6. Clean `cargo check` of its crates and the sample with tests, censuses green; named tests of `sf_shore_bevy` (22), `sf_terrain_bevy` (2), `sf_water_bevy` (71), `mw_environment_bevy` water and shore (68) on the merge before. Its repairs `water.join.look` and `shore.window.background` are on in the game. For `water-host`: one conflict with it, `mw_environment_bevy/src/water.rs` |
| `particles` (`touch`) | in, on top of 5c374c4b1. Clippy of the nine crates it meets green; tests: see `particles.md`. All of it off (`mw.particles.gpu`, `mw.particles.stand_ins`, `weather.precip.landing`), on in `level-fire`. CI never ran |
| `weather`, `haze`, `sea`, `splashes` | not in yet |
| `claude/after-dev-panel` (`solid`) | in at 02c3dde1d. Clippy of the whole workspace and the censuses green there. Before crafting and particles came in: `sf_devpanel_bevy`, `sf_sample`, `mw_devtools_bevy` whole green (268); not run again after. CI, hakari and deny never ran |
| `claude/after-switches` (`solid`) | in at 02c3dde1d, the two conflicts with `particles` cleared. `mw_assets` particles (32) and the switch test of `sf_precip_bevy` green on the merge; the rest of its tests before it (`switches.md`) |
| `claude/after-lamps` (`gaps`) | in, no conflict. Off (`shadow.lamp.day_gate.by_sight`), on in `level-shadow-lab-lamp-day` and `level-lamp-porch` (`lamps.md`). What ran on the merge: `fight-host.md`. CI never ran |
| cloth of `claude/lane-gaps` (`gaps`) | in, eight conflicts cleared, all lines added at the same place. Off (`cloth.enabled`), on in `level-cloth-lab` (`cloth.md`). What ran on the merge: `fight-host.md`. CI never ran |
| `claude/after-fight-host` (`gaps`) | in, no conflict: the dead, blows and hostility on sight, the death screen (`fight-host.md`). CI never ran |
| `claude/after-trees`, `claude/after-upscaler` (`people`) | in, the upscaler's two conflicts cleared (its name for a measured run is now given by the game's `RunPlace`). @RESULT@ All off in the game, on in `level-forest` and `level-upscale` (`trees.md`, `upscaler.md`). CI never ran |
