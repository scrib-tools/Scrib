# After V1, the weather map: state (2026-12-25)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran on this branch. Merges clean (0 conflicts) with main 01880ee3e and
with `origin/ci/batch18` 250c1871c.

**Works (rows 1 and 2, WP1, most of WP2):** main weathers, drifting patches and the CPU field in `sf_weather`; Morrowind's records in
`bevyrrowind/base/weather/moving.ron`; the map page. All of it is **off in the game**: the switch `weather.moving` (console, live).
As built: `superfargoth/docs/specs/weather/patches.md`.

**The switch** `weather.moving`: patches over the camera and the map alike, people seek shelter, storms have their own lightning, rain wets the
ground it passes over. Only tests have seen it.

**The test level** `weather-lab` (WE-27): a plate with towers and climates of its own (`levels/weather-lab.climates.ron`). Panel: the switch, a button per kind
of patch that jumps to the next one, speed of the day, what is over you. One more level, climate or kind: a text file.
Tested: `sf_weather` (56, this run); `mw_exterior_bevy weather_lab` (2), `bevyrrowind scenes` (8), the run before. Never in a window.

**This run: the picture for the panel**, without the panel. `sf_weather/src/picture.rs` `WeatherPicture::new(raster, longest)`, `paint(book, state, hours,
hour_of_day, mark, &mut rgba)`, `place(p)`: any moment as RGBA pixels, same layers and colours as the page (`layers.rs`). 2.1 ms a picture in a cloud test build:
paint about once a second, never while closed.

**How to try it:**
- `scene level-weather-lab`, then Insert. In the game: `--set weather.moving=true`.
- The made-up island: open `docs/reviews/sheet-weather-map-2026-12-24.html` (`cargo run -p sf_weather --example weather_page -- <out.html>`).
- Morrowind's own, on the laptop: `cargo run --release -p bevyrrowind -- weather map --out weather-map.html` (`--days 10 --seed 0`), then open the file.

**Nobody has seen** the page but the agent that checked that it opens and plays; Morrowind's was never written: check that the towns are towns, and
the printed warnings. All numbers are guesses, no cost in the game was measured.

**The map on the graphics card:** `map.wgsl` blends the patches as the CPU does. `cargo test -p sf_weather` runs both.
In the cloud install `mesa-vulkan-drivers` first, or the two GPU tests skip and still say "ok"; building the Bevy crates needs `libwayland-dev
libxkbcommon-dev libasound2-dev libudev-dev`. The pass inside the game was compiled, never run.

**Next:**
1. The laptop starts `level-weather-lab` once and reads the log (visual-checks WE-27).
2. **WP3, the panel** (not written). Plan: a small crate `sf_weathermap_bevy` beside `sf_texview_bevy` (same shape: node, `ImageNode`), so
   that `claude/after-dev-panel` is not touched. A feature switch `weather.map.enabled` (live, off) puts it on the Features panel without a new key; tunables for
   hours ahead, size and seconds between pictures; under the picture the main weather, what lies here, what comes next (`next_over`, about 48 h). Rows for
   it in `weather-lab.kit.ron`; names of towns from the host (`towns` in `mw_environment_bevy/src/weather.rs`). New crate: `cargo hakari`, `CATALOG`.
   Then live factors on `amount`, size and speed of the patches: applied to each `PatchKind` in `resolve_moving` (`regime.rs`), compared in `moves_over`.
3. `called_strike` takes its cloud base from the climate, not from a patch over the place.
4. Parked patches need a new `Override` variant, which changes the save's golden shape (`sf_save_bevy/tests/shapes/sf.weather.v2.json`).
5. `mw_weather::script::current_weather` (GetCurrentWeather) and `live_weather` (status) report the region's own draw, not a patch.

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world; rain, storms and fog drift over it, with their own
lightning and wet ground; a page shows it (`bevyrrowind weather map`); off in the game. DECISIONS (decided by the agents, owner to confirm): patch
rates come from the climates' chances, made up for what drifts out to sea; wet ground under patches is worked out again, not saved.
