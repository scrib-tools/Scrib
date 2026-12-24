# After V1, the weather map: state (2026-12-25)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran on this branch. Merges clean with main 01880ee3e.

**Works (rows 1 and 2, WP1, most of WP2):** main weathers, drifting patches and the CPU field in `sf_weather`; Morrowind's records in
`bevyrrowind/base/weather/moving.ron`; the map page. All of it is **off in the game**: the switch `weather.moving` (console, live).
As built: `superfargoth/docs/specs/weather/patches.md` "As built".

**The switch:** `weather.moving` on: the patches lie over the camera and the map alike, people seek shelter from a shower that passes, a
storm has its own lightning, and rain wets the ground it passes over. Only tests have seen it.

**This run: the test level** `weather-lab` (WE-27): a plate with towers and climates of its own, drawn as letters (`levels/weather-lab.climates.ron`, records
`weather/level-climates.ron`, level field `climates`, `sf_weather/src/drawing.rs`). Panel: the switch, "Go to when the next one comes" (a button per kind of
patch in the records, `WeatherState::next_over`), speed of the day, what is over you. One more level, climate or kind: a text file.
Tested: `sf_weather` (55, with the graphics card twin), `mw_exterior_bevy weather_lab` (2), `bevyrrowind scenes` (8). Never run in a window.

**How to try it:**
- `scene level-weather-lab`, then Insert. In the game: `--set weather.moving=true`.
- The made-up island: open `docs/reviews/sheet-weather-map-2026-12-24.html`. Written by
  `cargo run -p sf_weather --example weather_page -- docs/reviews/sheet-weather-map-2026-12-24.html`.
- Morrowind's own, on the laptop: `cargo run --release -p bevyrrowind -- weather map --out weather-map.html` (`--days 10 --seed 0`), then open the file.

**Questions for the owner** stand on the page: speed and size, too much or too little, regions that share rain.

**Nobody has seen** the page but the agent that checked that it opens, plays and fits a phone. Morrowind's page was never written (no install):
check there that the towns shown are towns, and the warnings the command prints. No cost was measured. All numbers are guesses.

**The map on the graphics card:** `map.wgsl` blends the patches as the CPU does. `cargo test -p sf_weather` runs both.
In the cloud install `mesa-vulkan-drivers` first, or the two GPU tests skip and still say "ok"; building the Bevy crates needs `libwayland-dev
libxkbcommon-dev libasound2-dev libudev-dev`. The pass inside the game (`sf_atmos_bevy/src/weather_map.rs`) was compiled, never run.

**Next (none of it is written):**
1. The laptop starts `level-weather-lab` once and reads the log (visual-checks WE-27).
2. **WP3**, the map in the dev panel (`WeatherMap::sample` as the page does). The dev panel is being moved (`claude/after-dev-panel`): look there first.
3. `called_strike` takes its cloud base from the climate, not from a patch over the place.
4. Parked patches need a new `Override` variant, which changes the save's golden shape (`sf_save_bevy/tests/shapes/sf.weather.v2.json`).
6. `mw_weather::script::current_weather` (GetCurrentWeather) and `live_weather` (status) report the region's own draw, not a patch. A held test
   weather (`force_everywhere`) already keeps patches away.

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world; rain, storms and fog drift over it, with their own
lightning and wet ground; a page shows it (`bevyrrowind weather map`); off in the game. DECISIONS (decided by the agents, owner to confirm): patch
rates come from the climates' chances, made up for what drifts out to sea; wet ground under patches is worked out again, not saved.
