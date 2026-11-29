# Bug lines before the register (moved 2026-11-29)

The lines moved verbatim into [`../bugs.md`](../bugs.md) on 2026-11-29 (owner: one bug list), fenced so their old relative links are not followed. History: grep by old ID.

## From bevyrrowind/docs/ROADMAP.md (removed)

```text
- [ ] 0.6 Bug (2026-11-22): `bevyrrowind/tools/owner_launch.sh` has no cross-session lock: two sessions launching in the
  same minute both pass the "no game window" check, share one `%TEMP%w-owner-<minute>` folder (copy fails: exe busy)
  and open two scenes at once; the owner had to quit. Fix: a lock file held from the check to the window's start.
- [ ] 1.19 **Streaming Upload budget multiply-charges a multi-frame stage** (latent, not live; `sf_world_bevy/src/stream.rs:814`); fix when any stage first spans frames. `docs/wiki/engine/streaming.md`.
- [ ] 1.21 **Flaky test** (logged 2026-11-15): `sf_world_bevy` `tests::reload_resident_respawns_cells_from_the_loaded_overlay` (`tests.rs:393`) failed 2 of 3 runs of `test --workspace` (1 in 5 on 2026-11-01, `docs/reviews/saves-2026-11-01.md:195`); not diagnosed. Seen again 2026-11-26 (now `tests.rs:398`, "the reload's deactivations discard"): once in CI (main run 45799749773 at 0c47f4bd, a commit that touches nothing there) and once in a local `test --workspace` at 1c699df9 (5326 passed, 1 failed), then 3 of 3 alone; the crate last changed at 9ef0093a: order- or timing-dependent under the full parallel run, not started. `mw_bake` `anim_sources_real_install` (99 clips vs 90) fixed 2026-11-16: the expected count comes from the manifest (speed-gait slots had been added). Also `park_tests::the_street_parks_while_inside_and_comes_back_whole` (`park_tests.rs:199`): failed once in `test --workspace` 2026-11-24 night, passed 3/3 alone and in a `--no-fail-fast` rerun.
- [ ] 1.30 **Door travel held 10 s at black** (same run): `reveal gate ... not ready after 10.0 s (max_hold): pending pipelines 455` entering Karlirah's house, and 72 entering the exterior at start; door travel 10.6 s both times (1.3 s on the way back out). Belongs to 1.5b (W4b3 reveal waits only for the shown set, W5/W6); owner 2026-11-26: a startup "compiling shaders" step plus an on-disk pipeline cache, like shipped games; later lane. Again 2026-11-26 (owner sitting, exe 1c699df9): into Arrille's Tradehouse `travel took 10.62 s (held 10.01 s at black)` after `reveal gate: door ... not ready after 10.0 s (max_hold): pending pipelines 12 (draws 0, shadow/prepass 0, compiling 0, resident 12)`, back out 5.41 s; the Census office shows the same line with 17 resident (logs in `%TEMP%/bw-owner-2026-11-26-2011` and `-2003`).
- [ ] 1.31 Bug (owner 2026-11-26, exe 1c699df9): **no fog at distance** on the Ghostfence, a sail and ground foliage; the rest of the view is fogged. Scenes `ghostfence-far` and Seyda Neen (run folders `%TEMP%/bw-owner-2026-11-26-1955` and `-2011`). Not diagnosed.
- [ ] 1.32 Bug (owner 2026-11-26, exe 1c699df9): **sun shadows shimmer as the sun moves** (Seyda Neen, hour 12). Not diagnosed.
- [ ] 1.34 Bug (2026-11-26, meta-7's sitting bake, exe 1c699df9): **a bake whose nav tiles are all cache hits still spends 390 s in the nav step** (humanoid: 110885 tiles, 1 built). Not diagnosed; logs `bake.log` / `bake2.log` kept by meta-7.
- [ ] 1.35 Bug (same bake, run 1): one failure `nav.tiles(0/0/86/-93/@exterior)`: "bake store I/O: Access is denied (os error 5)"; the rerun passed. Not diagnosed.
- [ ] 1.36 Bug (owner 2026-11-27, exe main 5b29ccaa, Seyda Neen, Arrille's Tradehouse interior): **shadows not updating properly** and **many lamp shadows very blocky** (low resolution). Owner: for later. Not diagnosed. `docs/wiki/engine/shadows.md`, `docs/ledger/shadows.md`.
- [ ] 2.1d Bug (owner 2026-11-26, exe 1c699df9, `view "Seyda Neen" --hour 12`, log `%TEMP%/bw-owner-2026-11-26-2011/last.log`): **the player walks through NPCs** ("I can also go through the npc without collision"). Code fact: actor-vs-actor blocking (`sf_action_bevy` `block_actors`) separates `ActionBody` bodies only, walkers are `sf_controller_bevy::Mover`s and characters are not in the world casts. Proposed slice: one capsule separation over both kinds (`sf_controller::separate_moved`) + the player as an ORCA neighbour of walkers.
  - [ ] found 2026-11-26 (specs-8, logged; each is fixed by the scatter slice named): scatter v1 runs at every world load, not as a cached product (`apps/bevyrrowind/src/world.rs:289` -> `flora::extra`; WG-E2j); v1 never scatters rocks under 14 m (`mw_worldgen/src/classify.rs:126-131` classes them "small rock", so the learned rocks are one size range; WG-E3); v1 excludes water by sea level only, so flora can stand in generated lakes and rivers (`sf_worldgen/src/scatter.rs:593-595`; WG-E2g).
  - [ ] found 2026-11-26 (specs-6, logged, not started): `worldgen-roads` never reads the stamps, so it routes on the generated ground under kept towns, and `worldgen-water` adds its carve under stamps too (`scrib-worldgen/crates/water/src/run.rs:249-261`; fixed for water by WG-W1b, roads need their own row after it); the tool recipes (`roads-x10s.toml`, `balmora*.toml`) are game data living in the tool repo (WG-W1g moves the water one); a 4 m regional road meets a ~2 m town lane at the S-2c join (width step, TN-4 question 4).
  - [ ] found 2026-11-26 (gameplay-roadmaps-12, logged, not queued until the owner picks it): **interior water levels in the WaterWorld, then drop the swimmer scaffold**. `Water.world` holds exterior water only (interior levels are render-only pools, `mw_environment_bevy/src/water.rs:150-157`, `:278`), so the live swimmer scaffold (`mw_walkers_bevy/src/walkers.rs:444`) cannot go yet.
```

