# The adjustable human

One human model, shaped by weights of named shapes, with a few expressions that move live. **Off** in the game (`character.human.enabled`);
on in the scenes `level-human` and `level-human-races`. Nobody has seen it. The real model is not converted: until then the built-in `made-up`, a figure of square tubes, stands in.

- **Who stands there:** `Human { model, shape, expressions, worn }` on an entity (`superfargoth/crates/sf_human_bevy/src/lib.rs:58`); what is shown: `HumanBody` (`:86`).
- **Someone of a people:** `Human::member` (`RaceMember { race, person }`) names a record `sf.human.race` and a number: build, spread and skin come from it (`make` in
  `superfargoth/crates/sf_human_bevy/src/make.rs`), `shape` on top. The tone is the material's colour (one per tone, dropped with its last wearer), the regions are vertex colours (`tint`,
  `superfargoth/crates/sf_human/src/races/tones.rs`) on surfaces that `human.ron` calls `toned`. The peoples: `HumanLibrary::set_races`, by the game from its records, live. Scene `level-human-races`.
- **A change of shape** is built on a task (`build`, `:238`) and swapped in on the same joints (`show`, `:302`). An expression only writes morph weights (`:418`).
- **On a stage** (`OnStage` on the person's entity, `sf_stage_bevy`): the copies come from `sf_character_bevy`'s `sync_stage_copies`, which asks for no character. It
  runs before the poses, so `HumanPlugin` runs it once more behind a new figure: the copies are there in the frame it is shown.
- **Render layers** of the person go to its meshes (`:438`): Bevy hands none to children.
- **Models:** `HumanLibrary` (`superfargoth/crates/sf_human_bevy/src/library.rs:66`); any name but `made-up` is `<name>.sfhuman` in the host's folder. Missing: a warning, and `made-up`.
- **Garments:** the host's own mesh, else `<model>/<name>.sfgarment` in that folder (`superfargoth/crates/sf_human/src/fit/file.rs`, refused on another body), else a row of `wardrobe.ron`. Pictures are paths; `HumanMaterials` makes their materials.
- **Sliders of a converted model:** `<name>.sliders.ron` beside it (`load_sliders` in the same file), written by `cargo run -p sf_human --release --example human_sliders -- <model>`. They become names one can
  weigh in `Human::shape` (`height`, `weight`, `age`: `framework/records/human.ron`), and every person passes `Sliders::limit` before the build. Made for another body or broken: a warning, the person
  stands without them. `made-up` has stand-ins of eight names.
- **The game:** `GameHumanPlugin` (`bevyrrowind/crates/mw_fx_bevy/src/human.rs:25`): look, wardrobe, joints and parts from `framework/human/` through the VFS, a mod's wins, live when saved; models from `target/human/`.
- **Clothes:** `Human::worn` names garments of `framework/human/wardrobe.ron`; `parts.ron` beside it says which joints make which part of the body (`superfargoth/crates/sf_human/src/parts.rs`).
  Fitted once per garment (`bind`) and once per person (`wear`), `superfargoth/crates/sf_human/src/fit/`; one made for another body is laid onto the template first (`lay.rs`, no tool calls it yet). A garment's `flattens` names
  kinds that give way under it: hair under a helmet. In the level: `worn`, and kit rows `human.wear.<name>`.
- **In a level:** its word `humans` (`superfargoth/crates/sf_level/src/human.rs`), spawned by `bevyrrowind/crates/mw_exterior_bevy/src/level/human.rs:70`. Kit rows
  `human.shape.<name>` and `human.face.<name>` act on the first person (`:41`): one more slider is one more row.
- **The face of an old head:** `superfargoth/crates/sf_human/src/faces/` finds it off the game, from the old mesh (`Fitter::fit`) or, better, from a head that Google's fitter made (`fitted.rs`,
  `Fitter::follow_head`); `HumanLibrary::face` reads `faces/<name>.face.ron` beside the models, a level names it with `head`
  (`Human::head`): its numbers, skin colour and painted marks (`faces/marks.rs`) are put on in `sf_human_bevy/src/make.rs`.
- **Shaping a person** (character creation): `superfargoth/crates/sf_human/src/measures/shaping.rs` `Shaping`: whom to start from, a second one mixed in, moved sliders; `shape()` is the person.
  The rows: `bevyrrowind/crates/mw_rpg_bevy/src/chargen_shape.rs`. The figure on the screen (`bevyrrowind/crates/mw_rpg_bevy/src/chargen_figure.rs`) is a `Human` while the picks have a shape and the
  switch is on, else the game's character; the one before stays until the stage has turned to the next. Its model and clothes: `model` and `worn` of the flow's shape step (`records/chargen.ron`).
  Shots: `inv.framing` slots `chargen_person`, `chargen_person_<part>`, by joint name. Design: `superfargoth/docs/specs/human-creator.md`.

- **Moved by clips:** `HumanMover` (the skeleton's `RigMap`) beside the `Animator` and the bones of `spawn_rig`; `hang` puts a new figure on them in one frame.
  Without it, or when the skeleton does not fit (a warning), the person stands on joints of its own. Proof: `superfargoth/crates/sf_human_bevy/src/moving_tests.rs`.

- **What a level's people do:** `does: "walk"` names a move of `bevyrrowind/base/human/moves.ron` (clips and skeleton from the bundled library, Git LFS), read off the
  frame by `bevyrrowind/crates/mw_exterior_bevy/src/level/human_moves.rs`. On the spot: nothing applies the clip's way. Clips missing: a warning, they stand.

Known limits: the figure of the creation screen stands still; every person is built alone, no levels of detail.

Specs: `superfargoth/docs/specs/parametric-human.md`, `human-dress.md` beside it.
