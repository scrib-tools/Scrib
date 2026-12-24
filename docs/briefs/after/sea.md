# After version 1: a stormy sea (row `sea`, taken by lane playtest)
Branch `claude/after-sea`, from `main` 01880ee3e. CI never ran on it. The diagnosis and its six slices: `docs/reviews/storm-sea-diagnosis-2026-12-21.md`, section 5.

## What works
- Slice 1 (whitecaps, `level-open-sea`, WA-47) was on `main` before and waits for the owner's look.
- **Slice 2, foam past the shore square.** With `water.foam.style=swash` the foam outside the shore window vanished; now the cut look draws it there and the two cross over (`foam_past_window`).
- **Slice 3, waves far out** (`water.sea_far_waves`, off in the game, on in the scene). The sea went flat 320 to 500 m away. Now the displacement has mips and
  each vertex reads the one its spacing asks for. Measured on a software graphics card at 20 m/s: 2.8 m of wave height at 500 m where there was 0.03 m, 2.6 m at 650 m.

## How to try it
`bevyrrowind scene level-open-sea`; panel (Insert): "Waves far out" on and off, the sea's wind up, camera "high". Slice 2: `scene level-swash`, `water.whitecaps` on, `water.sea_wind_mps` up, look out past the square.

## Nobody has seen
- Slice 3 on a screen: flicker or crawling of the far waves (at 500 m about a quarter of the height lies between two vertices), and the motion vectors far out. One frame of wrong motion is
  expected when the switch is turned on. Its cost is not measured: `ab water.sea_far_waves` in the console (new: mips of four layers, their copies, one more texture read per far vertex).
- Slice 2: whether a seam shows at the square's border.

## Tested, on Linux with a software graphics card
`sf_water_bevy` whole: 152 passed, 2 ignored; clippy on it; `mw_environment_bevy` the binding of the switch; wiki refs, both censuses. Merges clean with main 01880ee3e.
The scene's two tests (`mw_exterior_bevy open_sea`) and clippy on `mw_environment_bevy` are green too. Not run: clippy on `mw_exterior_bevy`, the tests of `sf_shore_bevy`, the app, a window.

The session of 2026-12-24, 15:24 UTC, has ended (its context is full); nobody is at work, whatever the age of the last commit.

## Next: slice 4, a real storm sea
A fully-developed cap in the spectrum, a larger first cascade, then a longer default fetch; the game's fetch and storm curve are adapter data (diagnosis, section 5). Then slices 5 and 6.
Open from slice 3: the displacement still ends at 900 m (`ClipmapSettings::displacement_range`, not a tunable), because the clipmap ends at 1 km. Two more rings
(`water.clipmap.rings`, read at start) would reach 4 km, with the range following them.

On Linux: `apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev pkg-config` (the graphics tests skip without the first; the build fails without the rest).

## Lines to add
CHANGELOG: Foam on the open sea no longer vanishes past the shore square with the Swash foam look (BG-325, storm sea slice 2). `The sea's waves stand out to 900 m instead of going flat after 400 m, behind water.sea_far_waves, off (BG-325, storm sea slice 3).`
ROADMAP: storm sea slices 2 and 3 built, not seen. `visual-checks`, WA-47: also "Waves far out" on the panel.
