# Clouds in the sky's light and reflections

`sky.clouds.env.enabled`, off. Code `superfargoth/crates/sf_atmos_bevy/src/env_clouds.rs`; scene `level-env-clouds`, check ENV-CLOUDS-1.
Built on 2026-12-25 before this spec, from one engine only; the research below was done afterwards and changed it (see "Design", the flat light).

## Goal
Water, wet ground and metal mirror the clouds that are overhead, and the land under a closed sky is lit by that sky, not by a clear one.

## Industry comparison
Code opened on 2026-12-25 (public repositories, at these commits). Epic's, EA's and Unity's documentation hosts were blocked in that run: what
only they say is not used here.

- **Unity HDRP** (Unity-Technologies/Graphics @ 09e812d, `Packages/com.unity.render-pipelines.high-definition/Runtime`)
  - The clouds are marched per cube face and blended over the sky's cube, which is filtered after that:
    `HDRenderPipeline.VolumetricCloudsSky.cs:274`, `SkyManager.cs:904-906`.
  - Traced at a quarter of the cube's side, then scaled up (`HDRenderPipeline.VolumetricCloudsSky.cs:78-80`); the cube is 256 by default
    (`GlobalLightLoopSettings.cs:198`), so 64 pixels a face. No history between frames.
  - The light of the sky on surfaces is computed from that same cube, clouds included; no flat light stands beside it there
    (`SkyManager.cs:1218-1223`). The clouds themselves are lit by the sky *without* them (`HDRenderPipeline.VolumetricCloudsLighting.cs:39-41`).
- **Wicked Engine** (turanszkij/wickedengine @ 810308b, `WickedEngine`)
  - One map of the upper half of the sky, 256 x 256 (`wiScene.h:85`), a quarter of its pixels each frame, blended into the old picture by 5 to 10 %
    (`shaders/volumetricCloud_renderCS.hlsl:754-815`); the first frame fills all of it. The sky drawn for probes takes the clouds from it
    (`shaders/skyHF.hlsli:148-153`), as do lens flares. Air and height fog in front of the clouds are in it.
- **Godot** (godotengine/godot @ 1d0a6fe): no volumetric clouds, but the same cost problem. Its incremental sky filters one roughness level a frame
  (`servers/rendering/renderer_rd/environment/sky.cpp:1402-1409`); its realtime sky does all in one frame at a small fixed size (`sky.cpp:618`).
- **Renzora** (renzora/engine @ b16ad202f, read on 2026-12-24): `renzora_clouds/src/probe.rs`, a cube with the deck marched over it, refreshed in parts.

| | HDRP | Wicked | Ours |
|---|---|---|---|
| Resolution | 64 a face | 256² for half the sky | 64 a face |
| Spread over frames | no, the whole sky on a timer or a change | a quarter a frame | a face a frame, all six first |
| Clouds light surfaces | from the map only | from the map | **was: map and a flat light; now the map only** |
| Blended over time | no | yes | no: the clouds move slowly, a jump in time needs up to 14 frames |
| Fog before the clouds | not looked at | yes | air yes, height fog no |

## Reuse check
Bevy 0.20 fills the environment cube from the sky-view table, which knows no clouds, and has no volumetric clouds. HDRP is under Unity's own licence:
read, nothing ported. Wicked (MIT) has its own march and noise; ours (`cloud_trace.wesl` `march_low`) already draws the visible clouds, and the
reflected ones have to be the same clouds, so that march is used again. No crate does this for Bevy's atmosphere.

## Owner
2026-12-25, on the list of ideas from the Renzora engine, of which this was the first: "all the good ideas from renzora should be included yes".
How bright the land is under a closed sky is a question nobody had asked: `docs/reviews/sheet-overcast-light-2026-12-25.html`, no answer yet.

## Design
1. The low clouds are marched into a kept cube layer (light, and how much sky is left), one face a frame; `sky.clouds.env.size` 64 as HDRP,
   `.steps` 24 (guess).
2. The layer is blended over Bevy's cube right before that is filtered (`EnvMapRefresh`, every 8th frame).
3. **The flat light** (`sky.cloud.ambient_nits`, exposure-tonemap.md) stood in for the deck. Once a camera's cube holds the clouds, its surfaces keep only
   `sky.clouds.env.flat_share` of it (0, as HDRP). The night floor stays. The sky says how much of the ambient
   is the deck's (`sf_render_order_bevy::DeckShare`). It is taken off in the render world: fog, the water's
   inside, spray and particles have no sky map and keep all of it.

Not in it: cirrus, distant rain, height fog. Raster only: Solari reads the cube before the clouds are in.

## Measured
2026-12-25, llvmpipe, `the_deck_light_by_sun_height_and_once_on_surfaces`: full cover, midsummer, no haze, the framework's sky without a game's weather. Light from
above, nits. "Before" is the clear map plus the flat light (switch off); 0, 0.5 and 1 are the switch on with that `flat_share`.

| Sun | Clear map | Marched deck | Flat light | Before | 0 | 0.5 | 1 |
|---|---|---|---|---|---|---|---|
| 6.5 deg | 424 | 175 | 134 | 558 | 175 | 242 | 309 |
| 16.3 deg | 742 | 494 | 710 | 1452 | 494 | 849 | 1204 |
| 26.7 deg | 947 | 841 | 1443 | 2390 | 841 | 1562 | 2284 |
| 47.7 deg | 1194 | 1457 | 2813 | 4007 | 1457 | 2864 | 4270 |
| 68.4 deg | 1313 | 1927 | 3735 | 5048 | 1927 | 3794 | 5662 |

With 0 the light from above is 1.4 stops lower than before at a high sun and 1.7 at 6.5 degrees. The flat light was sized so that no weather is darker by day
than the night (owner 2026-11-26, exposure-tonemap.md). **Not checked with 0:** that rule in the game's dark weathers at a low sun.

## Checks
- `the_deck_lights_surfaces_once` (plain test). On a graphics card or llvmpipe, `--ignored`: `an_overcast_sky_is_in_the_light_of_the_sky`,
  `the_deck_light_by_sun_height_and_once_on_surfaces`.
- Not measured: milliseconds. Not seen by anybody: the picture.
