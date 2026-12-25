# Why the storm sea is meek (2026-12-25)

Read-only pass after the owner's look at `level-open-sea` (WA-47, BG-325, Medium, build b2e869317). All `path:line` are at b2e869317. Paths under
`superfargoth/crates/` unless they start with `bevyrrowind/`. Nothing was run in the game; numbers marked "worked out" come from
the spectrum's own formulas (`sf_water/src/spectrum.rs:145-161`) integrated in a script, not from a frame. No cost was measured.

## Cause, in order of weight

1. **The small waves do not know the wind.** With the grown-sea limit the tail of the spectrum is `alpha g^2 / w^5`, and `alpha` depends on
   `U^2 / (fetch g)` alone (`spectrum.rs:154`), which `effective_fetch` pins once the sea is grown (`:90-93`). The wind then moves only
   the longest waves. Worked out, fetch 220 km as in the owner's log:

   | Wind | Height of the sea | Height of the 8 to 2 m waves | Slope variance, Medium | High | Measured at sea (Cox-Munk) |
   |---|---|---|---|---|---|
   | 8 m/s | 1.37 m | 0.244 m | 0.014 | 0.035 | 0.044 |
   | 12 | 3.08 m | 0.247 m | 0.018 | 0.039 | 0.064 |
   | 25 | 7.47 m | 0.277 m | 0.028 | 0.054 | 0.131 |
   | 30 | 8.78 m | 0.289 m | 0.031 | 0.059 | 0.157 |

   From 8 to 25 m/s the sea gets 5.5 times higher and its chop 14 % higher. The last column is an old linear fit, stretched
   beyond the winds it was made for; one later review calls it too high. The direction of the gap is safe, its size is not.
2. **Medium draws nothing shorter than 2 m.** A cascade keeps its band whatever the tier (`spectrum.rs:323-332`): the 16 m tile ends at
   `sizes[3] / 2` = 2 m. Medium runs three cascades (`sf_water_bevy/src/lib.rs:357-363`), so the fourth's waves are missing, not
   replaced. The help of `water.cascades` (`lib.rs:393`) and BG-523 say 0.25 m; that is wrong. The owner sat on Medium; no scene or preset
   sets `water.cascades`.
3. **Roughness does not know the wind either.** `roughness = look.roughness + 0.06 * lost + 0.22 * far` (`water_material.wesl:1003`);
   `lost` counts mip levels per drawn cascade (`:943`), not slope variance. A gale's far water is as glossy as a breeze's.
4. **Sharpness is fixed.** `water.choppiness` 0.8 at every wind (`sf_water_bevy/src/whitecaps.rs:48`).
5. **The storm was seen under a clear sky at 10:00** (`bevyrrowind/base/scenes.ron:1787-1793`, `--weather clear`). The panel's wind moves the sea alone
   (`sf_water/src/sea_wind.rs:25-31`). The owner's log confirms it: "weather 2.4 m/s -> sea 25.0 m/s, fetch 220 km, expected Hs 7.47 m".
6. **No spray at sea** (slice 9 not built), and foam fades where it lies (slice 8 not built; `water_whitecaps.wesl:41`).

## 1. Chop, ripples, roughness against wind

| | Ours | Godotwind (`src/core/water/`) |
|---|---|---|
| Height | physical, from wind and fetch | the spectrum and a factor on every tile that rises with the wind (`ocean_fft_provider.gd:2745`, `:2758`) |
| Small waves | see 1 and 2 above | the same factor, so they grow about as much as the big ones |
| Slopes in the light | as the waves are | extra strength with wind (`:2827`), the foam's picture bends the normal too (`shaders/ocean_fft_common.gdshaderinc:760-765`) |
| Roughness | constant | rises with wind (`:2845`) |
| Direction | Donelan-Banner (`spectrum.rs:177-201`) | wider spread and less swell in wind (`:2751-2753`): crossing, broken seas |
| Foam | fold of the summed waves, one threshold, cover from a law | threshold falls and amount rises with wind (`:2747-2749`), per tile |
| Light | crest light by pinch and sun | crest light stronger with wind (`:2853-2854`), water darker by cloud (`:2810-2812`) |

What carries over is the method: every layer hears the wind. Its values are tuned by eye and are not taken. Its slope strength also fades
within about a hundred metres (`ocean_fft_common.gdshaderinc:467`); ours must not.

## 2. Spray

- **Godotwind** (`ocean_spray.gd`, `shaders/ocean_spray_particles.gdshader`): one GPU system round the camera (180 m window, 1024 to 9216
  candidates by quality). Each candidate reads the waves where it stands and lives only on a crest: foam, sideways push and height
  (`:99-114`). It leaves with the wind and an updraft (`:130-135`), falls, never sinks under the moving surface (`:151-156`), widens and fades (`:158-169`).
  Below a breeze nothing is born (`ocean_spray.gd:97`).
- **Ours, `sf_fx`:** effects from files, lit, fogged, soft edges, wind (`sf_fx/src/def.rs:42-129`). Births know the shapes and the rain's
  shelter map (`:151-190`); none can read the wave or whitecap map. `max_particles` 20000 for everything (`sf_fx/src/settings.rs:66`).
