# Regional weather simulation and its view: research (2026-12-15)

Design that followed: `docs/specs/weather/patches.md` (it changes one point: odds by target region, not entry point).

Owner choice "Option A": one main weather per island, regional twists, drifting patches (rain, storm, foggy cloud), a way to see the
simulation, no reinvented wheel. Tags: **[S]** = a source I read in this run, **[I]** = my inference, **[?]** = unconfirmed.

## 1. Code we could port or adapt

### Veloren (GPL-3.0, `LICENSE` v3; gitlab.com/veloren/veloren, commit e9bd5eb, read from a blobless clone via `git show`)

- **State [S]:** `common/src/weather.rs:10-17`: per cell `Weather {cloud, rain, wind}`, three floats. The grid is `CHUNKS_PER_CELL = 16`
  chunks per cell (`weather.rs:74`). `server/src/weather/sim.rs:14-29`: `WeatherSim` keeps a per-cell constant `humidity` (the
  average of the world's per-chunk humidity, `sim.rs:46-60`) and optional `zones` with a time to live. There is no evolving state.
- **Motion [S]:** `sim.rs:92-148`, `tick`: every cell is a **pure function of `time_of_day`**. Position drifts by
  `pos = wpos + time * 0.1` (`sim.rs:116`). `pressure` is domain-warped noise (`Turbulence<Turbulence<SuperSimplex,Perlin>,Perlin>`,
  `sim.rs:95-101`) at two scales (30 km and 7.5 km), with time as the third noise axis (time scales 250 000 and 62 500 s,
  `sim.rs:122-135`). Then `+0.55 - humidity*0.6`. The noise seed is the literal `0`.
- **Outputs [S]:** `cloud = (1-pressure)^2 * 4` (`sim.rs:138`); `rain = ((1-pressure-0.25) * humidity * 2.5)^0.75` (`sim.rs:139-142`);
  `wind` = cubed noise * 200 * (1-pressure) (`sim.rs:143-147`). Lightning cells = `rain>0.2 && cloud>0.15` (`sim.rs:150`).
- **Forcing [S]:** `add_zone(weather, pos, radius, time)` (`sim.rs:70-89`) overwrites a disc of cells with a fixed weather for `time`
  seconds. It is queued from the `WeatherZone` chat command (`server/src/cmd.rs:244`), applied before each tick
  (`tick.rs:138-140`). Zones are server state, not replicated by formula.
- **Cost / cadence [S]:** a slow job every `WEATHER_DT = 5 s` (`server/src/weather/mod.rs:11`, `tick.rs:141-145`). The whole grid goes to
  every client as 2 bytes per cell (`CompressedWeather {cloud: u8, rain: u8}`, `weather.rs:84-117`; `tick.rs:117-125`).
- **Client [S]:** `client/src/lib.rs:227-262`: the client lerps the old and the new grid by wall-clock time since the last update; a
  TODO in the source admits it "assumes updates are regular". The player's weather is a bilinear sample of the grid
  (`weather.rs:219-244`); local wind comes separately every 30 ticks (`tick.rs:171-175`).
- **Lightning [S]:** random, `rand::rng()` (`tick.rs:154-169`), not replicated by formula (we already do better, see 3.8 of
  `distant-weather.md`).
- **Fit [I]:** the one idea worth taking is "weather = noise whose third axis is time and whose position drifts with a wind vector, so
  fast-forward is free". Taking the code itself gives a smooth blob field with no fronts, no cell identity, no kinds; its constants are
  tuned to a 30 km world (do not copy constants). It is a 160-line file; we port the shape, not the file. GPL-3.0 allows a port with a
  `THIRD_PARTY_NOTICES.md` entry.
- **Veloren's weather view [?]:** I found no map or scrubber for the weather in Veloren; only the `WeatherZone` command. Not confirmed absent.

### Cataclysm: DDA (`src/weather_gen.cpp`, current master via raw GitHub; licence CC-BY-SA 3.0 for code is [?], not checked)

- **[S]** `get_weather(location, time, seed)`: temperature, humidity, pressure from `raw_noise_4d(x/2000, y/2000, days, seed+offset)`
  (4-D simplex: space + time + seed), so a pure function. A discrete weather *type* is chosen by sorted data conditions on those values
  (priority order, last match wins). Wind is **not** pure (a static `current_winddir`, global rng).
- **Fit [I]:** the data-driven "type from (T, humidity, pressure)" rule list matches our rule that content is data. Licence unclear: read
  only, do not port.

### Luanti (Minetest) mods

- **[S]** `t-affeldt/climate` (cloned, commit 3296c3d): the repo is a modpack whose `climate_api` folder was empty in my clone (a
  submodule; code not read). Package page says "Climate API" activates effects by temperature, humidity, wind, position, light; licence
  LGPL-3.0 per the search summary, not verified in a file. Stock `minetest_game/mods/weather` uses noise for cloud density with a 600 s noise
  time scale (search summary of a mirror). **Not read in code; nothing taken.**

### Others found but not read [?]

OpenBattlesim (procedural weather, humidity and temperature, WIP), KerbalWeatherProject, Project Atmosphere (Luanti, pressure and
humidity per biome with a forecast). I did not read their code; licences unknown. No Rust or Bevy weather-*simulation* crate turned
up: `valence_weather` is Bevy 0.11 and only a rain-level component; `bevy_atmosphere` is sky only (docs.rs search results).

## 2. Crates (workspace state from `Cargo.lock` / `Cargo.toml`)

- **Our workspace has no noise crate** (`Cargo.lock`: no `noise`, `simdnoise`, `noise-functions`, `fastnoise-lite`); it has `image 0.25.9`
  and `serde_json`. Our `sf_weather::hash` already gives pure seeded hashes.
- `noise` 0.9.0 (razaekel/noise-rs), Apache-2.0/MIT, last release 2024-03-23, about 564 k recent downloads [S crates.io API]. It is what
  Veloren uses (`sim.rs:6`). Stale but stable.
- `noise-functions` 0.8.5 (bluurryy), MIT OR Apache-2.0, updated 2026-04-18, 4.6 k downloads [S crates.io API]. Maintained, small.
- **[I]** For patches we need only a smooth 3-D value or simplex noise for edge warping; 30 lines on our own hash avoid a dependency
  (and the hakari/deny pass). Decide when building.

## 3. Shipped-game patterns (only what a source states)

Already collected with sources in `superfargoth/docs/specs/weather/distant-weather.md:8-53` and not repeated:
Horizon (a 2-D weather map with coverage/precipitation/type; local rain = the map at the player), UE5 weather override volumes
(local preset blended at the volume edge), MSFS (gridded model sampled periodically and interpolated), RDR2 (mechanism unconfirmed).
New in this run: the MSFS dev docs list a "Debug Weather Sim" window that shows wind arrows and a turbulence slider
(docs.flightsimulator.com, devmode debug-weather-sim; page body not readable, so the contents come from a search summary).
Nothing found that states how a shipped game moves patches; "advected storm cells" has no shipped source here.

## 4. How others show a weather simulation

- **MSFS [S via search summary + a forum post, user-reported]:** the mission map has a layers menu, "advanced", weather layer "wind" at
  ground, low or high altitude, as a heat map; a time slider (UTC) updates after about 10 s. The dev window draws arrows over the aircraft.
- **Unreal weather plugins [S, search]:** only "show debug variables" and editor time/weather previews; no map or fronts found.
- **Veloren, Unity Enviro, COZY, windy.com:** nothing sourced in this run. [?]
- **[I]** The common minimum is: layer picker, wind arrows, a time slider and the player marker. We can do all of it because our field is
  a pure function, so scrubbing costs one evaluation per texel.

## 5. Fit with our code (read: `distant-weather.md` Design 1-5, "WE4 owner decisions"; `sf_weather/src/state.rs`; `map.rs`)

What exists [S]:
- `state.rs:1-14`: per-climate timeline of slots from `hash(seed, climate, k)`; "nothing is stepped or stored", a save keeps only
  `WeatherState {seed, overrides}` (`state.rs:67-70`); overrides are `Force` and `Weights` (`state.rs:47-62`), which is what
  `ChangeWeather` and `ModRegion` become; `forecast()` exists (`state.rs:295`).
- `map.rs:45`: `ClimateRaster` (own, neighbour, border distance); `site_at(p)` (`map.rs:112`) gives the camera's weights; the GPU map
  is built from one table row per climate blended by raster weights (design 1-3); the camera's local weather equals the map at the
  camera (design 5).
- Owner decision 2026-10-19: moving storms are "a later slice on the same map".

What must hold [from the task + I]: pure function of (seed, clock, overrides); no simulation state in saves; scripts still act per climate;
region chances still shape the odds; a "classic" setting turns patches off; one sample feeds clouds, rain curtains, fog and local weather.

| Approach | Meets purity? | What would change |
|---|---|---|
| Veloren `tick` shape (noise with time axis, drift) | yes | add kinds, region odds, overrides; replace the one-blob field by patches |
| Veloren zones (`add_zone`) | no (server state) | our `Override::Force` already does it per climate; add a disc form as an override |
| CDDA type-from-conditions | yes except wind | take only the idea (data rules), not the code |
| Stepped cell/front simulation (pressure, humidity grids) | no without replay from t0 | would need saved state or a replay; breaks co-op and fast-forward cost; rejected [I] |

## Recommendation: simulation

**Patches as closed-form events, on top of the climate state we already have. [I] throughout; ported shape from Veloren `sim.rs:116-148`.**

1. **Main weather:** unchanged machinery: the climate timeline of `state.rs`, with one island-wide "main" slot track that picks the
   preset (odds = the Morrowind chances summed over regions or a chosen reference region, an owner question) and each region's own
   climate acting as the twist. No new state.
2. **Patch `k` of kind `K`** is a pure function of `(seed, K, k)` through our hash: birth time, entry point on the map border, drift
   velocity (the main wind direction plus a hashed spread), radius 1-4 km, lifetime, peak strength. Position at `t` is
   `entry + v * (t - birth)`: **no stepping**, any time is one evaluation, fast-forward and a weather map for next week are free, and
   co-op peers agree from the clock alone. Kind odds at birth come from the chances of the region under the entry point, so each region's
   Morrowind odds still shape what drifts in.
3. **Field:** `strength(p, t) = peak * envelope(age) * falloff(|p - c| warped by the Veloren-style turbulence noise with time drift)`,
   summed per kind (rain, storm, foggy cloud). Output per texel feeds the existing map: blend weight of an extra table row (a "patch
   preset" evaluated once at weight 1, as in design 1), so clouds, shafts, fog and the camera's local weather all read one sample
   through `site_at`; the border blend already exists.
4. **Scripts:** `ChangeWeather`/`ModRegion` keep acting per climate. Add a `Patch` override (centre, radius, kind, from, until) as the
   Veloren-zone equivalent, so a quest can park a storm over a place. A "classic" setting evaluates zero patches.
5. **Cost:** at most a dozen live patches, each a few flops per texel in the resolve pass; CPU: `site_at` adds a loop over the live set.

What we **do not** take: a stepped front/pressure simulation (impure), Veloren's constants and seed `0`, CDDA's rng wind.

## Recommendation: view

Existing UI pieces [S]: `ImageNode` with a CPU-written image already runs in the perf panel (`mw_devtools_bevy/src/perf_panel_ui.rs:189-193,
230-234`, `new_image`), so an image widget exists; `sf_scenekit_bevy/src/panel.rs` has sliders, switches, buttons and tabs (header
comment lines 1-5) but no image; `sf_texview_bevy/src/lib.rs:13,363` also puts an image in an `ImageNode`.

- **Both, one exporter [I].** Put `weather_field_at(book, state, raster, patches, t, grid)` in Bevy-free `sf_weather` (the same function the
  map uses). (a) **Offline:** a small tool writes one self-contained HTML (inline JSON of e.g. 64x64 texels x 6-hourly steps for a
  month, a canvas, a time slider, layer switch rain/cloud/fog/storm, wind arrows, region outlines, forecast strip from `forecast()`).
  The owner can judge the simulation before any rendering work. (b) **In game:** a scene-kit tab "weather map" with an `ImageNode`
  filled by the same function, the player marker, a clock offset slider (scrub the day) and a fast-forward button; because the field is
  pure, scrubbing changes the sample time only.
- Build (a) first; (b) is the same exporter plus one panel tab.

## Open questions for the owner

1. Which odds pick the island's main weather: all regions' chances averaged, or one reference region (for example Ascadian Isles)?
2. How often should a patch pass: roughly one per in-game day, or a few per week? And may a patch run a storm over a clear main weather?
3. Foggy-cloud patches: should they block distant views for real (visibility drops), or only tint and thicken the fog?
4. Offline map first (judge before rendering work), or the in-game tab straight away?
5. Does the "classic" setting also freeze patches and regional twists, or only patches?
