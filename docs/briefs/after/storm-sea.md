# The storm at sea (lane water, branch `claude/after-storm-sea`)

Spec `superfargoth/docs/specs/storm-sea.md` (slices D0 to D5), causes `docs/reviews/storm-sea-look-2026-12-25.md`. Until 2026-12-26 12:00 Bangkok, this only.
Nobody has seen any of it; no cost is measured. Everything is off in the game, on in the scene.

## Built
- **D0**, the scene: `bevyrrowind scene level-open-sea-storm` (WA-54). The open sea under the thunderstorm's own sky, 15:00, sea wind 16 m/s. New cameras `storm`
  (9 m, into the wind and toward the sun) and `across`. Panel: wind, wave tiles, each switch, and the storm's own cloud cover, cloud speed and darkness, to find one gap of sun
  and hold it (speed 0). Those sky sliders now work in any scene's kit that names them (`storm_light::rows`).

## To look for
1. Is the sky dark, with the sun on the water through a gap?
2. Does the sea look like a storm, dramatic and not only high? (Before D1 to D5 the answer is expected to be no: this is the "before".)

## Left, in this order
- **D1:** `water.cascades=4` in the scene's flags (the row is on the panel); correct the help of `WATER_CASCADES` (`sf_water_bevy/src/lib.rs`): three tiles end at 2 m, the fourth holds
  2 m and shorter (it says 0.25 m); the same in `docs/wiki/engine/water-surface.md` and BG-523. Test: slope variance of the drawn bands per tier.
- **D2:** `water.sea_wind_chop`, `.strength`. The law comes first: Elfouhaily et al. 1997 is NOT opened. `archimer.ifremer.fr`, `data-ww3.ifremer.fr` and `www.oceanopticsbook.info` refuse
  the cloud's shell (proxy, 403). Find an open host, or a published implementation, and cite what was really read. Where it goes: `SpectrumParams::frequency_spectrum`
  (`sf_water/src/spectrum.rs`); GPU and twin share `h0`, so the factor belongs there, and `band_variance`, `fold_deviation` and the shore read it too. A switch follows the
  pattern of `sf_water_bevy/src/long_swell.rs` `follow`, bound in `sf_water_host_bevy/src/tunables.rs` `bind_whitecaps`, with a "false" row in `bevyrrowind/base/records/tunables.ron`.
  The fold counts the 8 to 2 m band (`whitecaps.rs` `FOLD_CASCADES`): fit the threshold again and hold the cover to `cover_law` in a test (`whitecaps_tests.rs`).
- **D3:** `water.wind_roughness`, at `var roughness` in `water_material.wesl`. `lost` there counts mips, not slope variance.
- **D4:** `water_whitecaps.wesl` reads and writes `held` in place: a blur needs last frame's foam apart (a second buffer). `dt` 0 (paused) must not blur.
- **D5:** a birth shape for `sf_fx` that reads the whitecap map (`Landing` in `sf_fx/src/def.rs` is the model). The panel's wind moves the sea alone, so spray must take the
  sea's wind, or the scene must pin the weather's (`wind.speed`, `wind.toward` rows).

## The cloud machine
`apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev pkg-config` before the first build; without `libwayland-dev` it fails late.
`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` saves disk and time.

## Tested
By name, all green: `mw_environment_bevy` `storm` (7), `mw_exterior_bevy` `storm open_sea` (9); clippy of both with all targets; both censuses, wiki refs. Not run: the app, a window, CI,
the water crates' own tests (no water code changed). The gap of sun is worked out on the CPU twin of the cloud shadow map: from the camera, 8 % of the sea ahead is in the sun as it opens, 1 to 20 % over
the first two and a quarter minutes, and half to four fifths is dark (at the level's middle it opened 80 % sunlit, so the camera stands at -1000, -1000). The game's clouds start drifting while it loads, so the
patch may stand elsewhere: sliders "Cloud cover" and "Cloud speed".
