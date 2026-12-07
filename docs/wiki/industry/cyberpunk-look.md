# Cyberpunk 2077: the look, without ray tracing

**What CD Projekt has published points to many cheap analytical area lights, layered materials with high texel density
and soft probe GI.** Cyberpunk and Decima are the look the owner wants to reach (2026-12-07). Studio sources are marked
**CDPR**; "capture" means the third-party captures in [the frame, pass by pass](cyberpunk-frame.md).

| Part | What it does | Published cost | Source |
|---|---|---|---|
| **Area lights** | Analytical capsule and spot-capsule lights (neon, ads, tubes), in very high numbers. Rectangular LTC lights rejected: unstable at grazing angles, expensive | About 60 area lights: about 2 ms of deferred lighting, Xbox One X, 2488x1400. A capsule costs about 30 % more than a point light | [CDPR, SIGGRAPH 2021][area] |
| **Sky light indoors and in alleys** | "Portal" lights: a local light takes the sky's colour and energy, so one large capsule lights an alley or a window | not given | [CDPR][area] |
| **GI** | "GI Probes": only lights near the camera, fixed grid set by hand per place (1.5 to 4 m), indirect diffuse only. Ultra and Psycho add a finer sun bounce | not given | [CDPR, NVIDIA interview][gi] |
| **Unshadowed lights** | Only a few lights on screen cast shadows; the others leak through walls and characters | - | [CDPR][gi] |
| **Contact shadows** | Moved from the lighting shader to the shadow mask pass, to save registers | not given | [CDPR][area] |
| **Materials** | Nearly everything, terrain included, blends shared tiling materials with sparse masks; "microblends" (height mask + normal) detail the transitions; variants are tints and overrides. Compute flattens the visible layers into a runtime texture | not given | [CDPR, Substance][mat] |
| **Particles** | Lit in compute into a texture, then sampled | About 0.5 ms, PS4, 1024x1024 | [CDPR, SIGGRAPH 2021][transp] |
| **Glass and distortion** | Dual-source blending for tint, deferred distortion buffer, flat-slab refraction | Under 1 ms + 0.3 ms, Xbox One X, 2160p, heavy frame | [CDPR][transp] |
| **AO, reflections, fog** | Half-resolution AO with bent normals; full-resolution SSR over probes; fog volume with temporal reprojection | not given | capture |

## Reference runs on the owner's laptop

Built-in benchmark, game 2.5, 2560x1440, RTX 4060 Laptop, no frame generation (2026-12-07). The first run set our frame
target (`superfargoth/docs/DECISIONS.md`, 2026-12-07).

| Settings | Average | Minimum |
|---|---|---|
| Custom preset, High textures, DLSS Quality, ray tracing off | 58.5 fps | 51.5 fps |
| "Ray Tracing: Low" preset (local shadows only), DLSS Auto | 63.0 fps | 54.5 fps |

The two differ in preset and DLSS mode, so they say nothing about the cost of ray-traced shadows.

## Elsewhere in the wiki

[Shadows](shadows.md), [streaming](open-world-streaming.md), [culling](gpu-driven-rendering.md),
[animation and crowds](character-animation.md), [first person](first-person.md).

## Not published

Cost per pass for GI, AO, SSR, fog or tone mapping; skin, hair and wetness shaders; the tone curve. The lighting talk
(GDC 2022, "Bringing Light to Night City") is members-only. Full notes and the sources searched:
`superfargoth/docs/research/look-cyberpunk-decima-2026-12-07.md`.

[area]: https://history.siggraph.org/wp-content/uploads/2022/06/2021-Talks-Sikachev_Area-Light-Sources-in-Cyberpunk-2077.pdf
[transp]: https://history.siggraph.org/wp-content/uploads/2022/06/2021-Talks-Sikachev_Transparency-Rendering-in-Cyberpunk-2077.pdf
[gi]: https://www.nvidia.com/en-au/geforce/news/cyberpunk-2077-ray-tracing-overdrive-mode-interview/
[mat]: https://magazine.substance3d.com/cyberpunk-2077-a-world-full-of-substance/