## From bevyrrowind/docs/ROADMAP.md (lines before they were trimmed)

```text
- [~] 1.1 **Stability first**: DR-4 crash fix, AU-1 indoor weather sound, door fade hold built (owner: DR-4, AU-1); reveal gate (pipeline warm-up W1) holds fades/loading for textures, assets, pipelines, 10 s cap (owner: RG-1). Wiki `docs/wiki/engine/streaming.md`. **Crash logged 2026-11-15 (owner, Balmora walk near houses, TX-4 run):** each loaded worldspace (interiors prefetched behind doors) takes a render-layer pair (`sf_world_bevy::worldspace` `allocate_layer`) that is never freed; past ~31 worldspaces `RenderLayers::layer(n >= 64)` (const constructor, `WorldspaceLayers::content`/`shadow`, `stream.rs:1363`/`:1555`, `sf_lod_bevy runtime.rs:538`) panics. **Fixed 2026-11-15 (door-crash, headless tests):** fully streamed-out worldspaces are released and their layer pair recycled (`Streaming::release_unloaded`, `WorldspaceRegistry::release_in`), runtime layers use the growing constructor; awaiting one game walk past Balmora doors. Open: per-worldspace physics worlds may never be freed (`sf_physics world.rs:979`). **Door prefetch has no budget (logged 2026-11-16, owner):** every door within 24 m prefetches its whole interior (unload 32 m, `sf_world::scheduler` `door_prefetch: RingRadii::new(24.0, 32.0)` `scheduler.rs:233`), no count or memory cap: dense towns load many interiors never entered (same mechanism as the ~31-worldspace crash). Industry: interiors load on activation behind the fade plus a small recently-visited cache (Bethesda, OpenMW); seamless games prefetch by intent (approach and facing) within a memory/IO budget with cancellation (UE5 World Partition, GTA/RDR2 interiors). Next: cap prefetch to the 1-2 doors approached or faced, within a budget; the rest loads behind the fade. Not started.
- [~] 1.12 Owner pass bugs built, awaiting owner: LT-4, SH-20, TR-3, WE-5, DL-5, RO-16 (terrain "veil"). Confirmed 2026-11-16: RO-B, RO-23, SW-7 night puffs. SW-5 shelter: dropped captures fixed 2026-11-17 (shelter-audit: anchor tables stripped by `extract_lights`; static casters only), awaiting owner; open: SW-6b drip lines, easing removal (owner go), SW-6 smooth ramp built (awaiting owner), NS-3 Secunda (OpenMW moon model, awaiting owner; later: pass the player's Morrowind.ini `[Moons]` to `night_sky::apply_with`), puff look rework, C2 POM depth by cover; unchecked: Sadrith Mora smoke in fog, Ghostgate ash under roofs, rain under trees. Logged, not diagnosed: RO-18 (floating clusters on vertical origin shifts, narrowed 2026-11-19), RO-11, RO-12, PH-12, PH-13, PL-9 (diagonal run); not urgent: cap ash shelter distance, WE-5 lee cap (owner unsure). Logged 2026-11-23 (feature-toggles): pre-existing test failures `sf_sky_bevy` `sun_gate_tests::gate_off_is_todays_behaviour` + `dim_moon_at_night_gets_no_cascades`, `sf_water_bevy` `rain::tests::no_rain_no_rings` (files untouched since 2026-11-17); lamp shadow ties broken by query order (`shadow_budget.rs:383` breaks ties by "holds a slot", not entity, against `lamp_cache.rs:800`): equal-importance lamps can swap shadows. Also failing (not touched by feature-toggles; first seen 2026-11-23 because the earlier run stopped at the sf_nav_bake hang): `sf_ragdoll` `tests::limp_drop` + `settles_on_stairs`, `sf_world_bevy` `park_tests::switch_off_parks_nothing` (asserts parking "off by default") + `flipping_live_indoors_and_a_late_spawn_unpark`. Fixed 2026-11-24 (st-m2): the sun gate, rain and park tests (they assumed the pre-2026-11-17 defaults; now set their switch explicitly). Flaky 2026-11-24 (1 of 4 runs): `sf_world_bevy` `tests::reload_resident_respawns_cells_from_the_loaded_overlay` (`tests.rs:398`, resident cell count after `settle`). Fixed 2026-11-23: `sf_bake` store deadlock (the object listing ran rayon inside a `OnceLock` init; a worker re-entered it: idle hung bakes, sf_nav_bake tests 11/300 hung -> 0/300).
- [ ] 1.37 **Big bug-fixing session** (owner 2026-11-27: later, all the things he noticed; not for the running loops): 20 items in `bevyrrowind/docs/owner-bugs-2026-11-27.md` (perf hit to confirm + a proper optimization pass, 4-min generated-world load, wall-brace arms, no dive, inventory, gamepad/cursor, dialogue keywords and walk-away, interaction prompts, IN-19/IN-38 wiring, wind on foliage, generated-world flora).
- [~] 3.2b Delirium experiment: DE-1 confirmed; 2026-11-19 adopted the no-game fork's stand-in numbers (no GTA IV), default on again, DE-1 re-confirmed (hand-back jump fixed); logged: crouch-landing slide, player/dummy takeover hold.
```

