# Visual checks: rendering

Open visual checks: far field, ghostfence, DLSS, render order, synthetic scenes, particles (FF, GF, DL, RO, FX). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## Far field (superfargoth `far-field.md`, "Measured on Morrowind")

Screenshots: `D:\Gamedev\Bevyrrowind\shots\farfield\` (`balmora_a*`,
`redmtn_view*`, `summit_vivec*`, `ebonheart_night*`, `handoff_forest*`).

### FF-2: Far-field levels
- Kind: game location. Run: `.\bevyrrowind scene balmora`, press F5.
- Look for: L1 green from ~400 m, L2 blue from ~2 km, L3 purple beyond; no
  untinted gap and no patch that flickers between levels while flying.
- A/B: F5 on/off.
- Status: awaiting owner (render-opt 2026-10-28: `ImpostorSet` now holds per-level `[Handle<ImpostorMaterial>; 3]` sharing GPU texture arrays plus an emissive debug boost so F5 tints L1 green, L2 blue, and L3 purple cleanly through aerial haze; check `.\bevyrrowind scene summit-vivec --far-tint`).
- Source: farfield-lod.
- Owner 2026-10-30 (Shift+F6; F5 is quicksave now): every distant asset is green up to the horizon; no blue or purple
  seen, so L2/L3 still look never selected (hard-problems.md second tier). Status: rejected.

## Ghostfence (superfargoth `weather/distant-shadows.md`, bug B)

### GF-1: Ghostfence appears complete, never late
- Kind: game location. Run: `.\bevyrrowind scene ghostfence-far` (day, plus `--hour 22` for night) and fly
  toward Ghostgate (the camera starts ~1.9 km south-west, 120 m up, facing it).
- Look for: the glowing fence field is visible as a wall from the start (L2/L1 blended proxy, no ring pop),
  stays visible while flying in, and the near NIF panel replaces it via stipple dissolve over one lead band
  at ~400 m x handoff scale with no sudden pop. Check for double brightness in the handoff band, seams at
  128 m node borders, matching brightness at night (`--hour 22`), and whether the blue light sprites now sit
  inside the field instead of floating as isolated spots.
- A/B: F5 tints L1 green / L2 blue — fence segments should now tint with L1/L2.
- Status: awaiting owner. Owner run 1 (2026-11-19): no far fence, glow objects popping in the sky, low fps. Diagnosed
  (ghostfence-diag): the far fence was erased by simplification (back-to-back panel faces) and had zero glow (emissive
  key), and the Ghostgate glow particles lost their near copy at 400 m (`FAR_PROXY` with nothing to hand off to). Fixed
  and rebaked the same day; also look for the floating glow particles staying put (no pops) while flying in and out.
  Fps: not measured; check the F3 panel against another exterior on the same build.
  Owner run 2 (2026-11-19, fixed build): the far fence shows, but much darker than the rest from afar (to tweak later
  with GF-2; likely the far copy's averaged texture for albedo and glow loses the panel's bright streaks). The objects in the
  sky are RO-18, not this check.
- History: known bug 2026-10-19 (round 2) and 2026-11-15 (owner repeated): field disappeared at distance and popped in at the ring.
- Source: weather-spec / farfield / nifpop / ghostfence-b5.

### GF-3: Far fog and haze on the Ghostfence and other blended surfaces (BG-16; render-order.md rule 1)
- Built: blended surfaces (the fence, sails, smoke, glass, blended foliage) now take the far fog and the sky's haze like the
  terrain behind them, to 32 km; before, only the near volumetric fog reached them (384 m, then a guess).
- Scene: `scene ghostfence-far` (1.9 km south-west of Ghostgate, 120 m up). Open the Features panel (Ctrl+F3) and flip
  "Far fog and haze on blended surfaces" (`sky.translucent_fog.far_media`): on = new, off = the near fog only. Try a
  hazy weather too (`--weather cloudy`, `--weather foggy`).
- Questions (yes/no): 1. with the switch on, does the fence sink into the haze like the mountain behind it? 2. flying
  toward it, is there no visible step or band in its fog (around 400 m)? 3. near smoke and glass unchanged? The fence may
  still look dark: its own glow is BG-292, next.
- Reach: headless `translucent_fog_tunables_reach_the_volume_and_the_frame` (the switch reaches the pass and the volume
  every blended material binds); `mw_world` adapter test of the `GhostfenceScript` activators (far copies exist).
  Status: passed (owner 2026-12-15: "the ghostgate seems fixed now", meaning its fog and draw order; its own glow is GF-4).

### GF-4: the Ghostfence glows blue on its own, near and far; no dots without a source (BG-292, BG-294; emitters.md E1b, E1c)
- Built: the fence is its own light (class `forcefield`), tinted blue by the class `tint` (starting guess 0.25, 0.45, 1.0, luminance
  divided out so the brightness stays), near panels and far copies alike. A light record with no model gets no distant dot (the 207
  fence lights, the coast and mushroom lights); lanterns, torches and street lights keep theirs. The scene forces the volumetric fog on.
- Scene: `scene ghostfence-far` (14:00, 1.9 km out; the far bake reruns once, run `bevyrrowind bake` first). Panel (Insert): "Emitter
  classes" classic = before, classes = now; "Forcefield" nits, floor, tint red/green/blue; "Volumetric fog" on/off. Fly in with W
  past 400 m. Night: `--hour 23`.
- Run 3 (2026-12-15): dots gone, blue near and far, no jump; failed on the fog (drawn over the fog bank, weak glow). Fixed for run 4:
  the fence takes the banks, clouds and sun shadow of the land; new slider "Fog glow" (`sky.froxels.local_light_scale`, default 1).
- Questions (yes/no): 1. in Foggy and Cloudy, does the fence disappear into the fog exactly like the land beside it, far and near?
  2. in Rain, does it too (a fence inside a distant curtain is still open, BG-293)? 3. does the fog glow read right, at which value?
- Guard: `mw_environment_bevy` `every_weather_fogs_blended_and_solid_surfaces_alike`.
- Reach: `mw_assets` `the_ghostfence_surfaces_resolve_to_the_self_lit_forcefield_class` (real NIF); `sf_lod_bevy`
  `host_emitter_terms_rewrite_the_blend_proxy_material`; `mw_devtools_bevy` `the_ghostfence_scene_forces_the_froxel_fog_on_over_a_saved_off`;
  `mw_bake` `far_lights_real_install` (counts of dots). Needs a bake (far copies and dots).
  Status: awaiting owner.

## DLSS (superfargoth `sky-lighting.md`; `.sessions/dlss.md`)

Screenshots: `D:\Gamedev\Bevyrrowind\shots\dlss\`.

### DL-2: Super Resolution at 1440p
- Kind: game location. Run: `.\bevyrrowind scene dlss-balmora-1440`
- Look for: as sharp as native (F4 to off) when still and when flying;
  frame time drops ~12 to ~9 ms.
- A/B: F4.
- Status: deferred 2026-10-19 (phase0): recheck with a solari,dlss build when the RT role is decided (Phase 1).
- Source: dlss.

### DL-3: Ray-traced Census Office with Ray Reconstruction
- Kind: game location. Run: `.\bevyrrowind scene census-rt` (raster
  baseline: `.\bevyrrowind scene census`).
- Look for: clean, stable bounce lighting without crawling noise; brightness
  close to raster.
- A/B: `.\bevyrrowind scene census-rt --off denoiser` (noisy); F4 changes the
  RR quality.
- Status: confirmed by owner 2026-10-19 (round 14, solari,dlss build): the Census Office looks nice. Feels very smooth (owner). Gaps: no characters (`--rt` still opens the single-cell viewer, which spawns no actors, and Solari 0.20 traces static BLASes only: skinned meshes need a compute skin cache). Phase 1.10.
- Source: dlss.

### DL-4: Rug-edge black bands under RT
- Kind: game location. Run: `.\bevyrrowind scene census-rt`, look at the floor where rugs end.
- Look for: black bands along rug edges, with and without the denoiser.
  Believed to be content (rug geometry), not DLSS.
- A/B: `--off denoiser`.
- Status: known bug, owner 2026-10-19 (round 14): black bands at the edges of rugs, and also a table, a bench and a chair. Cause not investigated. Suspects: objects touching or interpenetrating the floor (contact gaps fully occluded, ray-origin offset too small), double-sided or flipped faces, then bad normals. First test: same camera in raster; if the bands are RT-only, it's the RT scene, not the meshes. Phase 1.10.
- Source: dlss.

### DL-5: Interior `--rt` without Ray Reconstruction quits (wgpu validation)
- Kind: game location. Run: `view "Seyda Neen, Census and Excise Office" --rt --off denoiser` (or `--rt` with no
  DLSS plugin package, which falls back to TAA).
- Look for: the app quits at the first frame: `Device::create_bind_group 'sky_motion'`: the view depth texture has
  `COPY_SRC | RENDER_ATTACHMENT`, no `TEXTURE_BINDING`. With RR on it runs (the RR path makes depth bindable).
- Status: awaiting owner (render-opt 2026-10-28: guarded `sf_render_order_bevy/src/sky_motion.rs` `prepare` on `TextureUsages::TEXTURE_BINDING` so `view "Seyda Neen, Census and Excise Office" --rt --off denoiser` runs without wgpu validation panic).
- Source: dlss-plugin-2.

## Synthetic scenes (framework examples)

Run from `D:\Gamedev\Bevyrrowind\superfargoth`; they bake their data on
first run (cached afterwards). Each isolates one system on generated
content, so a bug seen here isn't Morrowind content.

## Haze and dust (superfargoth `weather/distant-shadows.md` "Aerial perspective and haze" N1/N2; ROADMAP M6 F1; `.sessions/m6-f1.md`)

The `--clouds` weather now also sets the atmosphere's aerosol haze and an absorbing dust/ash term (table in
`weather-adapter.md` "Haze and dust"); `--haze <x>` and `--dust <x>` fix them for A/B. The C key's genera use the
fair-weather look. Near fog, ground fog banks and god rays are F2/F3, not this check.

### RO-A: Translucents cast no shadows; distant lights and rain fade into fog (render-order RO-1/2/3, rofix1)
Status: **step 1 confirmed by owner 2026-10-19** (no flame/glow shadow blobs in Balmora); steps 2-4 not checked. Agent check: dev build renders, shaders compile, rain at night visible (`view "Seyda Neen"`, hour 22, rain); fading not judged.
1. `view "Balmora" --hour 11 --weather clear`: torch flames, glow cards and glass cast no shadow on sunlit walls/ground; trees (cutout leaves) and solid props still do. Compare `--off transfog` (old: flames/glows cast near-solid shadows).
2. `view "Seyda Neen" --hour 22 --weather foggy`, fly ~1-3 km out: the far town's light points dim with distance and vanish into the fog instead of staying full-bright.
3. `view "Seyda Neen" --hour 15 --weather rain` (then `foggy` + rain via C): far rain streaks fade into the fog colour; near streaks unchanged.
4. Ghostfence (`view "Ghostgate" --hour 12`): the field casts no shadow.

### RO-B: Fire/torch smoke not drawn in front of the sky, or not hiding objects behind it (owner report)
- Kind: game location. Run: `.\bevyrrowind scene hi-balmora-night` and `.\bevyrrowind scene particles-census-fire`;
  look at torch/brazier smoke with the sky (and then a wall or NPC) behind it.
- Seen by owner 2026-10-21 (bw-owner10, AU-2 and PA-4): smoke sometimes goes missing in front of the sky and/or does
  not hide the objects behind it properly. Render order (translucent sort vs sky/clouds/fog passes), Phase 1. Not the
  GPU particle path itself (PA-4 confirmed). ROADMAP 1.12 calls it "RO-8" (render-order.md RO-8 is a different, fixed item).
- Ruled out (smokeorder 2026-10-21, by code): sky, stars, cloud/fog composite all draw before the transparent pass.
  Open: H1 particles sort by emitter origin (no bounds, `NoFrustumCulling`), so smoke metres up sorts as the flame
  (RO-10); H2 particles always lit (`particles.wesl` ignores unlit): dark smoke on dark sky; H3 TAA, no smoke MVs.
- Status: awaiting owner (render-opt 2026-10-28: added lit smoke shading via `p.misc.z` in `particles.wesl` so dark smoke catches ambient/froxel/point light against dark skies, replaced emitter-origin `NoFrustumCulling` sort with dynamic conservative plume `Aabb` in `mw_assets/src/particles.rs`, and swept `RO-6` DLSS `main_pass_viewport` UVs across clouds/water/precip/sky_motion).
- Owner 2026-10-30 (`scene hi-balmora-night`, dev copy): torch smoke now draws over everything, but its blending looks
  wrong, like the Ghostfence (GF-1): it seems not to show over darker things. Hard to describe; looks like a blend-mode
  issue (additive vs alpha?). Status: partial.
- Owner 2026-11-15 (`view "Sadrith Mora" --hour 21.25 --weather foggy`, owner shots `Documents/ShareX/Screenshots/2026-11/bevyrrowind_hUnUMC5zsg.jpg`, `bevyrrowind_oQU4iWEVPc.png`): looking through torch smoke, distant mushrooms/rocks that the fog hides elsewhere show unfogged, at full contrast, inside the plume. Hypothesis (not tested): the fog composite (render-order.md step 8, fogs by depth) sees the smoke's near depth at those pixels (a particle depth write or prepass), so the background is fogged as if it were at the smoke's distance; industry: blended particles never write depth and fog themselves (render-order rule 1). Status: known bug.
- Diagnosis + fix 2026-11-15 (bugfix-11-15): no depth or blend bug (smoke is NIF 0xED alpha blend, no depth write, no prepass). Cause:
  smoke was lit as a PBR surface (no Morrowind light saturation), so near its torch it was a dark veil: invisible over dark walls, and
  in lit froxel fog it replaced the bright fog veil (the "unfogged hole"). Now lit as a volume (no N·L, Bevy point/spot/sun lights,
  sun keeps atmosphere transmittance) with per-lamp saturation to texture x colour; NIF colour keys converted sRGB->linear
  (`mw_assets` particles.rs/.wesl). Look for: `scene hi-balmora-night`, grey textured smoke over dark walls, no white blow-out at
  the flame, flames about as bright as before; `view "Sadrith Mora" --hour 21.25 --weather foggy`, plume sits in the fog, no clear
  hole. Risk: smoke far from lights darker than before. Status: awaiting owner.
- Owner 2026-11-15: smoke disappeared; carried-torch handles very bright (RO-23). Fix 2026-11-16 (smoke-2): the sRGB key  conversion was wrong (game-wide NIF vertex colours stay raw) and the per-lamp cap kept the plume at 0.08x its texture; now  Morrowind's clamp on the sum of lights, "fully lit" in exposed units: beside a torch the plume shows its plain texture  (1.0 at 0.5-1.5 m, 0.6 at 3 m) at any exposure (old path: 10.7x at 0.5 m, up to 121x at night). Same look checks as above.  Status: confirmed by owner 2026-11-16 (`scene hi-balmora-night`).

### RO-13: F7 wireframe drawn away from the model (owner report)
- Kind: synthetic. Any anim-lab level, dev build, F7 (wireframe over skinned meshes; `mw_devtools_bevy/src/live_ab.rs`).
- Seen 2026-10-30: the wireframe seems to exist but shows at a different place than the character it belongs to.
- Suspect (not tested): the wireframe copy isn't placed in the same big_space grid cell / transform as the skinned mesh.
- Status: known bug: not diagnosed (owner pass 2026-10-30).
- Owner 2026-10-30 (Balmora, release copy): in the game F7 shows the wireframe on the terrain only, none on characters.

### RO-16: Terrain "veil", as if seen through resin (owner report 2026-11-05; was ROADMAP 1.12 "RO-13")
- Kind: game location, dev build. Run: `powershell -File tools/run_dev.ps1 scene ro16-terrain-veil` (Balmora street, 12:00, clear), then again with `--hour 23`. Seen: strongest at grazing angles, ground takes the sky/env colour, night = smooth blue-grey "clay" sheet, silhouettes lighter, rocks/trees less hit.
- Console (backquote), one at a time, each followed by the same line again to restore: `flip terrain_env_specular` (env-map specular only), `flip terrain_specular` (every specular lobe), `flip ambient` (the sky's flat 4-nit blue night ambient, all objects), `flip terrain_indirect` (env map + ambient + GI on the terrain), `render.bloom 0` (back: `render.bloom 0.1`), `flip fog`, `flip surface`, `flip terrain_tint` (raw layers). F1 shows their state.
- If it's the culprit: env_specular fixes noon grazing/shade; terrain_specular also fixes night; ambient (night only) makes the ground darker and its own colour again, no blue; indirect = env or ambient (ask which of the two above); bloom/fog lift the whole image, not only the terrain; surface/tint should change nothing on dry ground.
- Owner 2026-11-05, night: `ambient` lifts it (ground dark, no blue); `terrain_specular` removes the blue reflection and keeps the ground visible; `terrain_env_specular` no visible change; the rest irrelevant. Cause at night: the flat blue ambient (its specular lobe most). Noon not checked yet. Status: night diagnosed, fix pending. Toggles are RO-16 scaffolds (`TerrainDebug` bits 8/16/32/64, `Switch::Terrain*`, console `ambient`): remove with the fix.
- Fix 1 (terrain reflectance 0.3, was 0.5; console `terrain.reflectance`): look for the blue night film mostly gone, sheen in sun and rain kept; try 0.2-0.4 live. Status: awaiting owner.
- Fix 2 (night ambient from weather, `flip weather_ambient`): look for no blue cast at night; Clear vs Overcast vs Ash tint; brightness unchanged. Weather via C (next weather), `--hour 23`. Vanilla Clear nights stay slightly blue (Morrowind's own colour); Overcast/Rain greyer. Status: awaiting owner.
- N1 (flat ambient diffuse only, 2026-11-06; `flip ambient_specular`, on = old): `--hour 23`, look for terrain, walls and roofs keeping their dark readable colour with no blue sheen at grazing angles (silhouettes no longer lighter); lamps' highlights unchanged; noon identical. Also an interior (`view "Seyda Neen, Census and Excise Office"`): no sheen, not darker overall. Status: awaiting owner.
- N2 (night sky glow, 2026-11-06; `flip night_sky_glow`, off = black sky): `--hour 23`, look for a dark sky brighter toward the horizon (not a twilight; vanilla Clear "Sky Night Color" is near grey: say if it should take the bluer ambient hue), thin clouds darker than the sky not distracting, stars still visible, overcast = dim grey-blue cloud not black, wet/smooth surfaces reflecting that sky faintly; C cycles weather (Blight: reddish sky). Noon identical. Status: awaiting owner.
- N3 (the moons light the world, 2026-11-06; `flip moonlight`, off = the old weak moon): `--hour 23` (half Masser), `--day 167 --hour 21.5` (both full, low), `--day 179 --hour 23` (new: floor only). Look for walls and ground facing the moon visibly lighter and bluer (`Sun Night Color`) than the shadowed side, soft moon shadows near the camera (2 cascades to 120 m), no part darker than with `flip moonlight` off; overcast = faint. Risk: the moon also lights the sky (a blue-grey moonlit sky, brighter than N2 alone): say if it reads as dusk. Status: awaiting owner.
- Owner 2026-11-06 (`--hour 23`, clear): ground better (fix 1 / N1 OK), soft moonlight OK (N3); the night is too lit ("we can see very
  well"): wants values closer to OpenMW (knobs `--night-ambient` 4 nits, `--exposure-floor` 3.5; 1 nit was "too dark" 2026-10-19).
  Secunda (white moon) not visible: hidden behind Masser or not drawn, not diagnosed. Status: night brightness + Secunda open.
- Audit 2026-11-13 (tex-audit, code only, not A/B tested): new suspect for the day+night veil: the ground gets no normal or ARM map at all (`mw_world/src/terrain.rs:239-240` sets `normal: None, arm: None`; T5 not built), so every layer is a flat normal at roughness 0.9 with one even specular sheen, and layers are cut to 256 px (`mw_bake/src/world.rs:39` `LAYER_ARRAY_SIZE`, about 35 px/m; packs ship 2K). Lever: T5 + T6 (terrain normals, BC7/BC5 arrays at a per-preset size).

### TX-lab: Texture lab, normal / ORM maps one asset at a time (tx-lab, 2026-11-13)
- Kind: synthetic scene + global A/B. Needs a current bake with the packs mounted (`texture.cook: layer mounted, ... K normal
  companions, L ORM companions`, K, L > 0). Run: `scene level-texture-lab` (07:30 clear; cameras `wide`, `models`, `swatch-1..6`,
  `model-1..4` via `--camera`); own picks with `--lab-textures tx_a,tx_b --lab-models x/ex_a.nif`.
- Keys: N normal maps, M ORM maps (= console `flip normalmaps` / `flip orm`, also usable in Balmora; `--off normalmaps,orm`
  starts with them off), Z turntable, X lamp orbit, I info panel, `[` `]` sun.
- Look for: on each swatch, relief that moves with its orbiting lamp and the low sun and vanishes with N (none = no data:
  read the panel); M: metal swatch darker with coloured highlights, stone/wood matte. Panel per swatch: normal / ORM file,
  format (BC5 / BC1-BC7), mips, "bound", tangents yes. Models the same while turning.
- Log (no picture): `texture-lab: 6 swatches, 4 models; normals K/6, orm L/6`, then `texture-lab swatch N: ...` lines.
- Status: owner 2026-11-13 (full re-bake, default picks): normal maps work but TOO FAINT ("had to turn N on to see"; wants stronger); log: 0 sRGB normals, 0 without tangents, swatches 1+3 no companions, models 3-4 (`terrain_rock_wg_01/05.nif`) do not exist in the install (lab default bug). Source: tx-lab (`.sessions/tx-lab.md`).
- Owner 2026-11-15 (after tx-nstrength + tx-labpicks, log normals 6/6, orm 6/6, depth 6/6): N "definitely works well", M works. Follow-up: the X orbit lamp only shows at night (the 09:30 sun swamps it) and is too bright at night; lab tuning only. Status: confirmed with follow-up.
- Owner 2026-11-15, new bug, not diagnosed: as the X lamp orbits, something pops off abruptly, possibly the lamp shadow; owner unsure it happens when the lamp passes behind an object (the lab lamp has no visible marker, so its position cannot be seen: a small gizmo would help). Candidates: lamp shadow budget / cache (SH-20/SH-21 family), the double-sided normal flip guard (tx-nstrength), light culling. Logged on SH-21 too.

### TX-5: Parallax occlusion on statics from `_nh` height (textures T4d, 2026-11-13)
- Kind: synthetic scene + game location, A/B. Needs a re-bake with the packs mounted: `texture.cook: ... N normal
  companions (D with depth)` and at runtime `texture.cook: layer mounted, ... D depth companions`, D > 0.
- Runs: `scene level-texture-lab --lab-textures tx_cobblestone_01,tx_bm_cobblestone_01,tx_doorbricks_01,tx_dwe_brick00,tx_wg_cobblestones_01,tx_v_floor_01`
  (all ship `_nh`; cameras `swatch-1..6`), then `view "Balmora" --hour 8` (Hlaalu atlas `_nh`). Default High (Relief);
  also `--quality medium` (Occlusion) once.
- Look for: cobbles and bricks with real depth at grazing angles (stones stand out, mortar sinks), no swimming or
  crawling when the camera moves, no smearing or stretched texels at silhouettes and edges, nothing floating off
  the surface. A/B: key L in the lab, `flip parallax` anywhere (`--off parallax` starts off).
- Log (no picture): lab panel `depth: textures/..._nh_depth.ktx2 ... bound Relief { max_steps: 5 } 16 layers,
  scale 0.04`; `materials.live:` depth count > 0.
- Status: owner 2026-11-13 (lab default picks, L toggled): ARTIFACTS: stepped layers (Bevy layer count = mix(max 16, 1, |V.z|): ~8 slices at 45°, depth scale 0.04); fix = more layers per preset (industry 32-64 at grazing) + check scale, then re-check. Source: tx-pom (`.sessions/tx-pom.md`).
- Owner 2026-11-13: texture SWIMMING on some meshes when moving around them (e.g. big mushrooms): not yet diagnosed (parallax on curved meshes? missing tangents?); A/B `flip parallax` / `flip normalmaps` on one. Owner also wants parallax as a player toggle.
- Owner 2026-11-15 (CK-1 run, `balmora-sunset-shadows`, after the tx-pomfix re-bake): texture swimming still on some rocks, not everywhere; owner suspects POM. A/B `--off parallax` in the TX-5 re-check.
- Owner 2026-11-15, lab half (default picks, depth 6/6, L toggled): parallax works (after tx-pomfix). Balmora half next.
- Owner 2026-11-15, Balmora 08:00: depth on walls and paving works. Swimming on some landscape rocks is POM (gone with `flip parallax`), only at grazing angles; "okay for now, fix later" (likely curved rock meshes: POM assumes a flat surface; silhouette fade / slope clamp of tx-pomfix not enough there). Status: confirmed with follow-up.

### SS-matclass: Static material classes look unchanged (static-scene S2, 2026-11-08)
- Kind: game location, A/B. Runs: `view "Balmora" --hour 14` and `view "Seyda Neen" --hour 14`, each default and
  restarted with `--off matclass` (old materials, one sampler per image). Default should look identical.
- Look for any surface that differs between the two: missing or wrong textures (sampler sharing), clamped vs tiled
  edges on signs and banners, cutout edges (fences, hedges, tree cards) thicker or thinner, two-sided leaves and
  banners losing their back face, leaf light-through (RO-15) still on, decals or glowing windows unchanged.
- Gauges in a perf run (`statics/material_pipelines`, `statics/material_bind_groups`, `statics/bindless`): perf.md
  "Static material classes (S2)". If anything changed, run with `--off matclass` and report the surface.
- Status: awaiting owner.

### RO-17: Tree leaves reflect as one flat panel (owner report 2026-11-05)
- Kind: game location. Seen in `scene ro16-terrain-veil` (Balmora, 23:00 clear): a whole leaf card reflects as one panel in the light's colour, the leaf texture lost, no micro detail.
- Suspects (not diagnosed): flat cards with no normal map catch one uniform specular (statics reflectance 0.3, roughness 0.85, `mw_assets/src/lib.rs:453`); the flat-ambient specular lobe (same as RO-16 night); foliage transmission (RO-15) lighting the card evenly (A/B `--off foliagetransmission`).
- Status: parked (owner 2026-11-06: later).

### SC-foliage: Cutout candidates drawn from the static table (static-scene S1b, 2026-11-09)
- Why: an authored blend marked `nif.blend = "cutout_candidate"` draws alpha-tested at load when its texture's
  alpha has holes, and blended when it does not. The bake now reaches the same verdict from the texture bake's
  per-texture alpha class (`texture.alpha_class` → `mw_bake::scene::runtime_alpha`), so foliage, fences and
  grates enter the GPU table while glass and gauze stay sorted entities. A misclassified texture would show up
  as one surface drawn with the wrong edges.
- Kind: game location, A/B. Needs the S3b `--scene` path and a current `bevyrrowind bake` (start log:
  `alpha classes: N cutout candidates`). Runs: `view "Seyda Neen" --hour 14` and `view "Balmora" --hour 14`,
  each default and restarted with `--scene`.
- Look for: no missing vegetation, hedges, fences, grates or tree cards with `--scene` on; and no candidate
  surface with hard cutout edges where it used to fade softly (glass, gauze, cobwebs, smoke cards) — name the
  surface, which names the misclassified texture (`textures::alpha_is_cutout` thresholds).
- Status: owner 2026-11-11 (Balmora): no missing cutouts seen. Source: static-scene scene-fixes, defects 1 + 5.

### SC-scene: Statics drawn by the static scene (static-scene S3b C2, 2026-11-11)
- Why: `--scene` draws exterior statics from the baked GPU table (one batch per material/slab, slots retained) instead
  of entities + precombine. First time it runs in the game: anything wrong shows as missing, doubled or misplaced statics.
- Kind: game location, A/B. Needs a current `bevyrrowind bake` (log: `static scene: N cell tables`, `N chains`).
  Runs: `view "Balmora" --hour 14`, default then restarted with `--scene`; then walk/fly ≥ 300 m in one direction with `--scene`.
- Look for: every building, rock, fence and tree present with `--scene` (none missing, none flickering or z-fighting
  as a double draw); after crossing ~256 m nothing jumps or drifts (origin shift, O1); doors, containers, lights and
  scripted objects still entities (interactable); cutouts as SC-foliage. Log: no `sf_scene_bevy` errors, no `is full` warning.
- Status: owner 2026-11-11: "seems perfect": nothing missing or popping; a subtle flicker now and then, maybe shadows or fog
  (unattributed: compare in sc-noscene); felt faster, no FPS counter in the overlay to tell. Log: 883 `batch ... @exterior is
  full (4096 slots)` warnings (the overflow spawns as entities, so the batch is undersized for Balmora, and the warn-once
  doesn't hold). Logged, not fixed.
- Owner 2026-11-11, later in the same run: **foliage floating in the sky** when flying up; grass/foliage only, appearing and
  disappearing as a batch every ~200 m. Check sc-noscene (A/B) to tell if `--scene` causes it. Frame rate from the log (physics
  line, frames per 10 s): ~49-62, mostly 60 (vsync cap?); the stairs scene ran ~121 in the same build.
- A/B (sc-noscene, owner 2026-11-11): "exactly the same things", the short shadow flickers included, so the flicker and
  the floating foliage are not from `--scene` (log them as their own bugs). Frames per 10 s off: 90, 72, 69 (35 s run,
  different spots) vs on ~49-62: no faster on this evidence; the batch overflow above may explain it. Perf suite pending.
- Perf A/B 2026-11-11 (profiling exe, 1440p, DLSS Quality loaded, 3 runs each; benchmarks/runs/scene_off, scene_on):
  balmora_walk median 11.4-12.3 ms off vs 14.4-14.9 ms on (+~2.7 ms); balmora 9.3 ms off vs 11.2-11.8 ms on (+~2.1 ms).
  GPU busy 77-96% off vs 63-88% on (more CPU-bound). The on runs log 81 `batch ... is full (4096 slots)` warnings
  (overflow spawns as entities, so both paths run at once). Audit 2026-11-11 (traced, incl. 32k slots, no overflow:
  still +1.8 ms): per-frame O(ranges) CPU in the GS port + per-frame `extract_chain_slabs`; capacity is secondary.
  `superfargoth/docs/research/static-scene-perf-audit-2026-11-11.md`.

### SC-lamps: Lamp shadows of statics drawn by the static scene (static-scene fix 5, 2026-11-12)
- Why: the point-light shadow cache only knew `Mesh3d` casters; scene batches are now static casters (capture after the
  batch visibility, `ShadowCastersChanged` from cell stream-in/out and promotion recaptures nearby lamps).
- Kind: game location, A/B. Run: `scene sc-scene-night` (Balmora 22:00, `--scene`); A/B: `scene sc-noscene` then `[`/`]` to night.
- Look for: lamps cast shadows of buildings and walls, steady (no flicker or popping); walk into a new cell: its statics cast
  lamp shadows within ~2 s; shadows of cells left behind clear. Same shadows as without `--scene`.
- Status: awaiting owner.

### RO-18: Grass and foliage floating in the sky (owner report 2026-11-11)
- Seen in `scene sc-scene` and `scene sc-noscene` (Balmora 14:00), so not the static scene: fly up high and grass/foliage
  hangs in the air; it disappears and reappears as a batch every ~200 m of travel (grass or cell streaming, unknown).
- 2026-11-11 later (scene-audit): not reproduced. A scripted climb to 700 m and the owner's own flight (to 595 m, coast and
  open water, BRP capture of every new mesh) showed nothing floating; vertical origin shifts move all statics correctly.
  Intermittent. Capture tool: `node bevyrrowind/tools/brp_capture_meshes.mjs <out.jsonl> [port]`; rerun when it shows again.
- 2026-11-19 (owner, `scene ghostfence-far`, static scene on, shot `Documents/ShareX/Screenshots/2026-11/bevyrrowind_FQdvI9BooR.jpg`):
  clusters of rocks, trees and structures hanging in the sky toward Red Mountain, untinted by Shift+F6 (so not far-field
  nodes or impostors). Camera at 404 m, origin in vertical cell 2; the shot came 6 s after an upward origin shift
  (`origin shift ... rebase [0, 256, 0]`), and earlier vertical shifts matched the moments things appeared. BRP: none of the
  14,787 `Mesh3d` entities floats (only terrain tiles sit above 280 m, by design), so it is GPU-placed geometry: static scene
  slots or groundcover (2026-11-11 also seen with the static scene off). The `sf_scene_bevy` shift test only covers X shifts.
  Next: owner flies down/up across 384 m and 128 m and says whether clusters jump at the crossings; then the same in
  `sc-noscene`; then a vertical-shift test in `sf_scene_bevy` residency_tests (and groundcover if scene-off repeats).
- 2026-11-26 (world-bugs): cause found for the 2026-11-19 sighting (static scene on): a streamed-out cell never wrote its
  batch slots inactive and `batch_ranges` lent the freed holes to the neighbour range, so stale slots kept drawing with the
  neighbour's mesh and no shift rewrote them (+256 m after a +Y shift). Fixed headlessly (F2, ledger statics 2026-11-26).
  The 2026-11-11 `sc-noscene` sighting ran the precombine (Mesh3d, no scene, no groundcover): not explained, stays open.
- Check (awaiting owner): `scene ghostfence-far`, fly up past 384 m and back down past 128 m, then along the coast ~1 km.
  Q1: anything (rocks, trees, structures) hanging in the sky after a climb or a descent? Q2: any shape that is the wrong mesh
  for its place (a rock where a tree stood) where cells streamed out? Proof: log has `origin shift` lines while climbing.
- 2026-11-26 owner verdict (`scene ghostfence-far`, exe 1c699df9): PASS, "all good". Seen in the same run, logged as
  ROADMAP 1.31: no fog at distance on the Ghostfence.
- Status: confirmed by owner 2026-11-26 (2026-11-19 cause); the 2026-11-11 precombine sighting was not seen again, reopen if it shows.

### RO-24: Exterior statics drawn inside interiors (ROADMAP 1.29, owner report 2026-11-26)
- Cause: static-scene batches on render layer 0 (every camera), so the exterior scene drew indoors; fixed by per-worldspace
  layers and slot frames (world-bugs F1a/F1b, ledger statics 2026-11-26). Kind: game location.
- Run: `scene wk-balmora`, walk into "Balmora, Karlirah's house" (and one more interior), stay ~30 s, come back out.
- Q1: inside, any rock, wall or tree that is not part of the room? Q2: back outside, is every building and rock where it was?
  Q3 (lamp shadows, F1a side effect; `scene hi-balmora-night`): do lamps now cast shadows from scene statics (walls, rocks), and
  does it look right? (ms not measured yet: a `perf suite` arm on balmora_walk_night if the look is kept.)
  Proof: log line `worldspace look: interior balmora, karlirah's house` then `parked @exterior`.
