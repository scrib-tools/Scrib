# Emitters: light sources that read hot on screen (flames, glow maps, windows, magic)

Owner 2026-12-13: a high-contrast look where lights blow out to white and bloom, before the inventory (plan:
`bevyrrowind/docs/research/render-gap-audit-check-2026-12-13.html`, step 3). Exposure and tone curve: `exposure-tonemap.md`.
Local lights (culling, units): `lights.md`. Status: E1, E1b, E1c, E2 built; `classes` is the default since 2026-12-15.

## Goal

Light sources pass white after exposure and bloom at night and indoors, stay visibly lit by day, and the parts of a light that
do not emit (a torch handle, a lantern frame) are lit like any surface. Every value is data per emitter class.

## Today (code read 2026-12-13)

- **Glow maps and NIF emissive:** `mw_assets::set_emissive` (`bevyrrowind/crates/mw_assets/src/lib.rs:61-68`) sets nits =
  colour × `emissive_nits()` (153.6, "fully lit" at the interior reference EV 7) with `emissive_exposure_weight = 1.0`, i.e.
  physical: 1.0 × texture at EV 7, ~5.7× at the night floor EV 4.5, ~0.008× at noon EV 14 (black by day).
- **Particles and flames:** clamped to "fully lit" in exposed units at every exposure (`particles.wesl`, the original's
  display-referred clamp, `max(scene, min(scene + lamps, cap))`): they never pass their texture value, so bloom never sees them.
- **Carried torches and lanterns:** the opaque parts of a held light are made `self_lit` (`lib.rs:70-96`, called from
  `mw_actors_bevy/src/held.rs:199`): black base, emissive = texture at weight 0. The cause is not the material: the light's own
  point light sits centimetres from its handle, and Bevy's inverse-square has no near clamp (`1 / max(d², 1 cm²)`), so the
  handle blew out to white (owner 2026-11-15, "handle of torches very very lit"). `self_lit` is a scaffold over that.
- Bloom: `Bloom::NATURAL`, energy-conserving, no threshold, 0.1 from Medium (`mw_environment_bevy/src/quality_tunables.rs`).
  With nothing over 1.0, it is a faint veil, not glow.

## Reuse check

- **Bevy `StandardMaterial::emissive`** is luminance in nits; **`emissive_exposure_weight`** (`vendor/bevy_pbr/src/pbr_material.rs:108-113`):
  0 = not affected by the camera exposure (constant on screen), 1 = multiplied by the exposure (physical). One float per
  material, no new pass. The per-class weight below is this field.
- **Bevy `PointLight::radius` does not help** (read 2026-12-13): it only widens the specular lobe; diffuse falls off as
  `1/max(d², 1e-4)` from the centre (`vendor/bevy_pbr/src/render/pbr_lighting.wesl:128-130`, `bevy_light` `point_light.rs:60-68`
  "does not affect diffuse"). Held lights already get a 0.12 m radius (`mw_actors_bevy/src/held.rs:97-121`). Fix: a vendored
  `bevy_pbr` hunk clamping the distance at the source size, `1/max(d², r²)` (Frostbite's rule for lights with a size, as
  `held.rs` notes); upstreamable, carried like the other `vendor/` patches.
- No crate found for emitter classes; this is data plus the two fields above.

## Industry comparison (sources read 2026-12-13)

