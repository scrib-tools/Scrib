# Storm sea

Status: slices 1 to 5 and 7 built, all off in the game. The owner passed the white caps and the waves to the horizon on 2026-12-25; the storm itself did not
pass, so slices D0 to D5 follow. Why it stayed meek: `docs/reviews/storm-sea-look-2026-12-25.md`.
Crates: `sf_water` (spectrum, whitecap law, CPU twin), `sf_water_bevy` (`whitecaps.rs`, `far_waves.rs`, `crest_light.rs`, `long_swell.rs`, `sea_join.rs`).
Levels `open-sea` (WA-47) and `swash-lab` (WA-43). Why the sea was meek: `docs/reviews/storm-sea-diagnosis-2026-12-21.md`; numbers of
each slice: `docs/ledger/water.md`. The rest of the water is `water.md`.

## What it is for

With a strong wind the open sea becomes a storm: long, high hills of water out to the horizon, white where they break, bright where the
sun stands behind a crest. In a light wind it stays calm. Any game with the sea has it; a game gives its wind and how far that wind has
blown over open water.

## Industry comparison

Code opened on 2026-12-25 at the commits in the links. Rare's talk could not be opened that day (the host is blocked from the cloud
machines); what stands here about it is from the project's own full reading of 2026-12-18 (`docs/research/foam-in-games-2026-12-18.md`)
and of 2026-11-25 (`docs/research/gameplay-2026-11-25/ships.md`, "Sea look"; talk and transcript).

