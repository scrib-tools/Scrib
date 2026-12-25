# Elves, orcs, cats and lizards from one human (`human-peoples`)

The ready-made human ([`parametric-human.md`](parametric-human.md)) learned adult people. Pointed ears, a heavy brow, a jutting jaw are not in it. A *pull* adds such a feature: a text record that names a place on the
body, a direction and a reach. For any game and any model. Code: `sf_human::pulls`; data: `sf.human.pull` records.

## Owner
- 2026-12-25, page `docs/reviews/sheet-human-peoples-2026-12-25.html`, answered 19:20: **B** (elves and orcs pulled from the human head, orc tusks small teeth of their own, cats and lizards heads of their own on the
  same body), "best inspo here is Oblivion remastered".
- Ears: no answer, so the page's default: Morrowind's length, measured on the old heads (laptop).

## Industry comparison
Opened 2026-12-25:
- **Oblivion Remastered:** a race has a head of its own, and face sliders and age work on top of it, as the maker of a face tool for it describes
  ([FaceOff, README](https://github.com/DerHeimataerde/Oblivion-Remastered---FaceOff-Real-World-Faces/blob/HEAD/README.md): it "sets the face sliders, the race's head and the age"). **Taken:** the feature belongs to the people, the
  player's sliders come on top. Its look could not be studied here: the wikis and mod pages are blocked in this session, and no picture was seen. No file or code of the game was opened.
- **Skyrim:** a model for each head part and files of shapes for race and character creation, both ways together
  ([xEdit `wbDefinitionsTES5.pas`](https://github.com/TES5Edit/TES5Edit/blob/dev-4.1.6/Core/wbDefinitionsTES5.pas)). **Taken:** a shape by name that a race sets, tusks as a part.
- **MakeHuman:** pointed ears as a list of moved points ([`l-ear-shape-pointed.target`](https://github.com/makehumancommunity/makehuman/blob/master/makehuman/data/targets/ears/l-ear-shape-pointed.target), CC0). **Not taken as a file:**
  it numbers another mesh. That is why a pull names no vertex number.
- **Blender,** proportional editing: smooth falloff `3t² - 2t³` ([`transform_generics.cc`](https://github.com/blender/blender/blob/main/source/blender/editors/transform/transform_generics.cc), `PROP_SMOOTH`) and "connected only", the
  distance over the triangles, not through the air ([`transform_convert_mesh.cc`](https://github.com/blender/blender/blob/main/source/blender/editors/transform/transform_convert_mesh.cc),
  `transform_convert_mesh_connectivity_distance`). **Taken: both ideas, our own code.** Through the air a pulled ear drags the scalp behind it.

## Reuse check
- `HumanModel::add_shape`, `ShapeKind::Extra`: a pull becomes a shape like any other; saves, sliders, clothes and `Race::shape` know it by its name already.
- `Races` carries the records from the game's record set to `HumanLibrary`; no new way in.
- Crates: `parry3d` has no distance along a surface. The walk is a few dozen lines.

## Design
A record `sf.human.pull`; its id is the name of the shape:
- `within`: groups that may move, the first the model has counts (`["ears", "head"]`: a model without ears lends its head). None there: the pull is left out, and the log says so once.
- `handles`: each picks the vertex **farthest along a direction** (`pick`) in its groups `on` (all the model has; none: in `within`), moves it by `by` metres at weight 1, and the skin around it less and less up to `reach` metres along the skin. Handles add up.
- `both_sides` (default yes): written for the person's left (+X), done on the right as in a mirror. Each side takes its own vertex on its own half.

Only vertices move, no joint: a pull is for skin, never for a longer limb. Expressions are offsets on top, so a pulled mouth still opens; whether it looks right is for the eye.

When: once for each model, when the library makes it ready, off the frame. In play it costs what any shape costs. One more feature needs: a record. One more people: a `sf.human.race` with that name in `shape`.

## Tests
A finely cut made-up head with a flap for an ear: the tip moves by what is written, the skin behind it stays though it is near through the air; both sides mirrored; a handle that takes hold in a group of its own; a model without the group; bad numbers in a file; the
framework's own pulls on the made-up human; in `sf_human_bevy` a person of a people has the pulled shape.

## Open
- All lengths in `human_races.ron` are guesses until measured on Morrowind's heads and seen on the real model.
- Tusks (a garment with its own small mesh), then cat and lizard heads: a mesh, its own jaw and lids (`head-rig`), a neck that meets the body. Where those meshes come from is not decided.
- A muzzle pulled out of the human head: a cheap trial by a record, on the laptop, before a mesh is made.
