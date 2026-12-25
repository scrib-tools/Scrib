# The ready-made human moves with our clips

A person of any size, shaped from `sf_human` ([parametric-human.md](parametric-human.md)), plays the clips a game already has. No new
clips, no second animation path. Rules for any game; the off switch is the human's own (`character.human.enabled`).

## Owner
- 2026-12-25: "we'll provide humanoit - like solution"; tonight one adjustable body with one adjustable head, walking. The words fix the
  direction; the player sees no choice here, so there is no page.

## Industry comparison
Opened 2026-12-25:
- [Godot `retarget_modifier_3d.cpp`](https://github.com/godotengine/godot/blob/master/scene/3d/retarget_modifier_3d.cpp): each frame, rotations
  carried between two rests by precomputed bases; a position is the offset from rest, scaled by the ratio of the two `motion_scale`, added to
  the target's rest. No correction of the feet. **Taken: offsets from rest, one scale for the motion. Added: the feet.**
- [ozz-animation `sample_foot_ik.cc`](https://github.com/guillaumeblanc/ozz-animation/blob/master/samples/foot_ik/sample_foot_ik.cc): goals for the
  ankles first, then the pelvis is lowered as far as the lowest ankle needs, then two-bone legs, then the ankle's turn. **Taken: this order.**
- [GNM Body](https://github.com/google/GNM/blob/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape/README_BODY.md): 64 joints in an A-pose, 24
  more that share a limb's twist (0.25, 0.5, 0.75), no pose corrections.
- [OpenMW `npcanimation.cpp`](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwrender/npcanimation.cpp): a race's height is a scale of the
  whole figure. We keep that for the common part of a person's size, and add what differs from limb to limb.
- Not opened: Unreal's and Unity's manuals (the build machine cannot reach them).

## Reuse check
- *Ours*: `RigMap`, `auto_align` (a T-pose for any rig), `RigMap::retarget_rig` (leg chains), `solve_limb`. `Retargeter` makes a clip for another
  skeleton at the bake; for people it would multiply every clip by every person, so it is not used.
- *Crates and Bevy*: nothing carries a pose between proportions; Bevy plays curves on named targets only.

## Design
A clip is bound to a skeleton's names and parents, not to its lengths. So a person is **the game's own skeleton with other lengths**.
Graph, events, sockets, foot placement and weapons stay as they are.

1. **Map** (a file, `base/framework/human/gnm_joints.ron`): the model's joints to `HumanoidBone`. The game's side is its `RigMap`.
2. **Once per person** (`sf_human::rig`): both rigs stand in the same T-pose. The person's joints give the lengths of the game's skeleton. What the
   game has and the human has not (root, weapon bone) keeps its place, or its share of the way between two known joints. The inverse binds
   lead from the model's own pose to the game's joints, so the mesh is not touched and any rest pose will do.
3. **One scale** for the body: how high the hips stand over the sole. The body entity carries it, as a race's scale. Steps, root motion and probes
   already honour it.
4. **Each posed frame** (`sf_anim::Proportions`), only for who has it: local offsets change; the feet go where the clip puts them, beside
   the person's own hips, the lower of heel and ball at the clip's height; the hips sink when a leg is too short; legs by `solve_limb`; feet keep
   their turn. Hands follow the arms' turns. Two hands close together keep the distance they have in the clip (a long weapon).

## Twist
A turned wrist wrings a forearm that hangs on two joints. A model may bring finer ones (`HumanModel::twists`), each with a share of a driver's twist.
- **Rule**, read in the makers' code ([`gnm_deformation_rig.py`](https://github.com/google/GNM/blob/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape/gnm_deformation_rig.py),
  `deformation_joint_transforms_world`): a finer joint moves with the joint it follows, turned about the limb at that joint by its share of the driver's twist;
  one that follows its own driver has the whole twist already, so it takes `share - 1`. Forearm by the hand, shin by the foot, upper arm and thigh by themselves.
- **Ours**: the limb's axis runs to the next joint of the *person*, not of the template, so the far end stays put on any body. Each finer joint is an entity
  on the bone it follows, with a turn and nothing else (`sf_anim::TwistShare`, `sf_anim_bevy::spawn_twists`): no second skeleton, no clip knows of it.
- `HumanRig::twisted` holds the palette for `TwistRig::skin` and the joints to add. Without it the plain skin works as before.

## Open
- Hands on a ledge or a lever: the graph's goal is for the game's own arms.
- The finger numbers: `_1` to `_3` are taken for the three segments, `_4` for the tip. To check on the real file.
