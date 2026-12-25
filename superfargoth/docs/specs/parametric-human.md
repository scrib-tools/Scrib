# The ready-made human (parametric)

One mesh with body, head and hands; named weights turn it into a person; from there it is an ordinary skinned part of
`sf_character`. For any game. Facts, licences and risks of the model: `docs/research/parametric-human-2026-12-25.md` (repo root).

Status 2026-12-25: types, evaluation, file, figure (`sf_human`) and the scene (`sf_human_bevy`) and the converter built.
Nobody has seen it. Off (`character.human.enabled`), and no game links it yet. **The real model file has never been opened by this code**: the build machine could not reach its host.

## Owner
- 2026-12-25: no rounder old bodies, "we'll provide humanoit - like solution", the way of Humanoit and Google's head.
- 2026-12-20: a ready-made parametric human, body and face, is "pretty important", belongs with character creation, and Morrowind
  gets it as a replacer.
- The words above fix the direction. What a player sees when shaping a person has its own page (row `human-creator`).

## Industry comparison
Opened 2026-12-25:
- [GNM Body](https://github.com/google/GNM/blob/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape/README_BODY.md) (Apache-2.0): 37,105
  vertices, 64 joints, 352 identity and 383 expression shapes, no neural network. The rest pose is a sum:
  [`vertex_positions_bind_pose` and `joint_positions_bind_pose`](https://github.com/google/GNM/blob/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape/gnm_common.py)
  add the weighted bases to the template, for vertices and joints alike. **Taken: this sum, and joints as part of a shape.**
- [MHR](https://github.com/facebookresearch/MHR) (Meta, Apache-2.0): 45 identity and 72 expression parameters, 7 detail levels, but
  pose corrections from a neural network, and no eyes, teeth or tongue. A yardstick for `human-lod`, not our model.
- [Anny](https://github.com/naver/anny) (Apache-2.0, CC0 data of MakeHuman): named sliders for age, weight and gender, 104 bones.
  A source for `human-measures`.
- [MPFB2 `targetservice.py`](https://github.com/makehumancommunity/mpfb2/blob/master/src/mpfb/services/targetservice.py): sliders are
  sparse offsets by name on one mesh, stacked and then baked. **Taken: an extra shape is a file beside the model.**
- Unreal's Mutable bakes shape morphs into the made mesh and keeps only the moving ones; so does our `assemble` (source and
  comparison: `character.md`, "Industry comparison").

## Reuse check
- *Bevy 0.20*: skinned meshes and morph targets, at most 256 targets a mesh (`bevy_mesh` `morph.rs:15`). Used for expressions only.
- *Ours*: `sf_character::ShapeWeights` is the person (already in `CharacterRecipe::shape`, saved, hashed); `sf_model` is the skinned
  model it becomes; `assemble` draws it. No second path for people.
- *Crates*: none reads this model. `npyz` (MIT) for the arrays and `zip` (MIT) for the archive, in the converter only.
- *Our own*: the model's types, the sum, the file, the converter. The project's own evaluators are Python.

## The model (`HumanModel`)
Space: metres, Y up, facing +Z, the person's left at +X, feet on the ground (the space of `HumanoidBone`). The converter turns
every source into it.

| Part | What |
|---|---|
| `positions`, `skin`, `mirror`, `groups` | for each *vertex*: a point of the surface, at most four joints |
| `corners`, `surfaces` | what is drawn: a vertex on a texture seam has several corners; a surface may have its own material |
| `joints` | name, parent (before its children), position, how the source turns it at rest. The mesh is bound to unturned joints |
| `shapes` | name, kind (`Identity`, `Expression`, `Extra`), offsets of vertices and of joints at weight 1 |
| `mixes` | a name that sets several shapes: the source's correlated bone lengths, and named measures later |
| `twists` | optional finer limb joints with their own weights |

- `Deltas`: 16-bit steps of the largest offset, whole or only the points that move, whichever is smaller. Error at most half a step.
- `add_shape`, `add_mix`: from a game or a mod, same types, checked against the model; the same name replaces.
- `HumanModel::check` runs on every load. A model that passes never makes `evaluate` panic (tested with cut and flipped files).
- `sample::made_up()`: a human of a few dozen vertices with a real one's joint names. Every row tests on it.

## Evaluation
`evaluate(&HumanModel, &HumanShape) -> EvaluatedHuman { positions, normals, joints, ignored }`: off the frame, once per change,
cached by `HumanShape::key`. Normals are smooth over texture seams. `ignored`: names the model does not have; the host warns once.
Weights by name, so a save outlives a new model.

Expressions stay live: a file names the few that become morph targets, on the part they move alone (next section).

## The figure
`figure(&HumanModel, &EvaluatedHuman, &HumanLook) -> HumanFigure { outfit, ignored }` (`figure.rs`): the person as a `sf_model::Model`, cooked
with one level, through `sf_character::assemble`. A node for each joint, unturned; the palette is in the order of the model's joints, so
`HumanRig::palette` can take its place. A mesh's material has its surface's name.

- **The cut.** The renderer stores and adds a target for every vertex of the mesh that carries it. So each surface is two meshes: the
  triangles a live expression moves or turns, and the rest. A triangle with a moving vertex turns the normals of its other vertices, so
  their triangles are live too: one ring more. Where the parts meet nothing moves or turns, and both sides have one normal (tested).
- Normals of a target are those of the person with that expression at weight 1, less the person's own.

`HumanLook` is the file `base/framework/human/human.ron`: live names, colour and roughness by surface, one look for any other surface.

(decided by the agents, owner to confirm)
- A live name may be a shape or a mix of shapes, all of kind `Expression`: the model has numbered parts, not a blink. Any other name is
  left out and told: who a person is moves joints, and joints stand still under a morph target. An expression's own joint offsets do
  not count while it is live.
- One look file for all models, a surface's look by its name. Roughness is not in `sf_model::Material`; it is read from the look by name.
- Offsets under a micrometre count as still (`MORPH_EPSILON`). To check on the real file: whether an expression of the face moves the whole body
  by more than that; then its part is the whole body.

## In a scene (`sf_human_bevy`)
`Human { model, shape, expressions }` on an entity, feet on it; `HumanPlugin`; `HumanLibrary` holds the models by name and the look. `made-up` is
built in; any other name is `<name>.sfhuman` in the folder the host sets (`set_folder`), or a model it gives (`insert`). A missing one
is warned of once and the made-up human stands there. A change of the library makes every person anew.

- **Built on a task**, one at a time for each person: evaluate, cut, cook, assemble, meshes. The next build takes the newest wish. A
  finished figure is shown before the next is taken, so a dragged slider shows people on the way and ends with the last.
- **A change** keeps the joints' entities (by name and parent) and sets their translation only. New meshes and a new asset of inverse binds go in
  and the old meshes out in one flush, `SETTLE_FRAMES` after the upload. The first figure is shown at once.
- **Render layers** of the person's entity go to its meshes, now and when they change: Bevy hands none to children.
- **Expressions** write `MeshMorphWeights`, only where a weight changed.
- `HumanBody` on the same entity says what stands there: `root`, `joints`, `meshes`, `model`, `shape`, `live`. `HumanStats`: figures made, last build in ms.
- With the switch off, or without a `Human`, no system runs. Switched off, all figures go; the component taken off, its figure goes.

(decided by the agents, owner to confirm)
- New mesh entities at a change, as `sf_character_bevy` does it: how many parts there are may change too.
- Bounds follow the joints (`DynamicSkinnedMeshBounds`): right in any pose, a cost for each person and frame. For crowds: row `human-lod`.
- Two people of the same weights are built twice. A cache by `HumanShape::key` when many of them stand somewhere.
- `human.ron` is read from disk by `HumanLibrary::default`; a game hands over the text of its VFS (`HumanLook::parse`, `set_look`), so that a mod's file wins.

In a level: its word `humans` (test-levels.md). The game's plugin (`GameHumanPlugin`) reads the look through its VFS and names the folder of models.

**Moved by clips** (`HumanMover`, human-rig.md): beside the `Animator` and its bones on the person's entity. The fit (`sf_human::rig`) is part of the
same build; meshes, binds, scale and `BodyProportions` change in one frame, between Evaluate and Apply, and only one in which the bones are written.
The `Animator` is not touched, so the clip runs on. The entity's scale is then the person's own. Clothes follow the finer joints of a limb too
(`BoundGarment::finer_skin`). Not fitting, or without a mover: it stands as before. (decided by the agents, owner to confirm)

## The file (`.sfhuman`)
`SFHUMAN\0`, version (`u32`, little-endian), postcard. An older version is an error that says "convert the model again".

## The converter
`sf_human::convert` and the program `human_convert`, both behind the feature `convert` (off; nothing of it in a game). Built and tested on an archive
written by hand; **never run on the real file**.

    bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --features convert --bin human_convert -- target/human/gnm_body.npz target/human/gnm_body.sfhuman

- Without the file it prints the address and a `curl` command. No network code. The SHA-256 is compared first, when it is pinned:
  `sf_human/src/convert/gnm_body.sha256` or `--sha256`. **Not pinned yet** (the model card could not be opened): it prints the file's own.
- Arrays by name (`npyz`, `zip`, deflate only), row or column order, f4/f8, i1 to i8. Sizes have limits; a missing, cut or misshapen array is an error by name.
- Surfaces: the seven texture tiles (`TILES`). Corners join where vertex and texture place agree; v is turned to run downward.
- Axes from the joints (hips to head, right to left leg, feet to toes), quarter turns only; a mirror image or a slanted body is refused. Unit from the height.
- Shapes keep the file's names (`skel_*`, `body_*`, `face_*`); each row of `skeletal_pca_mapping` is a mix `skeleton_000` and on; the finer joints in their order.
- The page: counts, height, axes, weight dropped beyond four joints, vertex groups, expression families with what they move, the iris' middle, times, what
  was left out, and **what is not as the documents say**. The licence is written beside the cooked file.

## Who builds what
`docs/briefs/lanes/human.md` on `claude/orders`. A need of another row: one line below, not an edit.

## Open
- The real file: size cooked, time to evaluate, axes, whether the pose reads well. First thing to run on a machine that can fetch it.
