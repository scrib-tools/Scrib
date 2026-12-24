# After V1, the weather map: state (2026-12-25, 04:00 Bangkok)

Branch `claude/after-weather`. Order: `climb.md` on `claude/orders`. CI never ran here. Merges clean (0 conflicts) with main 01880ee3e and `origin/ci/batch18` 250c1871c. **It waits: the interface pass comes first**
(`UI-PASS.md`; this lane's part is `claude/ui-magic`). Go on here when that is in `claude/ui`.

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

**Next:**
1. The laptop starts `level-weather-lab` once and reads the log (visual-checks WE-27).
2. The rest of WP3: live factors on number (`amount`), size and speed of the patches: applied to each `PatchKind` in `resolve_moving` (`regime.rs`), compared in
   `moves_over`, tunables in `sf_weather_bevy`, sliders in `weather-lab.kit.ron`. The rate already follows the size, so size alone keeps the rain.
3. `called_strike` takes its cloud base from the climate, not from a patch over the place.
4. Parked patches need a new `Override` variant, which changes the save's golden shape (`sf_save_bevy/tests/shapes/sf.weather.v2.json`).
5. `mw_weather::script::current_weather` (GetCurrentWeather) and `live_weather` (status) report the region's own draw, not a patch.

**Lines for later.** CHANGELOG: 2026-12-24 weather that travels: one main weather for a world; rain, storms and fog drift over it, with their own
lightning and wet ground; a page and a panel in the game show it (`bevyrrowind weather map`, `weather.map.enabled`); off in the game. DECISIONS (decided by
the agents, owner to confirm): patch rates come from the climates' chances, made up for what drifts out to sea; wet ground under patches is worked out
again, not saved; the weather map is a small crate of its own, not a tab of the dev panel.