- **The beach** has its own GPU spray, born from the solver's maps, up to 49152 (`sf_shore_bevy/src/spray.rs:6-8`, `:27`). It reads the square, not the open sea.
- **Slice 9 as approved** (`sf_fx` particles where the whitecap map is thick) stands, with one missing word: a birth shape that reads a map
  and drops candidates under a threshold. `Landing` is the model (births through a map in the init shader). Asking per crest from the CPU is not the
  way: the CPU twin holds the longest tile only (`sf_water_bevy/src/lib.rs:335`).

## 3. What a thunderstorm changes over our sea

- **Sea wind:** the weather's 8 m/s becomes 16 (`bevyrrowind/crates/mw_water/src/sea_state.rs:53`): 5.0 to 5.5 m with the long fetch, the height the
  owner settled. The game still has 50 km (`:22`) and the storm switches off: about 2 m. 25 m/s is near the blizzard's 26 (`:63`).
- **Light:** 35 to 20 % of the sun left under the deck, sun through gaps, land under cloud at 1 %, a darker eye
  (`bevyrrowind/base/weather/extra-presets.ron:46-53`), applied in `sf_weather_bevy/src/lib.rs:590-628`.
- **Sky:** cumulonimbus, 59 % cover, base 250 m, 2 km thick (`bevyrrowind/base/weather/clouds.ron:240-243`); lightning (`sf_weather_bevy/src/lightning.rs:339`).
- **Fog:** about 4 km, blue-grey, three quarters of it the rain's own near the player (`extra-presets.ron:46-48`, `lib.rs:700-723`). It should hide the far
  swell before the 900 m where waves end only in part. Not seen.
- **Rain on water:** rings in the normal (`water_material.wesl:990-995`).
- **Nothing in the water hears the weather's sky directly;** it gets it through light, reflections and fog. That is right. Never seen together
  with the new sea: no scene has both.

## Industry comparison (opened in this run)

- **Sea of Thieves**, [SIGGRAPH 2018 abstract](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf), section 1.1:
  Tessendorf FFT; water colour from view angle, sun and a peak mask made of the sideways push; foam at the peaks, blurred with feedback "to simulate
  the foam dispersing", blended with drawn textures. It says nothing of spray or of wind. A [PC Gamer piece](https://www.pcgamer.com/uk/sea-of-thieves-teases-its-terrifying-and-mesmerizing-storm-system)
  on its storms names tall, choppy waves and rain that turns with the wind.
- **Crest**, [waves.rst at 03cad68](https://github.com/wave-harmonic/crest/blob/03cad6837584918bfcc9c8cb54b8888b987178cc/docs/user/waves.rst): separate controls for wind speed, "Wind Turbulence" (how
  aligned waves are) and "Chop" ("crisper wave crests", but "inversions" if too high). So sharpness and spread are controls beside height there; ours tie none to wind.
- **Slopes at sea:** Cox and Munk's variance grows linearly with wind, `0.003 + 5.12e-3 U` ([Wu 1990](https://data-ww3.ifremer.fr/BIB/Wu_RS1990.pdf)); on an oil slick the waves shorter than a foot
  are almost gone ([Chapron et al. 1995](https://data-ww3.ifremer.fr/BIB/Chapron_etal_AirSeaGas1995.pdf)). That is the owner's "oily" in BG-523. Both read as search extracts, not in full.

## Proposed slices

| # | What | Switch | Proof without a screen |
|---|---|---|---|
| D0 | Scene `level-open-sea-storm`: the same level, `--weather thunderstorm`, sea wind 16, all sea switches on, wind slider and cascades on the panel. Data only | none | parses, camera reachable, weather and sea wind read back |
| D1 | Medium gets its small waves: `water.cascades` 4 (exists); correct its help text | `water.cascades` | slope variance of the drawn bands against the formula, per tier |
| D2 | The short waves hear the wind: a factor on the tail from a set wavelength down, so that the drawn slope variance follows a law of the wind; sea height held | `water.sea_wind_chop`, `.strength` | variance rises with wind on the CPU twin; total height within 2 %; calm sea unchanged; off = today's bits |
| D3 | What no wave draws goes into roughness: slope variance of the missing bands, by footprint, tier and wind | `water.wind_roughness` | near plus far variance the same at every distance and tier |
| D4 | Slice 8, foam spreads; also longer streaks along the wind | `water.whitecaps.spread`, `.streak` | sum of foam falls only by its decay; a spot grows longer downwind |
| D5 | Slice 9, spray: a birth shape for `sf_fx` that reads the whitecap map, one effect file for mist off crests, one for low streaks | `water.spray` | none under a breeze; births only above the threshold; none on dry land or under water |

Order: D0, D1, D2 with D3, D4, D5. D2 changes the fold, because the 8 to 2 m band counts in it (`sf_water/src/whitecaps.rs:22`): fit the threshold 0.71 again, or
white caps the owner passed would change. Crossing seas (more spread in wind) wait for D2's look. D3 may dull the reflections: the owner's A/B.

**Reuse:** the wave formula needs a published short-wave law; Elfouhaily et al. 1997 is the usual one and was not opened: first step of D2. Godotwind's spray is a method to
follow, no code to copy. Bevy has none of this.

## Not confirmed

- Look and cost of every slice; whether `water.cascades` 4 fits Medium's budget (one more FFT layer and one more read a pixel).
- Which of 1 to 5 the owner's eye weighs most: D0 and D1 can show that without new code.
- Rare's spray and storm settings: neither source tells them.
- The thunderstorm's fog, rain and light over the new sea: no run has had both.
