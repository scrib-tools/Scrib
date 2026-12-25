# Skin, eyes and hair answer to light

## What it does

Skin scatters light, eyes are wet and have depth, hair has its two shines, on any mesh that says which it is. Presentation only. **Off**
(`character.looks.enabled`); `character.looks.full` adds pores, a second shine and light through ears and inside hair. On in the scenes
`level-looks` and `level-human`. Nobody has looked at it.

## How it works

- **On a mesh:** `BodyPart(name)` beside a `StandardMaterial` (`superfargoth/crates/sf_skin_bevy/src/lib.rs`). While the switch is on the mesh is
  drawn with a `BodyMaterial` made of both; off, it has its own material back.
- **Looks** are a file, `superfargoth/base/framework/human/looks.ron`; a mod's file of that path wins, a saved one shows at once in a dev build
  (`GameLooksPlugin`, `bevyrrowind/crates/mw_fx_bevy/src/looks.rs`). One more look needs a row.
- **Styles** are a file too, `superfargoth/base/framework/human/look_styles.ron`: factors on all looks. `character.looks.style` names one; the player's row
  "Skin" (`bevyrrowind/base/ui/options.ron`) shows while the switch is on (`bevyrrowind/crates/mw_exterior_bevy/src/looks_option.rs`). One more style: a row
  there, an option and its words.
- **On the ready-made human:** `light` of a surface (`superfargoth/base/framework/human/human.ron`) or garment (`wardrobe.ron`) names a look. Whoever spawns such
  a mesh in `PostUpdate` does it before `SkinSystems`.
- **Copies of a mesh:** a dressed mesh has no `StandardMaterial`; the one it came with is in `Undressed`. The copies on a stage and in first person
  (`superfargoth/crates/sf_character_bevy/src/roles.rs`) read either one and take the `BodyPart` along, so a person on the stage wears its looks. The view model
  keeps its own shader: no look there. Other code that asks for `MeshMaterial3d<StandardMaterial>` has to know this too.
- **Light:** the vendored `pbr_lighting.wesl` asks `superfargoth/crates/sf_skin_bevy/src/shaders/body_light.wesl` for each light's share when the material
  sets the def `BODY_LIGHT`; shadows and falloff stay Bevy's. Skin reads a table by angle and roundness (`src/profile.rs`), made once per look.
- **In a level:** the word `body_parts` (`superfargoth/crates/sf_level/src/body_part.rs`), spawned by
  `bevyrrowind/crates/mw_exterior_bevy/src/level/body_parts.rs`.
- **Checked without a window:** every shader form links (`shader_tests.rs`); the ignored `render_tests.rs` builds all pipelines on any adapter
  and measures that red light comes further round a ball than blue.

Spec and sources: [skin-eyes-hair](../../../superfargoth/docs/specs/skin-eyes-hair.md).
