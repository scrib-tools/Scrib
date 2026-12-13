# Rendering gap audit: what's missing for a modern look (2026-12-13)

Provenance: written 2026-12-13 in the frozen `lihogloglo/bevyrrowind` repo (e498f39d) against its October snapshot,
copied here unchanged. Since that snapshot, outdoor GI has started in Scrib (`superfargoth/docs/specs/gi.md`: O0 and O1,
sky visibility map, `gi.sky.enabled` off by default, 2026-12-09), so section 1 and 3 predate it. Check each row
against the code before acting on it.

Status: research only, nothing built. Read from the code of both repos and from the Bevy 0.20 source
(`bevy_pbr`, `bevy_post_process`, `bevy_light`, `bevy_anti_alias`, `bevy_core_pipeline` 0.20.0).
The game was **not** run for this audit (no GPU in the session): no screenshots, no measurements.
Costs marked "estimate" are unmeasured. Earlier comparison: `superfargoth/docs/specs/sky-lighting.md`
"Industry comparison" (J9, 2026-10-12); this note updates it and adds what that table left out.

Question (owner): we have no outdoor GI, right? What else is missing, and which built features are
underused or nearly free to turn on?

## 1. Outdoor indirect light today

The raster exterior's light that isn't direct sun/moon or a lamp comes from:

- the sky's `AtmosphereEnvironmentMapLight` (diffuse + specular), re-filtered every 8th frame
  (`sf_sky_bevy::EnvMapRefresh`);
- a flat `AmbientLight` floor driven by `SkySettings::ambient` (`sf_sky_bevy/src/lib.rs`);
- Bevy GTAO (`ScreenSpaceAmbientOcclusion`, ROADMAP 1.5), default radius ~0.73 m, which scales the
  indirect terms only (`bevy_pbr` `pbr_functions.wesl`: `environment_light.diffuse * diffuse_occlusion`).

Consequences:

- **No sky occlusion past ~1 m.** Alleys, the floor under a canton arch, porches, the interior of an
  open shack and the wall facing away from the sun get the whole unoccluded sky. Shade reads flat and
  slightly blue, everything the same "clay" value.
- **No bounce.** Sunlit sandstone doesn't warm the shaded wall across the street (Balmora, Ashlands).
- The only GI is Solari (`--rt`, Phase 4, parked). The roadmap's "Raster GI & sky occlusion" entry
  (owner 2026-10-21) is parked in Phase 4.

## 2. Built or shipped in Bevy 0.20, but unused or underused

| Item | State (where) | Cost | Impact |
|---|---|---|---|
| **Bloom** | Not on game cameras; only `sf_sky_bevy`/`sf_atmos_bevy` examples use `Bloom::NATURAL`. Open since 2026-10-12 (sky-lighting.md open question 8). Lanterns, glow-mapped windows at night, the sun disk and magic stay flat without it. | ~0.3-0.5 ms 1440p (estimate) | high |
| **Tone curve + colour grading** | Bevy default `TonyMcMapface`, no `ColorGrading` on the game camera. Weather and region are known (`mw_weather`, `sf_weather`), so a per-weather/per-region grade (Ashlands red, Bitter Coast green haze, Grazelands gold) blended with the weather transition costs nothing at runtime. Also try AgX vs TonyMcMapface. | ~0 (runs in the tonemap pass) | high |
| **Material response** | `mw_assets::Surface::to_material` sets every object to roughness 0.85, reflectance 0.3: armour, glass, pottery, wet rock all read as matte clay, so the environment specular we pay for barely shows. The NIF specular colour is read (`mw_nif::material`) and dropped in `to_material`. Small version: a data-driven material-class table (texture/model name patterns → roughness, reflectance, metallic) in the adapter; big version: WISHLIST §10 PBR generation. | 0 | high |
| **Mod normal/specular maps** | The OpenMW `_n` / `_nh` / `_spec` texture convention used by replacer packs is not loaded (no `normal_map_texture` anywhere in `mw_assets`). Vanilla is unchanged; modded installs gain a lot ("everything is a mod"). | small (one more texture fetch) | high with mods |
| **Foliage light transmission** | `StandardMaterial::diffuse_transmission` (+ `thickness`) on cutout leaves gives the backlit canopy (WISHLIST §11). Check it needs no transmission pass for diffuse only. | small (estimate) | medium |
| **Sharpening** | Bevy `ContrastAdaptiveSharpening` after TAA/DLSS SR; TAA at native softens the image. | ~0.1 ms (estimate) | medium |
| **Froxel fog shafts** | Built (`sf_atmos_bevy`: froxels lit through the sun cascades, lamps and the cloud shadow map). To check with the owner: whether the clear-weather presets show sunrise/sunset shafts at all, or the density is tuned too low to read. | 0 (tuning) | medium |
| **Water reflections** | Water reflects the sky environment map only; SSPR + camera-centred dynamic probe is W4 (water.md "Water pass, refraction, reflections"), parked. No shore, docks or hills in the sea at Seyda Neen. | ~1 ms (water.md budget) | high on the coast |
| **Clustered decals** | `ClusteredDecal` in Bevy 0.20, unused: grime/dirt at wall-ground contacts (a cheap stand-in for the rejected object-terrain blend, WISHLIST §13), blood, scorch. | small | low-medium |
| **Depth of field** | `DepthOfField` (Gaussian/bokeh) unused: dialogue and inventory-preview framing. | only when on | low-medium |
| **Rect lights** | `RectLight` (LTC) new in Bevy 0.20: window light shapes in interiors. | small | low |
| Vignette, lens distortion, chromatic aberration, motion blur | In Bevy 0.20 (`bevy_post_process`), unused. A faint vignette at most; the rest optional. | small | low |

