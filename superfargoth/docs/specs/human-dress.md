# The ready-made human wears things

Hair, clothes and armour follow a person of any shape ([parametric-human.md](parametric-human.md)). For any game; off with the human
(`character.human.enabled`). Code: `sf_human/src/fit/`.

## Owner
- 2026-12-25: "we'll provide humanoit - like solution"; one body for all peoples and sizes. The words fix the direction.
- Coordination's order of the same day: the human wears hair, clothes and armour that follow every body shape; no soft bodies; robes stay out of the wind.
- Page `docs/reviews/sheet-human-dress-2026-12-25.html` (repo root), answered 2026-12-25, 15:19: armour **B** (made to measure, stays flat), "ideally hair should appear under but we don't have
  a hair system yet". So a helmet sits on the head, and hair shows wherever the helmet does not cover it.

## Industry comparison
Opened 2026-12-25:
- MakeHuman [`proxy.py`](https://github.com/makehumancommunity/makehuman/blob/master/makehuman/shared/proxy.py) (`ProxyRefVert`, `getCoords`, `getVertexWeights`): each
  garment vertex is three body vertices with weights plus an offset; the offset is scaled by body measures; joint weights come through the same
  three. MPFB2 [`clothesservice.py`](https://github.com/makehumancommunity/mpfb2/blob/master/src/mpfb/services/clothesservice.py) (`update_delete_group`,
  `_conservative_mask`): skin under a garment is deleted, but only faces with every vertex under it. **Taken: the anchor, the careful cut.**
- Outfit Studio [`Automorph.cpp`](https://github.com/ousnius/BodySlide-and-Outfit-Studio/blob/dev/src/components/Automorph.cpp) (`GenerateResultDiff`): a garment
  vertex moves by the mean of what the nearest body vertices move, weighted by nearness; a "solid mode" moves the whole piece by one step.
  **Taken: loose cloth moves by a mean, not by one point. Not taken: solid mode (a plate neither widens nor turns).**
- Unreal's Mutable, its makers' manual: [Mesh Reshape](https://github.com/anticto/Mutable-Documentation/wiki/Node-Mesh-Reshape-(v5.5)) binds a garment to the faces of a base
  body and re-targets it to a body of the same topology, made for "the same garment mesh to multiple body constitutions", with smoothing after and
  *rigid clusters* that take one transform; [Clip Mesh With Mesh](https://github.com/anticto/Mutable-Documentation/wiki/Node-Clip-Mesh-With-Mesh-(v5.5)) removes only faces wholly
  inside. All when the person is made, nothing per frame. **Taken: this order of work, and plates.**
- None of the three checks for skin that pokes through. **Added: the guard, and a count in the tests.**
- Not opened (the build machine cannot reach them): Epic's own manual on parametric clothing.

## Reuse check
- *Ours*: `sf_character::transfer_weights` (joint weights from the body, the unsure ones filled in from their neighbours), `assemble`, the figure of `sf_human`. Used.
- *Crates*: `parry3d` (nearest point and ray on a mesh), already used by `sf_character`. None fits garments.
- *Our own*: anchors, plates, the guard, the cut: the projects above are Python, a tool's C++ (GPL-3.0) and closed source; methods were taken, no code.

## Design
All of it off the frame. **Once per garment** (`bind`), on the model's template:
1. Vertices at one place are one *point* (a texture seam must not open).
2. Each point: the nearest place on the body parts the garment names (`over`), and its offset from there. Joint weights: near the skin and facing as it does, those of that place; else `transfer_weights`; a plate has one joint.
3. Skin wholly under it, with a margin to its open edges and one ring of faces spared: `cut`. Cloth that hangs farther off than `cover` hides nothing: one looks under a skirt.

**Once per person** (`wear`), garments from the inside out:
1. *Carry*: the place on the person, plus the offset turned as the skin there turned.
2. *Loose* points (far from the skin) take a share of their neighbours' movement.
3. *Plates* take the one affine change that fits their points best: they widen, deepen and grow, and stay as flat and straight as they were made.
4. *Guard*, against the skin and every garment under it at once: every point keeps the height over the skin it had, at least `gap`, at most `keep`; a skin vertex that comes through between the points lifts the
   triangle. One garment after the other did not work: lifted off the shirt, a cuirass sank back into the body.
5. Normals turn with the surface; hard edges stay hard.
6. *Flatten*: a garment has a `kind`, another names kinds in `flattens` (a helmet: hair). Such a thing does not lift what lies over it. Where it is covered it is not drawn, near the
   open edge it goes just under the steel, and what hangs out stays as it was.

**From another body** (`lay`, `fit/lay.rs`): a garment made for a game's old body is carried bone by bone onto the template, then bound like any other. For the bones both skeletons have:
turned as the bone turned, as long as the bone (at the end of a chain: as far as its skin reaches), and across from the middle and spread of the old limb's skin to the new one's,
measured by area. A point mixes its bones' changes by its weights; points at one place stay together. Limits: `lay` in `wardrobe.ron`.

**Parts of the body** (`base/framework/human/parts.ron`): the real model has no group for torso, arms or legs, so a part is the skin whose strongest joint is on the part's
list, without the groups it leaves out. A group of that name in the model comes first. Any model with these joint names gets them (`HumanModel::add_parts`).

**Garments are files.** `base/framework/human/wardrobe.ron`: a *shell* (named body parts, pushed out); one more needs a row. `<model>/<name>.sfgarment` beside the model's file: a mesh made for
that model (`fit/file.rs`); one more needs a file. It knows the body it was made for and is refused on another. A mesh the game hands over comes first, then the file, then the row.

**Pictures**: a garment names them by path (`paints`, and for each triangle which one), never holds them, so that a mod's picture takes the old one's place and the game's own compression and mips
hold. Each picture is a mesh of its own (`figure_model`); the colour of the look is laid over it.

## In a scene
`Human::worn` names garments; `HumanLibrary::garment` ties each to a model once, off the frame. A game hands over its own meshes with `insert_garment`, and with
`HumanMaterials` how a picture becomes a material (Morrowind: the same mapping as every other model). Colour and roughness are the garment's. An unknown name is left out and said once in the log.
Scene `level-human` (check HUM-2): `worn` in the level's `humans`, a switch for each garment (`human.wear.<name>`). The game reads wardrobe and parts through its VFS.

## Tests
`sf_human/src/fit/tests.rs`, on the made-up human (84 vertices, and the same with each triangle in sixteen), thin, as made, heavy, tall, tall and heavy: visible
skin outside its garment 0, garment points inside the skin 0. With a bent elbow and knee the count is 0 **around those two joints only**: at hip and shoulder the
made-up limbs stick in the trunk, so nothing can be counted there. Coarse cloth over fine skin does come through when a limb bends; the test uses cloth as fine as the skin.

`lay_tests.rs`: clothes of the made-up human as an old body would have them (arms level, a fifth wider, a sixth shorter, one spine joint fewer) come back to within 2 cm (boots 2.5: a foot's bone runs aslant),
then the counts above.

## Open
- Never run on the real model: its time, its armpits and fingers.
- Morrowind's shirt and cuirass: the tool that reads them, lays them (`lay`) and writes the files. `lay` has only seen made-up bodies, and no garment with a picture was seen drawn.
- Each garment is a draw of its own.
