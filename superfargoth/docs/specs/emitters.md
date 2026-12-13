# Emitters: light sources that read hot on screen (flames, glow maps, windows, magic)

Owner 2026-12-13: a high-contrast look where lights blow out to white and bloom, before the inventory (plan:
`bevyrrowind/docs/research/render-gap-audit-check-2026-12-13.html`, step 3). Exposure and tone curve: `exposure-tonemap.md`.
Local lights (culling, units): `lights.md`. Status: spec, nothing built.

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
- **Bevy `PointLight::radius`**: the emitter's size (spherical light). The canonical fix for the near blow-out (UE "Source
  Radius"), to be read in `bevy_light` / `bevy_pbr` before slice E3: what it does to irradiance at `d < radius`.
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

1. **Emitter classes are data** (framework format, a file in the base mod, patchable): `class`, `nits`, `exposure_weight`,
   `min_on_screen` (floor, as a fraction of the texture value, so a lit window never goes black by day), `max_nits` (well under fp16
   overflow). The framework reads the file and applies it to materials tagged with a class; it names no game.
2. **The adapter tags classes** from what the content says: NIF emissive colour or glow map → `glow`; emitting particle systems and
   flame meshes → `flame`; spell VFX → `magic`; a mod may add classes (e.g. `window`, `lava`) and map them by texture or model
   pattern in the same file. Smoke and dust (non-emitting particles) keep the "fully lit" cap.
3. **Exposure:** each class has its own `exposure_weight` (Bevy's field). A partial weight makes an emitter brighter than its texture
   at night (where exposure is high) and dimmer, floored by `min_on_screen`, by day. Starting guesses: flame 0.6, magic 0.6, glow 0.5.
4. **Lights' own geometry:** E3 sets each light's source radius from its model (flame size) so surfaces centimetres away are lit,
   not blown out; then held torches and lanterns lose `self_lit` and are ordinary lit surfaces. `self_lit` is deleted once the owner
   has seen E3.
5. **Switch:** `render.emitters` (`classes` / `classic`): `classic` = today's behaviour exactly, for the look A/B.

## Slices

- **E1** Class file + framework reader + weights on glow-map materials + `render.emitters` switch, with an override test per field.
- **E2** Particles: the cap lifted for emitting classes, kept for the rest.
- **E3** Light source radius from the model; `self_lit` off behind the same switch.
- **Look** One scene, Balmora at night with lanterns and a carried torch (and an interior with a fireplace), the kit's
  emitter switch and per-class strength sliders. Owner picks; values go into the base mod's file.
- **E4** (after the look, if fire reads as white blobs) blackbody colour ramp per flame class.

## Open questions (owner)

Taste only, in the look scene: how hot flames and windows read at night, how visible they stay by day.
