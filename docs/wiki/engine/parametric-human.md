# The adjustable human

One human model, shaped by weights of named shapes, with a few expressions that move live. **Off** in the game (`character.human.enabled`);
on in the scene `level-human`. Nobody has seen it. The real model is not converted: until then the built-in `made-up`, a figure of square tubes, stands in.

- **Who stands there:** `Human { model, shape, expressions }` on an entity (`superfargoth/crates/sf_human_bevy/src/lib.rs:52`); what is shown: `HumanBody` (`:72`).
- **A change of shape** is built on a task (`build`, `:206`) and swapped in on the same joints (`show`, `:265`). An expression only writes morph weights (`:330`).
- **On a stage** (`OnStage` on the person's entity, `sf_stage_bevy`): the copies come from `sf_character_bevy`'s `sync_stage_copies`, which asks for no character. The person's
  build runs before it (`HumanPlugin`), so a new figure has its copies in the frame it is shown.
- **Render layers** of the person go to its meshes (`:350`): Bevy hands none to children.
- **Models:** `HumanLibrary` (`superfargoth/crates/sf_human_bevy/src/library.rs:66`); any name but `made-up` is `<name>.sfhuman` in the host's folder. Missing: a warning, and `made-up`.
- **The game:** `GameHumanPlugin` (`bevyrrowind/crates/mw_fx_bevy/src/human.rs:25`): look from `framework/human/human.ron` through the VFS, a mod's wins, live when saved; models from `target/human/`.
- **In a level:** its word `humans` (`superfargoth/crates/sf_level/src/human.rs`), spawned by `bevyrrowind/crates/mw_exterior_bevy/src/level/human.rs:70`. Kit rows
  `human.shape.<name>` and `human.face.<name>` act on the first person (`:41`): one more slider is one more row.
- **Shaping a person** (character creation): `superfargoth/crates/sf_human/src/measures/shaping.rs` `Shaping`: whom to start from, a second one mixed in, moved sliders; `shape()` is the person.
  The rows: `bevyrrowind/crates/mw_rpg_bevy/src/chargen_shape.rs`. The figure on the screen (`bevyrrowind/crates/mw_rpg_bevy/src/chargen_figure.rs`) is a `Human` while the picks have a shape and the
  switch is on, else the game's character; the one before stays until the stage has turned to the next. Its model and clothes: `model` and `worn` of the flow's shape step (`records/chargen.ron`).
  Shots: `inv.framing` slots `chargen_person`, `chargen_person_<part>`, by joint name. Design: `superfargoth/docs/specs/human-creator.md`.

Known limits: no animation on the figure yet, so it stands still in the creation screen; every person is built alone, no levels of detail.

Spec: `superfargoth/docs/specs/parametric-human.md`.
