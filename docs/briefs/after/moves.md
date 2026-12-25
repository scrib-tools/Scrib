# `claude/after`: what is in

The common branch of everything after version 1 (`AFTER-V1.md` on `claude/orders`). On top of `claude/ui`, never into it. It compiles after every push; `[skip ci]` always; never force.
A lane that merges its branch adds or changes its line here: in at which hash and what was tested, or out and why. The handoff of each branch stays in its own file beside this one.

| Branch | State |
|---|---|
| `claude/ui` | in at 787caf65b |
| `claude/after-hosts` (`items`) | in, with the live `combat.*` numbers in the engine (d77403e6d). On the merge with cloth, lamps and the fight host: `cargo check --workspace --all-targets` and clippy of `sf_combat_bevy`, `sf_sample`, `mw_player_bevy` clean, censuses green, `sf_combat_bevy` and `sf_sample` whole green; `mw_player_bevy` and `sf_ai_bevy` whole one merge of `claude/after` or two earlier. The rest: `hosts.md`. CI never ran |
| `water-host` (brings level, menu, swim, sample), `sample-world`, `arrows`, `setup` | not in yet |
| `claude/after-crafting` (`screens`) | in at 0fd600f61: things thrown together, notebook, tasting, by files; the sample's level `making`. Clippy and the named tests of `sf_ui_screens`, `sf_sample`, `mw_rpg_bevy` green (`crafting.md`). CI never ran |
| `claude/after-shore` (`menu`) | in at 0701608d6. Clean `cargo check` of its crates and the sample with tests, censuses green; named tests of `sf_shore_bevy` (22), `sf_terrain_bevy` (2), `sf_water_bevy` (71), `mw_environment_bevy` water and shore (68) on the merge before. Its repairs `water.join.look` and `shore.window.background` are on in the game. For `water-host`: one conflict with it, `mw_environment_bevy/src/water.rs` |
| `particles` (`touch`) | in, on top of 5c374c4b1. Clippy of the nine crates it meets green; tests: see `particles.md`. All of it off (`mw.particles.gpu`, `mw.particles.stand_ins`, `weather.precip.landing`), on in `level-fire`. CI never ran |
| `weather`, `sea` | not in yet |
| `claude/after-dev-panel` (`solid`) | in at 02c3dde1d. Clippy of the whole workspace and the censuses green there. Before crafting and particles came in: `sf_devpanel_bevy`, `sf_sample`, `mw_devtools_bevy` whole green (268); not run again after. CI, hakari and deny never ran |
| `claude/after-switches` (`solid`) | in at 02c3dde1d, the two conflicts with `particles` cleared. `mw_assets` particles (32) and the switch test of `sf_precip_bevy` green on the merge; the rest of its tests before it (`switches.md`) |
| `claude/after-lamps` (`gaps`) | in, no conflict. Off (`shadow.lamp.day_gate.by_sight`), on in `level-shadow-lab-lamp-day` and `level-lamp-porch` (`lamps.md`). What ran on the merge: `fight-host.md`. CI never ran |
| cloth of `claude/lane-gaps` (`gaps`) | in, eight conflicts cleared, all lines added at the same place. Off (`cloth.enabled`), on in `level-cloth-lab` (`cloth.md`). What ran on the merge: `fight-host.md`. CI never ran |
| `claude/after-fight-host` (`gaps`) | in, no conflict: the dead, blows and hostility on sight, the death screen (`fight-host.md`). CI never ran |
| `claude/after-trees`, `claude/after-upscaler` (`people`) | in, the upscaler's two conflicts cleared (its name for a measured run is now given by the game's `RunPlace`). Clippy of the whole workspace and the censuses green. Tests: `sf_bigworld_bevy`, `sf_sky_bevy`, `sf_upscale_bevy` whole before cloth came in; with cloth in: `mw_exterior_bevy` forest, upscaler, cloth and kit (23), the tunables and console A/B tests of the panels (26). Not run: `sf_wind_bevy` and `sf_bigworld_bevy` whole with cloth in, the GPU tests, hakari, deny. All off in the game, on in `level-forest` and `level-upscale` (`trees.md`, `upscaler.md`). CI never ran |
| `claude/after-people-host` (`tools`) | in: the engine crate `sf_people_bevy`. Clippy of the whole workspace clean with it, censuses, catalog and wiki refs green. Tests on the merge with cloth, lamps and fight host: `sf_people_bevy` 23, the sample's `it` 147, the walkers' named ones (activity, slot, errand, directive, follow, door, lead) 182: none fails; not run again after the last merge. Not run: `mw_exterior_bevy`, `mw_player_bevy`, `mw_devtools_bevy`, deny, hakari, CI |
| `claude/after-haze` (`screens`) | in, conflicts cleared, all lines added at the same place. Off (`heat.enabled`), on in `level-heat-haze` (`haze.md`). What ran on the merge: `haze.md`. CI never ran |
| `claude/after-pick-things` (`solid`) | in, no conflict: a level changed from the console and saved as a file (`level.` commands), in the sample only. Clippy and named tests green on the merge (`pick-things.md`). CI, hakari and deny never ran |
| `claude/after-wading` with `splashes` (`touch`) | in, tests: `wading.md`. Legs that wade splash: off (`fx.wading.enabled`), on in `level-wade`. CI never ran |