| | Sea of Thieves (Rare, [SIGGRAPH 2018](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf)) | Crest ([Unity, MIT](https://github.com/wave-harmonic/crest/tree/03cad6837584918bfcc9c8cb54b8888b987178cc/crest/Assets/Crest/Crest)) | [Unity HDRP water](https://github.com/Unity-Technologies/Graphics/tree/09e812d2cbd497aa507fe67c07319cd9e384388c/Packages/com.unity.render-pipelines.high-definition/Runtime/Water) | [GodotOceanWaves](https://github.com/2Retr0/GodotOceanWaves/tree/a171446f8174348895aaafc426576c26261058b9) (MIT) | Ours |
|---|---|---|---|---|---|
| Waves | FFT after Tessendorf | FFT in octaves of wavelength, each tile twice the last (`FFTSpectrum.compute`) | three bands: swell, agitation, ripples | FFT cascades | FFT, four cascades |
| How high a wind can make them | not in our notes | the wind term of Pierson-Moskowitz, a grown sea; then everything times 1.5 (`spiceyMultiplier`) | amplitudes by table; the swell's tile is 250 to 5000 m (`WaterSystemDef.cs`) | JONSWAP with depth, 550 km of open water by default | JONSWAP, stops at the grown sea's 0.21 U²/g; longest tile 512 m |
| Far away | not in our notes | a wavelength is drawn only into the rings that can carry it, the longest fade over the last two (`LodDataMgrAnimWaves.cs` `FilterWavelength`) | each band fades out by distance (`SampleWaterSurface.hlsl` `DistanceFade`) | all fade from 150 m on (`water.gdshader`) | mips by vertex spacing, to 900 m |
| Where foam is made | at the peaks, from the sideways push; round things in the water | fold of the summed waves; water shallower than a set depth (`UpdateFoam.compute`) | fold, surface and deep foam apart (`SampleWaterSurface.hlsl`) | fold per cascade under 0.5 (`fft_unpack.glsl`) | fold of the summed waves, threshold fitted to measured whitecap cover |
| How foam lives | blurred again and again with feedback, so it spreads and gets a soft edge; drawn textures over it; amount, spread and texture differ in calm, normal and storm | carried by the current, fades by a rate | the artist's mask, erosion by time (`FoamUtilities.hlsl`) | grows by a rate, decays by `exp` | decays by `exp` in 2.5 s; no spread |
| Light in a crest | strong scattering on the sides of the waves; no screen-space reflection | light added where one looks toward the sun, `pow(dot, 5) * 1.7`, times how pinched the water is, less when looking down (`OceanEmission.hlsl`) | by wave height, sideways push and how thin the tip is (`WaterUtilities.hlsl` `EvaluateScatteringColor`, `EvaluateTipThickness`) | by wave height, looking toward the sun, `pow(dot, 4)`, on the side turned from it; a greener colour (`water.gdshader`) | 40 % more body colour by height, full at 1 m; knows no sun |
| Shallow water before the beach | not in our notes | waves fade once the depth is under half their length (`AnimWavesSpectrum.shader`) | not looked at | the spectrum's own depth term | each wave is capped where it breaks and trails foam; the simulated beach takes over by power |
| Spray off the crests | bow waves by the ship | none in what was read | none in what was read | particles where the foam is thick (`sea_spray_particle.gdshader`) | none at sea; the shore has its own |

What follows for ours:
- **Kept:** the summed fold, the threshold by whitecap cover, the grown-sea limit, waves out to the clipmap's end, breaking by depth before the
  beach. None of the open ones does the last two better.
- **To correct, first: the light in a crest.** `body *= 1.0 + 0.4 * saturate(height)` (`water_material.wesl`) is full at 1 m, so in a sea
  of 9 m nearly every upper half is equally bright, and it is the same with the sun behind the eye. Crest and the Godot sea both take the
  sun's direction; it is also what Rare's look rests on. Slice 7.
- **To correct, with the owner's answer: foam that spreads.** Ours fades where it lies; Rare's spreads and softens. Slice 8.
- **To look at:** whether 512 m repeats visibly (HDRP lets the swell's tile grow to 5000 m).
- **Not taken:** Crest's 1.5. If the owner wants seas higher than their wind it is a number a player's eye can judge, not a hidden factor.

## Reuse check

- **Bevy 0.20** has no sea. Our FFT began as bevy-aqua's (`water.md` "Reuse decision").
- **Crest and GodotOceanWaves** are MIT; both draw through another engine's material system, so a formula can be ported (source and commit in the module, a
  line in `THIRD_PARTY_NOTICES.md`), not a module. For slice 7 Crest's is the one to port: it uses the fold, which we already have per pixel.
- **HDRP** has Unity's own licence: only what it does is used, no code.

## Owner

- 2026-12-18, at the beach with the sea's wind from 12 to 30 m/s (BG-325): "it doesn't add foam or spray at the top of the waves; it also never
  reaches a big stormy sea level, ever". Go for the six slices on 2026-12-21. The owner's reference is Sea of Thieves.
- 2026-12-25, 15:19, on the page `docs/reviews/sheet-storm-sea-2026-12-25.html`: "yes to all recommended" = look B (lit crests, soft foam that spreads), a
  thunderstorm's waves about 5 m out at sea (at the beach they break and stay small), spray off the crests after the foam.
- 2026-12-25, evening, after looking at `level-open-sea` (WA-47, Medium): white caps and waves to the horizon passed. The storm at wind 25 did not: "even more extreme
  with more choppy when windy, more micro details, and some spray in the storms. You can look at godotwind's implementation, which was okay. Dramatic look during
  storm isn't yet there."
- 2026-12-25, 23:25, on a page with options, all as recommended: **1B** the short waves are rougher than real in a storm and calm in a breeze, the big waves keep
  their height; **2B** mist off the crests and long low streaks along the wind; **3A** our own thunderstorm sky with one gap of sun.
- Off in the game until the look and its cost are passed (the rule of 2026-12-21).

## Slices

| # | What | Switch | State |
|---|---|---|---|
| 1 | White crests where the summed waves fold | `water.whitecaps` | built, WA-47 waits |
| 2 | Foam goes on past the shore's square in the Swash look | none | built |
| 3 | Waves stand out to 900 m | `water.sea_far_waves` | built, not seen |
| 4 | Room for a storm's long waves, no sea higher than its wind can hold | `water.sea_long_swell` | built, not seen |
| 5 | The sea keeps its height round the simulated beach and breaks white before it | `water.sea_even_join`, `water.sea_outer_surf` | built, not seen |
| 6 | The test of BG-351 | none | done |
| 7 | Light through the crests: added to the body's colour where the eye looks toward the sun, by how pinched the crest is and by its height against the sea's own height (not metres), in the sun's colour and shadow, tinted by the water's own scattering. Replaces the 40 % by height; its strength is a tunable. As built: the fold is the pixel's own (its summed slopes, without the cross term), so it needs no whitecap pass; a crest is full at half the significant height and at the pinch where it would turn white | `water.crest_light`, `.strength`, `.falloff` | built, not seen |
| D0 | The storm's scene `level-open-sea-storm`: the open sea under the thunderstorm's own sky, sea wind 16 m/s, every switch of this page on; the panel has the wind, the wave tiles, and the storm's cover, cloud speed and darkness to set the gap of sun | none | built |
| D1 | Medium draws the 2 m to 0.25 m waves too | `water.cascades` 4 | next |
| D2 | The short waves hear the wind: a factor on the tail of the spectrum from a set wavelength down; the height of the sea is held | `water.sea_wind_chop`, `.strength` | after D1 |
| D3 | What no wave draws goes into roughness, by footprint, tier and wind | `water.wind_roughness` | with D2 |
| D4 | (was 8) Whitecap foam spreads and softens while it fades, and is drawn out along the wind | `water.whitecaps.spread`, `.streak` | after D3 |
| D5 | (was 9) Spray: mist off breaking crests and long low streaks along the wind, as `sf_fx` particles born where the whitecap map is thick | `water.spray` | after D4 |

Slice 7's proof without a screen: the same crest is brighter against the sun than with it, equal at night and in shadow, flat water unchanged, and with
the switch off every pixel is today's.

## Tests

`sf_water` `whitecaps`, `spectrum`; `sf_water_bevy` `far_waves_gpu_tests`, `whitecaps_gpu_tests`, `local_swell_gpu_tests`, `crest_light_gpu_tests`, `long_swell`;
`sf_shore_bevy` `sea_drive_tests`; `mw_exterior_bevy` `open_sea_tests`, `open_sea_storm_tests`.
