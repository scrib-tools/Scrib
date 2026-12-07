# Decima: the look (Horizon, Death Stranding)

**Horizon Zero Dawn gets its natural light from baked irradiance volumes blended over the day, plus a baked
sky-visibility term that darkens forests even far away.** Published detail is thin and mostly from 2017-2018. Nothing
was found on GI, AO, reflections or materials in Forbidden West, Burning Shores or Death Stranding 1.

| Part | What it does | Source |
|---|---|---|
| **Sun bounce** | Irradiance volumes instead of lightmaps, baked at four times of day and blended; used by static and moving objects | [Guerrilla interview][hzd] (Horizon Zero Dawn) |
| **Other lights' bounce** | A separate static volume for lights that don't move; a voxel cache of the world (albedo, normal, translucency) is re-lit per time of day | [Guerrilla interview][hzd] |
| **Sky light** | Dynamic sky light from all directions, masked by baked sky visibility, which acts as AO in 3D | [Guerrilla interview][hzd] |
| **Reflections** | Perspective-corrected local cubemaps, global ones at infinity; outdoor cubemaps renormalised for time of day and weather | [Guerrilla interview][hzd] |
| **Sun highlight** | Karis' sphere light with one Newton step, a more natural sun reflection at low angles; "may be virtually free" | [SIGGRAPH 2017][s17], slides 5-16 |
| **Fog and air** | Analytic height fog joined to a precomputed atmosphere; tables for two weathers (sunny, dense fog), so weather needs no runtime precompute | [SIGGRAPH 2017][s17], slides 17-27 |
| **God rays** | Volumetric height fog, quality set per shadow cascade | [Guerrilla interview][hzd] |
| **Vegetation** | Depth-only pass does the alpha test, then the geometry pass uses the plain depth test | [Guerrilla interview][hzd] |
| **Grading** | An "Ambience Manager" drives 2D and 3D colour LUTs, exposure and post effects over time | [Guerrilla interview][hzd] |
| **Antialiasing** | FXAA + a 2-frame TAA, at most 1 ms with the UI composite (PS4, 1080p). SMAA cost up to 2 ms over grass | [SIGGRAPH 2017][s17], slides 29-64 |
| **Death Stranding 2** | No ray tracing in the base look: cached irradiance volumes, cascades, screen-space shadows, analytical AO, area spotlights with soft shadows | [Binary Dinosaur][ds2] (third-party review) |

## Elsewhere in the wiki

[Clouds (Nubis)](clouds-and-weather.md), [culling](gpu-driven-rendering.md), [streaming](open-world-streaming.md),
[shadows](shadows.md). The other look references: [Cyberpunk](cyberpunk-look.md), [Crimson Desert](crimson-desert.md).

Full notes and what was not found: `superfargoth/docs/research/look-cyberpunk-decima-2026-12-07.md`.

[hzd]: https://80.lv/articles/horizon-zero-dawn-interview-with-the-team
[s17]: https://www.advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf
[ds2]: https://binarydinosaur.co.uk/death-stranding-2-pc-steamdeck-ps5-ps5-pro-technical-review
