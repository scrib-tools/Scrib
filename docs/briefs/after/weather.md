# After V1, the weather map: state (2026-12-24)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran on this branch.

**Works (rows 1 and 2, WP1):** main weathers, drifting patches and the CPU field in `sf_weather`; Morrowind's records in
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

**Next:**
1. WP2, behind a switch, off. `map.wgsl` needs the patch list, the noise (`pcg3d`, all in f32 round the centre) and the lead and lag per channel;
   twin test in `sf_weather/tests/map_gpu_twin.rs`. Then `world_strikes`, the surface wetness grid and the camera's `WorldWeatherMap::site_at`.
   `weather_reload.rs` must call `set_moving` again on the new book once the game uses it.
2. Parked patches need a new `Override` variant, which changes the save's golden shape (`sf_save_bevy/tests/shapes/sf.weather.v2.json`).
3. The classic setting is `set_moving(None)`. Then WP3: the map in the dev panel (`WeatherMap::sample` as the page does).
4. Rain arrives within about 6 game minutes at a patch's edge: look at it on the page first.

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world, rain, storms and fog that drift over it, and a
page that shows it (`bevyrrowind weather map`); off in the game. DECISIONS (decided by the agents, owner to confirm): patch rates come from the
climates' chances, made up for what drifts out to sea, not from a count per day.