## From bevyrrowind/docs/visual-checks.md (index lines, by their section then)

Section: Awaiting owner

```text
WA-13 | joins part FAIL 2026-11-26 evening (generated rivers rejected as a whole: hard cut, z-fighting, constant width, floating, no groove, no flow; docs/reviews/owner-sitting-2026-11-26-evening.md); flow parts planned (after FL-1, FL-2) | [terrain-water](visual-checks/terrain-water.md) | Generated river without sea waves, bank shear, joins (FL-1/2/4b). Joins: `scene river-join-ab` (river 6 into lake 33 on x10hs-b2w, Tab = `water.join.fade` 1 / 0); flow: `view "world:.../x10hs-b2w"` river 55 into lake 161, A/B `--off waterflowtex` (2026-11-26)
WA-9 | failed (2026-11-17: no surf at Seyda Neen, foam painted + wrong scale, no wet sand) | [terrain-water](visual-checks/terrain-water.md) | Surf: breaker foam + breaking shape (SF-1, SF-2): `scene wa-seyda-noon --water-wind 14` / `30`; A/B `--off surffoam,surfskew` (2026-11-17)
WE-17 | known bug | [weather-sky](visual-checks/weather-sky.md) | World very dark under a passing cloud shadow and in rain (owner 2026-11-24; exposure or overcast fill, not diagnosed)
SH-22 | known bug; owner 2026-11-15: shadow code changed since, may be stale, re-check | [shadows](visual-checks/shadows.md) | Exterior fps halves after leaving the Census office, not the GI (2026-11-02)
SH-27 | bug, logged | [shadows](visual-checks/shadows.md) | Night, Balmora: lamp shadows on some buildings appear only within ~10 m and fade in (budget of 8 maps on High, likely; owner 2026-11-16)
FF-2 | rejected (2026-10-30: all green to the horizon, L2/L3 never shown) | [rendering](visual-checks/rendering.md) | Far-field L1/L2/L3 F5 debug tint on proxies and impostors
FG-10 | known bug | [weather-sky](visual-checks/weather-sky.md) | No visible god rays at sunrise in fog (2026-11-02)
```

