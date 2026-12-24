# After V1, the weather map: state (2026-12-24)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran on this branch.

**Works (row 1, the engine half):** `sf_weather` has main weathers (regimes), drifting patches and the CPU field, off by default. As built, and
where it differs from the design: `superfargoth/docs/specs/weather/patches.md` "As built". Tests: `cargo test -p sf_weather` (made-up island in
`src/tests/moving.rs`: same seed same map, map at the camera = local weather, no steps, forced climates, changed chances, long-run hours, off).

**How to try it:** nothing to see yet. In code: `book.set_moving(Some(&raster))`, `WeatherMap::update_table`, then `sample(p)`, `site_at(p)`.

**Nobody has seen** any of it, on a map or in the game. No cost was measured. All default numbers are guesses.

**Next, in this order:**
1. Morrowind's records as a text file: `bevyrrowind/base/weather/moving.ron` (one `weather.main`, regimes, patch kinds for rain, thunderstorm,
   foggy with `parts: [Fog]`). Load it like `clouds.ron`: a constant beside `mw_weather::CLOUD_RECORDS`, pushed in `mw_mods/src/lib.rs` (about
   line 533) and read in `mw_environment_bevy/src/weather_reload.rs:57`. Ash, blight and snow stay with their regions.
2. The page: a writer in `sf_weather` (template file + data: per half hour a grid of about 64 x 64 for rain, storm, fog, cloud, ash, coarse wind
   arrows, the regime strip, hours per region next to the chances). Values in 16 steps, stored as differences to the frame before, run-length
   coded, keep it small. No simulation in JavaScript. An example binary writes the made-up island to
   `docs/reviews/sheet-weather-map-2026-12-24.html`; a `map` subcommand beside `Forecast` in `mw_environment_bevy/src/weather.rs`
   (`WeatherCommand`, raster from the environment setup's `raster()`) writes Morrowind's. Give the laptop that exact command.
3. On the page, look at the hours: patches cover 26 % where the chance is 40 %. Rain arrives within about 6 game minutes at a patch's edge.
4. WP2, then WP3 (spec "Slices"). `WeatherMap` already re-resolves while patches live; `map.wgsl` needs the patch list, the noise (`pcg3d`, all in
   f32 round the centre) and the lead and lag per channel. Parked patches need a new `Override` variant, which changes the save's golden shape
   (`sf_save_bevy/tests/shapes/sf.weather.v2.json`).

**Lines for later:** CHANGELOG: 2026-12-24 weather core: one main weather for a world and patches that drift over it (off, no game records yet).
DECISIONS (decided by the agents, owner to confirm): patch rates come from the climates' chances, not from a count per day.