| Who | What | Ours |
|---|---|---|
| [Unity HDRP Emission node][hdrp] | Units nits or EV100; **Exposure Weight** 0-1, `lerp(hdr × inverseExposure, hdr, weight)` | same knob, per class |
| [UE physical units][ue] | Emissive in cd/m²; pre-exposure needed or large values overflow | pre-exposure built (exposure-tonemap slice 1) |
| [Frostbite HDR (DICE)][dice] | After going HDR, fire was the top complaint (authored for the old curve's hue shifts); fix: fire colour ramps from blackbody temperature | slice E4, optional |
| [OpenMW nifloader][omw], [settings][omws] | NIF emissive → material emission, glow slot → emissive map; option to cap lighting at 1 like Morrowind | we drop the cap for emitters only |

Not found, so not claimed: published luminance values for flames, windows, lava or magic in any engine. The table starts from
`Guess` values tuned by the owner.

[hdrp]: https://docs.unity3d.com/Packages/com.unity.shadergraph@14.0/manual/Emission-Node.html
[ue]: https://dev.epicgames.com/documentation/unreal-engine/using-physical-lighting-units-in-unreal-engine
[dice]: https://www2.slideshare.net/DICEStudio/high-dynamic-range-color-grading-and-display-in-frostbite
[omw]: https://raw-githubusercontent-com.ali360.cloudns.ch/OpenMW/openmw/master/components/nifosg/nifloader.cpp
[omws]: https://openmw.readthedocs.io/en/latest/reference/modding/settings/shaders.html

## Design

1. **Emitter classes are data** (framework format, a file in the base mod, patchable): `class`, `nits` (physical brightness of
   texture value 1), `min_on_screen` (floor in exposed units, so a lit window never goes black by day), `max_nits` (well under fp16
   overflow). Bevy blends linearly, on screen = `emissive × mix(1, exposure, w)` (`pbr_functions.wesl:982-983`, `particles.wesl:229`),
   so the material gets `emissive = colour × (nits + floor)` and `w = nits / (nits + floor)`: on screen
   `texture × (floor + nits × exposure)`, brighter at night, floored by day. No `exposure_weight` column. The framework reads the file and applies it to materials tagged with a class; it names no game.
2. **The adapter tags classes** from what the content says: NIF emissive colour or glow map → `glow` (both model paths,
   `Surface::to_material`, `mw_assets/src/lib.rs:586-600`); emitting particle systems (additive or emissive) → `flame` (E2; additive and unlit flame
   meshes: none in the light content, see E2); animated emissive (`animation.rs:308-317`) and actor effects
   (`actor_fx.rs:259`) scale the class value instead of overwriting it; spell VFX → `magic`; a mod may add classes (e.g. `window`, `lava`) and map them by texture or model
   pattern in the same file. Smoke and dust (non-emitting particles) keep the "fully lit" cap.
3. **Exposure:** follows from point 1; starting values `Guess`, chosen so `classes` equals `classic` at the interior EV 7.
4. **Lights' own geometry:** E3 is the vendored distance clamp at the source radius (Reuse check), radius from the model's flame
   size, so surfaces centimetres away are lit, not blown out; then held torches and lanterns lose `self_lit` and are ordinary lit surfaces. `self_lit` is deleted once the owner
   has seen E3.
5. **Switch:** `render.emitters` (`classes` / `classic`): `classic` = today's behaviour exactly, for the look A/B.

## Slices

- **E1** Class file + framework reader + weights on glow-map materials + `render.emitters` switch, with an override test per field.
  *As built (2026-12-14):* format and maths in `sf_emitters` (`EmitterClass`: `nits`, `min_on_screen`, `max_nits`,
  `sources`, `matches`; `Classes::resolve`, `terms_with`); base file `bevyrrowind/base/records/emitters.ron` (class `glow`,
  115.2 nits + 0.25 floor = classic at EV 7). Adapter `mw_assets::emitters`: source kinds `nif.emissive`, `nif.glow_map`
  (both model paths via `Surface::to_material`; `set_emissive` for animated emissive and actor effects), registry of loaded
  surfaces rewritten on a switch or slider change, live tunables `render.emitter.<class>.nits` / `.floor` per class record.
  Records and their hot reload: `mw_environment_bevy::emitters::EmitterRecords`. Not yet: model patterns (cooked materials
  are shared across models: texture patterns only), LOD far materials; unlit flame meshes: dropped with E2.
- **E1b** Self-lit classes (2026-12-15, BG-292). A class word `self_lit: true` for surfaces that are only their own light
  (an energy barrier, a hologram, a sign): `sf_emitters` `EmitterClass::self_lit`, `Terms::self_lit`, `hue`. The adapter
  (`mw_assets::emitters::apply`) then takes the scene light away (black base colour with its alpha kept, reflectance 0) and
  sets `emissive = hue(authored colour) × scale`, so the texture reads `floor + nits × exposure` whatever the content's
  emissive strength; `classic`, or a class without the word, puts the lit look back exactly (`Tag::lit`). Tests under
  made-up names: `sf_emitters` `a_self_lit_class_reaches_its_terms`, `mw_assets` `switch_sliders_and_records_rewrite_loaded_emitters`.
  One more needs: a class record with `self_lit: true` and its `matches`. First user: the base mod's `forcefield` (38.4
  nits + 0.75 floor, `Guess`; `textures/tx_gg_fence_*`), real data in `mw_assets` `tests/emitters_install.rs`.
