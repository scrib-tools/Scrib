# Speed: frames without hitches (lane `speed`)

**What it does, off as shipped, live switches (console, no scene of its own: it changes no look):**
- `stream.arrivals.paced`: finished texture (`.ktx2`) and model (`.sfmesh`) loads reach the renderer under
  `stream.arrivals.mib_per_frame` (8, a guess) instead of all in the frame they finish. The loader waits at
  `sf_arrivals_bevy::ArrivalGate`, so a held file is just "still loading"; Bevy's own limiter stays off (it loses objects).
- `stream.reveal.spread`: a near cell's hidden spawn batches are shown `stream.reveal.batches_per_frame` (4, a guess) at a time.
- Neither works behind a loading screen, a fade or a burst; a cell reloaded in place is shown at once.

Source for the technique: Bevy's `RenderAssetBytesPerFrame` (`bevy_render/src/render_asset.rs`, main, read 2026-12-25), moved one
step earlier. Unity's and Epic's manuals could not be opened from here.

Proof: counts in headless tests (`sf_arrivals_bevy`, `sf_world_bevy` `tests_arrivals.rs`). No frame time claimed. CI never ran on it.
Also green: clippy of the five crates, the loaders' named tests, `check` of `mw_exterior_bevy`, `sf_sample`, `sf_lod_bevy`, `sf_scene_bevy`.

MERGED: claude/after-speed-reveal, claude/after-speed-idle (first slice), claude/after-speed-memory (two slices)
NOT merged, on `claude/after-speed-memory` only (written after the last cut of 20:11): the ray tracer's copies of materials that are gone are given
back (`sf_sky_bevy/src/path.rs`, `solari` build only). Merge it with the first batch after tonight; it touches nothing else.
Evening check, 25th 21:04, on `claude/after` 4de71fbb2: `mw_boot_bevy` `ui_theme` 50, `sf_sample` `dev` 11, `sf_world_bevy` 160 tests, all green (Linux).

Not covered: `.dds` and `.tga` (Bevy's loader), the far field's and precombines' files, the static scene's upload of a cell (one item).

## For the laptop
- Balmora walk, Medium: `ab stream.arrivals.paced false,true`, then `ab stream.reveal.spread false,true` (p99, frames over 25 ms).
- Balmora walk, Medium, camera still: `ab app.idle.rest false,true` (expected: under the noise; it says whether more of it in `Update` is worth anything).
- BG-574: one play of the four places for 20 minutes; do `physics/worlds`, `physics/shapes`, `gpu.memory:` and the process's memory climb together, or only the last?
- Look once: walking fast across cells with the spread on, does anything pop that did not before?

## Memory (`speed-memory`, BG-574: first slice, the cause is NOT found yet)
Repaired, found by reading the code: the physics world of every place left behind was kept for ever (BG-34); every collision mesh ever
loaded was kept for ever. Now the empty world of a place that streamed out goes, and meshes no body uses stay under
`physics.shapes.unused_triangles` (1,000,000, a guess, live; 50,000,000 = as before). Counters `physics/worlds`, `physics/shapes`.
Proof: `sf_physics_bevy` `release_tests.rs`. Both grow with NEW places, so neither explains BG-574, which grew over the same four places.
Ruled out by bytes: the streaming core (`sf_world_bevy` `long_life_of_cell...`, heaptrack, killed after 10 and 28 s, compared): of 735 KB more,
713 are the test's own counter, the rest a few thread buffers of a fixed size. It has no renderer, people, sounds or scene.
Also ruled out by bytes on 12-25, the same way (what is left without the tests' own counter `Levels`): fights and deaths (`mw_player_bevy`, 24 s
of rounds: 1.3 KB), sounds (`sf_audio_bevy`, 24 s: nothing), new game, save, door, rest, menu (`mw_exterior_bevy`, 14 s: 188 KB, start-up and working
buffers). So it is in what no such test has: the render side and the driver, people with bodies, the static scene. Next: the laptop's play below.
Second slice, repaired: copies made of a material were kept for every material ever loaded, and a model that loads again brings new ids: the dark
copies of snuffed lights (`mw_interaction_bevy` `DarkMaterials`), carried lights (`mw_actors_bevy` `SelfLitMaterials`), NIF particles (`mw_assets`
`ParticleBuffers`; a new particle buffer rebinds all of them, a change of the fog walks them). Small, not the cause of BG-574. Proof: a test each
(`..._that_are_gone_are_given_back`). The same fault in the ray tracer's emission-free copies (`sf_sky_bevy/src/path.rs` `stripped`, `solari` build only): repaired the same way.
How: `heaptrack -o a <test exe> <test>` from the crate's folder, `kill -9` the test at two times, compare with `heaptrack_print -f late.gz -d early.gz
-p0 -a0 -T0 -l1`; raise the test's `ROUNDS` for that. (`--massif` prints no places.)
Read, bounded by content, left alone: `OutfitCache` (256 unused outfits; its `materials` are never dropped), `HeldModelCache`, `CookedMaterials`.

## Next
`speed-idle` (BG-565), begun: the switch `app.idle.rest` (`sf_tunables_bevy::rest::when`) and its first users. **Go on in `PostUpdate` and
`PreUpdate`, not in `Update` and the fixed step**: those two run single-threaded since 12-23, where starting a small system costs 0.05 us; under
the multithreaded executor of `PostUpdate` and `PreUpdate` it is 0.52 us (`docs/wiki/engine/frame-and-views.md`, "Schedule executors"). A condition on a
system with one or two inputs saves nothing in `Update`. Ours that ran and changed nothing in `PostUpdate` on 12-23
(`bevyrrowind/docs/research/still-world-2026-12-23.md`, look first what was done since): `sf_water_bevy` 15, `sf_character_bevy` 15, `mw_player_bevy` 12,
`mw_exterior_bevy` 12, `sf_surface_bevy` 9, `sf_ui_bevy` 7, `mw_walkers_bevy` 7.
Then `speed-warm` (W4b3, W5), `speed-buffers` (F4b, F5): not begun.
A new tunable of a framework crate needs a row in **two** lists: the game's `CATALOG` and `TUNABLES` in `superfargoth/crates/sf_sample/src/dev.rs`.
`tunables-catalog.mjs --check` sees only the first; the sample's test `the_list_has_every_tunable_of_a_run` sees the second
(`physics.shapes.unused_triangles` was missing there and turned CI red, repaired in 983c97b14).

Cloud machine: `apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev` first; the tests of `sf_texture_bevy` link on
Linux only with `cargo_turn.sh rustc -p sf_texture_bevy --lib --profile test -- -C link-arg=-lstdc++`.

## Lines for `docs/bugs.md`
BG-34 fixed 2026-12-25, tests `release_tests.rs`. BG-574 stays open: see "Memory".

## Lines for the ledger (streaming)
2026-12-25 | Copies of materials that are gone given back (dark lights, carried lights, NIF particles) | headless counts only | on; no memory measured in the game | `docs/wiki/engine/streaming.md`
2026-12-25 | Physics worlds and unused collision meshes given back (BG-34) | headless counts only | on; no memory measured in the game | `docs/wiki/engine/streaming.md`
2026-12-25 | Arrival gate for loads and spread reveal of near cells, both opt-in | headless counts only | built, off; waits for `ab` on the laptop | `docs/wiki/engine/streaming.md`
