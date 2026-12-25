# After version 1: a stormy sea (row `sea`, lane playtest)
**In `claude/after` since 25 December.** To see it: `scene level-open-sea`, "Waves far out" and "Room for a storm": do big waves reach the horizon? `scene level-swash`, camera "above", "Sea keeps its height around the square": is there no dip and no edge where the beach's own water begins?
On the merge: clippy of the whole workspace, `sf_water`, `sf_shore`, `sf_water_host_bevy` whole, the named water and shore tests of the other five crates: green. CI, `cargo deny` and `hakari` never ran. Diagnosis and the six slices: `docs/reviews/storm-sea-diagnosis-2026-12-21.md`, section 5. Numbers of each slice: end of `docs/ledger/water.md`.

## What works (2 to 5 of six slices are looks; all off in the game, on in the scenes)
- 1, whitecaps: on `main` before, waits for the owner's look (WA-47).
- 2, foam past the shore square also with the Swash foam look.
- 3, `water.sea_far_waves`: waves stand out to 900 m; the sea went flat at 320 to 500 m.
- 4, `water.sea_long_swell`: room for a storm (9.2 m at 26 m/s with 300 km of open water), no sea higher than its wind can hold.
- 5, `water.sea_even_join`: no sag between the simulated beach and the open water (80 m off, 12 and 30 m/s: 1.42 and 3.33 m, before 1.00 and 2.36 m). `water.sea_outer_surf`: waves too high for the depth trail foam before the square.

## How to try it
- `bevyrrowind scene level-open-sea`, panel (Insert): "Waves far out", "Room for a storm", wind to 25, camera "high".
- `bevyrrowind scene level-swash`, camera "sea" or "above", the sea's wind to 25: "Sea keeps its height around the square", "Foam of waves that break before the square".

## Nobody has seen
- Any of it on a screen; no cost is measured (`ab <switch>` in the console).
- 3: flicker of the far waves, motion vectors far out. 4: whether the 512 m repeat shows, boats and swimmers on 9 m waves; a light wind makes a LOWER sea than today (clear weather 0.44 -> 0.14 m).
- 5: whether the outer surf's foam meets the square's own without an edge. Cost: 24 sines and cosines more per pixel and foam texel where waves can break, within 150 m of the square.

## Tested, on Linux with a software graphics card
Slices 2 to 4: see the commits. Slice 5: `sf_water` (301) and `sf_water_bevy` (154) whole, `sf_shore` whole but for one check rewritten since and green by name, the GPU twin, wiki refs, both censuses. In the game the switches' binding, `swash_lab`, `open_sea` and the water query around the square; clippy on `sf_water`, `sf_water_bevy`, `sf_shore`, `sf_shore_bevy`, `mw_environment_bevy` (not on `mw_exterior_bevy`). All green.
Not run: `sf_shore_bevy`'s and `sf_buoyancy_bevy`'s tests, `cargo deny` and `hakari` (not installed; `sf_shore` got two dev-dependencies of ours, `sf_coords`, `sf_world`), the app, a window.

Slice 6, the test of BG-351 (`sf_shore_bevy` `sea_drive_tests`): five sets of phases, 60 s each, for the swell that goes in (CPU, runs in CI) and for the solver (needs a real GPU, skipped in CI; here run by hand on the software card, numbers in the ledger).

## Next: the row is done. Left for whoever goes on
- The game's fetch and storm curve, after the owner's look (data: `water.sea_fetch_m`, `water.sea_state_curve.*`).
- The displacement ends at 900 m because the clipmap ends at 1 km: two more rings (`water.clipmap.rings`) and `ClipmapSettings::displacement_range`.
- For `docs/bugs.md`: the wave tiles hold 5 to 13 % too much height where few bins cross the peak; average the density over each bin in `H0::generate`, behind `water.sea_long_swell`.
- For `docs/bugs.md`: BG-351 closed, the test was wrong, not the solver; repaired on `claude/after-sea`.

On Linux: `apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev pkg-config`.

## Research, begun 25 December by lane playtest (`COMMON.md` 12 d); the spec is not written yet
- **Rare's own talk was not read.** "The Technical Art of Sea of Thieves" (Ang and others, SIGGRAPH 2018) is at `history.siggraph.org` and `dl.acm.org`; both are
  blocked from the cloud machines. Search summaries say: a Tessendorf FFT sea, foam at the peaks from the sideways push, blurred and fed back, other foam in calm and in
  storm. Not a source. The owner can allow `history.siggraph.org` in the environment's network settings, or the laptop session reads it.
- Opened, code: Crest (github.com/wave-harmonic/crest `03cad683`), Unity's HDRP water (Unity-Technologies/Graphics `09e812d2`), GarrettGunnell/Water `main`.
- Slice 3 (far waves): Crest draws a wave only into the detail rings whose spacing can hold its length and fades the longest over the last two (`LodDataMgrAnimWaves.cs`
  `FilterWavelength`). Same idea as our mips by vertex spacing.
- Slice 4 (room for a storm): Crest's storm sea is Pierson-Moskowitz, a sea that is as high as its wind can hold (`FFTSpectrum.compute`), as our cap. HDRP lets the longest
  tile be 250 to 5000 m (`WaterSystemDef.cs` `k_SwellMinPatchSize`, `k_SwellMaxPatchSize`); ours is 512 m. So whether 512 m repeats visibly is the thing to look at.
- Slice 1 (whitecaps): all three take foam from the fold of the surface (Jacobian). Crest keeps it, carries it with the current and fades it by a rate (`UpdateFoam.compute`);
  Gunnell adds over a threshold and decays by `exp` (`FFTWater.compute`).
- Slice 5 (the join at the beach): nothing comparable opened yet.
- Next: a spec `superfargoth/docs/specs/storm-sea.md` with the three sections, `// spec:` at the switches in `sf_water_bevy` and in `levels/open-sea.ron`, then a page if
  Rare's talk shows a look (foam, colour in storms) that ours does not have.

## Lines to add
CHANGELOG (BG-325, storm sea): `Foam on the open sea no longer vanishes past the shore square with the Swash look.` `Waves stand out to 900 m (water.sea_far_waves, off).` `A storm sea has room for its long waves (water.sea_long_swell, off).` `The sea keeps its height around the simulated shore and breaks white before it (water.sea_even_join, water.sea_outer_surf, off).`
ROADMAP: storm sea slices 2 to 5 built, not seen. `visual-checks`: WA-47 also "Waves far out", "Room for a storm"; WA-43 also the two rows of slice 5.
