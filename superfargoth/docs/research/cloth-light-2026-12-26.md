# Light seen through cloth (BG-634), research of 2026-12-26

**Status:** research done, options page `docs/reviews/cloth-light-2026-12-26.html`, the owner picked B on 2026-12-26, with the disc of the sun only (lamps: the glow). Built: cloth.md "Lights seen through cloth".

Owner, 2026-12-26 (`level-cloth-lab`, sun low behind the cloth): "the sun disk doesn't show through the clothes at all, it should"; later "yeah but first research how to do it".

## Ours today

The light that comes through is a Lambert lobe on the back side for each light (`superfargoth/vendor/bevy_pbr/src/render/pbr_functions.wesl`, the calls with `transmissive_lighting_input`: lamps, spots, sun), each
with its own shadow lookup behind the cloth. It does not depend on where one looks, so there is no brighter place where the light stands. Share per kind: banner 0.2, sail 0.25, tent wall 0.3, flag 0.35.

## Result

Light goes through cloth in three ways (Zhu et al. 2023 has the split, offline): straight through the gaps, scattered a little by the yarns, scattered evenly. We have only the third.

1. **Through the gaps.** Share `openness`. A real gap changes no direction, so what one sees is the light's own shape. The researcher holds that a disc needs see-through cloth. It does not: the
   shader knows the sun's direction and its angular size (`sun_disk_angular_size`), so the disc is drawn on the opaque cloth where the line of sight meets it, as the sky pass draws it on the sky.
   Radiance: `openness * E / 6.80e-5 sr` for a disc of 0.533 degrees. A lamp has no size in the shader: a narrow lobe of about 4 degrees in its place.
2. **Through the yarns.** One lobe about the straight-through direction: `k/(2 pi (1 - e^(-2k))) * e^(k (dot(V,-L) - 1))`, `k = ln 2 / (1 - cos h)`, h = angle at half strength. Integral over the sphere computed: 1.0000.
   Filament (`surface_shading_model_subsurface.fs`, read) and Community Shaders' True PBR (`PBR.hlsli`, read, half strength at about 23 degrees) have the same shape, not normalised.
3. **Evenly.** Today's term, less what 1 and 2 take. The front side's diffuse loses all three.

Slant: `cos^B`, `B = max(-0.5 ln(max(t, 0.01)), 0.35)` (EnergyPlus `WindowEquivalentLayer.cc:1414`, read).

Computed for the sun at 100,000 lux, white cloth, seen head on (candela per square metre). Shares and widths are guesses: no source read gives a width for any textile.

| Cloth | openness | scattered share | width h | share in the lobe | even | lobe, peak | disc |
|---|---|---|---|---|---|---|---|
| flag, thin cotton | 0.08 | 0.25 | 25 deg | 0.5 | 3,979 | 14,718 | 1.2e8 |
| sail | 0.005 | 0.20 | 30 deg | 0.4 | 3,820 | 6,588 | 7.4e6 |
| wool banner | 0.02 | 0.10 | 35 deg | 0.3 | 2,228 | 1,831 | 2.9e7 |
| heavy canvas | 0 | 0.04 | 45 deg | 0.1 | 1,146 | 152 | none |

So even a tiny openness shows a white disc: openness 0 is the way to have none.

