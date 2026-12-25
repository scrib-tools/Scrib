# Island weather and drifting patches

Spec, 2026-12-15; WP1 to WP3 are built (2026-12-25, "As built"), all off in the game. Owner: one main weather for the whole island with local twists; rain, storms and fog ("foggy cloud") as
patches that drift across regions; a weather map to watch the simulation. Supersedes "regions first" (distant-weather.md, WE4 owner
decisions). Sources and the code read: `docs/research/weather-simulation-2026-12-15.md`, `local-weather-storm-light-2026-12-15.md`.

## Reuse check

- *Bevy 0.20*: no weather. *Crates*: none found that simulates weather (`valence_weather`: Bevy 0.11, a rain level only).
- *Veloren* (GPL-3.0, `server/src/weather/sim.rs:92-148`, e9bd5eb): weather as a pure function of time, noise that drifts. We take that idea and
  its warped edge; not its field, which has no kinds and no per-region odds, nor its constants. A port gets its `THIRD_PARTY_NOTICES.md` entry.
- *Ours*: the seeded timeline (`sf_weather::state`), the climate table and the weather map that clouds, curtains, fog and the local weather
  already read. Patches are extra rows of that table: no second path.
- *Shipped games*: none found that documents moving patches. Size, speed and number are guesses, judged on the map before rendering work.

## Design

1. **Regime = the island's main weather.** One timeline for the whole world, the same slot machinery as a climate (`state.rs`). A regime
   (fair, damp, stormy...) is a record: its own weight, and a multiplier per weather preset.
2. **Region twist.** A region still draws from its own chances, multiplied by the regime's, on the regime's clock. Neighbours then agree
   by construction. Weathers that travel (rain, storm, fog) are not drawn by regions any more; they arrive as patches.
3. **Patch = a pure event.** A patch kind is a record: preset it carries, count per day by regime, radius, speed spread, lifetime, edge width.
   Patch `k` of a kind is hashed from `(seed, kind, k)`: time, size, strength, a **target region drawn by that region's own chance for the
   preset**, and a path along the regime's wind that reaches the target at mid-life. Centre at `t` is closed form. Nothing is stepped or
   saved: any past or future moment is one evaluation, and co-op peers agree from the clock.
   The target rule replaces the research note's "odds of the region at the entry point": a patch drifts, so its entry says nothing about
   where it rains.
4. **Into the map.** A patch is one more row (its preset at weight 1) with weight `strength x age envelope x soft edge`, the edge warped by
   noise. `site_at` and the GPU resolve blend it over the region rows, so near and far stay one sample. Overlapping patches: weights
   are normalised when they pass 1.
5. **Fog patches** write fog density; where the fog lies is the fog map's job (low ground, fog.md). No cloud deck comes with them.
6. **Scripts.** A forced region (`ChangeWeather`) keeps its weather: patches fade out at its border. Changed chances (`ModRegion`) change the
   targets drawn from then on. New override: a patch parked at a place for a time.
7. **Classic setting:** no regime, no patches, today's independent regions.

Fidelity check, printed and shown on the map, not a limit: hours of each weather per region over 100 days, next to the game's chances.

Invariants (tests): same seed and clock give the same map; evaluation order and frame cuts do not matter; the map at the camera is the
local weather; no visible step when a patch is born, dies or crosses a border; a forced region is never overridden.

Cost target: at most a dozen live patches; resolve pass within its 0.01 ms, CPU table within 0.05 ms. To be measured.

## As built (WP1 core, 2026-12-24)

`sf_weather`: records in `moving.rs` (`weather.main`, `weather.regime`, `weather.patch`), regimes, rates and events in `regime.rs`, shape and
blend in `patch.rs`, tests on a made-up island in `tests/moving.rs`. **Off** until `WeatherBook::set_moving(Some(&raster))`; the page
calls it, and the game's switch does (`weather.moving`, off). Where it differs from the design above (decided by the agents, owner to confirm):

- **Regime odds** are `weight x sum(mean chance x factor)`, the mean over the land. If the weighted factors of a preset add up to one over the
  regimes, a climate with the mean chances keeps them exactly.
- **One draw for all climates** per slot, presets ordered by cloud cover; `own_draw` is the share a climate draws alone.
- **No count per day in the record.** The rate follows from the preset's mean chance, the patch's size and life, and the regime's factor for that
  preset; `amount` scales it. `under` is what a climate has instead of a weather that travels.
