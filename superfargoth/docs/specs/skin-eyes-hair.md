# Skin, eyes and hair

How a character's skin, eyes and hair answer to light, for any game's character. Rows `human-looks`, `human-lod` of the ready-made
human (`parametric-human.md`). Status 2026-12-25: material and lighting built, off (`character.looks.enabled`), on in the scenes `level-looks` and
`level-human` and `level-human-races`; nobody has seen it.

## Owner
- 2026-12-25: no rounder old bodies, "we'll provide humanoit - like solution"; Morrowind's heads shall become "the realistic looking
  version".
- Page with the ways: `docs/reviews/sheet-human-looks-2026-12-25.html` (repo root). Answer of 2026-12-25, 15:19: "we should offer
  between Natural (default) and Painted I think": ways 1 and 2, the player's choice, 1 by default. Way 3 (a blur on the screen) was not mentioned: not
  built. Eyes, answered 19:12: "a little brighter, so they read
  from across a room": the iris of both looks is 1.25 times its colour in life (a guess); Painted 1.28 times that, as bright as it was.

## Industry comparison
Opened 2026-12-25:
- **Eye, O3DE**: [`Eye_SurfaceEval.azsli`](https://github.com/o3de/o3de/blob/de20ab61f9c87e40a812cbae695d0cbb111b53e4/Gems/Atom/Feature/Common/Assets/Shaders/Materials/Eye/Eye_SurfaceEval.azsli):
  the view ray is bent at the surface (index 1.336, the fluid behind the cornea) and followed to the plane of the iris; iris and white
  are blended over a narrow ring. **Taken.** It needs the eye's own object space, which a skinned head does not have.
- **Eye, Unity HDRP**: [`EyeUtils.hlsl`](https://github.com/Unity-Technologies/Graphics/blob/09e812d2cbd497aa507fe67c07319cd9e384388c/Packages/com.unity.render-pipelines.high-definition/Runtime/Material/Eye/EyeUtils.hlsl):
  the same refraction, a dark ring at the limbus, one normal for the light on the iris and another for the wet shine. **Taken as
  behaviour**; its licence is not ours, no code.
- **Skin, Community Shaders** (GPL-3.0): [`Skin.hlsli`](https://github.com/doodlum/skyrim-community-shaders/blob/dd2677fc4020db1da91b39cebef3dbfbe8913983/features/Skin/Shaders/Skin/Skin.hlsli):
  two shines of different roughness, light through thin parts (Jimenez' profile of six Gaussians). **Taken.** Its scattering is a blur on
  the screen; so is O3DE's (`ScreenSpaceSubsurfaceScatteringCS.azsl` in the same tree).
- **Skin without a blur**: [`PreIntegratedSkinLUT.compute`](https://github.com/Nuomi-Chobits/Unity-URP-SkinSSSLUTGenerator/blob/44b635efa86aba59834796babca74c77a27639c9/Assets/SkinSSSLUTGenerator/Shaders/PreIntegratedSkinLUT.compute):
  Penner's table, light scattered round a ring, by angle and curvature. **Taken**: no extra target, no pass.
- **Hair, Community Shaders**: [`Hair.hlsli`](https://github.com/doodlum/skyrim-community-shaders/blob/dd2677fc4020db1da91b39cebef3dbfbe8913983/features/Hair%20Specular/Shaders/Hair/Hair.hlsli):
  Scheuermann's two shifted shines, and Marschner's three paths of light (off the strand, through it, bounced inside).
  [O3DE's](https://github.com/o3de/o3de/blob/de20ab61f9c87e40a812cbae695d0cbb111b53e4/Gems/AtomTressFX/Assets/Shaders/HairLightingEquations.azsli) is the
  same model. **Ported from the first**: Marschner on High, Scheuermann on Medium.

Not reachable from the build machine: Epic's, Unity's and Jimenez' own pages. Nothing here rests on them.

## Reuse check
- *Bevy 0.20*: `StandardMaterial` has a clear coat, anisotropic shine and light through a sheet, but no scattering, no refraction into an
  iris, no strand. None can be put into its light loop from outside.
- *Ours*: nothing. `sf_human`'s look has colour and roughness only.
- *Crates*: none found for Bevy 0.20.
- *Own*: `sf_skin_bevy`, and one hook in the vendored `bevy_pbr`.

## Model
`BodyMaterial` = `StandardMaterial` + `BodyLight { uniform, table }`. A `BodyLook` (file) says which kind it is.

- **The hook** (`pbr_lighting.wesl`, def `BODY_LIGHT`, set only by this material): `point_light` (spot too) and `directional_light` ask
  `sf_skin_bevy::shaders::body_light` for this light's share instead of Bevy's. Shadows, atmosphere, textures of lights stay Bevy's.
  Without the def the shader is what it was.
- **Skin**: the table by angle and curvature, made at the start from the look's scatter widths in millimetres. Curvature from the
  change of normal and place over a pixel. Second, sharper shine; light through thin parts. Medium: one curvature, one shine, none through.
- **Eye**: the ray is bent at the surface and followed to the iris, in the frame the texture coordinates give on the pixel, so it
  works on a skinned mesh and needs nothing in it. Radius and depth of the iris are shares of the texture and of the radius, so an eye of
  any size keeps its look. Pupil, iris with fibres, dark limbus, white. The iris is lit as a bowl, brighter on the
  side away from the light. The wet shine keeps the smooth normal. Medium: no bowl.
- **Hair**: the strand runs along `v` or `u` of the texture coordinates.

- **Pores**: their grid doubles as the texture is stretched and one grid fades into the next, so they stay where they are.
- **Scene** `level-looks` (LOOKS-1): the level word `body_parts` hangs made-up pieces under a lamp that goes round.

- **Styles** (`look_styles.ron`, tunable `character.looks.style`): a row of factors on every look's scatter, light through, oil and iris. `natural` is times
  one. The options row "Skin" is there only while the switch is on.
- **On a person**: a surface of `human.ron` or a garment of `wardrobe.ron` names its look in `light`; `sf_human_bevy` puts `BodyPart` on the mesh before
  `SkinSystems` of the same frame, so a new mesh never shows without. `hidden` leaves a surface out.
- **On a copy** (stage, view model): it takes the part's own material, `Undressed` or not, and its `BodyPart`; `SkinSystems` runs after the copies, so
  a copy wears the look in its first frame. The first-person view model has a shader of its own and shows the plain material.

## Limits
- Scattered light behind the shadow line is cut by the shadow map, as it hides what faces away.
- The iris' place in the texture coordinates is the look's; the file has GNM's, measured (`docs/research/realdata/5-human-model.md`). GNM's eye is two surfaces: the
  clear outer one takes the look, the inner one is hidden (`human.ron`; never run on the real model). Eyes painted on a head need a mask first.
- Light from the sky is not scattered by colour.
- Not covered: lids darkening the eye, a tear line, wet skin, transparent hair cards.
