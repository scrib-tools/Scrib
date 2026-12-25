# Sun glare over silhouettes

Status: built, off in the game (`sky.sun_glare.enabled`); 2026-12-25. Crates: `sf_sky::glare` (settings, maths), `sf_sky_bevy/src/sun_glare.rs`,
`shaders/sun_glare.wesl`. Level `sun-glare`, check GLARE-1. The glow in the sky itself is `sky-lighting.md` "Night sky and drawn bodies".

## What it is for

The night pass draws the glow round the sun into sky pixels only, so a tree before the sun cuts it off like paper. In an eye or a lens the
light goes over the tree too, as far as the disk is seen. Any game with `SkyPlugin` has it; a game gives its weather's `sun_glare` (0 = none).

## Industry comparison

Opened on 2026-12-25; commits are what each default branch stood at that day. Epic's documentation and the studios' articles that were tried
are blocked from the cloud machines, so what Unreal does is not said here.

| Source | How much of the sun is seen | Light over silhouettes |
|---|---|---|
| Morrowind's look in [OpenMW `skyutil.cpp`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwrender/skyutil.cpp) (`OcclusionCallback`, `SunFlashCallback`, `SunGlareCallback`), numbers in [`openmw.cfg`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/files/openmw.cfg) | two occlusion queries on the sun's quad, seen over all pixels; follows by at most 10 a second | a flash picture round the sun without a depth test, and the whole screen tinted (222, 95, 39): 0.5 at most, falling to 0 when the sun is 30 degrees off the view's middle; times the weather's `Glare View`, times a fade from 0 at sunrise to 1 at midday |
| [Unity `LensFlareCommon.hlsl`](https://github.com/Unity-Technologies/Graphics/blob/09e812d2cbd497aa507fe67c07319cd9e384388c/Packages/com.unity.render-pipelines.core/Runtime/PostProcessing/Shaders/LensFlareCommon.hlsl) `GetOcclusion`, [`LensFlareComponentSRP.cs`](https://github.com/Unity-Technologies/Graphics/blob/09e812d2cbd497aa507fe67c07319cd9e384388c/Packages/com.unity.render-pipelines.core/Runtime/PostProcessing/LensFlareComponentSRP.cs), [`LensFlareCommonSRP.cs`](https://github.com/Unity-Technologies/Graphics/blob/09e812d2cbd497aa507fe67c07319cd9e384388c/Packages/com.unity.render-pipelines.core/Runtime/PostProcessing/LensFlareCommonSRP.cs) | 32 places (1 to 64) on a disk in the depth picture; a vote over 8 frames where the anti-aliasing shakes the depth; fog, clouds and water can count; the sun's disk goes by angle | pictures the artist places on the line through the screen's middle |
| [DarkPlaces `r_shadow.c`](https://github.com/DarkPlacesEngine/DarkPlaces/blob/6d754e4372fea51fd97689231ecd2ebcbb4c9ad7/r_shadow.c) `R_BeginCoronaQuery`, `R_DrawCorona` (Quake engine) | the same two queries, else a ray | an added round picture without a depth test, times the seen share |
| [Renzora `glare.wesl`](https://github.com/renzora/engine/blob/b16ad202f/crates/renzora_atmosphere/src/glare.wesl) (Bevy) | 7 places in the lit picture, into one pixel that settles in 0.1 s | a round profile added over everything |
| [Blender `fog_glow_kernel.cc`](https://github.com/blender/blender/blob/5087d6fa7c838975ab2b2cad161d607fe94ca187/source/blender/compositor/cached_resources/intern/fog_glow_kernel.cc) (equation 5 of Spencer and others 1995, "Physically-Based Glare Effects for Digital Images"; the paper itself was blocked) | not a sun: every bright pixel | the eye's own falloff: `0.478 * 20.91 / (d + 0.02)^3 + 0.138 * 72.37 / (d + 0.02)^2`, d in degrees, and a core 0.02 degrees wide |

What we take from it:
- **Measured on the graphics card and drawn there, as Unity does.** Queries come back a frame or more late.
- **32 places, evenly over the disk** (was 7, Renzora's number): the other three count the disk finer. With 7 a twig takes the light away in steps of 1/7.
  It is one pixel a frame, so more places cost next to nothing. No vote over 8 frames: the settling (0.1 s, near OpenMW's speed) does it.
- **The seen share is used as it is.** OpenMW never draws its flash smaller than 0.6 while more than a tenth of the sun is seen; that is a picture's look, not light.
- **Clouds, fog and water count by brightness**, not from their own opacity: the measurement reads the lit picture, so whatever dims the disk is in it.
- **The shape is a stylised one.** Against its own value at 1 degree ours is at 0.12 after 6 degrees and 0.04 after 12; the eye's is at 0.017 and 0.004. So the
  wide part is a hazy lens, not an eye. Which of them the game wants is the owner's: the page below.
- **Not taken:** lens ghosts and streaks (an artist's pictures, and a camera in the player's head); the whole-screen tint (option C on the page).

## Reuse check

- **Bevy 0.20:** nothing that knows the sun. `Bloom` spreads the disk's light over neighbours by blurring what the picture's ceiling left of it, with no
  measure of how much of the sun is seen; it stays as it is and runs after this.
- **Open projects:** Renzora's pass is Bevy, `MIT OR Apache-2.0`, and does the right thing in two small passes: ported (`THIRD_PARTY_NOTICES.md`).
  OpenMW and DarkPlaces draw through another kind of renderer; Unity's has a licence of its own. From those three only what they do is used, no code.

## Owner

- Page with three options: `docs/reviews/sheet-sun-glare-2026-12-25.html`. Answer, 2026-12-25, about 18:35, as the coordination wrote it down: "KEEP today's look; its
  strength is an option in Options (toggle, a slider from off to strong: yes). A is not taken."
- So the light over silhouettes (option A, `sky.sun_glare.enabled`) stays off and is no choice of the player's; its code and test scene stay.
- Read by the agents, owner to confirm: "today's look" is the glow in the sky as the weather gives it. Options, Graphics, Extras: "Sun glare" (on) and "Sun glare
  strength" (0 to 200 %, 100 % = today; there while the first is on).

## The player's glow

`sky.sun_glow.enabled` and `.strength` (`sf_sky::glare`; resource `SunGlow`) multiply the weather's `sun_glare` in the night pass (`night.rs` `prepare_frame`) and, where
the light over silhouettes is on, there too: off is off everywhere. The rows are `ui.setting` records of the game (`base/ui/options.ron`); another game adds the same
two records. No pass is added and none is saved: the glow is part of the night pass.

## Design

After the upscaler and before bloom. `measure`: how much of the disk is seen (the depth says sky, the brightness beside it says no cloud) and how
bright the sky above the sun is, into one pixel that settles over `settle_s`. `sun_glare`: light added by blending, so the picture is not copied. Over the
sky only the wide part, in proportion to the sky beside the sun; over all else that and the night pass's own glow: nothing is drawn twice.
No camera component and no pass while the sun is out of the picture, down, or the weather's glare is 0.

Known: none with MSAA, in a sub-viewport or orthographic. Where no sky is seen above the sun (deep in leaves) the wide part is missing. The edge between sky
and silhouette has the depth's resolution under an upscaler. A place of the disk outside the picture counts as covered, so the glare
fades as the sun leaves the picture (Unity makes that a choice). Cost not measured.

## Tests

`sf_sky --lib glare`; `sf_sky_bevy --lib glare`, and drawn on any adapter with `-- --ignored`: a dark pole beside the sun is lit, a wall hides all
of it, an edge that passes the disk takes the light away in small even steps; `mw_exterior_bevy --lib sun_glare`: the scene shows the sun;
`mw_rpg_bevy --lib the_sun_glare_options`: the two rows start at today's look and reach the tunables.
