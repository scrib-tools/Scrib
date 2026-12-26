# Characters and materials against the published methods (2026-12-26)

Research only: nothing was run, nothing was seen on screen. "Opened" means the document was downloaded and the cited part read. Paths are
under `superfargoth/`, branch `trial/ui2` (skin, cloth and human crates and specs do not differ on `origin/claude/after`). Costs are the
authors' hardware, not ours. No patent search was made.

## Ranked changes (most visible for least cost)

1. **Light through ears and back-lit hair is probably shadowed away.** Fix or confirm (§1, §3).
2. **Eyelid shading and reflection occlusion on eyes** (§2).
3. **Geometric specular anti-aliasing**, all materials (§6).
4. **Softer normal for skin's diffuse light than for its shine** (§1).
5. **Sheen for cloth** (§5).
6. **Hair under sky light, and hair self-shadow term** (§3).
7. **Stretch and compression wrinkles from mesh tension**, once faces move (§4).
8. **Parallax: distance fade, then self-shadow** (§6).

## 1. Skin

- **We do:** Penner's table by N·L and curvature, six Gaussians (`crates/sf_skin_bevy/src/profile.rs:9,29`), two GGX lobes and a
  constant-thickness transmission (`shaders/body_light.wesl:36-72`), curvature from `fwidth`, noise pores on the normal
  (`shaders/body.wesl:74-87`). Direct lights only, no screen blur.
