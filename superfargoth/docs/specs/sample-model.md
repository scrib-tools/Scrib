# People of the sample as models

The sample's people are capsules. They become a real model with a skeleton that stands, walks, jogs, sprints, falls and swims, brought in as
files through the engine's own import. Row `sample-model`. Off for nobody: the sample is the engine's own scene; the game does not use it.

## Industry comparison

Opened 2026-12-25:
- **Godot, third-person demo** ([player.gd](https://raw.githubusercontent.com/godotengine/tps-demo/master/player/player.gd)): the script names a state (`walk`, `strafe`, `jump_up`,
  `jump_down`) and sets a blend position from the length of the motion; which clips that means is in the animation tree, a file.
- **Kenney's 3D platformer kit** ([player.gd](https://raw.githubusercontent.com/KenneyNL/Starter-Kit-3D-Platformer/main/scripts/player.gd),
  [readme](https://raw.githubusercontent.com/KenneyNL/Starter-Kit-3D-Platformer/main/README.md)): `idle`, `walk` and `jump` by name in the script, faded over 0.1 s; the walk's
  speed follows the character's. Its models are CC0 and part of the kit.
- **Bevy** ([animated_mesh.rs](https://raw.githubusercontent.com/bevyengine/bevy/main/examples/animation/animated_mesh.rs)): a glTF scene, one clip by its number; no choice by speed.
- **OpenMW** ([character.cpp](https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwmechanics/character.cpp)): the clip's own speed divides the character's, so that feet do not slide.

Unreal's and Unity's own pages could not be opened from the cloud, so nothing is claimed about them.

Taken: a starter comes with a figure anyone may use (Kenney); the host says only how fast, in the air, in the water, and a file says which clips (Godot);
the clip's pace follows the speed (OpenMW, Kenney), which the engine's `SpeedMatch` does.

## Reuse check

All of it exists in the engine and no crate is needed: `sf_model` `GltfImporter` and `cook` (figure), `sf_anim` `GltfAnimImporter` and `cook_clip` (skeleton, clips),
`sf_anim_graph` `compile_str` (which clip when), `sf_anim_bevy` `Animator`, `spawn_rig`, `sf_model_bevy` `spawn_skinned`. `sf_anim_bevy/examples/blendspace.rs` shows them together.
Bevy's own glTF scenes and graphs are not used: the engine has its own, and two ways of animating would be two to look after.
`sf_character_bevy` (outfits, held items, many alike) wants an adapter with baked products; for a figure of one piece it is too much.
Figure and clips: Quaternius' Universal Animation Library, CC0 1.0, which this repository has already for the other game.

## Owner

The look is a choice: `docs/reviews/sheet-sample-people-2026-12-25.html`. The way of the files is the same for each, so it is built meanwhile with the plain figure.

## How it works

- `records/bodies.ron`, kind `sample.body`, its id a person's, a creature's or `sample/player`: `model` (a `.glb` below `assets/`), `graph` (which clip when), `paint` (the materials
  of the model that take the wearer's colour). Who has no record stays a capsule. One more: a record, and a model if it is another.
- `animation/person.animgraph.ron` gets three numbers and nothing else: `speed` (m/s over the ground, for a figure of the model's own size), `air`, `swim` (yes or no). A graph that lacks one is not told it.
- The model is made ready beside the game (a task); until then, and if a file is wrong, one sees the capsule; the log says which file and why.
- The figure is as tall as its wearer: the model's height, measured, scaled. The body's own leaning and falling (`animation/body.ron`) go on over it.
- A model faces +z and stands on y = 0, metres, its root joint the first one: as Blender writes glTF.

## Not there

- No clips for swinging, being hit and dying: weapon and body follow their timed points as before, and the arms do not know of the weapon or of what is held.
- No jump start and landing, no turning on the spot, no steps to the side; feet do not feel slopes. The engine has all of it; the file and the host here do not ask for it.
- Read at the start, not while it runs.
