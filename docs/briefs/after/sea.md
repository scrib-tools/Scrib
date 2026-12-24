# After version 1: a stormy sea (row `sea`, taken by lane playtest)
Branch `claude/after-sea`, from `main` 01880ee3e. CI never ran on it. The diagnosis and its six slices: `docs/reviews/storm-sea-diagnosis-2026-12-21.md`, section 5.

## What works
- Slice 1 (whitecaps, `level-open-sea`, WA-47) was on `main` before and waits for the owner's look.
- **Slice 2, foam past the shore square.** With `water.foam.style=swash` the foam outside the shore window vanished. Now the cut look draws it there and the two
  cross over by the window's weight (`foam_past_window`). Under the styles `cut` and `rayengine` nothing changes.

- Tested on Linux with a software graphics card: `sf_water_bevy`, all 152 tests in one run (149 green, 2 ignored, one that reads the shader's text was out of date);
  after its repair the 30 about foam, green; clippy on the crate; wiki refs. `bevyrrowind` was not built.

## How to try it
`bevyrrowind scene level-swash` (it sets the style `swash`), with `water.whitecaps` on and `water.sea_wind_mps` raised in the console; look out past the square.

## Nobody has seen
Slice 2 on a screen: whether a seam shows at the square's border. Whitecaps still fade within 150 m of the square, because they are scaled by the
FFT swell's share there; that is slice 5, so the first white crests stand further out.

The session of 2026-12-24 has ended (its context is full); nobody is at work, whatever the age of the last commit.

## Next: slice 3, waves on the horizon. Designed from the code, nothing built
1. Mip levels for the displacement image, as the slopes have (`wave_images`, `lib.rs`; the `gpu.mips` loop and the `water_mips` pass, `render.rs`): `wave_mips(n)` levels.
2. `fft_offset` (`water_common.wesl`) and `shore_chop` (`water_shore.wesl`) sample level 0 today. Sample `log2(spacing / texel)`, spacing `d / 48`, and let a cascade fade only where its
   coarsest level is finer than the spacing, in place of the fade at 10 to 16 of its shortest waves (`displacement_weight`).
3. `prev_displacement` (motion vectors) needs the same levels. It is copied at level 0 only, in two places; the copy after the FFT must move behind the mip pass.
4. A switch (`water.sea_far_waves`, say), off in the game, that also skips the new mips; bound beside `bind_whitecaps` (`mw_environment_bevy/src/water.rs`); a toggle in `open-sea.kit.ron`.
5. Test: extend `whitecaps_gpu_tests.rs` (it already runs the FFT without a window) with the mips and `fft_offset` at the clipmap's vertices.
   The diagnosis asks for a height at 500 m within 10 % of the spectrum. By estimate that is not reachable there: 8 to 16 m between vertices loses waves under about 40 m. Measure against what the vertices can carry.
   The displacement also ends at 900 m (`ClipmapSettings::displacement_range`, not a tunable).
Then slices 4 to 6.

On Linux the graphics tests skip without an adapter: `apt-get install mesa-vulkan-drivers` gives a software one.

## Lines to add
CHANGELOG: Foam on the open sea no longer vanishes past the shore square with the Swash foam look (BG-325, storm sea slice 2). ROADMAP: storm sea slice 2 built, not seen.