- 2026-11-26 owner verdict (exe 1c699df9): Q1 PASS ("yes no more rocks indoor"). Q2 no regression seen ("hard to tell, I
  don't know all the rocks"). Q3 lamp shadows present, look unchanged ("yes they do, just like they did before").
  Left: the ms of lamp shadows from scene statics is not measured.
- Status: confirmed by owner 2026-11-26; cost unmeasured.

### RO-19: Very short shadow flickers here and there (owner report 2026-11-11)
- Balmora 14:00, same in sc-scene and sc-noscene: brief, subtle flickers, the owner thinks shadows (maybe fog).
- Status: known bug, not diagnosed (see the shadows checks SH-* for related cases).

### FF-7: Far impostor trees unchanged with the alpha test in the prepass only (BW-2c, 2026-11-26)
- Why: far impostors are now alpha-tested once, in the depth prepass; the main pass shades only the pixels the
  prepass kept (`far.impostor.depth_equal`, default on). Nothing should look different; a fault shows as holes or
  missing trees.
- Kind: game location, look comparison in one scene. Run: `scene impostor-depth-ab` (Bitter Coast trees west of
  Seyda Neen, clear weather, 10:00, clock paused; impostors from ~400 m). It starts on arm A (new); Tab switches
  to B (stock Bevy) and back, and the line at the bottom names the live arm. The first switch compiles shaders
  (the line says so) and may blink once: judge from the second switch on.
- Log first: `[A/B] arm A (...): far.impostor.depth_equal = on` at the start, one `[A/B] arm ...` line per Tab;
  `sf_lod_bevy: far field of ...: ... N impostor models` with N > 0, and no line
  `sf_lod_bevy: ... impostor parts have a main-pass pipeline and no prepass pipeline`.
- Look for (yes/no): 1. Switching with Tab (from the second switch on), do the trees past ~400 m stay the same
  (shape, edges, brightness)? 2. In arm A, flying toward them (W) through the 350-450 m band: is any far tree
  missing, see-through or holed? 3. In arm A, any flicker on the far trees while turning the camera?
- Verdicts: 2026-11-26, two launches of `handoff-forest`. Run A (switch on; `110 impostor models`, no warn line):
  no fault ("I don't see any change"), "No flicker". Run B (`--set far.impostor.depth_equal=false`): the same-look
  question was not judged ("too many variables that change (weather etc). We need a test scene with a toggle").
- Status: awaiting owner (question 1, on the toggle scene).

### RO-22: Near/far handoff band with GPU-culled statics (perf-push P3, 2026-11-12)
- Why: near statics are no longer culled by distance on the CPU (`NoCpuCulling`); their visibility ranges (LOD levels,
  the dithered end band where the far field takes over) are now honoured only by the GPU preprocess, in every view.
- Kind: game location. Run: `scene handoff-forest` (Seyda Neen trees at ~400 m) and `scene lamps-handoff` (fly back with
  S, Shift 400-600 m); F5 shows the LOD tint. A/B with `--off cpuculltag`.
- Look for: no gap (ground showing where a building or tree should be) and no double (near and far copy both solid) in
  the handoff band; LOD switches dither as before; sun shadows of near statics end where the statics end.
- Status: awaiting owner.

### TX-6: Statics look unchanged with tangents everywhere + shared flat normal map (fix B2, 2026-11-15)
- Why: perf fix B2 (texture-cost doc): every static now bakes tangents (b2a) and statics without a normal map bind one
  shared 1x1 flat map (b2b, `matclass::FLAT_NORMAL_MAP`), so a class has one pipeline. The look must not change.
- Kind: game location, A/B by relaunch (no live toggle). Needs the 2026-11-15 re-bake (mesh rule v3).
- Runs: `view "Balmora" --hour 8`, then the same with `--off flatnormal`; also `scene hi-balmora-night` once.
- Look for: walls, roofs, rocks, plain wood and cloth statics shade the same in both runs (no facets, no dark or
  speckled patches, no seams on smooth curved meshes, nothing lit from the wrong side, no black meshes); normal-mapped
  statics unchanged. Most likely spot if wrong: meshes whose source had no normals (smooth-normals fallback).
- Status: confirmed 2026-11-15 (owner: default and `--off flatnormal` "looked exactly the same"). Source: orch-11-15b (b2a-tangents, b2b-flatnormal).

### RO-23: Carried-torch handles unnaturally bright at night (owner report 2026-11-15)
- Kind: game location. `scene hi-balmora-night`: look at torches carried by guards/NPCs (the handle and head, not the flame).
- Seen by owner 2026-11-15: "the handle of torches seemed very very lit, very unnaturally bright". Predates the RO-B work.
- Cause (bugfix-11-15, by code): `mw_assets::self_lit` (carried light models, `mw_actors_bevy` held.rs) mapped Morrowind's
  "fully lit" to nits calibrated at SCENE_EV100 7 and exposed them; night exteriors sit at the EV 3.5 floor (`lights.rs:81`),
  ~11x brighter (and near black at day EVs). Fix 2026-11-16: emissive in exposed units (emissive 1 x texture, exposure
  weight 0) = the plain texture at any exposure; torch smoke's saturation uses the same exposed "fully lit".
- Look for: at night the handle shows its plain wood/metal texture, not glowing; by day not black. Status: confirmed by owner 2026-11-16 (`scene hi-balmora-night`): handles no longer over-bright.

### PP-1: F3 perf panel shows honest live numbers (CW-17, 2026-11-16)
- Kind: game location, release build (`cargo build --release -p bevyrrowind`, no `dev`). Any exterior, e.g.
  `view "Balmora" --hour 12` or `scene hi-balmora-night`; flags none (start with env `BEVYRROWIND_PANEL_GPU_TIMERS=1` for GPU times).
- Press F3: compact panel top-right (frame ms + fps, p99, max; main, render, GPU; bound by). F3 again: full (main
  stages, top GPU passes, views by kind, lamp faces culled, lights, encoders/submits, entities, preset, non-default
  tunables). F3 again: off. Console `flip perfpanel` does the same as compact/off.
- Look for: digits refresh ~4x a second and stay readable; frame ms matches the top-left fps; "bound by" matches the
  feel (GPU when the view is heavy, main when the town crowd is busy); flipping a CW switch or a tunable (console)
  moves the numbers within ~1 s and shows the tunable in the list with its layer; no hitch on open/close.
- Status: confirmed 2026-11-16 (Balmora 22:00, release): works. Owner follow-up: "extremely rudimentary", wants visualizations (graphs, bars), CW-17b. Source: cw17-panel.

### PP-2: Graphics presets switch live, Extremely low to Ultra (tunables T5b, 2026-11-16)
- Kind: game location, release build. `view "Balmora" --hour 22` (night: lamps), then again `--hour 12` (day: sun
  cascades, GTAO, bloom); start level `--quality high` (default), `--quality extremely-low` for a cold start at the floor.
- Press F3 (full panel), then Shift+F4 repeatedly (key removed 2026-11-16, T5d: now Esc > Options > Graphics, PP-4, or
  console `preset <level>`): extremely_low, low, medium, high, ultra, wrapping. The overlay note says
  what changed and what "applies on restart" (texture cap, far handoff, probe GI); F3's `preset:` line follows.
- Look for: each step changes the look the same frame with no crash or long hitch (a short pipeline hitch on GTAO/contact/
  filter/upscaler changes is expected); Extremely low: no lamp shadows, short one-cascade sun shadow, no GTAO or bloom,
  softer (DLSS Performance builds) or aliased (MSAA) image, nearer LOD swaps; Ultra: 12 lamp shadows, 4 cascades to 280 m.
  Console `set shadow.lamp.count 2` turns the panel to `custom (...; shadows custom)`; `reset shadow.lamp.count` back.
  Compare the panel's frame/main/render/GPU per level (CPU vs GPU bound). Textures change only after a restart.
- Status: confirmed 2026-11-16 (Balmora 22:00, release): cycling works. Owner follow-up: presets belong in the options menu, no shortcut (T5d). Day half not run. Source: tunables-t5b.

### PP-3: F3 perf panel graphs: frame-time graph, thread bars, pass bars (CW-17b, 2026-11-16)
- Kind: game location, release build (`cargo build --release -p bevyrrowind`). `view "Balmora" --hour 22`; flags none
  (env `BEVYRROWIND_PANEL_GPU_TIMERS=1` for the GPU line, bars and passes). Fullscreen 1440p, then once `--resolution 1280x720`.
- F3 compact (top right, dark translucent): frame line (mean, med, p99, max), "bound by" in its colour, the frame-time
  graph (last 600 frames: columns coloured main orange / render blue / GPU green / none grey, main/render/GPU lines on
  top, dashed 8.3 ms white and 11 ms red target lines, 25 ms scale, magenta mark on spikes above it), legend + "last N s",
  main / render / GPU bars against the frame (the bound one in full colour, "< bound"). F3 again: full adds GPU passes and
  main stages as sorted bars, the counts, submit-ms and views sparklines, preset and tunables. F3 again: off.
- Look for: the graph scrolls smoothly, a hitch (open the console, turn fast) stands out as a tall column; the column
  colour and "bound by" agree; bars move with the numbers; text readable at 1440p and 720p, nothing cut off the
  screen; no hitch opening/closing; `set diag.panel.scale 1.5` grows it live. Say what to add or drop.
- Status: confirmed 2026-11-17 (Balmora 22:00, release): "visualisation seemed nice"; less informative than the F3 panel of the Clockwork renderer (owner reference; compare when the panel is next touched). Source: cw17b-panel-viz.

### PP-4: Graphics page in the options menu, live behind the pause menu (tunables T5d, 2026-11-16)
- Kind: game location, release build. `view "Balmora" --hour 22` (no `--quality`: it would win over the saved levels).
- Esc > Options > E twice (or click the tab) to **Graphics**: Graphics Preset, then View Distance, Shadows, Lighting, Post-processing,
  Textures, Effects, Water, Sky, each Extremely Low / Low / Medium / High / Ultra (starts at High).
- Change Graphics Preset (left/right): the town behind the menu changes at once (lamp shadows, sun cascade reach, GTAO,
  bloom, LOD swaps), every group row follows; then change one group (e.g. Shadows): it changes alone and the overall
  reads **Custom**; steps never land on Custom. Graphics Preset, View Distance, Lighting and Textures show "Applies after
  restart" in the right pane (texture size, far land reach, probe GI wait for a restart). The overlay note says what changed.
- Look for: no crash or long hitch per step, labels readable, rows match F3's `preset:` line; quit and start again with
  the same command: the picked levels come back (saved in `<user data>/machine.toml`).
- Status: blocked 2026-11-17: the page itself could not be judged, the options menu is unusable (earlier windows stay visible and overlap new ones, items move on hover). Owner: menu overhaul is a big later session (ROADMAP 2.2b), not now. Source: tunables-t5d.

### PP-5: CW gates on by default? Owner play session (ROADMAP 1.25, 2026-11-17)
- Kind: normal play, release build, F3 compact open. Start: `bash tools/owner_launch.sh --release view "Balmora"
  --tunables tunables/cw-gates-on.toml` (all gates on; the file lists them). Play as usual: walk Balmora by day, wait to
  night (`[`/`]` hour keys), go into a house and the Census Office (Seyda Neen), back out, cross a crowd, run fast.
- A/B any gate live in the console: `set <name> off`, then `reset <name>` (back on). Watch the F3 graph and main/render/GPU.
- Look for, per gate (anything that looks wrong = that gate stays off):
  - `shadow.lamp.day_gate`: lamp shadows switch on at dusk without a pop; none missing at night or indoors.
  - `shadow.lamp.face_cull`: no lamp shadow vanishing or appearing as you turn; shadows behind you come back when you look.
  - `shadow.sun.gate`: sun/moon shadows fade smoothly in overcast and at night; never cut while the sun is clearly visible.
  - `select.gate`: no terrain holes, late LOD swaps or far-field gaps after a fast run, a turn on the spot or a door.
  - `render.skin.skip_unchanged`: no frozen, stretched or T-posed characters, near or far, in the crowd.
  - `mw.matctrl.gate`: animated surfaces (water in fountains, lava, flame/sign textures) keep moving when you look back.
  - `stream.interior.disable_exterior` (DR-5): indoors nothing changes on screen and no outdoor sound; going back out is as
    fast as before; F3 entities drop indoors and main ms falls.
- Verdict per gate: keep (on by default), maybe, reject; plus a feel for the panel's numbers with all on vs all off.
- Measured 2026-11-17 (perf-tests, interleaved, ledger perf): **faster** `select.gate` (walk -0.44 ms) and
  `shadow.lamp.face_cull` (night walk -0.46): a "keep" turns these on by default. Inconclusive: skin skip, matctrl gate,
  day gate, sun gate (night), disable_exterior (bench starts indoors). Lamp cache: render +0.94 ms on the night walk.
- Status: confirmed 2026-11-17 (owner played `--scene` + every gate on, `tunables/perf-play-2026-11-17.toml`, profiling exe, DLSS auto = Performance: "very smoothly and very fast", 110 fps in Balmora many times): all on by default, lamp cache stays off. Source: orch-presets, perf-tests.

### FS-1: Features panel, every costly feature off live with its frame change (ROADMAP 1.28, 2026-11-23)
- Kind: game location, dev build, F3 compact open. `view "Balmora" --hour 22`, stand still.
- Ctrl+F3 opens the panel (game keeps running, cursor free, controls paused); tabs per category; click a row to switch the
  feature off/on; the row shows the frame change ("frame change when flipped", greyed under 0.5 ms); A/B runs 3 off/on
  pairs (~15 s, keep still) and shows "cost x ms"; Reset all puts everything back. Console: `features`, `toggle <name>`.
- Look for: each switch visibly turns its feature off and back on with no crash, stuck state or long hitch (groundcover,
  volumetric fog `sky.froxels.enabled`, sun visibility, far shadows, clouds, fog); badges honest (`startup only`, `hides`);
  and the numbers: which features cost the most (the FPS drop).
- Status: confirmed 2026-11-23 (owner: "seems to be working fine"; which feature costs most not yet reported). Source: feature-toggles (FS-1a..FS-L3).

### EM-1: emitter classes, do lit things glow? (emitters.md E1 + E2, 2026-12-14)
- Kind: test scene, dev build. **Main look: `scene emitters-census-fire`** (fireplace: flame, sparks and ash; candles), then `scene emitters-balmora-night` (paper street lanterns, 21:30; the only flames there are the walkers' carried torches). Brief: `owner_launch.sh --brief scene <name> EM-1`. Both start on `classic` (today's look).
- Keys: Alt+5 flips `render.emitters` classic / classes (the line names the live arm); Insert panel: Flames nits and floor, Glow class nits and floor sliders, Look tab as LOOK-1 (Alt+7 tonemapper, Alt+8 bloom, exposure). Move the hour (dev time keys) to check day.
- Questions: (1) with classes, do the fire, candle flames and sparks read hot and glow? (2) do the ash and smoke stay as with classic? (3) do the flame sliders visibly change the flames? (4) is anything blown out that should not be? In Balmora: do the lanterns stay lit by day with classes?
- What moves: flames and sparks (additive or emissive particles) lose the "fully lit" cap on classes and glow at floor + nits x exposure; smoke and ash keep it. At EV 7 a candle flame reads as on classic; the fire and torch flames read down to half of classic there (classic adds their NIF emissive on top of the saturated lit value, 2x the original's clamp). Not changed: carried torch handles (self-lit, E3).
- Reachable (headless): `mw_devtools_bevy` `look_reach_tests` (both scenes carry the kit; Alt+5 flips the switch, a glow material's emissive and a flame particle's `emit`, the flame slider moves it, ash stays capped); real data `mw_assets` `tests/emitters_install.rs` (Census fire: flame additive+emissive, sparks additive, ash blended; candles additive; all white, no colour keys). Not proven: the look.
- 2026-12-14 run (E1): the start line said "kit error: row glow-nits" (fixed). The glow slider was live (33 materials per step), but the Balmora camera sees only paper lanterns at 25-50 m, already past white at night: raising it mostly adds bloom. Drag it to 0 to see it act.
- Look (owner 2026-12-14, dfcaf00a, `emitters-census-fire`): "1-2 no visual difference (perceptible); 3 yeah they become white;
  4 nope all good". Balmora night (E1 only): same, lanterns already past white at night.
- Status: switches and sliders confirmed; values chosen in the fine-tuning sitting (Look panel + Save).

### LOOK-1: the high-contrast look, chosen by eye (exposure-tonemap.md "Look", owner 2026-12-13)
- Kind: test scene, dev build. `scene level-sky-light` first, then `scene balmora-sky-light` (brief: `owner_launch.sh --brief scene <name> LOOK-1`).
- Keys: Alt+7 cycles the tonemapper (the line names the live one), Alt+8 bloom; Insert, tab Look: exposure (stops), contrast
  of the brights and of the shade, saturation, warmth, gain, lift, sharpening, bloom amount. Starts on today's look (TonyMcMapface, no grade).
- Questions: a tonemapper where sunlit walls, sky and lights blow out while the shade stays dark? Bloom glows without going milky? Values
  you would keep (note them)? Colours natural with the tonemapper you prefer?
- Reachable (headless): `mw_devtools_bevy` `look_reach_tests` (rows bind catalog tunables, presses change the view). Not proven: the look.
- Look (owner 2026-12-13, 5e8bb2d8): level "the settings work, but I can't take any taste decision in a test scene with grey blocks";
  Balmora: "different tonemappings had advantages and inconvenients, I liked ACES as it brings contrast but it lacks color a bit (and tends
  to crush a bit the blacks). I guess finetuning will be for later." Look sliders not used.
- Status: switches confirmed; defaults unchanged until the fine-tuning sitting (in a real place, never the grey level).

## Particle effects (superfargoth `particles.md`)

### UP-1: FSR next to DLSS and TAA (upscaler.md U5, 2026-12-25)
- Kind: test scene. Run: `bevyrrowind scene level-upscale` (10:00, clear, camera `front`; the scene asks for `render.upscaler=fsr` at Quality,
  the game keeps `dlss`). Needs a build with `--features dlss` to compare with DLSS; without it that choice is TAA.
- Do: Insert: Upscaler `dlss` / `fsr`, Quality (`taa` = no upscaler), FSR sharpens; cameras `fence`, `leaves`, `cables`, `particles`.
- Questions: (1) Standing still, are fences, wires and cables calm and whole with fsr, about as with dlss? (2) Walking sideways, and at the
  runner: no trail that disturbs? (3) Leaves and particles without smearing? (4) Sharp enough, and at which value?
- Log: `upscaling: ... -> fsr quality`, `FSR: [w, h] to [w, h]`, no `FSR is off:`. Cost: console, camera still: `ab render.upscaler dlss,fsr`.
- Reachable (headless): `mw_exterior_bevy` `level/upscale_lab_tests.rs`. Not proven: the look, and a real graphics card. Status: awaiting owner.

### CLO-1: Cloth in the wind (2026-12-24)

- **Open:** `bevyrrowind scene level-cloth-lab` (18:30, clear). Cameras: overview, flag, banner, tent wall, sail, lamp, corner. Panel (Insert): on / off,
  camera, strength; near cloth on / off, its distance and flutter; send a ball, an arrow or a walker through the banner, a ball through the flag; wind speed 0-25 m/s, gustiness, direction, back to the level's own wind.
- **Built:** kinds of cloth from `records/cloth/`, bent by the wind in the vertex shader; near ones swing and are pushed, by what is sent and by the
  player's body (F11); all their numbers are guesses.
- **Look:** does each look like cloth of its kind? Hangs it well in no wind, and lifts smoothly with more? Do sun and lamp shine through, and the shadows
  move with it? Is the flag in the corner calm? Does walking up to a flag or banner show no seam? From camera banner: do ball, arrow and
  walker push it as you would expect, none without a trace, no holes? (A strong gust can lift the banner over the walker: 2 of 28 times.)
- **Reachable:** `level/cloth_tests.rs` (every cloth hangs, the shelter calms its flag, the panel binds, each thing sent meets its cloth and moves it, a body
  with a capsule too). Log: "level: 6 cloths", no "does not hang".

### CLO-2: Cloth with a soft edge (PA-13, 2026-12-26)
- Kind: test scene. Run: `bevyrrowind scene level-cloth-lab` (18:30, clear; the scene turns `cloth.sheen.enabled` on, it stays off in the game).
- Do: Insert: Go to camera "banner edge, lit", "banner edge, shaded", "tent edge, lit", then sail and overview; "Fuzz that shines from the side" on / off; "How bright".
- Questions: (1) Seen from the side, more like woven stuff with it on? (2) Right for its kind: a glow on the wool banner, a thin line on the flag, little on the
  canvas? (3) Nowhere too bright, and head on the same as before?
- Known: clothes do not have it yet.
- Log: no shader error. Cost: console, camera still: `ab cloth.sheen.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/cloth_tests.rs`; drawn against its twin: `sf_cloth_bevy` `sheen_tests.rs`. Not proven: the look, the cost. Status: awaiting owner.

### CLO-3: Lights behind cloth show in it (BG-634, 2026-12-26)
- Kind: test scene. Run: `bevyrrowind scene level-cloth-lab` (18:30, clear; the scene turns `cloth.through.enabled` on, it stays off in the game).
- Do: Insert: Go to camera "sun behind the flag", "sun behind the banner", "sun behind the sail", then "tent wall" and "lamp"; "They show in it: a glow, and the sun's
  disc" on / off; the three sliders below it.
- Questions: (1) Does the sun show in the flag as you wanted, disc and glow? (2) Right for its kind: clear in the flag, fainter in the sail, no disc in the canvas?
  (3) The lamp in the booth: a glow and no disc? (4) Still right when the cloth moves: no flicker, no smear?
- Known: the cloth stays solid, so nothing but lights shows through. The rays around the sun (sun glare) go out behind cloth.
- Log: no shader error. Cost: console, camera still: `ab cloth.through.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/cloth_tests.rs`; drawn against its twin: `sf_cloth_bevy` `through_tests.rs`. Not proven: the look, the cost. Status: awaiting owner.

### FX-1: Every particle effect on its stand (CHAIN-2b, 2026-12-22)
- Kind: test scene. Run: `bevyrrowind scene level-particles` (19:00, clear, camera `front`; the scene turns `fx.enabled` on, it stays off
  in the game). Every file in `records/fx/` has a stand with its name and plays every 2.5 s; trails go round a circle, then end.
- Do: Insert: Go to camera `left`, `middle`, `right`; Particle effects on / off; How many particles. The first round waits for the shaders.
  Spell effects are white here (in play the spell's colour), splashes play without water.
- Questions: (1) Does each read as what it is meant to be? (2) Right size against its 0.8 m wide stand? (3) No glare, and smoke, dust and
  drops fit the light? (4) Does each end softly, no popping or flicker?
- Log: `level: <n> particle effects on stands`, no `particle effects:` warning or error. Cost: console, camera still: `ab fx.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/effects_tests.rs`. Not proven: the look. Status: awaiting owner.

### FX-4: Rain that strikes the ground (2026-12-26)
- Kind: test scene. Run: `bevyrrowind scene level-rain-lands` (21:00, rain, among the torches; the scene turns splashes, lamp light on the drops and flames with depth on, they
  stay off in the game). Rough.
- Do: Insert, first section "Rain": Weather "Drizzle", "Rain", "Thunderstorm"; "Falling rain takes the light" on and off. Look at the ground two or three steps ahead; crouch; look straight down; go close to a torch and away from it. Splashes
  on and off; "How large a drop's splash is"; "How clearly it shows".
- Questions: (1) Does a drop's impact read as water thrown up, not as a circle? (2) Right size and number? (3) By a torch: do the splashes and the falling drops near it take its light, those far away not?
  (4) From right above and on the roof's edge: still right?
- Known: the same splash on dry stone, mud and water film; lamps behind a wall count too. Log: no `particle effects:` error. Cost: `ab weather.precip.landing false,true`, `ab weather.precip.lamps false,true`, camera still.
- Reachable (on the card): `sf_fx_bevy` `coronet_tests.rs`, `landing_tests.rs`; `sf_precip_bevy` `the_drops_know_the_lamps_near_the_eye`. Not proven: the look, the cost. Status: awaiting owner.

### FX-3: Flames with depth (2026-12-26)
- Kind: test scene. Run: `bevyrrowind scene level-fire` (19:00, clear, camera `torches`, then `front`, `hundred`), with `mw.particles.stand_ins=true` for the hundred. Rough.
- Do: Insert, first section: "Flames with depth" on and off; "How bright"; walk round a torch, look at it from above, turn away and back.
- Questions: (1) Does it look like fire, near and far? (2) Bright enough; white-hot, or more orange? (3) Does the camp fire read as a fire of logs or as one big torch?
  (4) Are the torches different enough; does any vanish or jump?
- Known: smoke, splashes and the lamps' flicker are as before (slices 2 to 4). Log: no `particle effects:` error. Cost: `ab fx.flame.volume false,true`, camera still.
- Reachable (headless and on the card): `sf_fx_bevy` `flame_tests.rs`, `mw_exterior_bevy` `level::burning`. Status: the owner, 2026-12-26: (1) "yes", (2) "looks alright", (3) "like a fire of log I think",
  (4) "yeah". Look passed; the cost is not measured, so off in the game.

### FX-2: Fire and smoke, the old way and on the graphics card (2026-12-24)
- Kind: test scene. Run: `bevyrrowind scene level-fire` (19:00, clear, camera `front`; the scene turns `mw.particles.gpu` on, it stays off in
  the game). Made-up emitters of the kind models have: two torches, one at a wall, a fire, a chimney, a hundred torches behind. New smoke
  (`smoke_column`): on the chimney further right, and at the wall over a lamp.
- Do: Insert: On the graphics card off / on at each camera (`front`, `torches`, `chimney`, `hundred`). Everything begins anew at the switch.
- Questions: (1) Same size, height, colour, thickness both ways? (2) Smoke as bright? (3) Do all
  hundred burn, also after turning away and back? (4) Any popping or flicker? (5) New smoke at the wall: no
  hard line where it meets the wall, and lit by the lamp under it? (6) The new torch (left of the old one) and the new fire (right of it):
  do they look like fire, better than the old? They burn with "New effects at all", whatever the first switch says. (7) "New flames and smoke
  in place of the old" on, off: are all torches (camera `hundred`), the fire and the chimney better with it, and as high as before?
- Log: `level: 108 effects stand`, no `level:` error. Cost: console, camera `hundred` still: `ab mw.particles.gpu false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/burning_tests.rs`. Not proven: the look. Status: awaiting owner.

## Heat haze (superfargoth `heat-haze.md`)

### HAZE-1: Hot air bends what is behind it (HH-2, 2026-12-25)
- Kind: test scene. Run: `bevyrrowind scene level-heat-haze` (12:00, clear, camera `plumes`; the scene turns `heat.enabled` on, it stays off
  in the game). Hot air over four orange boxes before a wall with dark bars, a blue post before the largest, a 30 m hot slab. No flames.
- Do: Insert: Go to camera `post`, `slab`; Heat haze on / off; How strong; How fast it rises.
- Questions: (1) Does the air over the boxes read as heat, not as water or glass? (2) Does the blue post stay straight and sharp, no smear
  beside it? (3) Over the slab, do the feet of the red poles shimmer more than their heads? (4) Right strength and speed at 1x?
- Log: `level: 5 hot places`, no `heat haze:` warning, no shader error. Cost: console, camera still: `ab heat.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/heat_tests.rs`. Not proven: the look, a real card. Status: awaiting owner.

### ENV-CLOUDS-1: Clouds in the light and reflections from the sky (2026-12-25)
- Kind: test scene. Run: `bevyrrowind scene level-env-clouds` (13:00, cloudy, camera `metal`; the scene turns `sky.clouds.env.enabled` on, it stays
  off in the game). A metal block and pillar, white and dark blocks, still water.
- Do: Insert: the switch on / off; Go to camera `water`, `white`; Extra flat light under clouds.
- Questions: (1) With the switch on, do metal and water show the clouds overhead? (2) Do they stay calm, no flicker, no visible edges? (3) Is the
  ground about as bright as such a sky should make it?
- Log: no shader error. Cost: `ab sky.clouds.env.enabled false,true`, camera still (GPU spans `clouds_env`, `clouds_env_apply`). Status: awaiting owner.

## Falling leaves (superfargoth `docs/specs/fall-leaves.md`)

### LEAF-1: Leaves and needles fall from the trees (2026-12-25) (FAILED 2026-12-26: no leaf is seen, BG-655)
- Kind: test scene. Run: `bevyrrowind scene level-fall-leaves` (10:00, clear, camera `glade`; the scene turns `fx.leaves.enabled` on, it stays off in the game).
- Do: Insert: Wind 0 to 15; Season autumn, winter; How many; Go to camera `ground`, `under`.
- Questions: (1) Do they read as leaves and needles by how they rock, turn and drift? (2) Is a gust a flurry, and calm air about right? (3) Do they lie
  flat on the slope and go quietly?
- Log: no shader error, no `sf.fx.shed` or `sf.fx.effect` refused. Cost: console, camera still: `ab fx.leaves.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/fall_leaves_tests.rs`. Not proven: the look, a real card. Status: awaiting owner.

## Sun glare (superfargoth `docs/specs/sun-glare.md`)

### GLARE-1: A low sun bleeds over what stands before it (2026-12-25)
- Kind: test scene. Run: `bevyrrowind scene level-sun-glare` (19:00, clear, camera `tree`; the scene turns `sky.sun_glare.enabled` on, it stays off
  in the game).
- Do: Insert: Go to camera `roof`, `pillars` (walk sideways), `wall`; Glare on / off; Strength; Reach; Time to follow the sun.
- Questions: (1) Does the tree look seen through a lens, not cut out of paper? (2) Does the glare come and go softly at the pillars, no flicker?
  (3) Is the wall free of it? (4) Right strength and reach?
- Log: no shader error. Cost: console, camera still: `ab sky.sun_glare.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/sun_glare_tests.rs`. Not proven: the look, a real card. Status: dropped, the owner kept today's look (2026-12-25).

## Night vision and steady highlights (superfargoth `exposure-tonemap.md`, `textures.md`)

### NV-1: Moonlight that feels like night (PA-14, 2026-12-26)
- Kind: test scene. Run: `bevyrrowind scene level-night-colour` (1:00, clear, both moons full, camera `colours`; the scene turns `render.night_vision.enabled` on, it
  stays off in the game).
- Do: Insert: "Night as the eye sees it" on / off; Go to camera `lamp`, `both`, `moons`; "How much of it".
- What it does: the night gets bluer and up to about a stop brighter; reds stay as they are, so they look darker beside the rest. Nothing gets darker in itself.
- Questions: (1) On, does it look like night, and off more like a dim day? (2) Are red and orange still fine, or too dark? (3) Does the light round the lamp stay
  warm? (4) Right strength?
- Log: no shader error. Cost: console, camera still: `ab render.night_vision.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/look_labs_tests.rs`; drawn against its twin: `sf_sky_bevy` `view_patch_tests.rs`. Not proven: the look, the cost. Status: awaiting owner.

### GLIT-1: Small shiny things stop glittering (PA-7, 2026-12-26)
- Kind: test scene. Run: `bevyrrowind scene level-glitter-lab` (19:00, clear, camera `all`; the scene turns `render.specular_aa.enabled` on, it stays off in the game).
- Do: move slowly sideways and forward; Insert: "Small shiny things stop glittering" on / off; Go to camera `near`, `far`, `large ball`.
- Questions: (1) Do rods and small balls sparkle less, near and far? (2) Do they still look like polished metal? (3) Is the large ball the same on and off?
- Later, in the game: wet stone and armour in rain.
- Log: no shader error. Cost: console, camera still: `ab render.specular_aa.enabled false,true`.
- Reachable (headless): `mw_exterior_bevy` `level/look_labs_tests.rs`; drawn: `sf_sky_bevy` `view_patch_tests.rs`. Not proven: the look, the cost. Status: awaiting owner.

## Wild animals (superfargoth `sf_wildlife`)

### WILD-1: Animals that live by themselves (world-life, 2026-12-25) (almost, 2026-12-26: BG-662 to 664)
- Kind: test scene. Run: `bevyrrowind scene level-wildlife` (10:00, clear; the player stands south of a pond; the scene turns `wildlife.enabled`
  on, it stays off in the game). Seven large brown animals, six small light ones, a dark hunter: plain blocks with swinging legs.
- Do: wait two or three minutes, then walk up to a herd. Insert: what they do now, on / off, how long they stand and drink.
- Questions: (1) Do they wander, stand and drink like animals? (2) Do they run at the right distance, and calm down? (3) Is the hunt to be
  seen? (4) Does one slide, jump, or walk into the water or a rock?
- Log: `level: 3 herds of wild animals`, no `level:` error. Known: they pass through each other.
- Reachable (headless): `mw_exterior_bevy` `level/wildlife_tests.rs`. Not proven: the look, a real card, the cost. Status: awaiting owner.

### WILD-2: Big animals warn, then charge; hunters kill (owner's answer B, 2026-12-25) (almost, 2026-12-26: BG-664)
- Kind: test scene, the same one: `bevyrrowind scene level-wildlife`. The large brown ones no longer run from the player.
- Do: walk up to one; the herd turns to you and rears. Go away once, the second time stay; then strike one. Insert: how long they warn, days until a killed one is back.
- Questions: (1) Is the warning easy to see, and long enough to go? (2) Left alone when you go, one charge and one blow when you stay: fair?
  (3) Struck, does it fight back, and run once badly hurt? (4) Does the dark hunter catch a small one and eat?
- Log: `level: 3 herds of wild animals`. Known: no sound; a bite asks no armour; blocks only.
- Reachable (headless): `mw_exterior_bevy` `level/wildlife_tests.rs`. Not proven: the look, a real card, the cost. Status: awaiting owner.
