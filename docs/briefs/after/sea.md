# After version 1: a stormy sea (row `sea`, taken by lane playtest)
Branch `claude/after-sea`, from `main` 01880ee3e. CI never ran on it. The diagnosis and its six slices: `docs/reviews/storm-sea-diagnosis-2026-12-21.md`, section 5.

## What works
- Slice 1 (whitecaps, `level-open-sea`, WA-47) was on `main` before and waits for the owner's look.
- **Slice 2, foam past the shore square.** With `water.foam.style=swash` the foam outside the shore window vanished; now the cut look draws it there and the two cross over (`foam_past_window`).
- **Slice 3, waves far out** (`water.sea_far_waves`, off in the game, on in the scene). The sea went flat 320 to 500 m away. Now the displacement has mips and
  each vertex reads the one its spacing asks for. Measured on a software graphics card at 20 m/s: 2.8 m of wave height at 500 m where there was 0.03 m, 2.6 m at 650 m.
- **Slice 4, a storm sea** (`water.sea_long_swell`, off in the game, on in the scene). The first wave tile is 512 m instead of 256 m, and a sea stops growing at the height its wind can hold.
  With 300 km of open water: 5.5 m at 16 m/s, 9.2 m at 26 m/s, where 50 km gave 2.2 and 3.4 m. Drawn on a software graphics card at 26 m/s: 10.1 m, and 9.9 m at 500 m (that seed's own height is 10.15 m).

## How to try it
`bevyrrowind scene level-open-sea`; panel (Insert): "Waves far out" on and off, the sea's wind up, camera "high". Slice 4: same panel, "Room for a storm" on and off with the wind at 25, and the slider "How far the wind has blown". Slice 2: `scene level-swash`, `water.whitecaps` on, `water.sea_wind_mps` up, look out past the square.

## Nobody has seen
- Slice 3 on a screen: flicker or crawling of the far waves (at 500 m about a quarter of the height lies between two vertices), and the motion vectors far out. One frame of wrong motion is
  expected when the switch is turned on. Its cost is not measured: `ab water.sea_far_waves` in the console (new: mips of four layers, their copies, one more texture read per far vertex).
- Slice 4: the storm on a screen, whether the 512 m repeat shows, boats and swimmers on 9 m waves, and its cost (the CPU's own copy of the waves has four times the points; whitecap pixels are 1 m instead of 0.5 m).
- Slice 4 in the game: with the switch on, a light wind makes a LOWER sea than today (clear weather 0.44 -> 0.14 m). True to the source, but the owner should see it before it goes on. The game's fetch is still 50 km.
- Slice 2: whether a seam shows at the square's border.

## Tested, on Linux with a software graphics card
`sf_water_bevy` whole: 152 passed, 2 ignored; clippy on it; `mw_environment_bevy` the binding of the switch; wiki refs, both censuses. Merges clean with main 01880ee3e.
The scene's two tests (`mw_exterior_bevy open_sea`) and clippy on `mw_environment_bevy` are green too. Not run: clippy on `mw_exterior_bevy`, the tests of `sf_shore_bevy`, the app, a window.

Slice 4: `sf_water`, `sf_water_bevy` whole, `mw_water` whole, the water tests of `mw_environment_bevy`, `mw_exterior_bevy open_sea`, clippy on these and `sf_shore*`, wiki refs, both censuses: green. Merges clean with main 01880ee3e.
Not run: the tests of `sf_shore_bevy` and `sf_buoyancy_bevy`, the app, a window.

Nobody is at work here (the commit `Free: playtest`).

## Next: slice 5, no dip and a white outer surf line
A crossfade that keeps the height between the shore square and the open sea (today -30 % at 100 to 150 m), and foam where `sea_at` breaks at the depth limit (diagnosis, section 5). Then slice 6 (the test of BG-351).
Left from slice 4: the game's fetch and storm curve, after the owner's look; it is data (`water.sea_fetch_m`, `water.sea_state_curve.*`).
Found, for `docs/bugs.md`: the wave tiles hold more height than the spectrum where few bins cross its peak: an eighth at 7 m/s (old), 5 to 6 % at 26 to 30 m/s on the new tile (a third and more on the old one; the diagnosis asked for 5 %).
The repair is to average the density over each bin in `H0::generate`; it changes every sea a little, so behind the same switch.
Open from slice 3: the displacement still ends at 900 m (`ClipmapSettings::displacement_range`, not a tunable), because the clipmap ends at 1 km. Two more rings
(`water.clipmap.rings`, read at start) would reach 4 km, with the range following them.

On Linux: `apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev pkg-config` (the graphics tests skip without the first; the build fails without the rest).

## Lines to add
CHANGELOG: Foam on the open sea no longer vanishes past the shore square with the Swash foam look (BG-325, storm sea slice 2). `The sea's waves stand out to 900 m instead of going flat after 400 m, behind water.sea_far_waves, off (BG-325, storm sea slice 3).` `A storm sea has room for its long waves and no sea is higher than its wind can hold, behind water.sea_long_swell, off (BG-325, storm sea slice 4).`
ROADMAP: storm sea slices 2 to 4 built, not seen. `visual-checks`, WA-47: also "Waves far out" and "Room for a storm" on the panel.
