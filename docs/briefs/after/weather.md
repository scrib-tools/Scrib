# After V1, the weather map: state (2026-12-24)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran on this branch.

**Works (rows 1 and 2, WP1, part of WP2):** main weathers, drifting patches and the CPU field in `sf_weather`; Morrowind's records in
`bevyrrowind/base/weather/moving.ron`; the map page. All of it is **off in the game** (nobody calls `WeatherBook::set_moving` there).
As built: `superfargoth/docs/specs/weather/patches.md` "As built".

**How to try it:**
- The made-up island: open `docs/reviews/sheet-weather-map-2026-12-24.html`. Written by
  `cargo run -p sf_weather --example weather_page -- docs/reviews/sheet-weather-map-2026-12-24.html`.
- Morrowind's own, on the laptop: `cargo run --release -p bevyrrowind -- weather map --out weather-map.html` (`--days 10 --seed 0`), then open the file.
- Change a number in `moving.ron` and write the page again: no code.

**Questions for the owner, on the page:** Do rain and storms pass at a believable speed and size? Is there too much or too little of it? Does
it matter that wet regions share some rain with their neighbours (table under the map)?

**Nobody has seen** the page but the agent that checked that it opens, plays and fits a phone. Morrowind's page was never written (no install):
check there that the towns shown are towns, and the warnings the command prints. No cost was measured. All numbers are guesses.

**WP2, first part (the map on the graphics card) is built:** `map.wgsl` blends the patches as the CPU does. `cargo test -p sf_weather` runs both.
In the cloud install `mesa-vulkan-drivers` first, or the two GPU tests skip and still say "ok"; building the Bevy crates needs `libwayland-dev
libxkbcommon-dev libasound2-dev libudev-dev`. The pass inside the game (`sf_atmos_bevy/src/weather_map.rs`) was compiled, never run.

**Next (the design is checked against the code, nothing of it is written):**
1. **Switch and camera** (`sf_weather_bevy/src/lib.rs`). A tunable `weather.moving`, off, wired like `valley_switch`: `set_moving(Some(map raster))` or
   `None` on the book, again after a hot reload (it brings a new book). The classic setting is off. Keep `WeatherSite` as climates only, and let
   `evaluate` add the patches at `WorldWeatherMap::camera` for this frame's clock: a patch row kept in the site would index a row that is gone once
   the switch goes off (panic), and `surface.rs` and the panels read the site as climates. Tests: override changes the weather; off after on; reload.
2. **Lightning.** `world_strikes` spreads a climate's rate over a disk of 16 km, so a storm patch of 1.4 km would get under 1 % of it. Give each patch
   its own strikes: buckets as in `strikes`, key from the kind and the patch, places inside it, thinned by its precipitation share there and then.
   The climates' own strikes x what the patches leave. A pure function of the strike's time, not of the frame.
3. **Wetness.** `sf_surface` keeps wetness per climate, snow and ash per 32 m cell. Rain from a patch needs wetness per cell (sparse, saved, on the
   graphics card). A patch covers some 7,000 cells and a load catches up 432 steps: measure that first.
4. A test level with the switch on its panel; then WP3, the map in the dev panel (`WeatherMap::sample` as the page does).
5. Parked patches need a new `Override` variant, which changes the save's golden shape (`sf_save_bevy/tests/shapes/sf.weather.v2.json`).
6. Rain arrives within about 6 game minutes at a patch's edge: look at it on the page first.

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world, rain, storms and fog that drift over it, and a
page that shows it (`bevyrrowind weather map`); off in the game. DECISIONS (decided by the agents, owner to confirm): patch rates come from the
climates' chances, made up for what drifts out to sea, not from a count per day.
