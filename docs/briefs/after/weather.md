# After V1, the weather map: state (2026-12-25, afternoon, Bangkok)

**MERGED into `claude/after`:** `after-weather`, `ui-magic`, `lane-climb` (all of lane climb). Researched: `patches.md`, "The land" and "Every world". CI never ran on it.
**The host of the test scene** (`direction.md` 17:50, finding 2; row `level-hosts-home`): `mw_exterior_bevy/src/level/weather_lab.rs` needs of the game `mw_environment_bevy::weather::WeatherSetup` and
`mw_base::GAME` (it reads the climates' file, line 44); `weather_pick.rs` needs `force_everywhere` and puts `mw_weather/` before a bare name (line 37). The rest is the engine's.
The cost check (`feature-cost-census --check`) is red there for `water.join.look` and `weather.precip.enabled`: on by default, no measured cost; not touched here.

**For the owner, to try:** `scene level-weather-lab`, panel (Insert): "Let one stand here for four hours" brings a storm over you, "Go to when the next one comes"
waits for one that drifts by. Look for: it is seen coming, passes, goes, and the ground is wet where it went. Switches: `weather.moving` (the weather travels),
`weather.map.enabled` (the map, lower left). Both off in the game.

**New at 16:00: what people say follows the weather.** Morrowind's own lines that ask for the weather always read "Clear" until now; they read the real one, with a
storm that drifts over the player while `weather.moving` is on. **This one is on in the game** (a repair, no switch). Rule files can ask `world.weather is mw_weather/rain`,
`world.raining`, `world.night`. To try on the laptop: `--weather rain` or `ashstorm` in a town and greet people. Nobody has: which lines ask for it was not counted here (no install).
Green on the 25th, 17:15: all of `mw_rpg_bevy`, `mw_rpg`, `mw_weather`, the weather and free-time tests of `mw_exterior_bevy`, clippy of the six touched crates with all targets.
MERGED with it: `after-weather`; nothing of lane climb is left outside. CHANGELOG line: "People's lines that depend on the weather follow the real weather."

**New in the afternoon: the weather follows the land** (owner's question; decided by the agents, owner to confirm). Same scene: rain falls on the west side of the
new ridge in the east and little behind it; fog keeps low. Slider "What the ridge does to them" (`weather.patches.land`, 0 = nothing). In the game the heights come
from the baked terrain; off with `weather.moving`. Numbers: `ground:` and `land:` in `bevyrrowind/base/weather/moving.ron`. How: `patches.md` "The land".
Nobody has seen it. On the laptop, with `weather.moving` on: does the west of Red Mountain get more rain than its east (the wind blows east)? The page tool
`weather map` still draws Morrowind flat (it reads no baked terrain).

Branch `claude/after-weather`, in `claude/after` since the 25th, 11:40. Order: `climb.md` on `claude/orders`. CI never ran here. `main` 238dcb31e (batch 18) and `claude/ui` are in it.
On that merge: workspace check clean, the lab's and the weather's tests green; one merge earlier (e2d9732f4) workspace clippy and 76 named tests.

**Works (rows 1 and 2, WP1, most of WP2 and WP3):** main weathers, drifting patches and the CPU field in `sf_weather`; Morrowind's records in
`bevyrrowind/base/weather/moving.ron`; the map page; the map in the running game. All of it is **off in the game**.
As built: `superfargoth/docs/specs/weather/patches.md`.

**The switch** `weather.moving` (console, live): patches over the camera and the map alike, people seek shelter, storms have their own lightning,
rain wets the ground it passes over. Only tests have seen it.

**New at noon: a talk brings a storm.** A line in a rule file: `effects: [Weather(kind: "mw_weather/patch_thunderstorm", radius_m: 1500, minutes: 240, grow_minutes: 30)]`, over the
player; `WeatherEnds("mw_weather/patch_thunderstorm")` lets it go. Console: `weather.park mw_weather/patch_rain 4`, `weather.let_go mw_weather/patch_rain`. Seen only while
`weather.moving` is on. No talk of the game uses it yet; the sample refuses the effect. Code: `sf_weather_bevy/src/request.rs`, `mw_exterior_bevy/src/weather_effects.rs`.

**The test level** `weather-lab` (WE-27): a plate with towers and climates of its own (`levels/weather-lab.climates.ron`). Panel: the switch, a button per
kind of patch that jumps to the next one, speed of the day, the map and its hours ahead. One more level, climate or kind: a text file.

**How to try it:**
- `scene level-weather-lab`, then Insert. In the game: `--set weather.moving=true --set weather.map.enabled=true`.
- The made-up island: open `docs/reviews/sheet-weather-map-2026-12-24.html` (`cargo run -p sf_weather --example weather_page -- <out.html>`).
- Morrowind's own, on the laptop: `cargo run --release -p bevyrrowind -- weather map --out weather-map.html` (`--days 10 --seed 0`), then open the file.

**Nobody has seen** the panel, nor the page but the agent that checked that it opens and plays. Morrowind's was never written: check that the towns are
towns, whether their names overlap on the panel, and the printed warnings. All numbers are guesses, no cost in the game was measured.

**In the cloud** install `mesa-vulkan-drivers` first, or the two GPU tests of `sf_weather` skip and still say "ok"; building the Bevy crates needs
`libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev`. The pass inside the game was compiled, never run.

**New on the 25th, morning:** three sliders in the lab's panel (`weather.patches.amount`, `.size`, `.speed`; live, also in the console), "Let one stand here
for four hours" (a parked patch, `WeatherState::park`), and a called strike takes the storm that drifts over its place. Saves: `sf/weather` is v3
(parked patches), older saves open through a step; new golden `weather-v3.sfsave`. Green on the 25th: clippy of the five touched crates, the named tests of sf_weather, sf_weather_bevy, sf_weathermap_bevy, the saves and the lab level.

**Which worlds feed the land to the weather** (owner's question, 12:15; tests only, never run in a window):
- A level with `climates` and a `relief` in its file: yes (`weather-lab`).
- Morrowind's island: yes, from its baked terrain (`strike_land.rs`). Needs the bake, so no test here has run it.
- A generated world with a `climate/` folder (`scene world-walk`, `-volcano`, `-dry`): **yes, new.** Its own climates and heights, also for lightning; before, it had
  Morrowind's regions and heights. Which class of land has which weather: `bevyrrowind/base/weather/world-classes.ron`, chances in `world-climates.ron` (guesses).
  Try: `scene world-walk --set weather.moving=true --set weather.map.enabled=true`. The scene holds clear weather (`--weather clear`), so only what drifts is seen.
  The console says `world climates: ...` at the start. This also changes the weather of generated worlds while `weather.moving` is off.
- Spec: `patches.md` "Every world".

**Next:**
0. A world's own wind: `climate.wind_toward_deg` of its recipe should steer the main weather's `drift_deg` (both blow about east today).
1. The laptop starts `level-weather-lab` once and reads the log (visual-checks WE-27).
2. `world.hour` and `world.day` in rule files have no answer yet (`Outside`, `sf_rpg/src/rules/facts.rs`, is the place). `GetCurrentWeather` in the game's scripts neither.
3. `live_weather` (status, `mw_environment_bevy/src/weather.rs`) reports the region's own draw, not a patch over the camera; its caller sits in `live_ab.rs`,
   which `after-dev-panel` moves: after that. `mw_weather::script::current_weather` the same; nothing in the game calls it yet.
4. CI, `cargo deny` and `cargo hakari` never ran here; `sf_weather_bevy` now names `bevy_log`: run `cargo hakari generate --diff` once.

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world; rain, storms and fog drift over it, with their own
lightning and wet ground; a page and a panel in the game show it (`bevyrrowind weather map`, `weather.map.enabled`); off in the game. DECISIONS (decided by
the agents, owner to confirm): patch rates come from the climates' chances, made up for what drifts out to sea; wet ground under patches is worked out
again, not saved; the weather map is a small crate of its own, not a tab of the dev panel.
