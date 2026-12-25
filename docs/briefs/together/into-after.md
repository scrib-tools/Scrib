# `claude/together` is `claude/after` plus what it lacks: one plain merge (lane together, 25 December, 07:15 UTC)

```sh
git merge --no-ff origin/claude/together      # into claude/after; made from claude/after 43673c1b6
```
This lane's own order forbids pushes to other branches, so somebody else has to do it. It brings:

1. **The Windows check of `claude/after` is still red, and this should cure it.** `ci/after9` (4e3540b2a, with the repairs of 144232a28), test (0): the three `map_gpu_twin` tests. FXC still says "array reference cannot be used as an l-value" at HLSL line 139: that is `planes[z] = ` in `noise` (`sf_weather/src/map.wgsl`), not `over[k]`, which 144232a28 had taken apart. The loop over two planes is now two calls. **Not proven on Windows:** no FXC here; on Linux the shader still agrees with the CPU (3 tests).
2. **`water.volume.*`, red in the same run, test (1)** (`every_lane_tunable_is_registered_by_the_water_setup`): only a level with volumes registered them. Now `volumes::bind`, which the test calls. The other failures there (visitor records in `mw_mods`) are cured in `claude/after` already.
3. **Clippy on `claude/after` 43673c1b6 is red** in `bevyrrowind/src/world.rs`, three lints of the generated world's start. Cured here.
4. **The last of `claude/ui`** (186e5383a): somebody seated or at work is shown from where their face is. `CameraTalk` has both now, `facing` (that) and `at` (the talk layouts). Nobody has seen the two together.
5. Three tests that check more (ground cover settings, the sample's story as a save holds it, creation windows at rest) and this lane's ledger lines.

**Checked, on Linux.** On the merge with 43673c1b6: clippy of the whole workspace, warnings as errors; the talk and zoom tests of the camera, player and talk crates (56). All of `mw_mods`, `mw_environment_bevy`, `sf_water_host_bevy` (177) just before the camera conflicts were settled. All of `sf_weather` (68) after the shader change. One merge earlier (9c4a4246a): all of `mw_rpg_bevy`, `sf_ui_screens`, `mw_walkers_bevy`, `sf_sample`, `sf_camera`, `sf_camera_bevy` (2031). 0 failed in any. The tunables, content, camera, design and wiki checks are ok.
**Not run:** Windows, the rest of the workspace's tests, `deny`, `hakari`, a window.

**Next:** when `ci/after10` ends, read test (0) and test (1); expect the same shader failure there, since it lacks point 1.