- **Published:**
  - Penner, "Pre-Integrated Skin Shading", SIGGRAPH 2011 Advances ([pptx](https://advances.realtimerendering.com/s2011/Penner%20-%20Pre-Integrated%20Skin%20Rendering%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx)): three
    problems, each pre-integrated: curvature, small bumps (diffuse lit with per-channel blurred normals, "bent normals"), shadow penumbrae.
  - Jimenez et al., "Separable Subsurface Scattering" ([pdf](https://www.iryoku.com/separable-sss/downloads/Separable-Subsurface-Scattering.pdf)): screen pass, under 0.5 ms; 0.489/0.348/0.304 ms at 1080p on HD 7970.
  - Golubev (Unity), "Efficient Screen-Space Subsurface Scattering Using Burley's Normalized Diffusion", SIGGRAPH 2018 ([pdf](https://advances.realtimerendering.com/s2018/Efficient%20screen%20space%20subsurface%20scattering%20Siggraph%202018.pdf)): shipped in HDRP; 1.16 ms for its test scene, PS4 capped at 21 samples.
  - Jimenez, transmission from the shadow map, position shrunk inwards along the normal ([pdf](https://www.iryoku.com/translucency/downloads/Real-Time-Realistic-Skin-Translucency.pdf); 2012 talk [pptx](https://advances.realtimerendering.com/s2012/activision/Jimenez-Separable_Subsurface_Scattering_and_Eye_Rendering(Siggraph2012).pptx)).
- **Difference:** *simplified*. We have Penner's curvature part only.
  - Bumps: `body.wesl:87` writes the pores into `pbr.N`, and the same N looks up the diffuse table (`body_light.wesl:50`). Pores are
    lit as hard in diffuse as in shine, which Penner's part 2 removes.
  - Shadows: not pre-integrated; the shadow edge stays hard and grey (the spec's "Limits" says the light beyond it is cut).
  - Transmission (**from code reading, not run**): `body_through` is inside `color_times_NdotL` (`body_light.wesl:52`), which
    `vendor/bevy_pbr/src/render/pbr_functions.wesl` multiplies by a shadow fetched with the front-face normal (point lights about line
    557, sun likewise). A back-lit point shadows itself, so ears likely stay dark under shadowed lights. Bevy's own transmitted lobe
    avoids this with a moved position and `-N` (`TransmittedShadowReceiver`, used by our cloth). Thickness is also one number per look, so
    with shadows off the whole body would pass as much light as an ear.
- **Player notices:** no red ears against the sun; skin grainy and dry up close; hard terminator on faces in sun.
- **Cost:** transmission fix: one extra shadow fetch on skin pixels, unknown ms. Diffuse normal: none (a lerp between geometric and bumped normal). A screen blur: about 0.5-1.2 ms on old hardware (above).
- **Verdict:** **small change** (transmission: test in `level-looks` first; diffuse normal). Keep the table over a screen blur: no target, no
  pass, no halo, and faces are few pixels in third person. Burley's profile is a better fit than Gaussians (Golubev) but matters mostly to the blur.

## 2. Eyes

- **We do:** one `refract` at the cornea to a parabolic-depth iris, limbus blend and dark ring, procedural fibres, iris normal tilted
  away from the offset to fake the caustic (`body.wesl:92-113`), soft white / bowl iris (`body_light.wesl:56-61`), one smooth wet shine.
- **Published:** Jimenez et al., "Separable SSS and Photorealistic Eyes Rendering", SIGGRAPH 2012 Advances (pptx above), eye half:
  reflections with wetness normals and roughness, **reflection occlusion** (a baked map so lids cover the environment reflection), view
  refraction (parallax hack or exact), light refraction (irradiance on the iris pre-computed by photon mapping into a 3D table),
  **coloured eye ambient occlusion** with coordinates fixed as the eye turns, iris normal map, limbal ring from limbus width, redness.
  Shown in Activision's Digital Ira ([course pdf](https://vgl.ict.usc.edu/Publications/2014/Digital%20Ira%20and%20Beyond%20Creating%20Photoreal%20Real-Time%20Digital%20Characters.pdf), skimmed).
- **Difference:** view refraction: **same** idea. Caustic: simplified to a tilt. **Missing:** lid occlusion (ambient and reflection), tear
  line, wetness variation.
- **Player notices:** eyes that glow in the shade and mirror the sky under a brow ("doll eyes"). The caustic table is a close-up detail.
- **Cost:** a lid darkening term by position in the eye: a few instructions. A mesh tear line: one small draw per head. Unknown ms.
- **Verdict:** **small change**: occlusion first (needs the eye's direction relative to the lids, from the mesh or a per-head mask).
  Keep the rest. No newer shipped eye method was found in this run (one search; not exhaustive).

## 3. Hair

- **We do:** mesh or card surfaces with a UV-derived strand direction. High: Karis' fit of Marschner's R, TT, TRT plus a Kajiya soft term
  (`body_light.wesl:76-118`, ported from Community Shaders). Medium: Scheuermann (`:125-134`). Strand noise (`body.wesl:116-122`). No strand
  renderer, no hair shadow of its own, sky light goes through Bevy's isotropic GGX.
- **Published:**
  - Marschner et al. 2003 ([pdf](https://graphics.stanford.edu/papers/hair/hair-sg03final.pdf)); Karis, "Physically Based Hair Shading in Unreal", SIGGRAPH 2016 ([pdf](https://blog.selfshadow.com/publications/s2016-shading-course/karis/s2016_pbs_epic_hair.pdf)):
    shipped in UE4. Its scattering is admitted to be a hack: fake normal, wrapped Lambert, absorption by path length **taken from the
    shadow map**, and "I rely on shadows for the shading model"; environment light by widening roughness.
  - Tafuri, strand hair in Frostbite, SIGGRAPH 2019 ([pptx](https://advances.realtimerendering.com/s2019/hair_presentation_final.pptx), slide 35): PS4 900p, short hair (15k strands) 1.9 ms render + 0.4 ms
    physics, long hair 4.5 + 4.7 ms. Multiple scattering by LUTs.
  - MachineGames, "Strand-Based Hair in Indiana Jones and the Great Circle", SIGGRAPH 2025 ([pdf](https://www.advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20(Post-Conference).pdf), slides 5-12): shipped, strands for
    all grooms, no card fallback; simulation to composite 2.39 ms Series S 1080p, 1.94 ms Series X 1800p (async off), software rasteriser.
- **Difference:** shading **same** in structure as Karis (constants not re-checked against the slides), **without** its shadow-driven
  scattering and its environment treatment. TT is multiplied by the same self-shadow as §1, so the back-lit rim is probably lost (not run).
  Geometry: cards/meshes against strands.
- **Player notices:** no glowing rim against the sun; flat, plastic-looking hair in overcast or shade (sky shine is isotropic).
- **Cost:** environment term: small, unknown. Strands: about 2 ms of a 16.7 ms frame for the whole system on a console (MachineGames);
  on a 4060 laptop unknown, plus a large engine part (compute raster, strand assets we do not have).
- **Verdict:** shading **small change** (transmitted shadow; anisotropic or roughened sky term). Geometry **keep cards**; strands is its own
  project and needs groomed assets first. Chiang et al. 2016 ([pdf](https://media.disneyanimation.com/uploads/production/publication_asset/152/asset/eurographics2016Fur_Smaller.pdf)) and d'Eon 2011 are path-tracing models: downloaded, not relied on.

## 4. Faces and bodies from a parametric model

- **We do:** GNM body model: shape as a linear sum (`crates/sf_human/src/evaluate.rs`), a few live expressions as morph targets
  (`crates/sf_human/src/figure.rs:38`, `crates/sf_human_bevy/src/lib.rs:469`). Old heads: MAP fit with a Gaussian prior, linear steps
  (`crates/sf_human/src/faces/solve.rs:69`, `fitted.rs:43`), colours by region. Sliders: linear regression measures → numbers
  (spec `human-measures.md` "How"). No wrinkles, no visemes, no lip sync (grep of `crates/` and specs).
- **Published (both formerly "blocked", now opened):**
  - Blanz, Vetter 1999 ([pdf](https://cseweb.ucsd.edu/~ravir/6998/papers/p187-blanz.pdf)): PCA of shape **and texture** from 200 laser-scanned heads, fitted to a photo by analysis-by-synthesis
    with pose and lighting as unknowns, under a probability prior.
  - Allen, Curless, Popović 2003 ([pdf](https://grail.cs.washington.edu/projects/digital-human/pub/allen03space-submit.pdf)): template registration (data + smoothness + marker terms) over 250 scans, PCA, and linear
    maps from attributes (height, weight) to shape.
- **Difference:** fit: **same** core (prior-regularised least squares), without texture statistics or a lighting solve; painted marks are
  lost by design. Sliders: **same** idea as Allen's attribute regression, plus holding and range limits. Registration of scans is already
  done by GNM, so Allen's main part is not ours to build. Nothing to replace.
- **Wrinkles:** Jimenez et al., "Practical and Realistic Facial Wrinkles Animation" ([pdf](https://graphics.unizar.es/papers/JimenezWrinkles_low.pdf)): wrinkle maps blended by region per blend shape,
  0.09-0.31 ms on 2008-era GPUs; needs artist maps per head. Weiss et al., Eurographics 2024 short ([pdf](https://studios.disneyresearch.com/app/uploads/2024/04/Fast-Dynamic-Facial-Wrinkles-Paper.pdf)): wrinkles wider when
  stretched, deeper when compressed, with a shader version blending pre-computed maps binned by stretch direction. Offline baseline
  costs seconds; the shader version has no ms in the parts read. **Ours should be tension-driven** (no artist per head): a later row.
- **Talking:** NVIDIA Audio2Face-3D ([arXiv 2508.16401](https://arxiv.org/pdf/2508.16401)): audio to blendshape weights; blendshape solve 0.3 ms, network FPS measured on an
  RTX 4090, v3.0 uses 1.4 GB of GPU memory. Too heavy for in-frame use; offline per voice line at bake would fit. Code and model licence:
  **unconfirmed** (LICENSE fetch returned 404). Needs mouth shapes on our model first (GNM expressions → named visemes).
- **Player notices:** mouths that do not move when people talk is far the biggest of these.
- **Verdict:** **keep** shape, fit and sliders. Talking faces: open design, separate research pass. Wrinkles: later.

## 5. Cloth

- **We do:** shading is Bevy `StandardMaterial` with diffuse transmission, two-sided (`crates/sf_cloth_bevy/src/material.rs:77-86`).
  Simulation: far bend in the vertex shader; near XPBD, 240 substeps/s, one pass each, long-range attachments, ≤256 points
  (`crates/sf_cloth/src/sim.rs`, spec "As built (slice 5)").
- **Published:**
  - Macklin et al., "Small Steps in Physics Simulation" 2019 ([pdf](https://mmacklin.com/smallsteps.pdf), abstract): n substeps with 1 iteration beat 1 step with n iterations.
  - Chen et al., "Vertex Block Descent" 2024 ([pdf](https://graphics.cs.utah.edu/research/projects/vbd/vbd-siggraph2024.pdf)) and Giles et al., "Augmented VBD" 2025 ([pdf](https://graphics.cs.utah.edu/research/projects/avbd/Augmented_VBD-SIGGRAPH25.pdf)): GPU parallel,
    unconditionally stable, for high stiffness ratios and very large scenes (110k blocks, 3.5 ms solve on RTX 4090). No shipped game
    cited in the parts read.
  - Estevez, Kulla, "Production Friendly Microfacet Sheen BRDF" 2017 ("Charlie", [pdf](https://blog.selfshadow.com/publications/s2017-shading-course/imageworks/s2017_pbs_imageworks_sheen.pdf)): sheen distribution, albedo-scaling layering.
    Zeltner, Burley, Chiang 2022 ([pdf](https://tizianzeltner.com/projects/Zeltner2022Practical/sheen.pdf)): multiple-scattering sheen as one LTC lobe from a 32×32 table; used in Disney production.
- **Difference:** simulation **same** as small steps. Shading: **no sheen at all** (no hit for sheen in our cloth or in Bevy's lighting).
- **Player notices:** banners, capes and clothes look like plastic or paper at grazing angles: no velvet or wool rim.
- **Cost:** one analytic lobe plus a small table on materials that ask; unknown ms.
- **Verdict:** simulation **keep** (VBD solves problems 256 points do not have). Shading **small change**: a per-material sheen (LTC
  version preferred), in the cloth material and for garments through the same hook as skin (`pbr_lighting.wesl:779`).

## 6. General material model

- **We do (Bevy, vendored):** GGX with Filament-style multi-scatter compensation on direct light
  (`vendor/bevy_pbr/src/render/pbr_lighting.wesl:335`), Fdez-Agüera compensation on environment light
  (`light_probe/environment_map.wesl:321`), clear coat, anisotropy. No specular anti-aliasing outside water (no derivative term in
  `pbr_functions.wesl:415-416`; spec `textures.md` §3 lists Toksvig as later). POM: occlusion/relief at mip 0, no fade, no self-shadow (`textures.md` §7.4).
- **Published:**
  - Energy: Fdez-Agüera, JCGT 2019 ([pdf](https://jcgt.org/published/0008/01/03/paper.pdf)); Turquin 2019 ([pdf](https://blog.selfshadow.com/publications/turquin/ms_comp_final.pdf)). OpenPBR ([pdf](https://jcgt.org/published/0014/01/01/paper.pdf)) is an authoring-model superset.
  - Aliasing: Tokuyoshi, Kaplanyan, I3D 2019 ([pdf](https://www.jp.square-enix.com/tech/library/pdf/ImprovedGeometricSpecularAA.pdf)) and JCGT 2021 ([pdf](https://www.jcgt.org/published/0010/02/02/paper.pdf), listing with `SIGMA2 = 0.159`,
    `KAPPA = 0.18`): widen roughness by the normal's screen derivative. Table 2 (2019): the normal-based form, Sponza forward at 8K,
    1.80 → 1.88 ms on RX Vega 56.
  - Parallax: Tatarchuk, SIGGRAPH 2006 ([pdf](https://advances.realtimerendering.com/s2006/Tatarchuk-POM.pdf)): POM with soft self-shadows.
- **Difference:** energy: **same** as the published methods (**already state of the art**). Specular AA: **missing**. Parallax: simplified.
- **Player notices:** sparkle and crawl on wet stone, metal, armour and pores, which DLSS does not fully remove; flat, shimmering distant relief.
- **Cost:** specular AA: a few instructions, under 0.1 ms by the 8K figure above. Parallax self-shadow: a second march, unknown.
- **Verdict:** energy **keep**. Specular AA **small change** (vendored `bevy_pbr` patch: geometric normal form; candidate upstream PR),
  and bake normal variance into roughness mips at cook (Toksvig; its paper NOT OPENED). Parallax: the fade is already audit row 36;
  self-shadow **needs a measurement**. Moss adds no BRDF question beyond these.

## Blocked: open in Chrome

- https://graphics.pixar.com/library/ApproxBSSRDF/paper.pdf (Burley, normalized diffusion; served an HTML page. Its method is taken here from Golubev's talk only)
- (opened later the same day: Jimenez GDC 2013, see "Addendum")
- https://www.cemyuksel.com/research/hairmeshes/ (hair meshes; the direct PDF link was wrong; the arXiv copy was downloaded, not read)
- NOT OPENED, wanted: Toksvig "Mipmapping Normal Maps"; Oat "Animated Wrinkle Maps" (SIGGRAPH 2007); JALI (lip sync, SIGGRAPH 2016);
  https://github.com/NVIDIA/Audio2Face-3D (licence)

## Open

- Are §1 and §3 transmission really dark? One look at `level-looks` with the lamp behind the ear, shadows on and off.
- Lid occlusion needs to know where the lids are on a skinned head: a mask in the model, or the eye joint?

## Addendum: Jimenez, "Next-Generation Character Rendering" (Activision, GDC 2013), slides and notes read

[pptx, 339 MB](https://www.iryoku.com/downloads/Next-Generation-Character-Rendering-v6.pptx). It gives §2's "occlusion first" its recipe:
- Slides 93-100: with physically based sky light, occlusion is "crucial" for eyes and skin. Screen-space occlusion alone was not enough; they
  add baked occlusion per vertex and take the smaller of the two (slide 101: baked for what is long-range and still, screen-space for moving lids).
- Slides 102-108: shine is hidden by occlusion raised to a power (8 shown), and only at grazing angles: `lerp(pow(ao, 8), 1, saturate(-0.3 + NdotV^2))`.
- Slide 115: coloured occlusion without a second pass: `pow(ao, 1 - strength)`, strength (0.4, 0.15, 0.13) for their head; "important for the eyes".
- Slides 118-121: variable-penumbra shadows are "a key ingredient" for a face's shadow on itself.
- Slides 60-67: fine bumps must turn into roughness with distance, else faces look sweaty from afar (same point as §6, specular anti-aliasing).

Ours: Bevy derives a specular occlusion from its screen-space term in the forward path too
(`vendor/bevy_pbr/src/render/pbr_fragment.wesl:544`). Neither the per-channel power nor a baked term for heads exists. **Small change**: slide 115's power on skin and eyes is one line.
