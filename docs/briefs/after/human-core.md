# human-core (lane life), 25 December, 12:45 Bangkok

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

**Next, in this order**
1. Converter, in `sf_human` behind a feature `convert`, with a binary: `npyz` 0.9 without its `npz` feature (it pulls `zip` 0.6; it
   reads `<U` names as `Vec<char>`) and `zip` 9 with deflate only. Facts about the file are in the spec, "The converter". Weights are
   J x V, groups G x V, `triangle_uvs` T x 3 x 2; assumed, to check on the real file: v runs upward, the axes. The rig is under
   `deformation_rig/` (`joint_names`, `skinning_weights`, `control_joint_indices`, `twist_driver_indices` with a value for none,
   `twist_fractions`; `gnm/shape/gnm_deformation_rig.py`). Pin the SHA-256 of the model card. Licence into `THIRD_PARTY_NOTICES.md`.
2. `EvaluatedHuman` to `sf_model::Model`, then `cook`, then `sf_character` (`assemble`): no second path. Expressions as morph targets
   on the head's part alone, chosen by a file.
3. `sf_human_bevy`, `character.human.enabled` (off), level `human` with sliders on its panel, a wiki page.

**Also open in this lane:** `claude/lane-life` (walkers' fifth optimization slice, the bake's overlap test) is not in `claude/after`:
5 files conflicted at 11:45. Then the tests only `claude/together` has. Neither was started in this run.

Lines to add. CHANGELOG: "The ready-made human: model, named shapes, evaluation and file (`sf_human`); no figure yet."