**Choices:** A = 2 alone (Filament's way), B = 1 + 2 (suggested), C = really see-through cloth. C shows the things behind as well, at the price of the opaque pass: sorting, and
the upscalers need a mask (FSR2 documents it; DLSS not confirmed). It can come later for gauze.

**Not covered:** no talk found on sails, flags or tents of a shipped game; Unreal's two-sided foliage formula only second-hand; no real-time work of 2020-2026 with a sharp part found.
**To look at when built:** the sun glare effect reads the depth (`sf_sky_bevy/src/shaders/sun_glare.wesl`), so cloth switches it off; a fold of two layers shadows the light; cost not measured.

# Researcher's notes: papers and measured data

## Light through thin fabric: what was read (2026-12-26)

Downloads and extracted text: scratchpad/clp/dl/. Page numbers are PDF page numbers (1 = first page).

### Recommendation (mine, not from one paper)

Keep the Lambert back lobe; take a share of its energy and add two view-dependent lobes per light.

    c    = max(dot(V, -L), 0)              V: surface to eye, L: surface to light
    mu   = abs(dot(N, L))
    vMF(c, k) = k / (2*pi*(1 - exp(-2k))) * exp(k*(c - 1))      integrates to 1 over the sphere (1/sr)
    k from half-width at half max h:  k = ln 2 / (1 - cos h)

    B(t)     = max(-0.5*ln(max(t, 0.01)), 0.35)     (Kotey fabric exponent, EnergyPlus FM_BEAM)
    T_gap    = openness * mu^B(openness)
    T_scat   = tau_dif  * mu^B(tau_total)
    T_halo   = w_halo * T_scat
    T_lambert= T_scat - T_halo

    L_through = E_light_perp * [ T_gap*vMF(c,k_core) + tint*T_halo*vMF(c,k_halo) ]      (no NoL, no 1/pi)
              + E_light_perp * mu * tint * T_lambert / pi                              (what we have now)
    front diffuse *= (1 - openness - tau_dif)

E_light_perp = illuminance on a plane facing the light, after shadow map and attenuation.
The gap term is untinted (light never touched a yarn); the two scattered terms take the yarn colour.

Why no NoL on the peak terms (own derivation): flux hitting a patch dA is E*mu*dA; if fraction T leaves with
intensity distribution p about -L, radiance = E*mu*T*p/|N.V|. At the peak V = -L, so mu/|N.V| = 1 and
L = E*T*p. Exact at the centre of a narrow lobe, approximate in the wide tail. Do not divide by NoV.
Grazing: mu^B takes the transmission to 0.

The sun's 0.53 deg disc: a delta gap term (Zhu eq. 2) cannot be shaded with an analytic light; the core lobe
must be at least a few degrees wide anyway (aliasing, eye glare). Source size can be ignored for h >= 2 deg.

Values of k and peak (vMF at c = 1, computed here):
h=2deg k=1138 peak 181 /sr; 3: 506, 80; 5: 182, 29; 8: 71, 11; 12: 32, 5.0; 20: 11.5, 1.8; 30: 5.2, 0.82; 45: 2.4, 0.38.
Lambert is 0.32 /sr. So openness 0.05 with h=3deg peaks at 4.0 /sr: 12 times an ideal Lambert sheet of T=1.

### Numbers

#### Cover factor and UV transmission (Kerr/Capjack, JAIC 39(3) 2000) - OPENED
https://cool.culturalheritage.org/jaic/articles/jaic39-03-003.html  Table 1. "% UV Transmission 280-380 nm" is UV, NOT visible.
Columns: mass g/m2, thickness mm, cover %, UV T %.
- Cotton unbleached 160, 0.46, 98, 6
- Cotton unbleached 117, 0.29, 90, 7
- Cotton bleached 106, 0.28, 93, 27
- Linen bleached 107, 0.26, 77, 19
- Rayon 140, 0.33, 92, 23
- Wool unbleached 118, 0.37, 88, 16
- Polyester 133, 0.35, 90, 12
- Nylon 125, 0.36, 86, 22
- Black cotton muslin 131, 0.36, 97, 1.7
"Fabric cover, defined as the percentage of a given fabric area covered by yarns or fibers, was determined by image analysis"
"estimated accuracy of the cover measurement was on the order of several percent". Openness = 1 - cover (my reading).
These are UV-test cloths, incl. spun-yarn plain weaves. No silk, no heavy canvas.

#### Shade fabrics, visible (Wang et al., LBNL field validation, OSTI 1880814) - OPENED
https://www.osti.gov/servlets/purl/1880814  p.3, Table 2: normal hemispherical / direct-normal / normal-diffuse
BL1 .173/.015/.158; BL3 .194/.029/.165; BL5 .227/.057/.170 (light basket); BD1 .010/.007/.003; BD3 .028/.025/.003;
BD5 .052/.048/.004 (dark); T'L1 .154/.004/.150; TL1 .061/.015/.046; TL3 .110/.048/.062 (twill). Polyester and PVC shades.
"specular transmission (over a 10 deg apex angle)" p.3.
Peak extraction (p.3): direct transmission is pulled out of the tabulated BSDF and put on "the solid angle of the sun (0.53 deg)".

#### Glare screens (Karmann et al., Building and Environment 282, 2025) - OPENED
https://infoscience.epfl.ch/server/api/core/bitstreams/9c63519b-c415-4e7b-8ab0-38cbde9430c4/content  table near p.3
tau_nn (6 deg) / tau_ndif / tau_nh / openness / cut-off H(V):
B_1.1 black .011/.019/.031/1.1%/43(58); B_4.0 black .040/.023/.069/4.0%/55(61). Other rows scrambled in extraction: check the PDF.
Says (p.10 area) the EN14500 cut-off angle (tau_dirdir = 0.005) underestimates direct transmittance for low-openness fabric.

#### Awning cloth, visible (Practical Sailor, Drew Frye, 2021-05-21) - OPENED, magazine test
https://www.practical-sailor.com/?p=456701
"Dark colors block the sun more effectively than lighter colors; 0-7% transmission vs. 18-25% for the lightest colors."
"Transmission will typically double over the life of the awning". Sunbrella (and a white polyester sailcloth sample).

#### Proposed starting values (GUESSES anchored on the above; openness/tau are tunables)
| fabric | openness | tau_dif | h_core | h_halo | w_halo | anchor |
| silk / very thin gauze | 0.15 | 0.35 | 3 | 20 | 0.6 | none (no silk transmission data found) |
| thin loose cotton, linen | 0.08 | 0.25 | 4 | 25 | 0.5 | Kerr openness 7-23 %; BL shade tau_dif .16 |
| wool banner | 0.02 | 0.10 | 6 | 35 | 0.3 | Kerr wool cover 88 % (light-duty wool); thick felted banner is lower |
| sailcloth | 0.005 | 0.20 | 5 | 30 | 0.4 | Practical Sailor white 18-25 % |
| heavy canvas | 0.0 | 0.04 | - | 45 | 0.1 | Practical Sailor dark 0-7 % |
Every h_core, h_halo, w_halo value is a guess: no source read gives an angular width for these textiles.
Note Kerr's cover understates how closed a cloth is to a straight ray at angle; Wang's direct-normal values for
shade cloth sold at 1-5 % openness are 0.4-5.7 %.

### Papers and specs

#### Zhu, Jarabo, Aliaga, Yan, Chiang, SIGGRAPH 2023 - OPENED (main + supplement)
https://sites.cs.ucsb.edu/~lingqi/publications/paper_sig23cloth.pdf  and supplementary_sig23cloth.pdf
p.4 eq.1: f = I(x) f_r,s + f_r,d + I(x) f_t,s + f_t,d + (1 - I(x)) f_delta ; I(x) = 0 in a gap, 1 otherwise.
p.4 eq.2: f_delta = delta(i + o) / <i . n_s>. "there is an extra cosine <i.n_s> in this equation. This is because
the energy of delta transmission is not related to the surface area".
p.4: f_t,s is a SpongeCake lobe, "SGGX distribution aligned to the fiber tangent t(x) and with roughness alpha_t".
Supp p.1 eq.4-6: f_t,s = k_t,s D(h) G_t / (4 (i.n_s)(o.n_s)); G_t = (1 - e^{-T(L(i)+L(o))}) / (L(i)+L(o)) * e^{T L(o)}
(as extracted; the sign conventions of the exponent should be checked visually), L = Smith Lambda, T thickness;
f_t,d = w k_t,d <-i.n_p> / (pi <-i.n_s>) + (1-w) k_t,d / pi.   n_p ply normal, n_s surface normal, w blend.
Gap share is geometric (texture ID map + visibility V(x,d) per texel fitted as an anisotropic spherical Gaussian),
so openness falls with angle through masking. Cross highlight comes from the fibre-aligned SGGX lobe: elongated
across each yarn family, not round.
Cost p.7 Table 1: offline path tracer, 1.3-2.8 min at 128-256 SPP, ~10 % over Jin 2022. p.7 LoD: not yet real time.
No energy statement for gaps beyond the indicator; "binary visibility function introduces an energy loss" (p.7).
Per-fabric k_t / alpha_t values: not found in the text read.

#### Irawan and Marschner 2012 - NOT OPENED (404/300 at cornell.edu). Zhu describes it as reflection only: unconfirmed here.

#### Sadeghi, Bisker, De Deken, Jensen 2013 - OPENED
https://cseweb.ucsd.edu/~henrik/papers/practical_microcylinder_appearance_model_for_cloth_rendering.pdf
Reflection only: f_rs = F_r cos(phi_d/2) g(gamma_s, theta_h); f_rv = F ((1-k_d) g(gamma_v, theta_h) + k_d) A,
g a unit-area Gaussian. p.9 Table II (degrees): linen gs 12, gv 24, kd .3; silk flat 5/10, twisted 18/32; polyester
satin flat 2.5/5, twisted 30/60. p.12: "we aim to investigate the transmission term" (future work).
The gamma widths are REFLECTION widths of thread scattering; the only measured hint that fibre volume scattering
is 10-60 deg wide. Using them for h_halo is an analogy.

#### Kotey/Wright model, via EnergyPlus source - OPENED (the ASHRAE paper itself was not)
https://github.com/NREL/EnergyPlus/blob/develop/src/EnergyPlus/WindowEquivalentLayer.cc (commit 37a55e095704cdb4fd862b398e85e983e35a2764) FM_BEAM (fabric), RB_BEAM (roller blind)
FM_BEAM: B = max(-0.5 ln max(TAU_BB0, .01), .35); TAU_BB = TAU_BB0 cos^B(theta)
         B = max(-0.5 ln max(TAU_BT0, .01), .35); TAU_BT = TAU_BT0 cos^B(theta); TAU_BD = TAU_BT - TAU_BB
         RHO_Y = RHO_BT0/(1-TAU_BB0); RHO_BT90 = RHO_BT0 + (1-RHO_BT0)*0.7 RHO_Y^0.7
         RHO_BD = RHO_BT0 + (RHO_BT90-RHO_BT0)(1 - cos^0.6 theta)
RB_BEAM: theta_cut = 90 - 25 cos(TAU_BB0 pi/2) deg; TAU_BB = TAU_BB0 cos^e(pi/2 theta/theta_cut),
         e = 0.6 cos^0.3(TAU_BB0 pi/2); 0 past the cut-off.
TAU_BB0 = openness. Built for window solar gain: hemispherical beam-diffuse, no angular lobe.

#### Greg Ward peak extraction: the 2021 papers - eScholarship 403, OSTI 1773962 404. Method read second-hand in Wang (above).
#### Roos model, LBNL Radiance woven-shade BSDF (Jonsson, Lee, Rubin 2008) - not opened (core.ac.uk 403).

#### Barre-Brisebois and Bouchard GDC 2011 - OPENED (slide transcript)
https://www.slideshare.net/slideshow/colin-barrebrisebois-gdc-2011-approximating-translucency-for-a-fast-cheap-and-convincing-subsurfacescattering-look-7170855/7170855
half3 vLTLight = vLight + vNormal * fLTDistortion;
half fLTDot = pow(saturate(dot(vEye, -vLTLight)), iLTPower) * fLTScale;
half3 fLT = fLightAttenuation * (fLTDot + fLTAmbient) * fLTThickness;
outColor.rgb += cDiffuseAlbedo * cLightDiffuse * fLT;
"Generates approx.13 ALU instructions". Slide figures: power 4 vs 12, distortion 0 vs 0.2. Not normalised, nothing
removed from diffuse, no grazing term. Thickness map multiplies (their fLTThickness is larger = more light).

#### Filament subsurface model - OPENED, commit e617d5e7de692885c60b940c521f4a9c4eb25e39
https://github.com/google/filament/blob/main/shaders/src/surface_shading_model_subsurface.fs
scatterVoH = saturate(dot(V, -L)); forwardScatter = exp2((scatterVoH - 1) * subsurfacePower);
backScatter = (NoL*thickness + (1-thickness))*0.5; subsurface = mix(backScatter, 1, forwardScatter)*(1-thickness);
color = subsurfaceColor * subsurface / pi.  "The BTDF itself is not physically based". Not normalised.
(exp2((c-1)p) is the vMF shape with k = p ln 2.)

#### Disney 2015 thin-surface (Burley) - OPENED
https://blog.selfshadow.com/publications/s2015-shading-course/burley/s2015_pbs_disney_bsdf_notes.pdf  p.12 sec 2.6
"diffTrans parameter transfers energy from the diffuse reflection lobe to the diffuse transmission lobe; a value of 1
makes the front and back lobes equal, and ... up to 2". "specular transmission using a microfacet distribution
equivalent to our BRDF specular lobe but reflected to the other side"; thin roughness scaled by (0.65 eta - 0.35).
"We approximate thin-surface diffuse transmission with an isotropic lobe." Grazing: not discussed there.

#### OpenPBR (thin-walled) - OPENED  https://academysoftwarefoundation.github.io/OpenPBR/  "Thin-walled mode"
f_R = 1/2 S (1-g) f+ ; f_T = 1/2 S (1+g) f-  (S subsurface_color, g subsurface_scatter_anisotropy, f+/f- albedo-1
EON diffuse lobes). E_R + E_T = S <= 1. So g only moves energy front/back; NO view-peaked diffuse part.
Translucent-base thin sheet: "reflected lobe and un-deflected refracted lobe", roughened as Kulla 2017.

#### Autodesk Standard Surface - OPENED  https://autodesk.github.io/standard-surface/
thin_walled: subsurface "degenerates to diffuse transmission"; specular_btdf roughness = specular_roughness +
transmission_extra_roughness (not physical, says the spec); no refraction.

#### glTF - OPENED, KhronosGroup/glTF commit 748284ce8a88a147e7369ac404963d561a80b44f
KHR_materials_diffuse_transmission: base = mix(diffuse_brdf, diffuse_btdf, diffuseTransmission); btdf = color/pi.
"takes away energy from the diffuse reflection BSDF"; Fresnel layer unaffected.
KHR_materials_transmission: GGX microfacet lobe "sampled along the view vector rather than the reflection", tinted by
baseColor, mix with diffuse by transmission factor; thin surface, no macroscopic refraction; blur via roughness/IOR.

### 2020-2026 real time
Searches found no real-time paper with a sharp cloth transmission part. Zhu 2023 is offline (their p.7). Not an
exhaustive survey; neural fabric (arXiv 2406.17782) was not opened. Unreal's two-sided foliage and Unity HDRP
thin transmission were not read.

# Researcher's notes: engines and games

## Light through thin cloth: how engines do it (read 2026-12-26)

Source checkouts under `scratchpad/src/`: Unity Graphics `09e812d2`, Godot `1d0a6fe9`, Filament `e617d5e7`,
doodlum/skyrim-community-shaders `dd2677fc` (2026-08-25).

### Short answer
A spot where the light stands behind the cloth needs a transmitted term that depends on view versus light
(dot(V,-L)). A back-side Lambert term (ours; Unity HDRP Fabric/Lit; Godot Backlight; Skyrim BACK_LIGHTING)
cannot make one. None of the BTDF terms shows the sun disc itself: they give a soft halo around the light direction.

### 1. Forward-scatter lobe (Filament)
filament `shaders/src/surface_shading_model_subsurface.fs:14-17` (Apache-2.0), opened.
```
float scatterVoH = saturate(dot(shading_view, -light.l));
float forwardScatter = exp2((scatterVoH - 1.0) * pixel.subsurfacePower);
float backScatter = (NoL * pixel.thickness + (1.0 - pixel.thickness)) * 0.5;
float subsurface = mix(backScatter, 1.0, forwardScatter) * (1.0 - pixel.thickness);
vec3 color = pixel.subsurfaceColor * (subsurface * Fd_Lambert());
```
- The file's comment says the BTDF is not physically based. It has `// TODO: apply occlusion to the transmitted light`;
  only the reflected part is multiplied by occlusion.
- Filament's Cloth model (`surface_shading_model_cloth.fs`) has no view-dependent transmission: wrap diffuse
  `Fd_Wrap(NoL, 0.5)` times `saturate(subsurfaceColor + NoL)`.
- The design document's Subsurface section is "[TODO]" (https://google.github.io/filament/Filament.md.html).

### 2. Community Shaders True PBR "Subsurface" (GPL-3.0 + modding exception)
`package/Shaders/Common/PBR.hlsli:174-187`, opened.
```
const float subsurfacePower = 12.234;
float forwardScatter = exp2(saturate(-VdotL) * subsurfacePower - subsurfacePower);
float backScatter = saturate(satNdotL * material.Thickness + (1.0 - material.Thickness)) * 0.5;
float subsurface = lerp(backScatter, 1, forwardScatter) * (1.0 - material.Thickness);
lightingOutput.transmission += material.SubsurfaceColor * subsurface * softLightColor * BRDF::Diffuse_Lambert() * kD;
// TREE_ANIM branch: saturate(-NdotL) * (1 - Thickness), detailedLightColor, no view term
```
- Uses `softShadow`, not `detailedShadow`, for the transmitted term.
- My arithmetic: at power 12.234 the lobe is at half strength about 23 degrees off the light: a broad halo.
- A search summary of modding.wiki says the feature suits "some fabrics (like banners)"; the wiki page was not opened.

Vanilla-style paths in the same repo:
- `Common/LightingEval.hlsli:146` BACK_LIGHTING: `softLightColor * saturate(-NdotL) * backLightColor` (no view term).
- `Lighting.hlsl:592-595` rim: `pow(1 - NdotV, k) * saturate(dot(V, -L))` (view term, grazing edges only).

"Extended Translucency" (`features/Extended Translucency/.../ExtendedTranslucency.hlsli`) is not a light term. It changes
alpha with view angle on alpha-blended materials, e.g. `alpha / min(1.0, abs(dot(view, normal)) + 0.001)`.
A search summary of its Nexus page says it was deprecated in CS 1.4.7: unconfirmed (page returned 403).

### 3. Unreal
Official page (opened): https://dev.epicgames.com/documentation/en-us/unreal-engine/shading-models-in-unreal-engine
- Two Sided Foliage: "allows light transmission through the surface"; better than Subsurface for thin surfaces like leaves.
- Cloth: a fuzz layer. No transmission mentioned. Thin Translucent: tinted glass.
- The page mentions no flags, curtains or fabric. An Epic recommendation for them: unconfirmed.

SubsurfaceBxDF, as quoted by https://diarychris.info/blog/2020/12/09/Subsurface%20Scattering%20in%20Raster%20Pipeline%20of%20UE4/ (opened):
```
float InScatter = pow(saturate(dot(L, -V)), 12) * lerp(3, .1f, Opacity);
float NormalContribution = saturate(dot(N, H) * Opacity + 1 - Opacity);
float BackScatter = GBuffer.GBufferAO * NormalContribution / (PI * 2);
Lighting.Transmission = AreaLight.FalloffColor * ( Falloff * lerp(BackScatter, 1, InScatter) ) * SubsurfaceColor;
```
- The same post: transmission is multiplied by a separate `Shadow.TransmissionShadow`, built from shadow-map thickness
  `exp(-Thickness * density)`.

TwoSidedBxDF: exact code NOT confirmed from any page I could open. Second-hand only: a third-party code comment seen in a
GitHub search result (anxiangsir/wukong-tiger-engine `src/vfx.js`) describes it as "wrapped -N.L (wrap 0.5) times a GGX
scatter lobe (alpha 0.6)"; a search summary of blogs says the same. Unreal code is under Epic's licence, not portable.

### 4. Unity HDRP (Unity Companion License: read, do not port)
- `Material/Fabric/Fabric.hlsl:425,477` and `Material/Lit/Lit.hlsl:1398,1508`:
  `flippedNdotL = ComputeWrappedDiffuseLighting(-NdotL, TRANSMISSION_WRAP_LIGHT); cbsdf.diffT = diffTerm * flippedNdotL;`
  times a baked transmittance (diffusion profile + thickness). No view term, so no spot.
- Thick mode (`Lighting/SurfaceShading.hlsl`, EvaluateTransmittance_Punctual): thickness from shadow map,
  `transmittance * exp(-dt*S/3)`; not supported for the directional light.
- Shadows, thin: `Lighting/LightLoop/HDShadow.hlsl:28,44` `normalWS *= FastSign(dot(normalWS, L));`
  ("flip the normal to correctly bias lit back-faces (used for transmission)").

### 5. Godot (MIT)
`servers/rendering/renderer_rd/shaders/scene_forward_lights_inc.glsl`
- :247 Backlight: `light_color * (1/PI - diffuse_brdf_NL) * backlight * attenuation` (no view term).
- :46-50 Transmittance: `exp(-d*d) * color * clamp(boost - NdotL, 0, 1) / PI`, d from shadow-map depth (no view term).
- :646, :891 and `forward_clustered/scene_forward_clustered.glsl:2684`: lookup position pushed by
  `-normal * transmittance_bias`.
- Docs: backlight "works well for thin objects such as plant leaves".
  https://docs.godotengine.org/en/stable/tutorials/3d/standard_material_3d.html

### 6. Frostbite / DICE 2011 (Barre-Brisebois, Bouchard)
https://colinbarrebrisebois.com/wp-content/uploads/2022/06/gdc2011-approximatingtranslucency-1.pdf (text read)
- Slides describe: ambient term, a "power attenuation ... on the view-oriented back translucency", a distortion that
  shifts the inverted light vector by the normal, thickness map, per-light scale; "13-15 ALUs".
  The text notes mention `saturate` of the eye dot `-vLTLight`.
- The HLSL itself is a slide image; not transcribed (no renderer for it here).

### 7. Games and talks
- Ghost of Tsushima, Patry SIGGRAPH 2020 slides
  (https://blog.selfshadow.com/publications/s2020-shading-course/patry/slides/index.html): only "Optional translucency"
  on Lambert diffuse; fuzz BRDF for some cloth. Nothing on banners in the part read (first 100k of 110k characters).
- Sea of Thieves SIGGRAPH 2018 (https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf):
  the text mentions sails only regarding ropes; no sail shading.
- A hobby project, not a shipped game: https://github.com/benwmax/sailing-sim/pull/261 per-cloth transmission
  (Dacron 0.34, spinnaker 0.55), strongest toward the sun.
- Horizon, Assassin's Creed, RDR2, God of War, Uncharted 4: nothing found. Unconfirmed.
- Skyrim vanilla/ENB, OpenMW: ENB and OpenMW source not read. No cloth-light mod for OpenMW turned up in one search.

### 8. Really seeing through
- Alpha blend: sorting errors, slower with overlap, absent from reflections (search summary of Godot docs).
- Alpha hash / dither: hash casts shadows (same summary); Wyman and McGuire's hashed alpha testing trades for
  noise that wants temporal AA (https://research.nvidia.com/labs/rtr/publication/wyman2017hashed, seen as search summary only).
- Upscalers: FSR2 needs a reactive mask for alpha-blended objects (value = alpha, clamp about 0.9)
  (https://gpuopen.com/manuals/fsr_sdk/techniques/super-resolution-temporal/). DLSS guidance: unconfirmed.
- Screen-space transmission with blur: three.js `transmission_pars_fragment.glsl.js` (MIT, dev `0fe7e6bb`) samples a
  transmission target at `lod = log2(width) * applyIorToRoughness(roughness, ior)`, bicubic.
- Shipped games using these for sheer cloth, and measured cost: unconfirmed.
- Would show the real disc (it is in the sky behind); that is my reasoning, not from a source.

### Blocked / not opened
- Auto mode denied ([Unauthorized Access]) a web.archive.org fetch of the CSDN and Zhihu pages that had refused direct
  access (521, 403). I did not try another route to them.
- programmersought 410; Nexus 403; three.js SubsurfaceScatteringShader.js 404 at the old path.
- GitHub search lists third-party copies of Epic's shader files; not opened.
- Not covered: CryEngine, O3DE, Babylon.js, Substrate docs.