- **Speed is in meters per game hour**, so that a patch's way stays a function of the game clock at any time scale.
- **Wind:** patches ride on the one main wind (`WeatherState::drift`), and the weathers' own ground wind blows the same way while it is on.
- **Edges** use the preset's own lead and lag: clouds reach farther than rain. `parts: [Fog]` brings fog without a cloud deck.
- **Patches are rows** of the table after the climates, one per kind that has a patch out (so a kind far from its time costs nothing and does not
  widen the clouds' envelope). The CPU map and `map.wgsl` (binding 4, `WeatherMap::gpu_patches`) blend them alike: twin test
  `gpu_patches_match_the_cpu_twin`, 1e-3 on a software driver.
- **Lightning** (`storm.rs`): a patch strikes inside its own reach at its preset's rate, thinned by its share of the precipitation there; the
  climates' strikes (`world_strikes`) are thinned by what patches leave.
- **Wet ground** (`sf_surface::Rained`): wetness and puddles on nodes of 128 m, blended; what shows is the wetter of it and the climates'. Not
  saved: loading steps the last hours again. Patches' snow and ash go into the 32 m cells, and their rain washes those.
- **The map is drawn anew only when patches have moved enough to show** (`patch::same_picture`, 1/256 of a weight): one frame in three at 60 fps
  and thirty game seconds to the second. What else is made from the map (fog map) follows its redraws. No milliseconds measured.
- **The switch** `weather.moving` (`sf_weather_bevy`, off, live) turns the book's travelling weather on for the map's world, again after a hot
  reload or a new map. Off is the classic setting. `WeatherSite` stays the climates; whoever asks what the weather is where the player stands
  adds the patches at the clock (`WorldWeatherMap::under_patches`, then `evaluate` or `WeatherState::blend_at`): the camera's weather and the
  people's shelter (`ai_ambient.rs`) do. A patch's row must not be kept: it is gone once the switch is off.
- **The rate makes up for the sea:** each climate asks for `-ln(1 - chance)` patches over it, and patches that drift off the land are replaced by
  more of them. Over 400 days the made-up island is under 0.157 of rain and storms where its records ask 0.169. Single regions still differ: a
  wet region gives some of its rain to its neighbours (wet west 17 % rain for 25 % asked, high ground 6 % for none).
- **The page** is `sf_weather::chart` (`chart.html` draws, Rust samples). Made-up world: two text files in `examples/weather_page/`;
  `cargo run -p sf_weather --example weather_page -- <out.html> [world.ron] [records.ron]`. Morrowind: records in `bevyrrowind/base/weather/moving.ron`,
  page by `bevyrrowind weather map --out weather-map.html` (needs the install). Nothing of it has been seen by the owner.
- **Climates as a drawing** (`drawing.rs` `ClimateDrawing`): letters in a text file, for the page's island and for a level that has climates of its
  own (`sf_level` `Level::climates`, the host's file name). The weather map then covers the level's worldspace: its rain falls, its ground gets wet.
- **The next patch over a place** is known ahead (`WeatherState::next_over`): the test level jumps to it; a forecast can use it.
- **Test level** `weather-lab` (`scene level-weather-lab`, WE-27): one more climate, kind of patch or level is a text file.
- **The picture for a panel** (`picture.rs` `WeatherPicture`): the land and its weather at any moment as RGBA pixels, with wind arrows and a mark,
  from the same layers, land and colours as the page (`layers.rs`). 2.1 ms for 320 x 256 in a cloud test build.
- **The panel** (`sf_weathermap_bevy`, switch `weather.map.enabled`, off; lower left): the picture with the host's towns and the player's mark, some
  hours ahead on request (`weather.map.ahead_h`), and under it the main weather, what drifts over the player and what comes next. A picture a
  second while the clock goes on (`weather.map.interval_s`), none while it stands; closed, no system runs. A crate of its own beside the weather,
  not a tab of the dev panel: any game can add it.
- **Live values** `weather.patches.amount`, `.size`, `.speed` (1 = the records) scale every kind before the rates are worked out (`PatchScale`), so
  larger patches are fewer and it rains as often. Another value draws other patches: the sky jumps while a slider moves.
- **Parked patches** (`Override::Park`, `WeatherState::park`, `unpark`): a kind's patch, standing over a place from one time to another, with the time
  it takes to come and go; it gives way to a forced climate. Kept in saves (`sf/weather` v3). Shown only while weather travels. Asked for by message
  (`WeatherRequest`, `sf_weather_bevy/src/request.rs`): a rule file's line, `effects: [Weather(kind: "<patch record>", radius_m: 1500, minutes: 240,
  grow_minutes: 30)]` and `WeatherEnds("<patch record>")`, over the player; the console's `weather.park <record> [hours] [radius_m]` and
  `weather.let_go <record>`; the weather lab's panel. An unknown kind is refused with the names there are.

## The land (as built, 2026-12-25)

`sf_weather::ground`: a factor on a patch's weight for each square of the raster, eight winds and each kind of patch, read by `LivePatch::weight_at`
and by `map.wgsl` (binding 5) from the same bytes, so the sky overhead, the map, wet ground, lightning and shelter agree. Off with the rest (`weather.moving`).

- **What it does**, a number each in the patch's record (`ground: (climb, shadow, valley, inland)`, all 0 by default): stronger where the wind climbs,
  weaker behind a ridge, fog in valleys and thin on summits, weaker after a long way over land. How high, deep and far count is the main record's `land`.
- **More births** where the factor is high: a patch's place is drawn among six by the factor. The rate makes up for what the land takes, so an island
  gets about the rain its records ask (made-up island: 0.223 with the ridge, 0.226 flat).
- **Limits.** A patch's own weight tops out at 1, so a slope makes it wider and more often there, not wetter at its heart. A parked patch
  (a script's) ignores the land. Each climate still gets its own number of patches: the land moves rain within it and at its borders.
- **Heights:** `ClimateRaster::set_heights` (the host: Morrowind's baked terrain, once it is read, `strike_land.rs`; until then the weather is a plain's);
  a drawn land has `relief`, digits over the same squares. Live: `weather.patches.land`, x all four.
- **Measured in a cloud test build:** 16 ms for 64 x 64 squares, 189 ms for 256 x 256, once per world or slider step, on the main thread: a much larger
  world should do it in a task. Rain before the ridge against behind it: 0.36 to 0.21.
- **Sources opened:** PISM `OrographicPrecipitationSerial.cc` (the linear theory of Smith and Barstad 2004: rain follows the rise along the wind and falls out
  downwind of it, negative rain is cut off); SMRF `utils/wind/model.py` (Winstral's shelter: the steepest slope found upwind within a distance); mapgen4 `map.ts`
  `assignRainfall` (Red Blob Games: moisture carried from cell to cell, lost where the ground is high). Reused as ideas, no code taken: a transform per wind suits
  neither a shader nor a wind that turns, and moisture passed from cell to cell has no storms in it. No shipped game was found that documents this.

## Every world (as built, 2026-12-25)

**Owner** (25 December, 12:15): "do we apply that to each world's geography (like Vvardenfell)?" That fixes the design: every world, not one.

- **A generated world** (`scene world-walk`, any folder with `climate/`) brings its own climates and heights: `sf_weather::ClassClimates` turns its classes
  into a raster (most common class per square, half water or more is sea, mean height over the sea). Until now such a world had the regions, the baked
  heights and the lightning targets of the game's own island under it.
- **Which class has which climate** is a text file (`bevyrrowind/base/weather/world-classes.ron`, records in `world-climates.ron`), read through the VFS. A class
  it does not name takes `other` and the console says so. The chances are guesses in the order of the classes' yearly rain.
- **Not done:** a world's own wind. `climate.wind_toward_deg` steers the world's making, the main weather's `drift_deg` the patches; both blow about
  east today. Trees and houses of a generated world are no lightning targets. A folder without `climate/` keeps the regions.
- **Industry comparison** (opened 2026-12-25): Minecraft Bedrock, `Mojang/bedrock-samples` `behavior_pack/biomes/taiga.biome.json`: temperature, `downfall` and snow
  stand in the biome's file. Veloren `server/src/weather/sim.rs`: the humidity of the generated land under a cell moves pressure and rain. Cataclysm-DDA
  `src/weather_gen.cpp`, `data/json/weather_type.json`: a base humidity in the generator's data, conditions per weather in a file. All three let the made land decide, two by data.
- **Reuse check:** `ClimateRaster`, `set_heights` and the climate records are ours and unchanged; `sf_worldgen::ClimateMap` had the classes. No code taken.

## The weather map

One Bevy-free function samples the field at a time; both views use it.

- **Page first** (a small tool writes one self-contained HTML): the island from above with region outlines and towns, layers (rain, storm, fog,
  cloud, ash), wind arrows, a time slider with play at several speeds, a strip with the regime and the forecast, the table of hours per
  region. Exported from the Rust code, never a second simulation in JavaScript.
- **In the game after:** a tab of the dev panel with the same picture (an `ImageNode` filled on the CPU, as `mw_devtools_bevy`
  `perf_panel_ui.rs` does), the player's marker, a time offset, and the live values (patches per day, size, speed).

## Slices

- WP1: regimes, patches, the field function and its tests, in `sf_weather`; Morrowind's records in `mw_weather`; the page. **Owner look:** does
  the weather feel right on the map?
- WP2: patches in the table, `site_at` and the GPU map (twin test); scripts; the classic setting. Owner look in the game.
- WP3: the in-game map tab.

WP1 starts when the valley-fog slice has left `sf_weather`.

## Defaults taken (owner may change them on the map)

- Regime odds: the chances of all regions, weighted by their area.
- Showers may cross a fair day, seldom; storms need a damp or stormy regime.
- Patch counts start from the game's own share of each weather.