Section: Known bug

```text
PL-9 | known bug (owner 2026-11-15, not diagnosed) | [player-ui](visual-checks/player-ui.md) | Player run looks sideways: the character runs on a diagonal to its travel
SH-13 | known bug; owner 2026-11-15: shadow code changed since, may be stale, re-check | [shadows](visual-checks/shadows.md) | Point-light (lamp) shadows
SH-14 | known bug; owner 2026-11-15: shadow code changed since, may be stale, re-check | [shadows](visual-checks/shadows.md) | Contact-shadow bands at object edges
DL-4 | known bug | [rendering](visual-checks/rendering.md) | Rug-edge black bands under RT
RO-19 | known bug; owner 2026-11-15: shadow code changed since, may be stale, re-check | [rendering](visual-checks/rendering.md) | Very short shadow flickers in Balmora (2026-11-11)
PH-12 | known bug | [physics](visual-checks/physics.md) | Walkable hole in the Census Office floor (again 2026-10-30)
PH-13 | known bug | [physics](visual-checks/physics.md) | Player and NPCs drop onto the ground when a cell loads (2026-10-30)
RO-13 | known bug | [rendering](visual-checks/rendering.md) | F7 wireframe drawn away from the model (2026-10-30)
WE-6 | known bug | [weather-sky](visual-checks/weather-sky.md) | Rain turns grainy while the camera moves (2026-10-30)
WE-7 | known bug | [weather-sky](visual-checks/weather-sky.md) | Rain curtain stops in front of distant water (2026-10-30)
AU-6 | known bug | [audio](visual-checks/audio.md) | Third-person listener in the character head, not the camera (2026-10-30)
FG-8 | known bug | [weather-sky](visual-checks/weather-sky.md) | Weather fog vanishes at night (2026-10-30)
```

Section: Rejected

```text
SH-9 | rejected | [shadows](visual-checks/shadows.md) | Many shadowed lights indoors
LT-3 | rejected | [lights](visual-checks/lights.md) | Point-light shadows, torch-bearers
```

Section: Deferred

```text
WE-10 | fix 1 (history) failed 2026-11-06: shimmer stays, storm not over water; owner 2026-11-12: still a lot of shimmer on everything behind fog and clouds | [weather-sky](visual-checks/weather-sky.md) | Local storm seen from outside: cloud curtain and noisy border (`scene we3-ridge` + BRP region force)
ANIM-6c | FAIL 2026-11-26 evening (the mirrored pose is twisted) | [anim](visual-checks/anim.md) | clip-preview --browse: X shows the mirror image of the clip or of the group row, preview only, `[mirrored]` on line 1 and a white notice per press, gone on the next clip (AN46d); same launch as ANIM-6b
```

## Index headings before the move (old counts)

### Known bug (29)
### Rejected (2)
### Awaiting owner (66)
### Partial (9)
### Confirmed with follow-up (8)
### Deferred (23)

## Rule text before the register (edited 2026-11-29)

```text
This file holds **open** checks only (awaiting, partial, rejected, known bug, deferred). Closed ones (confirmed,
   F9 or a screenshot from F12. Agents pick up rejected entries.
`confirmed`, `rejected: <note>`, or `known bug: <fix queued>` (the check
shows a bug that's already understood; confirm the bug or skip).
   measured.
   Regressions, leftovers and bugs found along the way go in the ROADMAP or visual-checks with whatever
   evidence you have, unless they block your task; the owner picks what gets fixed next.
```
