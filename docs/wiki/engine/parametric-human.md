# The adjustable human

One human model, shaped by weights of named shapes, with a few expressions that move live. **Off** in the game (`character.human.enabled`);
on in the scene `level-human`. Nobody has seen it. The real model is not converted: until then the built-in `made-up`, a figure of square tubes, stands in.

- **Who stands there:** `Human { model, shape, expressions, worn }` on an entity (`superfargoth/crates/sf_human_bevy/src/lib.rs:49`); what is shown: `HumanBody` (`:67`).
- **A change of shape** is built on a task (`build`, `:199`) and swapped in on the same joints (`show`, `:258`). An expression only writes morph weights (`:323`).
- **Render layers** of the person go to its meshes (`:343`): Bevy hands none to children.
- **Models:** `HumanLibrary` (`superfargoth/crates/sf_human_bevy/src/library.rs:66`); any name but `made-up` is `<name>.sfhuman` in the host's folder. Missing: a warning, and `made-up`.
- **Sliders of a converted model:** `<name>.sliders.ron` beside it (`load_sliders` in the same file), written by `cargo run -p sf_human --release --example human_sliders -- <model>`. They become names one can
  weigh in `Human::shape` (`height`, `weight`, `age`: `framework/records/human.ron`), and every person passes `Sliders::limit` before the build. Made for another body or broken: a warning, the person
  stands without them. `made-up` has stand-ins of eight names.
- **The game:** `GameHumanPlugin` (`bevyrrowind/crates/mw_fx_bevy/src/human.rs:25`): look, wardrobe, joints and parts from `framework/human/` through the VFS, a mod's wins, live when saved; models from `target/human/`.
- **Clothes:** `Human::worn` names garments of `framework/human/wardrobe.ron`; `parts.ron` beside it says which joints make which part of the body (`superfargoth/crates/sf_human/src/parts.rs`).
  Fitted once per garment (`bind`) and once per person (`wear`), `superfargoth/crates/sf_human/src/fit/`. In the level: `worn`, and kit rows `human.wear.<name>`.
- **In a level:** its word `humans` (`superfargoth/crates/sf_level/src/human.rs`), spawned by `bevyrrowind/crates/mw_exterior_bevy/src/level/human.rs:70`. Kit rows
  `human.shape.<name>` and `human.face.<name>` act on the first person (`:41`): one more slider is one more row.

- **Moved by clips:** `HumanMover` (the skeleton's `RigMap`) beside the `Animator` and the bones of `spawn_rig`; `hang` puts a new figure on them in one frame.
  Without it, or when the skeleton does not fit (a warning), the person stands on joints of its own. Proof: `superfargoth/crates/sf_human_bevy/src/moving_tests.rs`.

- **What a level's people do:** `does: "walk"` names a move of `bevyrrowind/base/human/moves.ron` (clips and skeleton from the bundled library, Git LFS), read off the
  frame by `bevyrrowind/crates/mw_exterior_bevy/src/level/human_moves.rs`. On the spot: nothing applies the clip's way. Clips missing: a warning, they stand.

Known limits: every person is built alone, no levels of detail.

Specs: `superfargoth/docs/specs/parametric-human.md`, `human-dress.md` beside it.
