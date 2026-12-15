# Local weather seen from afar, and thunderstorm light (2026-12-15)

Two research passes plus a check of our code. Builds on `weather-sky-references-2026-12-14.md`. Owner-facing version with the proposal:
`docs/reviews/weather-and-storm-light-2026-12-15.html`. Nothing here is decided or built.

## Sourced

- **RDR2** (Bauer, SIGGRAPH 2019, <https://advances.realtimerendering.com/s2019/slides_public_release.pptx>, slide text only, video not seen):
  slide 14 cloud map 512x512 over 32x32 km, "modulated by texture and weather data"; 19 "rain fog below rain clouds, derived from cloud map,
  height based falloff"; 20 fog map over the playable 8x8 km, 512x512: fog start height, falloff distance, density, "weather and time of
  day dependent e.g. morning mist"; 21 global height fog + fog map; 40 lightning strikes are point lights in the fog march (HG phase,
  exponential falloff). Not in the slides: how weather is chosen, region borders, exposure, how the bright breaks are made.
- **OpenMW** (`apps/openmw/mwworld/weather.cpp`): weather follows the player's region only, one sky for the whole view, a timed fade on a region
  change. Nothing of another region is ever drawn.
- **Far Cry 6** (<https://www.ubisoft.com/en-us/company/how-we-make-games/technology/articles/simulating-tropical-weather-in-far-cry-6>): 3 regions,
  hourly forecast per region, cloud cover capped even in storms to avoid a flat overcast.
- **Forza Horizon 5** (<https://www.gamepressure.com/newsroom/forza-horizon-5-weather-system-explained-by-devs/z034fc>): storms seen from afar.
- **Veloren** (<https://veloren.net/devblog-176>): weather grid, bilinear between cells, rain drawn in the cloud pass.
- **Nubis 2022** (<https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf>): p.172 in-cloud glow, p.173-178 repeated
  flashes of rising intensity then a ground discharge, p.180 stable mask against the temporal pass.
- **HZD 2015** p.70-71: extra absorption for rain clouds only. **UE auto exposure**: compensation curve on the scene's EV100, metering mask.
- **Lightning**: several strokes 20-50 ms apart, under half a second in all (<https://www.weather.gov/mlb/what_is_lightning>). **WCAG**: at most 3
  flashes a second (<https://www.w3.org/WAI/WCAG21/Understanding/three-flashes-or-below-threshold.html>).

Not found: weathers at once on a map our size, rules between neighbouring regions, rain cell sizes, storm lighting talks for Ghost of
Tsushima, Witcher 3, Forza, Flight Simulator.

## Our code

- Foggy is a cloud deck (`bevyrrowind/base/weather/clouds.ron:64`: base 40 m, 180 m thick, cover 0.85) on top of its fog. From afar on Medium
  only the deck draws (no far weather there). Ashstorm's deck (base 150 m) has the same shape.
- Measured (80 days, 9:00 and 15:00, 6 places): some region within 2 km with a deck under 260 m 61-100 % of the time, over 25-47 % of the
  horizon then; a pure Foggy one within 4 km 40-68 %.
- Height fog and banks are exponential over **sea level** (fog.md "Fog as built"), not over the local ground: no valley fog above the coast.
- Regions change weather on their own clocks, each from its own chances (`mw_weather/src/lib.rs` `climate`); border band 256 m.
- **Storm sun:** `sf_sky::Weather::sun_light_factor` scales the one sun by `deck_light` (Thunderstorm 0.35 at the horizon, 0.2 from 45 deg up) x the
  cover's dimming, everywhere; the cloud shadow map then takes the deck's share again. A gap, or land outside the storm, gets at most
  20 % of the sun. No cloud shape can give a bright break while this holds.
- Lightning has: 3 strokes over ~0.3 s (`LightningStrike::flash_at`), world positions, glow inside the cloud, rain brightening, delayed thunder.
  Lacks: shadows (`fx.rs:293` `shadow_maps_enabled: false`), a drawn bolt, light in the fog, the stable mask.
- Silver lining and powder terms are in the cloud march (`cloud_trace.wesl` `multi_scatter`, `powder_v2`, `silver_strong`).
