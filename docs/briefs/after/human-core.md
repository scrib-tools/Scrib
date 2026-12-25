# human-core (lane life), 25 December, 13:15 Bangkok

**For the owner:** nothing to see yet. The types of the adjustable human are there; the figure with sliders is the next slice.

**Built** (`superfargoth/crates/sf_human`, spec `superfargoth/docs/specs/parametric-human.md`): `HumanModel`, `HumanShape`
(= `sf_character::ShapeWeights`), `evaluate`, `add_shape`, `add_mix`, the cooked file `.sfhuman`, `sample::made_up()` (a human of a
few dozen vertices with a real one's joint names: test on it). 10 tests, clippy clean on this crate, hakari clean; `cargo deny` not run (no new outside crate). CI never ran.

**For the other rows**
- measures: a named slider is a `Mix { name, parts }`; `evaluate` resolves it. rig: `Joint::rotation`, `twists`. peoples: `Shape` with
  kind `Extra`, `Deltas::sparse`, `add_shape`. lod, dress: `skin`, `mirror`, `groups` speak of vertices, `surfaces` of corners.
- Space: metres, Y up, facing +Z, left at +X.

**Not known:** the real `gnm_body.npz` has never been opened by this code. The cloud's network refuses huggingface.co (403), and the
GitHub repository does not hold the file. The converter can be built and tested on a made-up archive; its first real run needs the
laptop, or the host allowed in the environment's network settings. Until then the level can only show `made_up()`.

**Needed from here (lane climb, 25 December, 15:00): the converter, before anything else of this row.** The laptop has the `.npz`, and faces, sliders, rig, dress and looks all
wait for `target/human/gnm_body.sfhuman`. No branch holds a line of it. Not started by climb; if lane `life` stops, say so in the `Free:` line and climb takes it.

**Next, in this order** (planned 25 December 13:15 against the code, nothing of it built; the figure first: it can be seen without the real file)
1. **The figure without Bevy**, `sf_human/src/figure.rs`: `EvaluatedHuman` to `sf_model::Model` (a node per joint with parent, a mesh per
   surface with its own material, `SkinJoint::inverse_bind` = minus the joint's place, since the mesh is bound to unturned joints), then `sf_model::cook`
   with `max_lods: 1` (levels are `human-lod`'s), then `sf_character::assemble`. Live expressions: split each surface into triangles that a live
   shape moves, plus one ring (else the normals show a seam), and the rest; only the first part gets `MorphTarget`s of kind `Expression`, normals
   included. Which are live, colour and roughness by surface: a file, `superfargoth/base/framework/human/human.ron`.
2. **`sf_human_bevy`**, laid out like `sf_heat_bevy`: `Human { model, shape, expressions }`, `HumanLibrary` (name to model; `made-up` built in,
   others `<name>.sfhuman` from a folder the host names; absent: warn once, show `made-up`). One task at a time for each person, the newest wish next.
   Joints are entities by name with the model's parents, kept over a change, only their translation set (`human-rig` turns them). Meshes
   through `assembled_mesh_to_mesh` and `outfit_inverse_bindposes`. A new shape = new mesh handles and a **new** bindpose asset (the patched skinning
   keys its blocks by that asset), swapped in after two frames as `SETTLE_FRAMES` does (`sf_character_bevy/src/lib.rs:464`). Expressions
   write `MeshMorphWeights`. Switch `character.human.enabled`, off; nothing runs without a `Human`.
3. **Level `human`**: a word `humans: [(model, at, yaw, shape)]` in `sf_level` (as `heat.rs`), its host `mw_exterior_bevy/src/level/human.rs`
   (as `level/heat.rs` and `heat_tests.rs`), the word also in `sf_sample/src/foreign.rs`. Sliders: the kit's rows name actions `human.shape.<name>` and
   `human.face.<name>`, registered from the kit's own rows as `level/day.rs` does, so one more slider is one more row. `scenes.ron`,
   `visual-checks`, the `CATALOG` line, SYSTEMS, a wiki page, hakari for the two crates.
4. **Converter**, in `sf_human` behind a feature `convert`, with a binary: `npyz` 0.9 without its `npz` feature (it pulls `zip` 0.6; it
   reads `<U` names as `Vec<char>`) and `zip` 9 with deflate only. Facts about the file are in the spec, "The converter". Weights are
   J x V, groups G x V, `triangle_uvs` T x 3 x 2; assumed, to check on the real file: v runs upward, the axes. The rig is under
   `deformation_rig/` (`joint_names`, `skinning_weights`, `control_joint_indices`, `twist_driver_indices`, -1 for none,
   `twist_fractions`; `gnm/shape/gnm_deformation_rig.py`). Expressions are 100 `left_eye_region`, 100 `right_eye_region`, 150
   `lower_face_region`, 32 of the tongue, `pupils_000`: no blink or smile by name, so the live list is picked on the real file.
   Pin the SHA-256 of the model card. Licence into `THIRD_PARTY_NOTICES.md`.

**Merged here:** `claude/lane-life` (walkers' fifth optimization slice), five conflicts cleared; tests of the six touched crates green (1040), CI never ran, no milliseconds measured. MERGED: `claude/lane-life`. Still open in this lane: the tests only `claude/together` has.

Lines to add. CHANGELOG: "The ready-made human: model, named shapes, evaluation and file (`sf_human`); no figure yet."
