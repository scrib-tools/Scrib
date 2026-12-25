# After V1, the weather map: state (2026-12-25, morning, Bangkok)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran here. `main` 01880ee3e and later (batch 18) is merged in.

**Works (rows 1 and 2, WP1, most of WP2 and WP3):** main weathers, drifting patches and the CPU field in `sf_weather`; Morrowind's records in
`bevyrrowind/base/weather/moving.ron`; the map page; the map in the running game. All of it is **off in the game**.
As built: `superfargoth/docs/specs/weather/patches.md`.

**The switch** `weather.moving` (console, live): patches over the camera and the map alike, people seek shelter, storms have their own lightning,
rain wets the ground it passes over. Only tests have seen it.

**New this run: the panel**, crate `sf_weathermap_bevy`, switch `weather.map.enabled` (Features panel under Debug, weather lab's panel, console).
Lower left: the world from above with towns and the player's mark, now or `weather.map.ahead_h` hours ahead; under it the main weather, what drifts over
you, what comes next within `weather.map.next_h`. Closed: no system runs. Open: one picture a second while the clock goes on. Added beside the weather
in `mw_exterior_bevy/src/exterior.rs`; the towns come from `WeatherSetup::towns`. Tests: 6 in the crate (it opens, closes, costs nothing closed;
hours ahead equal what comes; the next weather it names arrives).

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

**Next:**
1. The laptop starts `level-weather-lab` once and reads the log (visual-checks WE-27).
2. **A quest parks a patch** (code read on the 25th, nothing built). Not through Luau: parked by the owner. Plan:
   - `sf_weather_bevy`: a message `WeatherRequest` (`Park { kind, at: Option<[f64; 2]>, radius_m, hours, grow_hours }`, `LetGo { kind }`), applied by the plugin to
     `WorldWeather` at the game clock; no place = over the camera; an unknown kind is a warning. The lab's button (`level/weather_lab.rs` `park`) sends it too.
   - a console command `weather.park` / `weather.let_go` that sends it (pattern: `surface.rs` `register_console`).
   - `sf_rpg/src/rules/rule.rs` `DialogueEffect::Weather { .. }`: a line of a rule file does it. `DialogueEffect` is `Eq`: whole numbers (meters, minutes). The game
     applies it in `mw_rpg_bevy/src/dialogue/checks.rs` `apply_dialogue_effects`: it is no result script's op, so keep it for a system that writes the message.
     The sample refuses effects it does not know (`sf_sample/src/talk.rs`), nothing to do there. Test under a made-up name.
3. `live_weather` (status, `mw_environment_bevy/src/weather.rs`) reports the region's own draw, not a patch over the camera; its caller sits in `live_ab.rs`,
   which `after-dev-panel` moves: after that. `mw_weather::script::current_weather` the same; nothing in the game calls it yet.
4. From 16:00 on the 25th: merge `main` with the interface pass in it. Conflict known so far: `bevyrrowind/docs/visual-checks.md` (against `claude/ui`).

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world; rain, storms and fog drift over it, with their own
lightning and wet ground; a page and a panel in the game show it (`bevyrrowind weather map`, `weather.map.enabled`); off in the game. DECISIONS (decided by
the agents, owner to confirm): patch rates come from the climates' chances, made up for what drifts out to sea; wet ground under patches is worked out
again, not saved; the weather map is a small crate of its own, not a tab of the dev panel.
