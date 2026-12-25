# The ready-made human (parametric)

One mesh with body, head and hands; named weights turn it into a person; from there it is an ordinary skinned part of
`sf_character`. For any game. Facts, licences and risks of the model: `docs/research/parametric-human-2026-12-25.md` (repo root).

Status 2026-12-25: types, evaluation and file built (`sf_human`); the converter and the scene are next. Off in the game
(`character.human.enabled`). **The real model file has never been opened by this code**: the build machine could not reach its host.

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

Expressions stay live: a file names the few that become morph targets, on the head's part alone.

## The file (`.sfhuman`)
`SFHUMAN\0`, version (`u32`, little-endian), postcard. An older version is an error that says "convert the model again".

## The converter
Reads `gnm_body.npz` (79 MB, never in git) and writes the cooked file, the licence beside it.
- Fetched by one command from `huggingface.co/google/gnm-v4`, no login; the SHA-256 is compared before anything is read.
- Arrays by name (`gnm_data_schema.py`); weights are joint x vertex, groups group x vertex.
- Surfaces are the seven texture tiles, from the vertex groups (`gnm_udim.py` `UDIM_TILE_REGIONS`).
- Axes are measured from the joints (hips to head, foot to toes, left foot), turned by quarter turns, and refused when they fit none.
- `skeletal_pca_mapping` becomes one mix per row.

## Who builds what
`docs/briefs/lanes/human.md` on `claude/orders`. A need of another row: one line below, not an edit.

## Open
- The real file: size cooked, time to evaluate, axes, whether the pose reads well. First thing to run on a machine that can fetch it.
