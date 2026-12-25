# human-rig (lane people), 25 December

**For the owner:** nothing to see yet. The adjustable human can move with the clips we have; it needs the figure (`human-core`) to show it.

**Built.** Spec `superfargoth/docs/specs/human-rig.md` (researched; Unreal's and Unity's manuals could not be opened from the cloud).
- `sf_human::rig(model, person, joint_map, skeleton, rig_map) -> HumanRig`: once per person. The game's skeleton gets the person's lengths.
- `sf_anim::Proportions::apply`: each posed frame. Feet where the clip puts them, hips sink for a short leg, two hands on one grip keep their
  distance. `sf_anim_bevy::BodyProportions` (component) runs it before the bones are written; without it nothing runs.
- `superfargoth/base/framework/human/gnm_joints.ron`: the model's joints as bones.
- Tests on made-up content: a small, tall and heavy body, four poses; the soles within 2 mm of the ground when standing, feet within
  5 mm, arms within 0.5 degrees. A thigh far shorter than its shin (0.24 to 0.42 m) misses a deep crouch by 3.5 cm: no real body is so.

**For `human-core`** (three lines of use):
1. `SkinnedMesh`: joints and inverse binds from `HumanRig::palette`. It is in the order of the model's joints: `HumanModel::skin` stays as it is.
2. The body entity's scale is `HumanRig::scale` (`CharacterRecipe::scale`), times a race's if one is wanted.
3. `BodyProportions(Arc::new(rig.proportions))` on the entity with the `Animator`. Its skeleton and `RigMap` are the game's own
   (Morrowind: `mw_actors/src/source.rs` `rig_maps`; the T-pose must be filled in, `RigMap::auto_align`).
Read the joint map through the VFS. One need: `sample::made_up()` has no right toe; both feet should have one.

**The laptop,** after the converter has written `target/human/gnm_body.sfhuman`:
`bash bevyrrowind/tools/cargo_turn.sh test -p sf_human measure_the_real -- --ignored --nocapture`
It prints which joints have no bone, how long each finger joint is, the fit's scale and time. If `_1` of a finger is a long bone in the palm,
the finger lines of the joint map move up by one.

**Twist joints** (second slice, 25 December 14:00). A wrist turned by 150 degrees no longer wrings the forearm: in the test the plain skin
shrinks a ring in its middle to under 0.6 of its width, the finer joints keep it within 0.1 %. Every finer joint moves as the makers' formula says, on all four bodies.
For `human-core`, when `HumanRig::twisted` is there (the made-up model has none, the real one has):
1. The mesh's weights from `TwistRig::skin`, not `HumanModel::skin`; joints and inverse binds from `TwistedRig::palette`.
2. `sf_anim_bevy::spawn_twists(commands, body, &SkeletonBinding, &twisted.joints)` gives the entities for the names that begin with `twist#`;
   all other names are the skeleton's. Another shape: despawn `BodyTwists::entities` first.
3. The converter: `follows` = `control_joint_indices`, `driver` = `twist_driver_indices` (-1: none), `share` = `twist_fractions`, all 88 rows in their order.
A body that only a ragdoll moves, with its graph asleep, keeps the last twist.

**Not known:** nobody has seen it move; the real model was never opened (huggingface.co refused, 403); no Morrowind skeleton was tried; cost
not measured. CI never ran.

**Next**
1. Hands on a ledge or lever: the goals in the graph are for the game's own arms.
2. Then `claude/after-parkour`: nothing newer than its handoff.

Lines to add. CHANGELOG: "The ready-made human plays the clips a game has, whatever its proportions (`sf_human::rig`, `sf_anim::Proportions`)." "A turned wrist turns the ready-made human's forearm with it (`sf_anim::TwistShare`)."

MERGED: claude/after-human-rig into claude/after. After the merge: tests of `sf_human` (23) and clippy of `sf_human`, `sf_anim_bevy` green; the 17 tests of
`sf_anim_bevy` and clippy of `sf_anim` ran just before it.

MERGED again, with the twist joints (25 December, 14:15): after the merge the tests of `sf_human` (26) and `sf_anim_bevy` (18) and clippy of `sf_anim`, `sf_human`, `sf_anim_bevy`
are green. `sf_anim`'s own tests were not run (one new file, nothing changed). CI never ran.