**Trap: Bevy SSR needs deferred.** `ScreenSpaceReflections` requires `DeferredPrepass` and deferred
lighting (`bevy_pbr/src/ssr/mod.rs`); exteriors render forward (only Solari forces deferred,
`sf_sky_bevy/src/path.rs`). The owner's plan for puddle reflections "with Bevy's SSR first"
(ROADMAP Phase 4, weather polish) therefore needs either the water's SSPR pass or a deferred exterior.

## 3. Outdoor GI: proposed path, cheapest first

1. **Baked sky visibility per cell** (`sf_bake`): per probe, the visible fraction of the sky and its
   mean direction (bent normal; or L1 SH of visibility, 4 coefficients). Time-of-day independent, so
   baked once from terrain + statics. Runtime: one 3D-texture fetch that scales the environment
   diffuse (and specular occlusion) under arches, in alleys, inside open structures. Needs a small
   `bevy_pbr` hunk (we already vendor `bevy_pbr` hunks, shadow reset B2) or a material extension.
   Industry: UE distance-field sky occlusion, Unity Adaptive Probe Volumes (sky occlusion option),
   precomputed sky visibility in AAA open worlds. Note Bevy's `IrradianceVolume` stores irradiance,
   not visibility, so it can't carry a time-of-day-independent term; it fits interiors (static light).
2. **Ground bounce term** on top of 1: ground albedo (terrain macro colour) × sun irradiance on the
   ground × the probe's lower-hemisphere visibility. A few shader lines; gives warm shaded walls.
3. **Screen-space indirect light**: visibility-bitmask GTAO / SSIL (Therrien, Levesque, Gilet,
   "Screen Space Indirect Lighting with Visibility Bitmask", 2023) over the depth + normal prepass and
   the previous frame's colour: short-range bounce and thickness-aware AO. Not in Bevy 0.20 (no SSGI
   module in `bevy_pbr`); our own pass. ~1-1.5 ms (estimate). Only if 1 + 2 leave a visible gap.
4. **Solari** stays the Ultra tier (owner decision 2).

Before any of these: rule 9 check for a crate or project that already does it on Bevy 0.20
(e.g. `bevy-baked-gi`, which Bevy's irradiance-volume docs point to), and a spec section in
`superfargoth/docs/specs/sky-lighting.md` (open question 7 covers interiors).

## 4. Suggested order

1. Cheap block (hours each, together < ~0.6 ms, estimate): bloom, grading + tone curve, material
   classes (+ NIF specular), CAS, foliage transmission, mod `_n`/`_spec` maps. One visual-check scene
   each (rule 5), costs per preset.
2. Sky visibility bake + ground bounce (section 3, steps 1-2).
3. Water W4 (SSPR + dynamic probe); the probe also feeds wet surfaces later.
4. Screen-space indirect light, interior irradiance volumes, decals, DoF.

Budget context: Balmora 1440p 11.9 ms native, 8.9 ms DLSS Quality (perf.md reference, 2026-10-12,
before TAA and GTAO were defaults); 13.1 ms after the terrain-blend removal (ROADMAP 1.6); target
≤ 11 ms (owner decision 1). The post block fits on the DLSS path; at native resolution every item
needs its per-preset cost. Re-measure before choosing.
