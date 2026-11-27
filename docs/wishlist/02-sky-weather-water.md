# 02 Sky, atmosphere, clouds, weather, time, seasons, wetness and snow, water and oceans

Written 2026-11-27. Exposure, grading and reflections in general are in 01; rivers and terrain generation in 03;
boats and swimming controls in 06. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen in code
this pass, `D` = docs only. **Every web source below was read as a search summary only (or through our own wiki), so
all external claims are U** (not read in full); several are press coverage of showcases or interviews.

## Top of the art

- **Weather as a simulation.** AC Shadows' Atmos simulates temperature, vapour and humidity in real time; one wind
  drives clouds, rain, cloth, hair, foliage and sound; wetness and thunder come out of it; seasons change the lighting
  ([Ubisoft, Inside Anvil](https://www.ubisoft.com/en-us/game/assassins-creed/news/3aw71nNlR7kZJzoCATuNtm/inside-anvil-the-technology-powering-assassins-creed-shadows),
  [Atmos interview](https://wccftech.com/assassins-creed-shadows-atmos-real-time-weather-simulation-anvil/), U).
  Its vegetation moves on the GPU from a fluid wind field
  ([tech Q&A](https://www.ubisoft.com/en-us/game/assassins-creed/news/4XbPPtFyQEtIMWrA9xVDmZ), U).
- **GTA VI (as announced):** localized, persistent weather; independent clouds, storms forming in the distance,
  different weather across the map at once; tropical storms and hurricanes; wind moves trees, clouds and waves;
  storms damage aircraft, rock boats and send people to shelter
  ([GamesRadar on Edge](https://gamesradar.com/games/grand-theft-auto/gta-6s-weather-will-rock-your-boat-damage-your-plane-and-send-vice-city-denizens-seeking-shelter),
  [VGC](https://www.videogameschronicle.com/news/gta-6-map-is-officially-twice-as-large-as-gta-5-features-hurricanes-and-tropical-storms/), U).
- **Crimson Desert (BlackSpace):** FFT ocean with tides plus shallow-water simulation around obstacles in creeks,
  shores and rivers; weather from patterns, temperature, elevation, time and wind; wind on grass, trees, cloth, hair
  and banners; fog stirred by a fluid simulation
  ([showcase](https://wccftech.com/crimson-desert-blackspace-engine-showcase-demonstrates-big-tech-advancements/),
  [80.lv](https://80.lv/articles/srimson-desert-looks-mind-blowing-in-new-blackspace-engine-deep-dive), U).
- **RDR2:** one integrated cloud and fog system: a world-wide two-layer cloud map, rain fog under rain clouds, fog
  gathering over water ([talk listing](https://advances.realtimerendering.com/s2019/index.htm),
  [write-up of the talk](https://dtf.ru/id17412/62607-kak-v-red-dead-redemption-2-ustroeny-vizualnye-effekty), U).
- **Decima:** weather-map clouds, regional cloudscapes, superstorms, then voxel clouds you can fly through
  ([our survey](../wiki/industry/clouds-and-weather.md),
  [Nubis3](https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf), U here); waves that
  break and collapse ([developer remarks](https://gamesradar.com/horizon-forbidden-west-dev-explains-why-its-water-looks-so-unbelievably-good), U).
- **Sea of Thieves:** stylised FFT ocean, crest light scattering, foam at crests and around objects, kept over time and
  scaled by sea state; art-directed clouds without costly raymarching
  ([SIGGRAPH 2018](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf), U).
- **UE5:** water bodies, volumetric clouds, Local Fog Volumes, 2D shallow-water simulation for wakes and rivers
  ([fluid overview](https://dev.epicgames.com/documentation/unreal-engine/fluid-simulation-in-unreal-engine---overview),
  [5.6 shallow-water river](https://forums.unrealengine.com/t/community-tutorial-new-in-unreal-engine-5-6-turn-your-water-body-river-into-a-game-ready-niagara-2d-fluid-simulation/2583651), U).
- **Zelda BotW/TotK:** a "chemistry engine": fire, water, ice, wind and electricity change material states, so
  weather is gameplay ([GDC 2017 coverage](https://gamesbeat.com/the-legend-of-zelda-breath-of-the-wild-makes-chemistry-just-as-important-as-physics/), U).

## Feature table

`sf/` = `superfargoth/crates/`. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Sky, time, clouds, fog

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Physical atmosphere, aerial perspective, sky light | RDR2, UE5 | built | `sf/sf_sky_bevy/src/lib.rs`, vendored `bevy_pbr` | V | sun visibility pass cost unmeasured | | |
| Clock, calendar, sun path with latitude and axial tilt | all | built | `sf_sky/src/celestial.rs`, `sf_calendar` | V | | | |
| Night sky: stars, phased textured moons, moonlight, airglow | RDR2 | built | `sf_sky/src/night.rs`, `mw_weather` moons | V | glow artefact (NS-3); night brightness still being tuned (EX-1) | S | |
| Aurora, rainbow, milky way, meteors | RDR2, GTA VI | missing | no aurora or rainbow code | V | extra sky layer, mod-authorable | S-M | sky layer record |
| Volumetric clouds with cloud shadows, cirrus | Nubis, RDR2 | built | `sf_atmos`, `sf_atmos_bevy` shaders | V | look: noise shape, no cloud types, shimmer (CL-1..7, WE-15) | M | |
| Regional weather seen from afar (storm cells, rain curtains) | HFW, GTA VI | partial | `sf_weather/src/map.rs`, `weather_map.rs` | V | shimmer behind fog and cloud (WE-10) | M | H3 draw order |
| Fly-through, voxel or authored clouds; plumes; ground-level cloud | Nubis3, TotK | missing | WISHLIST §5 | D | no envelope or voxel volumes | L | flight (06) |
| Height fog, ground banks, froxel fog and god rays | RDR2, UE5 | built | `sf_atmos_bevy` (`fog*.wesl`, `froxel_*.wesl`) | V | fog missing on some far objects (1.31); gone at night (FG-8) | S | |
| Local fog volumes (mods, interiors, swamps) | UE5 | missing | | D | only global and bank fog | S-M | record type |
| Fog that swirls around actors | Crimson Desert | missing | | D | no flow injection | M | wind or actor field |

### Weather, wind, surfaces, seasons

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Data-driven weather: presets, climates, deterministic forecast, mods | all | built | `sf_weather` (`records.rs`, `state.rs`), `mw_weather` | V | few presets (mist, drizzle, supercell listed as candidates) | S | |
| Simulated weather (humidity, temperature, fronts) | AC Atmos, Crimson Desert | missing | slots draw from climate weights | V | no temperature; weather does not follow elevation | L | seasons spec |
| Rain, snow, ash, dust particles blocked by roofs | all | built | `sf_precip_bevy` (`occlusion.rs`) | V | no splashes or textured drops; smears under upscaling (RO-7) | S-M | motion mask (01) |
| Rain on lens, drips and runoff on surfaces | GTA VI, CP2077 | missing | | D | | M | |
| Lightning: flash, in-cloud glow, delayed thunder | all | partial | `sf_weather_bevy/src/fx.rs` | V | no visible bolt, shadowless, strikes nothing | M | 09 |
| Hurricanes, tornadoes, flying debris | GTA VI | missing | one storm wind source | D | | L | physics (06), VFX (01) |
| Shared wind field | AC, Crimson Desert | partial | `sf_wind`; read by grass, rain, clouds, water, kick-up | V | **trees and static foliage do not sway** (WD2/WD3); no cloth or hair | M | 03, 05 |
| Wetness, puddles, rain rings | RDR2 | built | `sf_surface`, `sf_surface_bevy` (`layer.wesl`) | V | puddles reflect sky only (no SSR) | M | 01 SSR |
| Snow and ash cover with shelter, altitude snow lines | RDR2, AC | built | `sf_surface/src/grid.rs`, `sf_surface_bevy/src/shelter.rs` | V | roof drip edges (SW-6b); ash look unchecked | S | |
| Deep-snow deformation, footprints, kick-up puffs | RDR2, GoW | built | `sf_surface_bevy` (`deform.rs`, `trail.rs`, `kickup.rs`) | V | mud not authored; small creatures leave no trace | S | |
| Character and gear wetness, mud, snow on clothes | RDR2, KCD2 | specced | W8; shader hook `instance_wet` unfed | V | actors stay dry in rain | S-M | 10 |
| Seasons: vegetation, snow, daylight, weather odds | AC Shadows, KCD2 | missing | `Climate` has no season; only sun path varies | V | needs records, foliage tint, snow policy | L | calendar, 03 |
| Weather sound and ambience | all | built | `sf_audio_bevy/src/weather.rs` | V | indoor muffling is 12 | | |
| Weather affects gameplay (hearing, sight, slip, fire, strikes, NPC shelter) | TotK, GTA VI | partial | `AiWeatherMask` (`sf_ai_bevy/src/hearing.rs`) has **no game writer**; scripts read weather | V | no gameplay system reads weather or surface state | M-L | 07, 09 |

### Water

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| FFT ocean with CPU twin query, wind-driven sea state | SoT, Crimson Desert | built | `sf_water` (`spectrum.rs`, `query.rs`), `water_fft.wesl` | V | no tides | S tides | |
| Storm sea: breaking crests, whitecaps, spray | SoT, HFW | partial | Jacobian whitecaps; no spray | V | owner: meek (WA-10); separate session | L | VFX |
| Shore: depth colour, Gerstner shore waves, breaker foam, wet sand | HFW, UE5 | partial | `shore.rs`, `shore_waves.rs` | V | surf failed check (WA-9); no wet sand | M | owner look |
| Refraction, absorption, crest scattering, screen-space reflections | all | built | `water_material.wesl`, `water_sspr.wesl` | V | off-screen reflections fall to sky | M | probe |
| Underwater medium and fog | all | built | `medium.rs`, `water_underwater.wesl` | V | interior pools not in the query | S | |
| Waterline split, Snell window, lens droplets, caustics, shafts | HFW, SoT | specced | U2, U4a-d, W-LENS, U5, U6 | V (no code) | whole view flips at the surface | M-L | |
| Water bodies at any height: lakes, pools, rivers with flow and joins | UE5 | built | `body_mesh.rs`, `joins.rs`, `flow.rs` | V | guide rivers wade-deep (no carved bed); interior pools are drawn but not in the CPU query | M | 03 terrain |
| River shear, flow normal map, solved flow | UE5, Naughty Dog | specced | FL-1..3 | D | ripples dance in place | M | |
| Waterfalls | all | specced | FL-6; no code | V | | M | VFX |
| Rain rings on water | all | built | `sf_water_bevy/src/rain.rs` | V | rings under shelter | S | shelter map |
| Interactive ripples, wakes, splashes | UE5, Crimson Desert | specced | water.md R2-R4; no code | V | water ignores actors | M | VFX |
| Swimming and currents | all | partial | `mw_environment_bevy/src/swim.rs`, `sf_water/src/swim.rs` | V | no swimming in interior water; no swim animation, dive or breath | M | 05, 06 |
| Buoyancy (items, corpses, boats) | TotK, SoT, GTA | specced | water.md "Buoyancy", ROADMAP 3.7; no code | V | nothing floats | M | physics |
| Hull water masking, flooding, simulated shallow water | SoT, UE5, Crimson Desert | missing | | D | boats would fill with water | L | 06 |

## Christmas list

1. A living weather front you watch arrive: distant curtains, gusts bending whole forests, visible forked lightning
   that sets a dead tree alight.
2. Seasons on the calendar: blossom, harvest, bare branches, frozen shallows, high snow lines that move, per-region and
   per-mod.
3. Rain that touches everything: splashes, runoff on walls, drips from eaves, soaked cloaks, mud on boots, NPCs running
   for cover and saying so.
4. Systemic elements: wet surfaces slip, rain douses torches, metal draws lightning, wind carries fire and smell, cold
   and wet matter to survival mods.
5. A storm sea worth sailing: breaking crests, wind-torn spray, foam trails, hulls that stay dry inside.
6. One water you can play in: seamless waterline, Snell's window, caustics, wakes, floating cargo, rivers that push you
   over waterfalls.
7. Flyable clouds and set-piece skies: ash plume over Red Mountain, aurora over Solstheim, rainbows after rain.
8. Local effects as data: fog volumes, personal storms, weather spells, all as records any mod can ship.
9. Floods and tides that change where you can walk.

## What's left (priority for this project)

1. **Fix what the owner already sees:** dark overcast (WE-17, exposure X1-X2), shimmer behind weather (WE-10), missing
   far fog (1.31), surf (WA-9); finish waiting checks.
2. **Buoyancy (3.7)** on the fixed tick: items, corpses, then boats; with interior water in the query, swim
   animation and diving (3.6).
3. **Wind on trees and static foliage** (WD2/WD3): the cheapest large gain in life; same field later for cloth and hair.
4. **Finish the water chain:** waterline U4/U2, river look FL-1..3, waterfalls FL-6, ripples and wakes R2-R4.
5. **Contact with weather:** rain splashes, character wetness (W8), visible lightning bolts.
6. **Weather as game state:** one deterministic, host-replicable query (weather + surface cover) read by AI, movement,
   fire and scripts; first wire the existing hearing mask. Rules as data.
7. **Cloud look** (CL-1..7, est. under 1 ms), then local fog volumes and an extra sky layer (aurora, rainbow, plume)
   as records.
8. **Seasons: spec first** (calendar-keyed climates, snow lines, foliage tint, all data); decide on simulated
   temperature there, keeping weather a pure function for co-op.
9. **Later:** storm sea with spray (own session), hull masking with boats, flyable clouds, shallow-water simulation,
   extreme events.