- **E1c** Far copies carry the class (2026-12-15, BG-292). The bake asks the host for a blended surface's class
  (`sf_lod` `FarSource::emitter_class`, adapter `mw_bake` `far.rs`), groups blended far submeshes by it and keeps class
  and full colour in the proxy material; `sf_lod_bevy` `FarEmitterTerms` gives the runtime terms, so the switch and the
  sliders move near and far together. A class's `matches` or `sources` changed = the far bake runs again; its
  brightness never needs one. Scene `ghostfence-far`, visual check GF-4.
- **E1d** Class `tint` (2026-12-15, BG-292). `EmitterClass::tint` (linear RGB, default white) multiplies the class's emitted
  colour per channel, near surfaces (`mw_assets::emitters::look`) and blended far copies (`sf_lod_bevy` `blend_proxy_look`)
  alike, through `Terms::tint`. Only the hue counts: `sf_emitters::tint_weights` divides out the Rec. 709 luminance, so a
  tint never darkens or brightens the glow (tint (0.25, 0.45, 1.0) gives factors about (0.56, 1.0, 2.24); `nits` and
  `min_on_screen` stay the brightness); any grey or white tint is exactly white, a bit-for-bit no-op. Live tunables
  `render.emitter.<class>.tint_{r,g,b}` (0-4, the kit sliders 0-1) beside `nits` and `.floor`, rewritten at `Mod` on a records
  reload. Not applied to flames (E2): their `emit` uniform has no colour term. First user: `forcefield` (0.25, 0.45, 1.0,
  `Guess`). No bake: the far copies read the live terms. Tests: `sf_emitters`
  `a_tint_reaches_the_terms_without_changing_the_luminance`, `mw_assets` `switch_sliders_and_records_rewrite_loaded_emitters`
  (near and far terms follow the sliders, white again is bit-for-bit), `sf_lod_bevy` `host_emitter_terms_rewrite_the_blend_proxy_material`.
- **E2** Particles: the cap lifted for emitting classes, kept for the rest. *As built (2026-12-14):* source kind
  `nif.flame` = a particle system whose material is additive or carries a NIF emissive colour (`mw_assets` `Flame::of`);
  base class `flame` (115.2 nits + 0.25 floor, `Guess`), live sliders `render.emitter.flame.nits` / `.floor`.
  `ParticleExt` binds `emit = (scale, weight, on, 0)` at 115 (`emitters::class_terms`, zero on `classic` or with no
  class); `particles.wesl` draws an emitting system as `texture × colour × scale × mix(1, exposure, weight)`, unlit and
  uncapped, every other system (and all on `classic`) through the lit, capped path unchanged. Live: `emitters::sync`
  bumps a generation, `particles::sync_flames` (chained after it) rewrites the uniforms. The particle colour is kept
  (fades of an emitting particle stay); the real flames are all white with no colour keys, so the start equals the lit
  path's saturated "fully lit" at EV 7. The NIF emissive of fire and torch flames is not added on top: `classic` adds it
  past the saturated value (up to 2x the original's clamp `min(emissive + light, 1)`), the class takes the clamp.
  *Dropped:* unlit vertex-emissive and additive flame *meshes*: the real-data check (`tests/emitters_install.rs`,
  2026-12-14) found none in the 138 light models (their flames are all particles: 81 additive, 26 additive+emissive,
  17 emissive; 26 plain = smoke and ash), so no vendored unlit exposure term is built; a mod with such meshes reopens it.
- **E3** Vendored `bevy_pbr` distance clamp at the source radius; `self_lit` off behind the same switch.
- **Look** One scene, Balmora at night with lanterns and a carried torch (and an interior with a fireplace), the kit's
  emitter switch and per-class strength sliders. Owner picks; values go into the base mod's file.
- **E4** (after the look, if fire reads as white blobs) blackbody colour ramp per flame class.

## Open questions (owner)

Taste only, in the look scene: how hot flames and windows read at night, how visible they stay by day.
